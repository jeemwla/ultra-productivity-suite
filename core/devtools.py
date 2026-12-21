"""
Shared routes every Ultra Suite web app mounts (alarm, sentinel, insights):

  /__ui/<file>          shared UI assets: theme.css, theme.js, motion.js (core/static)
  /__dev/reload.js      live reload in dev mode (ULTRASUITE_DEV=1); empty script otherwise
  /__dev/version        newest modification time of the app's UI files
  /api/theme            GET/POST the theme chosen in any app, so all apps match
  /api/update           GET: is a newer Ultra Suite on GitHub? (cached, checked every 6 hours)
  /api/update/install   POST: download the newest installer and start it
  /api/about            app version, mode, data folder
"""
import hashlib
import json
import os
import re
import subprocess
import sys
import tempfile
import time

import httpx
from fastapi import HTTPException
from fastapi.responses import FileResponse, JSONResponse, Response

HERE = os.path.dirname(os.path.abspath(__file__))
STATIC = os.path.join(HERE, "static")
ROOT = os.path.dirname(HERE)
REPO = os.environ.get("ULTRASUITE_REPO", "jeemwla/ultra-productivity-suite")
DATA = os.environ.get("ULTRASUITE_DATA") or os.path.join(ROOT, "data")
THEMES = {"system", "light", "dark", "midnight", "sakura", "matcha", "ember", "arctic", "paper", "terminal", "synthwave"}
_upd = {"at": 0.0, "data": None}
ALARM_PORT = int(os.environ.get("ULTRASUITE_ALARM_PORT", "8081"))
UPDATE_ALARM_MARGIN_SEC = 30 * 60
INSTALLERS = {"suite": "UltraSuite", "sentinel": "PCSentinel", "alarm": "CodeRedAlarm"}


async def update_release(client, product):
    """Latest vX.Y.Z stays suite-only for legacy clients that install the first exe.
    Publish standalone installers separately under apps-vX.Y.Z, never marked Latest.
    """
    base = f"https://api.github.com/repos/{REPO}/releases"
    release = (await client.get(f"{base}/latest")).json()
    match = re.fullmatch(r"v([0-9]+\.[0-9]+\.[0-9]+)", release.get("tag_name", ""))
    if not match:
        raise ValueError("Unexpected latest release tag")
    number = match[1]
    if product != "suite":
        tag = f"apps-v{number}"
        release = (await client.get(f"{base}/tags/{tag}")).json()
        if release.get("tag_name") != tag:
            raise ValueError("Unexpected apps release tag")
    name = f"{INSTALLERS[product]}-Setup-{number}-x64.exe"
    matches = [a for a in release.get("assets", []) if a.get("name") == name]
    return number, release, matches[0] if len(matches) == 1 else None


def expected_sha256(asset):
    """The installer's SHA-256 from GitHub's release asset 'digest' ("sha256:<64 hex>"), or None."""
    digest = (asset or {}).get("digest") or ""
    m = re.fullmatch(r"sha256:([0-9a-fA-F]{64})", digest.strip())
    return m.group(1).lower() if m else None


def alarm_blocks_update(next_info, ring_info):
    """A reason not to update now, or None. Updating restarts the alarm service, so never while an alarm rings or is
    due within 30 minutes. An unreadable alarm state also blocks: an unavailable check is not a safe result."""
    import math

    unknown = "Couldn't confirm that no alarm is due, so the update was not started. Try again in a moment."
    if (not isinstance(ring_info, dict) or type(ring_info.get("is_ringing")) is not bool
            or not isinstance(next_info, dict) or "in_sec" not in next_info):
        return unknown
    if ring_info["is_ringing"]:
        return "An alarm is ringing. Update after you stop it."
    due = next_info["in_sec"]
    if due is None:
        # /api/next returns only this field when no alarm or timer is scheduled.
        return None if len(next_info) == 1 else unknown
    if (type(due) not in (int, float)
            or (isinstance(due, float) and not math.isfinite(due))):
        return unknown
    if due <= UPDATE_ALARM_MARGIN_SEC:
        return "An alarm is due within 30 minutes, so the update will wait. Try again after it rings."
    return None


def version() -> str:
    for p in (os.path.join(ROOT, "VERSION"), os.path.join(getattr(sys, "_MEIPASS", ROOT), "VERSION")):
        try:
            with open(p, encoding="utf-8") as f:
                return f.read().strip()
        except Exception:
            pass
    return "0.0.0"


