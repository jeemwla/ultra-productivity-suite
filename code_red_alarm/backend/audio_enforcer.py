#!/usr/bin/env python3
"""
Host Audio Bridge for the Code Red Alarm (runs on the PC itself, not in Docker).

- Lists every speaker/output device on this computer and lets the user pick one
  ("default" = whatever the OS is currently using). The choice is saved in
  device_config.json next to this file, so it works on any PC with any speakers.
- Plays the siren on the chosen device (sounddevice/PortAudio; falls back to the
  default device via winsound on Windows).
- Optional Windows volume lock restores the previous volume after ringing.
- Progressive gain is local to the alarm audio; the ramp never adjusts the Windows mixer.
- Runs the user's OneScript VPN hook for the Hardware Sentinel.
- Listens on 127.0.0.1 only and requires X-Bridge-Token (from the suite's .env).

  python audio_enforcer.py --list-devices
  python audio_enforcer.py --serve [--port 8091]
"""
import sys as _sys, os as _os
if _sys.stdout is None or _sys.stderr is None:  # pythonw: no console, log to file
    _log = open(_os.path.join(_os.path.dirname(_os.path.abspath(__file__)), "audio_enforcer.log"), "a", buffering=1, encoding="utf-8")
    _sys.stdout = _sys.stdout or _log
    _sys.stderr = _sys.stderr or _log
import warnings as _w
_w.filterwarnings("ignore")

import argparse
import hmac
import json
import math
import os
import struct
import subprocess
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

HERE = os.path.dirname(os.path.abspath(__file__))
_envp = os.path.join(HERE, "..", "..", ".env")
if os.path.exists(_envp):
    with open(_envp, encoding="utf-8") as _envf:
        for _line in _envf:
            if "=" in _line and not _line.lstrip().startswith("#"):
                _k, _v = _line.split("=", 1)
                os.environ.setdefault(_k.strip(), _v.strip())

IS_WINDOWS = os.name == "nt"
try:
    import sounddevice as sd
    SD_OK = True
except Exception:
    SD_OK = False
PYCAW_OK = False
if IS_WINDOWS:
    try:
        from comtypes import CoInitialize, CoUninitialize
        from pycaw.pycaw import AudioUtilities
        PYCAW_OK = True
    except Exception:
        pass
    import winsound

BRIDGE_TOKEN = os.getenv("BRIDGE_TOKEN", "")
ONESCRIPT_PATH = os.getenv("ONESCRIPT_PATH", "")
CONFIG_PATH = os.path.join(os.environ.get("ULTRASUITE_DATA") or HERE, "device_config.json")
DEFAULT_DURATION = int(os.getenv("DEFAULT_RING_DURATION_SEC", "600"))
# How long /trigger waits for sound to really start before answering. The alarm engine's request times out at 2.5 s.
START_CONFIRM_SEC = 1.5
LOOPBACK_HOSTS = ("127.0.0.1", "localhost", "[::1]")


# ----------------------------------------------------------------------------- devices
def _preferred_hostapi():
    if not SD_OK:
        return None
    names = [h["name"] for h in sd.query_hostapis()]
    for want in ("Windows WASAPI", "Core Audio", "PulseAudio", "ALSA"):
        if want in names:
            return names.index(want)
    return None


def list_outputs() -> list:
    """Output devices with full names, de-duplicated. Always starts with 'default'."""
    out = [{"name": "default", "label": "System default output", "default": True}]
    if SD_OK:
        try:
            api = _preferred_hostapi()
            seen = set()
            for i, d in enumerate(sd.query_devices()):
                if d["max_output_channels"] < 1 or (api is not None and d["hostapi"] != api):
                    continue
                if d["name"] in seen:
                    continue
                seen.add(d["name"])
                out.append({"name": d["name"], "label": d["name"], "default": False})
            if api is not None:
                didx = sd.query_hostapis(api).get("default_output_device", -1)
                if didx is not None and didx >= 0:
                    out[0]["label"] = f"System default ({sd.query_devices(didx)['name']})"
        except Exception as exc:
            print(f"[bridge] device scan failed: {exc}")
    elif PYCAW_OK:
        CoInitialize()
        try:
            for dev in AudioUtilities.GetAllDevices():
                n = dev.FriendlyName or ""
                if n and "Active" in str(dev.state) and not n.lower().startswith("microphone"):
                    out.append({"name": n, "label": n, "default": False})
        finally:
            CoUninitialize()
    return out


