# Security audit, 2026-12-03

Scope: origin/main at 3e9ef20 (2.2.33): local services in `core/`, `pc_sentinel/`, `code_red_alarm/`, and the Insights collector in `insights/`, which this PC publishes through Tailscale Funnel.

| # | Item | Result | Evidence and action |
|---|---|---|---|
| 1 | Middleware-only auth | PASS, by design | Local apps share one guard (`core/devtools.py` `request_allowed`, `add_local_guard`): Host must be loopback (blocks DNS rebinding) and state-changing requests need a suite Origin. There are no user accounts, so there is no per-route auth to repeat. |
| 2 | Exposed .git / .env | PASS | Services serve fixed frontends only. `.env` is untracked (`.gitignore`). `repo_guard.py`: 306 tracked files, 0 problems. |
| 3 | Supabase storage | N/A | None. |
| 4 | Client-trusted price | N/A | No payments. |
| 5 | Credential stuffing | N/A | No logins. The speaker helper uses a random `BRIDGE_TOKEN` (`core/suite_core.py`), compared with `hmac.compare_digest`. |
| 6 | Open database | PASS | SQLite under `%LOCALAPPDATA%`. Every service binds 127.0.0.1 (`core/suite_core.py`). |
| 7 | Third-party CDN scripts | PASS | UI is static files in the repo; no CDN script tags found. |
| 8 | SMS pumping | N/A | No SMS. |
| 9 | Prompt injection | N/A | No LLM. |
| 10 | Weak JWT secret | N/A | No JWT. |
| 11 | Race conditions | N/A | No one-time or balance logic. |
| 12 | Account pre-hijacking | N/A | No accounts. |
| 13 | Subdomain takeover | FAIL, needs you | Funnel on this PC also publishes `https://jimpc.tail95b9d9.ts.net:10000/` to `127.0.0.1:8200`, where nothing listens. Only `/ultrasuite` (8300) is meant to be public. |
| 14 | SSRF | PASS | Outbound calls go to fixed hosts (GitHub API, the router at a configured address, 127.0.0.1 helpers). |
| 15 | Path traversal | PASS | No file paths from request input in the reviewed handlers. |
| 16 | Reset poisoning | N/A | No password reset. |
| 17 | Source maps | PASS | No `.map` files in `ultra_dock/ui`, `pc_sentinel/frontend`, `code_red_alarm/frontend`. |
| 18 | Clickjacking | PASS | Local pages are only reachable on loopback hosts; Insights sends its own security headers (`insights/insights.py` `SECURITY_HEADERS`). |
| 19 | Open redirect | N/A | No redirect endpoints taking a URL. |
| 20 | User enumeration | N/A | No accounts. |

The public collector (`POST /v1/event`) caps bodies at 4096 bytes, validates the event type, rate-limits per key with a bounded table, and stores no IP addresses (`insights/insights.py`).

Rust: GitHub Dependabot lists 2 open moderate alerts in `ultra_dock/src-tauri/Cargo.lock`: `cookie` (GHSA-8wcq-xq25-7fhm, fixed in 0.18.3) and `glib` (GHSA-wrw7-89jp-8q8g, fixed in 0.20.0). Both are transitive through Tauri; `glib` is the Linux GTK binding and is not built for the Windows installer. Not fixed on this branch: updating them means a Tauri dependency bump and a release build, which belongs to the release owner.

Dependencies: `pip-audit` 2.10.1 on `requirements.txt` (28 resolved packages): no known vulnerabilities on 2026-12-03. `requirements.txt` uses `>=` ranges, so a future build can pull a different version than the one audited.

Added: `.github/workflows/security.yml` (pip-audit on both requirement files, gitleaks over full history). The unittest suite passes (565 tests).
