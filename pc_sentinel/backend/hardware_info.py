"""Hardware details for the Hardware page: graphics, memory modules, network adapters, firmware and Windows.

Read-only and admin-free on any Windows PC. One PowerShell CIM query, cached for five minutes, plus the drive list
storage_health already reads. Personal identifiers are never returned: no MAC addresses, IP addresses, Wi-Fi network
names or serial numbers. Every field is optional; a value Windows doesn't report stays None and the page says so.

  GET /api/hardware   {gpus, memory, network, storage, firmware, os, cpu, collected_at}
"""
import json
import re
import threading
import time
from typing import Optional

CACHE_SECONDS = 300
_cache = {"at": 0.0, "data": None}
_lock = threading.Lock()

PS = r"""
$o=[ordered]@{}
$o.gpus=@(Get-CimInstance Win32_VideoController -ErrorAction SilentlyContinue | Select-Object Name,DriverVersion,DriverDate,AdapterRAM,PNPDeviceID,CurrentHorizontalResolution)
$o.vram=@(Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}\0*' -ErrorAction SilentlyContinue | ForEach-Object { [ordered]@{desc=$_.DriverDesc; mem=$_.'HardwareInformation.qwMemorySize'} })
$o.mem=@(Get-CimInstance Win32_PhysicalMemory -ErrorAction SilentlyContinue | Select-Object DeviceLocator,BankLabel,Capacity,Speed,ConfiguredClockSpeed,Manufacturer,PartNumber,SMBIOSMemoryType,FormFactor)
$o.memarr=@(Get-CimInstance Win32_PhysicalMemoryArray -ErrorAction SilentlyContinue | Select-Object MemoryDevices,MaxCapacityEx,Use)
$o.net=@(Get-NetAdapter -ErrorAction SilentlyContinue | Select-Object Name,InterfaceDescription,Status,ReceiveLinkSpeed,TransmitLinkSpeed,PhysicalMediaType,MediaType,Virtual,HardwareInterface,DriverVersionString)
$o.bios=Get-CimInstance Win32_BIOS -ErrorAction SilentlyContinue | Select-Object -First 1 Manufacturer,SMBIOSBIOSVersion,ReleaseDate
$o.board=Get-CimInstance Win32_BaseBoard -ErrorAction SilentlyContinue | Select-Object -First 1 Manufacturer,Product
$o.cpu=Get-CimInstance Win32_Processor -ErrorAction SilentlyContinue | Select-Object -First 1 Name,Manufacturer,NumberOfCores,NumberOfLogicalProcessors,MaxClockSpeed,L2CacheSize,L3CacheSize,SocketDesignation
$o.os=Get-CimInstance Win32_OperatingSystem -ErrorAction SilentlyContinue | Select-Object -First 1 Caption,Version,BuildNumber,OSArchitecture,LastBootUpTime
$o | ConvertTo-Json -Depth 4 -Compress
"""

# SMBIOS memory types (SMBIOS 3.x, table 7.18.2) that desktop and laptop PCs use.
MEMORY_TYPES = {20: "DDR", 21: "DDR2", 24: "DDR3", 26: "DDR4", 27: "LPDDR", 28: "LPDDR2", 29: "LPDDR3", 30: "LPDDR4",
                34: "DDR5", 35: "LPDDR5"}
MEMORY_FORMS = {8: "DIMM", 12: "SO-DIMM", 13: "SO-DIMM"}
_DATE = re.compile(r"/Date\((-?\d+)")


def _text(value, limit=120) -> Optional[str]:
    if not isinstance(value, str):
        return None
    value = " ".join(value.split())
    return value[:limit] if value and value.isprintable() and value.lower() not in ("unknown", "undefined", "to be filled by o.e.m.", "default string") else None


def _int(value) -> Optional[int]:
    if isinstance(value, bool):
        return None
    if isinstance(value, (int, float)) and value == value:
        return int(value)
    if isinstance(value, str) and value.strip().isdigit():
        return int(value.strip())
    return None


def _list(value):
    if value is None:
        return []
    return value if isinstance(value, list) else [value]


def cim_date(value) -> Optional[str]:
    """ISO date from PowerShell's JSON for a CIM DateTime ("/Date(1700000000000)/") or a CIM string (20231115...)."""
    if isinstance(value, dict):  # PowerShell 7 can emit {"value": "...", "DateTime": "..."}
        value = value.get("value") or value.get("DateTime")
    if not isinstance(value, str):
        return None
    m = _DATE.search(value)
    if m:
        return time.strftime("%Y-%m-%d", time.gmtime(int(m.group(1)) / 1000))
    m = re.match(r"(\d{4})(\d{2})(\d{2})", value)
    if m:
        return f"{m.group(1)}-{m.group(2)}-{m.group(3)}"
    m = re.match(r"(\d{4})-(\d{2})-(\d{2})", value)
    return m.group(0) if m else None


