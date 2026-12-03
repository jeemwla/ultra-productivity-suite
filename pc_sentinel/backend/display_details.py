"""Per-monitor details for the Displays panel: connection, HDR, color depth, Windows scaling and screen size.

Read-only Windows display APIs (QueryDisplayConfig, DisplayConfigGetDeviceInfo, GetDpiForMonitor) and the monitor's
EDID size bytes. Nothing changes the display configuration. Each value is None when Windows doesn't report it.
"""
import ctypes
import os
from ctypes import wintypes

from .display_identity import _HEADER, _MODE_INFO, _PATH_INFO, _SOURCE_NAME, I32, U32

IS_WIN = os.name == "nt"

# DISPLAYCONFIG_VIDEO_OUTPUT_TECHNOLOGY
CONNECTIONS = {0: "VGA", 1: "S-Video", 2: "Composite", 3: "Component", 4: "DVI", 5: "HDMI", 6: "Built-in (LVDS)",
               8: "D-Jpn", 9: "SDI", 10: "DisplayPort", 11: "Built-in (eDP)", 12: "UDI", 13: "Built-in (UDI)",
               14: "SDTV dongle", 15: "Miracast (wireless)", 16: "Indirect (wired)", 17: "Virtual",
               18: "DisplayPort over USB-C", 0x80000000: "Built-in"}
COLOR_MODES = {0: "SDR", 1: "WCG", 2: "HDR"}  # DISPLAYCONFIG_ADVANCED_COLOR_MODE (Windows 11 24H2 and later)


class _COLOR_INFO(ctypes.Structure):  # DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO (type 9)
    _fields_ = [("header", _HEADER), ("value", U32), ("colorEncoding", U32), ("bitsPerColorChannel", U32)]


class _COLOR_INFO_2(ctypes.Structure):  # DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO_2 (type 15, Windows 11 24H2)
    _fields_ = [("header", _HEADER), ("value", U32), ("colorEncoding", U32), ("bitsPerColorChannel", U32),
                ("activeColorMode", U32)]


def color_state(value, bits, mode=None, v2=False):
    """Pure: the advanced-color bit fields to {hdr_supported, hdr_on, bits_per_color, mode}."""
    if v2:
        hdr_supported = bool(value & (1 << 4))
        hdr_on = mode == 2 if mode in COLOR_MODES else bool(value & (1 << 5)) and bool(value & (1 << 1))
        label = COLOR_MODES.get(mode)
    else:  # older Windows: "advanced color" is HDR on these builds
        hdr_supported = bool(value & 1)
        hdr_on = bool(value & 2)
        label = "HDR" if hdr_on else "SDR"
    return {"hdr_supported": hdr_supported, "hdr_on": hdr_on,
            "bits_per_color": int(bits) if bits and 1 <= bits <= 16 else None, "color_mode": label}


def connection_name(tech):
    return CONNECTIONS.get(int(tech) & 0xFFFFFFFF) if isinstance(tech, int) else None


def edid_size_cm(data):
    """(width_cm, height_cm) from EDID base-block bytes 21 and 22, or None (projectors and some TVs report 0)."""
    if not isinstance(data, (bytes, bytearray)) or len(data) < 128 or data[:8] != b"\x00\xff\xff\xff\xff\xff\xff\x00":
        return None
    w, h = data[21], data[22]
    return (w, h) if w and h else None


def diagonal_inches(size_cm):
    if not size_cm:
        return None
    w, h = size_cm
    return round(((w * w + h * h) ** 0.5) / 2.54, 1)


def _targets(user32):
    flags = 2  # QDC_ONLY_ACTIVE_PATHS
    sizes, query, info = user32.GetDisplayConfigBufferSizes, user32.QueryDisplayConfig, user32.DisplayConfigGetDeviceInfo
    sizes.argtypes = [U32, ctypes.POINTER(U32), ctypes.POINTER(U32)]
    sizes.restype = I32
    query.argtypes = [U32, ctypes.POINTER(U32), ctypes.POINTER(_PATH_INFO), ctypes.POINTER(U32), ctypes.POINTER(_MODE_INFO), ctypes.c_void_p]
    query.restype = I32
    info.argtypes, info.restype = [ctypes.POINTER(_HEADER)], I32
    for _ in range(3):
        path_count, mode_count = U32(), U32()
        if sizes(flags, ctypes.byref(path_count), ctypes.byref(mode_count)) != 0 or path_count.value > 256 or mode_count.value > 2048:
            return {}
        paths = (_PATH_INFO * max(1, path_count.value))()
        modes = (_MODE_INFO * max(1, mode_count.value))()
        result = query(flags, ctypes.byref(path_count), paths, ctypes.byref(mode_count), modes, None)
        if result == 122:
            continue
        if result != 0:
            return {}
        out = {}
        for path in paths[:min(path_count.value, len(paths))]:
            if not path.flags & 1 or not path.targetInfo.targetAvailable:
                continue
            source = _SOURCE_NAME()
            source.header = _HEADER(1, ctypes.sizeof(source), path.sourceInfo.adapterId, path.sourceInfo.id)
            if info(ctypes.byref(source.header)) != 0:
                continue
            row = {"connection": connection_name(path.targetInfo.outputTechnology)}
            c2 = _COLOR_INFO_2()
            c2.header = _HEADER(15, ctypes.sizeof(c2), path.targetInfo.adapterId, path.targetInfo.id)
            if info(ctypes.byref(c2.header)) == 0:
                row.update(color_state(c2.value, c2.bitsPerColorChannel, c2.activeColorMode, v2=True))
            else:
                c1 = _COLOR_INFO()
                c1.header = _HEADER(9, ctypes.sizeof(c1), path.targetInfo.adapterId, path.targetInfo.id)
                if info(ctypes.byref(c1.header)) == 0:
                    row.update(color_state(c1.value, c1.bitsPerColorChannel))
            out.setdefault(source.viewGdiDeviceName.casefold(), row)  # a mirrored view keeps its first target
        return out
    return {}