def summarize_notes(notes: str, limit: int = 140) -> str:
    """One line for the update notice: the first plain sentence after the title, else the first bullet's lead."""
    def clean(s):
        return re.sub(r"[*_`#>]+", "", s).strip()
    lines = [ln.strip() for ln in (notes or "").splitlines() if ln.strip()]
    plain = [ln for ln in lines if not ln.startswith(("#", "-", "*", "|")) and len(clean(ln)) > 20]
    bullets = [ln[1:].strip() for ln in lines if ln.startswith(("- ", "* "))]
    pick = clean(plain[0]) if plain else clean(bullets[0]) if bullets else ""
    if not plain and pick:
        m = re.match(r"(.+?[.!?])(\s|$)", pick)  # a bullet's bold lead usually ends at its first full stop
        pick = m.group(1) if m else pick
    return pick if len(pick) <= limit else pick[:limit - 1].rsplit(" ", 1)[0] + "…"


def _vtuple(v: str):
    out = []
    for part in v.lstrip("vV").split("."):
        num = "".join(ch for ch in part if ch.isdigit())
        out.append(int(num) if num else 0)
    return tuple(out + [0] * (3 - len(out)))


DEV_JS = """(() => { let v = null; const tick = async () => {
  try { const r = await fetch('/__dev/version', {cache: 'no-store'}); const n = (await r.json()).v;
    if (v !== null && n !== v) location.reload(); v = n; } catch {}
  setTimeout(tick, 700); }; tick();
  const b = document.createElement('div'); b.textContent = 'DEV'; b.title = 'Live reload is on';
  b.style.cssText = 'position:fixed;left:50%;transform:translateX(-50%);top:6px;z-index:99;font:600 10px/1 system-ui;letter-spacing:.08em;padding:5px 7px;border-radius:6px;background:#e5484d;color:#fff;opacity:.85;pointer-events:none';
  document.addEventListener('DOMContentLoaded', () => document.body.appendChild(b)); })();"""


LOCAL_HOSTS = {"127.0.0.1", "localhost", "[::1]"}
# Only origins that actually serve suite pages. A different localhost service is
# not a trusted browser client. Keep this in sync with the native window URLs.
def _suite_origin():
    ports = set()
    for item in os.environ.get("ULTRASUITE_ORIGIN_PORTS", "8081,8084,8098,8301").split(","):
        item = item.strip()
        if not re.fullmatch(r"[0-9]{1,5}", item) or not 1 <= int(item) <= 65535:
            raise ValueError("ULTRASUITE_ORIGIN_PORTS must contain comma-separated ports from 1 to 65535")
        ports.add(int(item))
    owned_ports = "|".join(str(port) for port in sorted(ports))
    return re.compile(
        r"(?:https?://(?:127\.0\.0\.1|localhost|\[::1\]):(?:" + owned_ports + r")"
        r"|https?://tauri\.localhost|tauri://localhost)\Z"
    )


SUITE_ORIGIN = _suite_origin()


def host_name(host_header: str) -> str:
    h = (host_header or "").strip().lower()
    return h.split("]")[0] + "]" if h.startswith("[") else h.split(":")[0]


def request_allowed(method: str, host_header: str, origin) -> bool:
    """Local services answer only requests addressed to this PC (blocks DNS rebinding), and accept changes only
    from the suite's own pages: a website open in your browser can't change alarms, power settings or the VPN."""
    if host_name(host_header) not in LOCAL_HOSTS:
        return False
    if method.upper() in ("GET", "HEAD", "OPTIONS") or not origin:
        return True
    return bool(SUITE_ORIGIN.fullmatch(origin))


class LocalWebSocketGuard:
    """Check the handshake before any route accepts or starts work.

    Browser handshakes have an Origin. Origin-less native/local clients retain
    the HTTP API's existing trust model; this is not local-process authentication.
    A sandboxed page's literal 'null' Origin is never treated as missing.
    """

    def __init__(self, app):
        self.app = app

    async def __call__(self, scope, receive, send):
        if scope["type"] == "websocket":
            hosts = [v.decode("latin-1") for k, v in scope["headers"] if k.lower() == b"host"]
            origins = [v.decode("latin-1") for k, v in scope["headers"] if k.lower() == b"origin"]
            if (len(hosts) != 1 or len(origins) > 1
                    or host_name(hosts[0]) not in LOCAL_HOSTS
                    or (origins and not SUITE_ORIGIN.fullmatch(origins[0]))):
                await send({"type": "websocket.close", "code": 1008})
                return
        await self.app(scope, receive, send)