def _vendor(name: str, pnp: str = "") -> str:
    n, p = (name or "").lower(), (pnp or "").upper()
    if "nvidia" in n or "VEN_10DE" in p:
        return "NVIDIA"
    if "amd" in n or "radeon" in n or "VEN_1002" in p:
        return "AMD"
    if "intel" in n or "VEN_8086" in p:
        return "Intel"
    if "qualcomm" in n or "adreno" in n:
        return "Qualcomm"
    return ""


def gpus(raw: dict) -> list:
    """Every display adapter except Microsoft's basic and remote drivers. VRAM comes from the 64-bit registry value,
    because Win32_VideoController.AdapterRAM stops at 4 GB."""
    from .native_sensors import _is_integrated
    vram = {}
    for row in _list(raw.get("vram")):
        if isinstance(row, dict) and _text(row.get("desc")) and _int(row.get("mem")):
            vram.setdefault(_text(row["desc"]).lower(), _int(row["mem"]))
    out = []
    for g in _list(raw.get("gpus")):
        if not isinstance(g, dict):
            continue
        name = _text(g.get("Name"))
        if not name or re.search(r"basic (display|render)|remote display|indirect display|virtual display", name, re.I):
            continue
        memory = vram.get(name.lower())
        ram32 = _int(g.get("AdapterRAM"))
        if not memory and ram32 and ram32 > 0:
            memory = ram32 if ram32 < 4 * 1024 ** 3 - 1024 ** 2 else None  # a capped 4 GB reading is not a real size
        out.append({"name": name, "vendor": _vendor(name, g.get("PNPDeviceID") or ""),
                    "integrated": _is_integrated(name), "driver_version": _text(g.get("DriverVersion"), 40),
                    "driver_date": cim_date(g.get("DriverDate")), "memory_bytes": memory,
                    "active": bool(_int(g.get("CurrentHorizontalResolution")))})
    return out


def memory(raw: dict) -> dict:
    modules = []
    for m in _list(raw.get("mem")):
        if not isinstance(m, dict):
            continue
        capacity = _int(m.get("Capacity"))
        if not capacity:
            continue
        modules.append({"slot": _text(m.get("DeviceLocator"), 40) or _text(m.get("BankLabel"), 40),
                        "capacity_bytes": capacity,
                        "rated_mts": _int(m.get("Speed")) or None,
                        "configured_mts": _int(m.get("ConfiguredClockSpeed")) or None,
                        "type": MEMORY_TYPES.get(_int(m.get("SMBIOSMemoryType"))),
                        "form": MEMORY_FORMS.get(_int(m.get("FormFactor"))),
                        "maker": _text(m.get("Manufacturer"), 40),
                        "part": _text(m.get("PartNumber"), 40)})
    locators = [m["slot"] for m in modules]
    for m, raw_row in zip(modules, [r for r in _list(raw.get("mem")) if isinstance(r, dict) and _int(r.get("Capacity"))]):
        bank = _text(raw_row.get("BankLabel"), 40)
        if m["slot"] and locators.count(m["slot"]) > 1 and bank and bank != m["slot"]:
            m["slot"] = f"{bank} {m['slot']}"  # some boards name every slot "DIMM 1" and tell them apart by bank
    arrays = [a for a in _list(raw.get("memarr")) if isinstance(a, dict) and _int(a.get("Use")) in (None, 3)]  # 3: system memory
    slots = sum(_int(a.get("MemoryDevices")) or 0 for a in arrays) or None
    if slots is not None and slots < len(modules):
        slots = None  # firmware reported fewer slots than modules: not trustworthy
    speeds = {m["configured_mts"] for m in modules if m["configured_mts"]}
    types = {m["type"] for m in modules if m["type"]}
    total = sum(m["capacity_bytes"] for m in modules)
    return {"total_bytes": total or None, "modules": modules, "slots_total": slots,
            "slots_used": len(modules) if modules else None,
            "speed_mts": max(speeds) if speeds else None, "type": types.pop() if len(types) == 1 else None,
            "mixed_speeds": len(speeds) > 1,
            # Running below the rated speed usually means XMP/EXPO is off; only said when every module agrees.
            "below_rated": bool(modules) and all(m["rated_mts"] and m["configured_mts"] and m["configured_mts"] < m["rated_mts"] for m in modules)}