class _MONITORINFOEXW(ctypes.Structure):
    _fields_ = [("cbSize", wintypes.DWORD), ("rcMonitor", wintypes.RECT), ("rcWork", wintypes.RECT),
                ("dwFlags", wintypes.DWORD), ("szDevice", wintypes.WCHAR * 32)]


def _scales(user32):
    """{gdi device: Windows scale %} from each monitor's effective DPI, read per-monitor aware on this thread only."""
    try:
        shcore = ctypes.WinDLL("shcore")
    except OSError:
        return {}
    out = {}
    previous = None
    try:
        set_ctx = user32.SetThreadDpiAwarenessContext
        set_ctx.restype, set_ctx.argtypes = ctypes.c_void_p, [ctypes.c_void_p]
        previous = set_ctx(ctypes.c_void_p(-4))  # DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2
    except AttributeError:
        set_ctx = None
    try:
        PROC = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HMONITOR, wintypes.HDC, ctypes.POINTER(wintypes.RECT), wintypes.LPARAM)

        def each(hmon, _hdc, _rect, _data):
            mi = _MONITORINFOEXW()
            mi.cbSize = ctypes.sizeof(mi)
            if user32.GetMonitorInfoW(hmon, ctypes.byref(mi)):
                x, y = wintypes.UINT(), wintypes.UINT()
                if shcore.GetDpiForMonitor(hmon, 0, ctypes.byref(x), ctypes.byref(y)) == 0 and x.value:  # MDT_EFFECTIVE_DPI
                    out[mi.szDevice.casefold()] = round(x.value * 100 / 96)
            return True

        user32.EnumDisplayMonitors(None, None, PROC(each), 0)
    finally:
        if set_ctx and previous:
            set_ctx(ctypes.c_void_p(previous))
    return out


def _edid_bytes(interface_path):
    """Raw EDID for one exact monitor interface path (same strict path check as display_identity)."""
    import re
    if not IS_WIN or not isinstance(interface_path, str):
        return None
    match = re.fullmatch(r"\\\\\?\\DISPLAY#([a-z0-9&_.-]{1,128})#([a-z0-9&_.-]{1,128})#\{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7\}", interface_path, re.I)
    if not match:
        return None
    try:
        import winreg
        key = "SYSTEM\\CurrentControlSet\\Enum\\DISPLAY\\" + match[1] + "\\" + match[2] + "\\Device Parameters"
        with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, key, 0, winreg.KEY_READ) as handle:
            data, kind = winreg.QueryValueEx(handle, "EDID")
        return data if kind == winreg.REG_BINARY else None
    except OSError:
        return None


def details():
    """{gdi device (casefolded): {connection, hdr_supported, hdr_on, bits_per_color, color_mode, scale_pct}}."""
    if not IS_WIN:
        return {}
    try:
        user32 = ctypes.WinDLL("user32", use_last_error=True)
    except OSError:
        return {}
    try:
        out = _targets(user32)
    except (OSError, AttributeError, ValueError):
        out = {}
    try:
        for device, pct in _scales(user32).items():
            out.setdefault(device, {})["scale_pct"] = pct
    except (OSError, AttributeError, ValueError):
        pass
    return out


def merge(display, extra, monitors=()):
    """Pure: add details and the EDID size to one /api/display row without changing existing keys."""
    row = dict(display)
    d = extra.get((display.get("device") or "").casefold(), {}) if isinstance(extra, dict) else {}
    for key in ("connection", "hdr_supported", "hdr_on", "bits_per_color", "color_mode", "scale_pct"):
        row[key] = d.get(key)
    size = None
    for m in monitors:
        size = edid_size_cm(_edid_bytes(m.get("device_path")))
        if size:
            break
    row["size_in"] = diagonal_inches(size)
    return row