# ----------------------------------------------------------------------------- config
def load_config() -> dict:
    cfg = {"output": "default", "lock_volume": False}
    if os.path.exists(CONFIG_PATH):
        try:
            with open(CONFIG_PATH, encoding="utf-8") as f:
                saved = json.load(f)
            if isinstance(saved, dict):
                cfg.update(saved)
                return cfg
        except Exception:
            pass
    # First run on a new PC: honor ALARM_SPEAKER_MATCH (older name: PEBBLE_DEVICE_MATCH) if that device exists here
    match = (os.getenv("ALARM_SPEAKER_MATCH") or os.getenv("PEBBLE_DEVICE_MATCH") or "").strip().lower()
    if match:
        for d in list_outputs()[1:]:
            if match in d["name"].lower():
                cfg["output"] = d["name"]
                break
    return cfg


def save_config(cfg: dict):
    """Write the speaker choice atomically: a crash or power cut mid-write keeps the previous file whole instead of
    leaving half a file that would reset the alarm speaker to the default."""
    tmp = CONFIG_PATH + ".tmp"
    with open(tmp, "w", encoding="utf-8") as f:
        json.dump(cfg, f, indent=2)
        f.flush()
        os.fsync(f.fileno())
    os.replace(tmp, CONFIG_PATH)


def _sd_device_for(name: str):
    if not SD_OK or name == "default":
        api = _preferred_hostapi() if SD_OK else None
        if api is not None:
            didx = sd.query_hostapis(api).get("default_output_device", -1)
            return didx if didx is not None and didx >= 0 else None
        return None
    api = _preferred_hostapi()
    devs = list(sd.query_devices())
    for i, d in enumerate(devs):
        if d["max_output_channels"] > 0 and d["name"] == name and (api is None or d["hostapi"] == api):
            return i
    for i, d in enumerate(devs):  # fuzzy fallback: names differ per host API
        n = d["name"].lower()
        if d["max_output_channels"] > 0 and (name.lower() in n or n in name.lower()):
            return i
    return None


def _endpoint_volumes(name: str):
    """pycaw volume interfaces for the chosen device (Windows only)."""
    vols = []
    try:
        targets = []
        if name != "default":
            low = name.lower()
            for dev in AudioUtilities.GetAllDevices():
                n = (dev.FriendlyName or "").lower()
                if n and "Active" in str(dev.state) and (n == low or low in n or n in low):
                    targets.append(dev)
        if not targets:
            targets.append(AudioUtilities.GetSpeakers())
        for dev in targets:
            if hasattr(dev, "EndpointVolume"):
                vols.append(dev.EndpointVolume)
            else:  # older pycaw
                from ctypes import cast, POINTER
                from comtypes import CLSCTX_ALL
                from pycaw.pycaw import IAudioEndpointVolume
                iface = dev.Activate(IAudioEndpointVolume._iid_, CLSCTX_ALL, None)
                vols.append(cast(iface, POINTER(IAudioEndpointVolume)))
    except Exception as exc:
        print(f"[bridge] volume endpoint error: {exc}")
    return vols


# ----------------------------------------------------------------------------- siren
def ring_level(elapsed: float, duration: float, preview=False) -> int:
    """Ten levels, nine transitions in 60% of the ring. The last 40% stays at 10."""
    if preview or duration < 10:
        return 1
    return min(10, 1 + int(max(0.0, elapsed) * 15 / duration))