def _adapter_kind(row: dict) -> str:
    media = (_text(row.get("PhysicalMediaType")) or "").lower()
    desc = (_text(row.get("InterfaceDescription")) or "").lower()
    if "802.11" in media or "wi-fi" in desc or "wireless" in desc or "wlan" in desc:
        return "Wi-Fi"
    if "bluetooth" in media or "bluetooth" in desc:
        return "Bluetooth"
    if "wwan" in media or "mobile broadband" in desc:
        return "Cellular"
    if "802.3" in media or "ethernet" in desc:
        return "Ethernet"
    return "Network"


def network(raw: dict) -> list:
    out = []
    for a in _list(raw.get("net")):
        if not isinstance(a, dict) or not _text(a.get("Name")):
            continue
        virtual = a.get("Virtual") is True or a.get("HardwareInterface") is False
        down = _int(a.get("ReceiveLinkSpeed"))
        up = _int(a.get("TransmitLinkSpeed"))
        status = _text(a.get("Status"), 30)
        out.append({"name": _text(a.get("Name"), 60), "description": _text(a.get("InterfaceDescription")),
                    "kind": _adapter_kind(a), "status": status, "connected": (status or "").lower() == "up",
                    "virtual": bool(virtual), "receive_bps": down if down and down > 0 else None,
                    "transmit_bps": up if up and up > 0 else None,
                    "driver_version": _text(a.get("DriverVersionString"), 40)})
    out.sort(key=lambda a: (a["virtual"], not a["connected"], a["kind"] != "Ethernet", a["name"] or ""))
    return out


def summarize(raw: dict, drives: Optional[list] = None, now: Optional[float] = None) -> dict:
    """Pure: the CIM query's JSON (and storage_health's drive rows) to the page model."""
    raw = raw if isinstance(raw, dict) else {}
    def part(key) -> dict:
        value = raw.get(key)
        return value if isinstance(value, dict) else {}
    cpu, os_row, bios, board = part("cpu"), part("os"), part("bios"), part("board")
    boot = cim_date(os_row.get("LastBootUpTime"))
    storage = []
    for d in drives or []:
        if isinstance(d, dict):
            storage.append({k: d.get(k) for k in ("name", "kind", "bus", "size_gb", "health", "life_left", "temp", "hours", "firmware")})
    return {
        "cpu": {"name": _text(cpu.get("Name")), "cores": _int(cpu.get("NumberOfCores")), "threads": _int(cpu.get("NumberOfLogicalProcessors")),
                "base_mhz": _int(cpu.get("MaxClockSpeed")), "l2_kb": _int(cpu.get("L2CacheSize")) or None,
                "l3_kb": _int(cpu.get("L3CacheSize")) or None, "socket": _text(cpu.get("SocketDesignation"), 40)},
        "gpus": gpus(raw), "memory": memory(raw), "network": network(raw), "storage": storage,
        "firmware": {"bios_vendor": _text(bios.get("Manufacturer"), 60), "bios_version": _text(bios.get("SMBIOSBIOSVersion"), 60),
                     "bios_date": cim_date(bios.get("ReleaseDate")),
                     "board": " ".join(filter(None, [_text(board.get("Manufacturer"), 60), _text(board.get("Product"), 60)])) or None},
        "os": {"name": _text(os_row.get("Caption")), "version": _text(os_row.get("Version"), 30),
               "build": _text(str(os_row.get("BuildNumber") or ""), 20), "architecture": _text(os_row.get("OSArchitecture"), 20),
               "last_boot": boot},
        "collected_at": time.time() if now is None else now,
    }


def collect(max_age=CACHE_SECONDS) -> dict:
    with _lock:
        if _cache["data"] is not None and time.time() - _cache["at"] < max_age:
            return _cache["data"]
        from .console_text import powershell
        try:
            raw = json.loads(powershell(PS, timeout=25) or "{}")
        except ValueError:
            raw = {}
        try:
            from .storage_health import drives
            rows = drives()
        except Exception:
            rows = []
        data = summarize(raw, rows)
        data["status"] = "ok" if raw else "unavailable"
        _cache.update(at=time.time(), data=data)
        return data


def register(app):
    from starlette.concurrency import run_in_threadpool

    @app.get("/api/hardware")
    async def get_hardware():
        data = dict(await run_in_threadpool(collect))
        try:
            import psutil
            data["os"] = {**data["os"], "uptime_s": max(0, int(time.time() - psutil.boot_time()))}
        except Exception:
            pass
        return data