def add_local_guard(app):
    from fastapi.middleware.cors import CORSMiddleware
    app.add_middleware(CORSMiddleware, allow_origin_regex=SUITE_ORIGIN.pattern, allow_methods=["*"], allow_headers=["*"])
    app.add_middleware(LocalWebSocketGuard)

    @app.middleware("http")
    async def _local_only(request, call_next):
        if not request_allowed(request.method, request.headers.get("host", ""), request.headers.get("origin")):
            return JSONResponse({"detail": "Only Ultra Suite's own windows can do this."}, status_code=403)
        return await call_next(request)


THEME_DEFAULTS = {"theme": "system", "motion": "full", "density": "comfortable"}
THEME_CHOICES = {"theme": THEMES, "motion": {"full", "reduced", "off"}, "density": {"comfortable", "compact"}}


def merge_theme(current, changes):
    """current with every valid choice from changes applied; unknown keys and values are ignored."""
    out = dict(current)
    if isinstance(changes, dict):
        for key, allowed in THEME_CHOICES.items():
            if changes.get(key) in allowed:
                out[key] = changes[key]
    return out


def read_theme(path):
    """The saved appearance, with each field checked: a damaged or hand-edited file can't break every app's page."""
    try:
        with open(path, encoding="utf-8") as f:
            saved = json.load(f)
    except (OSError, ValueError):
        saved = None
    return merge_theme(THEME_DEFAULTS, saved)


def write_json_atomic(path, value):
    """Write to a temporary file in the same folder, then swap it in, so a crash never leaves half a file."""
    folder = os.path.dirname(path) or "."
    os.makedirs(folder, exist_ok=True)
    fd, tmp = tempfile.mkstemp(prefix=".tmp-", suffix=".json", dir=folder)
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as f:
            json.dump(value, f)
            f.flush()
            os.fsync(f.fileno())
        os.replace(tmp, path)
    except BaseException:
        try:
            os.remove(tmp)
        except OSError:
            pass
        raise