def tone_pcm(sr: int, level: int) -> bytes:
    """One second of stereo 16-bit samples. Generate only the current level."""
    if not 1 <= level <= 10:
        raise ValueError('Invalid sound level')
    notes = ((523.25, 659.25) if level <= 4 else
             (659.25, 880, 659.25, 880) if level == 5 else (960, 1440, 960, 1440))
    period = 1 / len(notes)
    frames = bytearray(sr * 4)
    for i in range(sr):
        note = i * len(notes) // sr
        t = i / sr - period * note
        phase = math.tau * notes[note] * t
        # Short attack and release prevent clicks at note and loop boundaries.
        envelope = min(1.0, t / .012, (period - t) / .018)
        if level <= 5:
            wave = (.9 * math.sin(phase) + .1 * math.sin(phase * 2)) * math.exp(-t * 3)
        else:
            wave = .85 * math.sin(phase) - .15 * math.sin(phase * 3)
        sample = round(wave * envelope * 3000 * level)
        struct.pack_into('<hh', frames, i * 4, sample, sample)
    return bytes(frames)


class _StartSignal(threading.Event):
    """Set when one ring's sound starts or the ring ends; played tells the two apart."""
    played = False


class Siren:
    def __init__(self):
        self.lock = threading.Lock()
        self.stop_event = threading.Event()
        self.is_ringing = False
        self.code_red = False
        self.alarm_id = None
        self.started_at = None
        self.duration = DEFAULT_DURATION
        self.device_used = None
        self.last_error = None
        self.playing = False
        self._ready = _StartSignal()

    def start(self, alarm_id: str, duration: int, code_red: bool, confirm_sec: float = START_CONFIRM_SEC,
              *, preview: bool = False) -> bool:
        """True once sound is really playing (or the output is still opening after confirm_sec). False when it is
        already ringing, or when every output failed, so the alarm engine logs a failure and retries."""
        with self.lock:
            if self.is_ringing:
                return False
            self.stop_event.clear()
            self.is_ringing, self.code_red, self.alarm_id = True, code_red, alarm_id
            self.duration = max(1, int(duration or DEFAULT_DURATION))
            self.preview = preview
            self.started_at = time.time()
            self.last_error = None
            self.device_used = None
            self.playing = False
            ready = self._ready = _StartSignal()  # this start's own signal, so a later start can't change the answer
            threading.Thread(target=self._run, daemon=True).start()
        finished_or_playing = ready.wait(confirm_sec)
        return ready.played or not finished_or_playing

    def _sound_started(self):
        self.playing = True
        self._ready.played = True
        self._ready.set()

    def stop(self, alarm_id=None) -> bool:
        """Stop the siren. With an alarm_id, only when that alarm is the one ringing, so a late stop for an alarm
        that was just dismissed can't silence the next one."""
        with self.lock:
            if alarm_id is not None and self.alarm_id is not None and str(alarm_id) != str(self.alarm_id):
                return False
            self.stop_event.set()
            return True

    def _play_sd(self, dev_idx, deadline):
        info = sd.query_devices(dev_idx) if dev_idx is not None else sd.query_devices(kind="output")
        sr = int(info.get("default_samplerate") or 48000)
        chunk = (sr // 10) * 4  # 100 ms of stereo int16
        level, pos, pcm = 0, 0, b''
        with sd.RawOutputStream(samplerate=sr, channels=2, dtype="int16", device=dev_idx) as stream:
            self.device_used = info["name"]
            while not self.stop_event.is_set() and time.time() < deadline:
                current = ring_level(time.time() - self.started_at, self.duration, self.preview)
                if current != level:
                    pcm = tone_pcm(sr, current)
                    level, pos = current, 0
                if self.stop_event.is_set() or time.time() >= deadline:
                    break
                end = pos + chunk
                part = pcm[pos:end] if end <= len(pcm) else pcm[pos:] + pcm[:end - len(pcm)]
                pos = end % len(pcm)
                stream.write(part)
                if not self.playing:
                    self._sound_started()

    def _play_fallback(self, deadline):
        import tempfile
        import wave
        self.device_used = 'System default output'
        level = 0
        with tempfile.TemporaryDirectory(prefix='code-red-') as folder:
            try:
                while not self.stop_event.is_set() and time.time() < deadline:
                    current = ring_level(time.time() - self.started_at, self.duration, self.preview)
                    if current != level:
                        wav = os.path.join(folder, f'{current}.wav')
                        with wave.open(wav, 'wb') as w:
                            w.setnchannels(2); w.setsampwidth(2); w.setframerate(44100)
                            w.writeframes(tone_pcm(44100, current))
                        if self.stop_event.is_set() or time.time() >= deadline:
                            break
                        winsound.PlaySound(wav, winsound.SND_FILENAME | winsound.SND_ASYNC |
                                           winsound.SND_LOOP | winsound.SND_NODEFAULT)
                        self._sound_started()
                        level = current
                    self.stop_event.wait(.05)
            finally:
                if level:
                    winsound.PlaySound(None, 0)

    def _run(self):
        ready = self._ready
        try:
            self._ring()
        except Exception as exc:
            self.last_error = f"Siren stopped: {exc}"
            print(f"[bridge] {self.last_error}")
        finally:
            # Covers a failure before _ring's own cleanup, such as an unreadable config: without this the helper
            # would stay "ringing" and refuse every later alarm.
            ready.set()
            with self.lock:
                if self._ready is ready:  # no newer ring has started since
                    self.is_ringing, self.code_red, self.alarm_id = False, False, None
                    self.playing = False

    def _ring(self):
        ready = self._ready
        cfg = load_config()
        name = cfg.get("output", "default")
        deadline = self.started_at + self.duration
        saved, enforcer = [], None
        if PYCAW_OK:
            CoInitialize()
        try:
            if PYCAW_OK and cfg.get("lock_volume") is True:
                for v in _endpoint_volumes(name):
                    try:
                        saved.append((v, v.GetMasterVolumeLevelScalar(), v.GetMute()))
                    except Exception:
                        pass

                def enforce():
                    CoInitialize()
                    try:
                        local = _endpoint_volumes(name)
                        while not self.stop_event.is_set() and time.time() < deadline:
                            for v in local:
                                try:
                                    v.SetMute(0, None)
                                    v.SetMasterVolumeLevelScalar(1.0, None)
                                except Exception:
                                    pass
                            time.sleep(0.4)
                    finally:
                        CoUninitialize()
                enforcer = threading.Thread(target=enforce, daemon=True)
                enforcer.start()

            played = False
            if SD_OK:
                try:
                    self._play_sd(_sd_device_for(name), deadline)
                    played = True
                except Exception as exc:
                    self.last_error = f"Could not play on '{name}': {exc}. Used default output instead."
                    print(f"[bridge] {self.last_error}")
            if not played and IS_WINDOWS and not self.stop_event.is_set():
                self._play_fallback(deadline)
        finally:
            self.stop_event.set()
            if enforcer:
                enforcer.join(timeout=2)
            for v, level, mute in saved:  # put the user's volume back
                try:
                    v.SetMasterVolumeLevelScalar(level, None)
                    v.SetMute(mute, None)
                except Exception:
                    pass
            if PYCAW_OK:
                CoUninitialize()
            ready.set()  # wakes a start() still waiting; it reports failure unless sound played
            with self.lock:
                self.is_ringing, self.code_red, self.alarm_id = False, False, None
                self.playing = False

    def status(self) -> dict:
        elapsed = int(time.time() - self.started_at) if self.is_ringing and self.started_at else 0
        cfg = load_config()
        return {
            "is_ringing": self.is_ringing,
            "playing": self.playing,
            "code_red_active": self.code_red,
            "active_alarm_id": self.alarm_id,
            "elapsed_sec": elapsed,
            "target_duration_sec": self.duration,
            "output": cfg.get("output", "default"),
            "lock_volume": cfg.get("lock_volume") is True,
            "device_used": self.device_used,
            "last_error": self.last_error,
            "capabilities": {"choose_output": SD_OK, "volume_lock": PYCAW_OK, "platform": _sys.platform},
        }


siren = Siren()


def run_onescript(enable: bool) -> dict:
    if not ONESCRIPT_PATH or not os.path.exists(ONESCRIPT_PATH):
        return {"ok": False, "error": f"OneScript not found at '{ONESCRIPT_PATH or '(ONESCRIPT_PATH not set)'}'"}
    if not IS_WINDOWS:
        return {"ok": False, "error": "OneScript (PowerShell) runs on Windows only"}
    try:
        proc = subprocess.run(
            ["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", ONESCRIPT_PATH,
             "-State", "on" if enable else "off"],
            capture_output=True, text=True, timeout=60)
        return {"ok": proc.returncode == 0, "exit_code": proc.returncode,
                "stdout": proc.stdout[-2000:], "stderr": proc.stderr[-2000:]}
    except Exception as exc:
        return {"ok": False, "error": str(exc)}


# ----------------------------------------------------------------------------- HTTP
def request_allowed(token, headers) -> bool:
    """With a token, the request must carry it. Without one (a hand-made settings file), only a local program may
    call: web pages always send Origin or Sec-Fetch-Site, and a DNS-rebinding page sends a foreign Host."""
    if token:
        return hmac.compare_digest(headers.get("X-Bridge-Token", "").encode(), token.encode())
    if headers.get("Origin") or headers.get("Sec-Fetch-Site"):
        return False
    host = (headers.get("Host") or "").strip().lower()
    name = host.split("]")[0] + "]" if host.startswith("[") else host.split(":")[0]
    return name in LOOPBACK_HOSTS


class Handler(BaseHTTPRequestHandler):
    def log_message(self, fmt, *args):
        pass

    def _send(self, payload, status=200):
        body = json.dumps(payload).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def _auth(self):
        if request_allowed(BRIDGE_TOKEN, self.headers):
            return True
        self._send({"error": "Missing or wrong X-Bridge-Token"}, 401)
        return False

    def _body(self):
        n = int(self.headers.get("Content-Length", "0") or 0)
        try:
            return json.loads(self.rfile.read(n).decode("utf-8") or "{}") if n else {}
        except Exception:
            return {}

    def do_GET(self):
        if not self._auth():
            return
        if self.path == "/devices":
            cfg = load_config()
            self._send({"devices": list_outputs(), "selected": cfg.get("output", "default"),
                        "lock_volume": cfg.get("lock_volume") is True,
                        "capabilities": siren.status()["capabilities"]})
        elif self.path == "/status":
            self._send(siren.status())
        elif self.path == "/health":
            self._send({"ok": True})
        else:
            self._send({"error": "Not found"}, 404)

    def do_POST(self):
        if not self._auth():
            return
        data = self._body()
        if self.path == "/trigger":
            started = siren.start(data.get("alarm_id", "manual"), int(data.get("duration_sec", DEFAULT_DURATION)),
                                  bool(data.get("code_red", False)), preview=data.get("preview") is True)
            self._send({"ok": True, "started": started, **siren.status()})
        elif self.path == "/stop":
            self._send({"ok": True, "stopped": siren.stop(data.get("alarm_id"))})
        elif self.path == "/output":
            cfg = load_config()
            if "output" in data:
                if data["output"] not in [d["name"] for d in list_outputs()]:
                    self._send({"ok": False, "error": "That output device is not connected"}, 400)
                    return
                cfg["output"] = data["output"]
            if "lock_volume" in data:
                cfg["lock_volume"] = bool(data["lock_volume"])
            save_config(cfg)
            self._send({"ok": True, **cfg})
        elif self.path == "/run-onescript":
            self._send(run_onescript(bool(data.get("enable", True))))
        else:
            self._send({"error": "Unknown endpoint"}, 404)


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description="Code Red Alarm host audio bridge")
    ap.add_argument("--list-devices", action="store_true")
    ap.add_argument("--serve", action="store_true")
    ap.add_argument("--port", type=int, default=int(os.getenv("HOST_AUDIO_BRIDGE_PORT", "8091")))
    args = ap.parse_args()
    if args.list_devices:
        print(json.dumps(list_outputs(), indent=2))
        _sys.exit(0)
    bind = os.getenv("BRIDGE_BIND", "127.0.0.1")
    print(f"[bridge] http://{bind}:{args.port}  token={'set' if BRIDGE_TOKEN else 'NOT SET'}  "
          f"sounddevice={SD_OK} pycaw={PYCAW_OK}")
    ThreadingHTTPServer((bind, args.port), Handler).serve_forever()
