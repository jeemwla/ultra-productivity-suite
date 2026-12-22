"""Console tool output, decoded the way Windows wrote it, on any Windows language.

powercfg and other console tools write in the OEM code page when their output is redirected, and PowerShell writes
in the console's output code page. Python's text=True decodes with the ANSI code page instead, so non-English plan,
adapter and device names came out garbled. PowerShell commands here ask for UTF-8 output explicitly; everything else
is decoded as UTF-8 when it is valid UTF-8, then with the OEM code page, then with the ANSI code page.
"""
import ctypes
import os
import subprocess

IS_WIN = os.name == "nt"
NO_WINDOW = 0x08000000
# Prepended to every PowerShell command so its pipeline output reaches us as UTF-8 regardless of the system locale.
UTF8_PS = "[Console]::OutputEncoding=[System.Text.Encoding]::UTF8;$OutputEncoding=[System.Text.Encoding]::UTF8;"


def codepages():
    """OEM first (console tools), then ANSI. Empty off Windows."""
    pages = []
    if IS_WIN:
        try:
            k32 = ctypes.windll.kernel32
            for cp in (k32.GetOEMCP(), k32.GetACP()):
                if cp and cp != 65001 and cp not in pages:
                    pages.append(int(cp))
        except Exception:
            pass
    return pages


def decode(data, pages=None) -> str:
    """Bytes to text: UTF-8 (with or without BOM) when valid, else the OEM then ANSI code page. Text passes through."""
    if data is None:
        return ""
    if isinstance(data, str):
        return data
    if not isinstance(data, (bytes, bytearray, memoryview)):
        return ""
    data = bytes(data)
    if data.startswith(b"\xef\xbb\xbf"):
        data = data[3:]
    try:
        return data.decode("utf-8")
    except UnicodeDecodeError:
        pass
    for cp in (codepages() if pages is None else pages):
        try:
            return data.decode(f"cp{cp}")
        except (LookupError, UnicodeDecodeError):
            continue
    return data.decode("utf-8", errors="replace")


def run(args, timeout=20):
    """subprocess.run with hidden window and decoded text. Raises like subprocess.run (OSError, TimeoutExpired)."""
    r = subprocess.run(args, capture_output=True, timeout=timeout, creationflags=NO_WINDOW if IS_WIN else 0)
    return subprocess.CompletedProcess(r.args, r.returncode, decode(r.stdout), decode(r.stderr))


def powershell(cmd: str, timeout=15) -> str:
    """PowerShell stdout as text, or "" when PowerShell is missing, hangs past the timeout or fails to start."""
    try:
        return run(["powershell", "-NoProfile", "-NonInteractive", "-Command", UTF8_PS + cmd], timeout=timeout).stdout or ""
    except (OSError, subprocess.SubprocessError, ValueError):
        return ""