def add_shared_routes(app, frontend_dir: str):
    product = os.environ.get("ULTRASUITE_APP", "suite")
    dev = os.environ.get("ULTRASUITE_DEV") == "1"
    edition = os.environ.get("ULTRASUITE_EDITION", "Public")
    self_update = edition != "Dev" and os.environ.get("ULTRASUITE_SELF_UPDATE") != "0"
    add_local_guard(app)

    @app.get("/__ui/icons/{name}")
    async def ui_icon(name: str):
        if not re.fullmatch(r"[a-z]+\.png", name or ""):
            raise HTTPException(404)
        icons = os.path.join(STATIC, "icons", "dev") if edition == "Dev" else os.path.join(STATIC, "icons")
        p = os.path.join(icons, name)
        if not os.path.isfile(p):
            raise HTTPException(404)
        return FileResponse(p, media_type="image/png", headers={"Cache-Control": "max-age=3600"})

    @app.get("/__ui/{name}")
    async def ui_asset(name: str):
        if "/" in name or "\\" in name or ".." in name:
            raise HTTPException(404)
        p = os.path.join(STATIC, name)
        if not os.path.isfile(p):
            raise HTTPException(404)
        media = "text/css" if name.endswith(".css") else "application/javascript" if name.endswith(".js") else None
        return FileResponse(p, media_type=media, headers={"Cache-Control": "no-cache"})

    @app.get("/__dev/reload.js")
    async def dev_reload():
        return Response(DEV_JS if dev else "", media_type="application/javascript", headers={"Cache-Control": "no-store"})

    @app.get("/__dev/version")
    async def dev_version():
        newest = 0.0
        for base in (frontend_dir, STATIC):
            for dp, _, files in os.walk(base):
                for f in files:
                    try:
                        newest = max(newest, os.path.getmtime(os.path.join(dp, f)))
                    except OSError:
                        pass
        return {"v": newest}

    @app.get("/api/theme")
    async def get_theme():
        return read_theme(os.path.join(DATA, "theme.json"))

    @app.post("/api/theme")
    async def set_theme(body: dict):
        path = os.path.join(DATA, "theme.json")
        cur = merge_theme(read_theme(path), body)
        try:
            write_json_atomic(path, cur)
        except OSError:
            raise HTTPException(500, "Couldn't save the appearance setting. The previous choice is kept.")
        return cur

    @app.get("/api/about")
    async def about():
        return {"version": version(), "dev": dev, "data": DATA, "repo": REPO, "edition": edition}

    @app.get("/api/update")
    async def check_update(force: bool = False):
        if not self_update:
            cur = version()
            return {"current": cur, "latest": cur, "available": False, "edition": edition}
        if _upd.get("product") == product and _upd["data"] and not force and time.time() - _upd["at"] < 6 * 3600:
            return _upd["data"]
        cur = version()
        out = {"current": cur, "latest": cur, "available": False}
        try:
            async with httpx.AsyncClient(timeout=8, headers={"Accept": "application/vnd.github+json", "User-Agent": "ultra-suite"}) as c:
                tag, r, asset = await update_release(c, product)
            out.update(latest=tag, available=bool(asset and asset.get("browser_download_url")) and _vtuple(tag) > _vtuple(cur),
                       notes=(r.get("body") or "")[:4000],
                       summary=summarize_notes(r.get("body") or ""),
                       url=r.get("html_url"), asset=asset.get("browser_download_url") if asset else None,
                       asset_sha256=expected_sha256(asset),
                       published=r.get("published_at"))
        except Exception as exc:
            out["error"] = exc.__class__.__name__
        _upd.update(at=time.time(), data=out, product=product)
        return out

    @app.post("/api/update/install")
    async def install_update():
        if not self_update:
            raise HTTPException(403, "Self-update is disabled for this edition. Use a local build instead.")
        info = await check_update(force=True)
        if not info.get("available") or not info.get("asset"):
            raise HTTPException(409, "You're already on the newest version.")
        if not info.get("asset_sha256"):
            raise HTTPException(409, "This release has no published checksum, so it can't be verified. Download it from GitHub instead.")
        async def check_alarm_state():
            if product == "sentinel":  # this installer never restarts an alarm process
                return None
            try:
                async with httpx.AsyncClient(timeout=5) as c:
                    nxt = await c.get(f"http://127.0.0.1:{ALARM_PORT}/api/next")
                    nxt.raise_for_status()
                    nxt = nxt.json()
                    ring = await c.get(f"http://127.0.0.1:{ALARM_PORT}/api/ring")
                    ring.raise_for_status()
                    ring = ring.json()
            except Exception:
                nxt, ring = None, None
            return alarm_blocks_update(nxt, ring)

        blocked = await check_alarm_state()
        if blocked:
            raise HTTPException(409, blocked)
        dest = None
        started = False
        h = hashlib.sha256()
        try:
            try:
                async with httpx.AsyncClient(timeout=120, follow_redirects=True) as c:
                    async with c.stream("GET", info["asset"]) as r:
                        r.raise_for_status()
                        # A unique candidate cannot overwrite an older download or unrelated file.
                        with tempfile.NamedTemporaryFile(prefix=f"{INSTALLERS[product]}-Setup-", suffix=".exe", delete=False) as f:
                            dest = f.name
                            async for chunk in r.aiter_bytes():
                                h.update(chunk)
                                f.write(chunk)
            except Exception:
                raise HTTPException(502, "Couldn't download the update. Check your connection and try again.")
            if h.hexdigest() != info["asset_sha256"]:
                raise HTTPException(502, "The download did not match GitHub's published checksum, so nothing was installed.")
            # Downloading can outlast the safe window. Fetch both states again before launch.
            blocked = await check_alarm_state()
            if blocked:
                raise HTTPException(409, blocked)
            # The installer closes the running app itself, then reinstalls in place and restarts it.
            subprocess.Popen([dest], close_fds=True, creationflags=0x00000008 if os.name == "nt" else 0)  # DETACHED_PROCESS
            started = True
            return {"ok": True, "started": dest}
        finally:
            if dest is not None and not started:
                try:
                    os.remove(dest)
                except OSError:
                    pass

    return app


def mount_static_page(app, frontend_dir: str):
    """Serve <frontend_dir>/index.html with no-cache so UI edits show on reload."""
    @app.get("/")
    async def page():
        return FileResponse(os.path.join(frontend_dir, "index.html"), headers={"Cache-Control": "no-cache"})
