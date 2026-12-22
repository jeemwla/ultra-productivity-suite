"""PSU sizing check: compares a desktop PSU rating with what the detected CPU and graphics card can draw.

This is a sizing estimate from published power limits, not a measurement. The CPU figure is the maker's sustained
boost limit (Intel PL2 / Maximum Turbo Power, AMD PPT); the graphics figure is the maker's total board power (NVIDIA
TGP / AMD TBP). The rest of the PC (motherboard, memory, drives, fans, USB) is a fixed allowance. The recommendation
adds 20 percent for load spikes and ageing, rounded up to the next 50 W, which matches the makers' own guidance
(for example NVIDIA and MSI: 1000 W for an RTX 5090 system, AMD: 750 W minimum for an RX 9070 XT system).

  GET /api/power/psu-check?watts=650   verdict for that rating (nothing is saved)
  GET /api/power/psu-check             verdict for the saved rating, if any
"""
import math
import re
from typing import Optional

REST_OF_SYSTEM_W = 75   # motherboard, memory, storage, fans and USB devices at full load
HEADROOM = 1.20         # recommended = estimated full-load need + 20 %, rounded up to 50 W
UNKNOWN_GPU_W = 250     # a discrete card this table doesn't know: a mid-range assumption, flagged as such

# (pattern on the lowercased Windows name, watts). First match wins, so longer names come before their prefixes.
GPU_TABLE = [
    # NVIDIA GeForce RTX 50 (TGP)
    (r"rtx\s*5090\s*d", 575), (r"rtx\s*5090", 575), (r"rtx\s*5080", 360), (r"rtx\s*5070\s*ti", 300),
    (r"rtx\s*5070", 250), (r"rtx\s*5060\s*ti", 180), (r"rtx\s*5060", 145), (r"rtx\s*5050", 130),
    # RTX 40
    (r"rtx\s*4090", 450), (r"rtx\s*4080\s*super", 320), (r"rtx\s*4080", 320), (r"rtx\s*4070\s*ti\s*super", 285),
    (r"rtx\s*4070\s*ti", 285), (r"rtx\s*4070\s*super", 220), (r"rtx\s*4070", 200), (r"rtx\s*4060\s*ti", 165),
    (r"rtx\s*4060", 115),
    # RTX 30
    (r"rtx\s*3090\s*ti", 450), (r"rtx\s*3090", 350), (r"rtx\s*3080\s*ti", 350), (r"rtx\s*3080", 320),
    (r"rtx\s*3070\s*ti", 290), (r"rtx\s*3070", 220), (r"rtx\s*3060\s*ti", 200), (r"rtx\s*3060", 170), (r"rtx\s*3050", 130),
    # RTX 20 and GTX 16
    (r"rtx\s*2080\s*ti", 260), (r"rtx\s*2080\s*super", 250), (r"rtx\s*2080", 225), (r"rtx\s*2070\s*super", 215),
    (r"rtx\s*2070", 185), (r"rtx\s*2060\s*super", 175), (r"rtx\s*2060", 160), (r"gtx\s*1660\s*(ti|super)", 125),
    (r"gtx\s*1660", 120), (r"gtx\s*1650", 75), (r"gtx\s*1080\s*ti", 250), (r"gtx\s*1080", 180), (r"gtx\s*1070", 150),
    (r"gtx\s*1060", 120),
    # AMD Radeon RX 9000 (TBP)
    (r"rx\s*9070\s*xt", 304), (r"rx\s*9070\s*gre", 220), (r"rx\s*9070", 220), (r"rx\s*9060\s*xt", 160), (r"rx\s*9060", 132),
    # RX 7000
    (r"rx\s*7900\s*xtx", 355), (r"rx\s*7900\s*xt", 315), (r"rx\s*7900\s*gre", 260), (r"rx\s*7800\s*xt", 263),
    (r"rx\s*7700\s*xt", 245), (r"rx\s*7600\s*xt", 190), (r"rx\s*7600", 165),
    # RX 6000
    (r"rx\s*6950\s*xt", 335), (r"rx\s*6900\s*xt", 300), (r"rx\s*6800\s*xt", 300), (r"rx\s*6800", 250),
    (r"rx\s*6750\s*xt", 250), (r"rx\s*6700\s*xt", 230), (r"rx\s*6700", 175), (r"rx\s*6650\s*xt", 180),
    (r"rx\s*6600\s*xt", 160), (r"rx\s*6600", 132), (r"rx\s*6500\s*xt", 107), (r"rx\s*6400", 53),
    (r"rx\s*5700\s*xt", 225), (r"rx\s*5700", 180), (r"rx\s*5600\s*xt", 150), (r"rx\s*580", 185), (r"rx\s*570", 150),
    # Intel Arc
    (r"arc\s*\(tm\)\s*b580|arc\s*b580", 190), (r"arc\s*\(tm\)\s*b570|arc\s*b570", 150),
    (r"arc\s*\(tm\)\s*a770|arc\s*a770", 225), (r"arc\s*\(tm\)\s*a750|arc\s*a750", 225),
    (r"arc\s*\(tm\)\s*a580|arc\s*a580", 185), (r"arc\s*\(tm\)\s*a380|arc\s*a380", 75),
]

# CPU sustained boost limits. Intel: PL2 / Maximum Turbo Power. AMD: PPT (socket power), the 105 W mode for chips
# that offer one, so a firmware switch can't make the check optimistic.
CPU_TABLE = [
    (r"threadripper", 350),
    # AMD Ryzen 9000 / 7000 (AM5)
    (r"ryzen\s*9\s*9950x3d|ryzen\s*9\s*9950x|ryzen\s*9\s*7950x\b", 230), (r"ryzen\s*9\s*7950x3d", 162),
    (r"ryzen\s*9\s*9900x3d|ryzen\s*9\s*9900x|ryzen\s*9\s*7900x3d", 162), (r"ryzen\s*9\s*7900x\b", 230),
    (r"ryzen\s*7\s*9850x3d|ryzen\s*7\s*9800x3d|ryzen\s*7\s*7800x3d", 162),
    (r"ryzen\s*7\s*9700x|ryzen\s*7\s*7700x|ryzen\s*5\s*9600x|ryzen\s*5\s*7600x", 142),
    (r"ryzen\s*[579]\s*[789]\d00\b|ryzen\s*[579]\s*[78]\d00g", 88),
    # AMD Ryzen 5000 (AM4)
    (r"ryzen\s*[79]\s*5\d00x3d|ryzen\s*[79]\s*5[89]\d0x|ryzen\s*7\s*5800x", 142),
    (r"ryzen\s*[3579]\s*5\d00", 88),
    (r"ryzen\s*[3579]\s*[1-4]\d00x", 142), (r"ryzen\s*[3579]\s*[1-4]\d00", 88),
    # Intel Core Ultra 200S (desktop)
    (r"ultra\s*[79]\s*2[68]5k", 250), (r"ultra\s*5\s*24[05]k", 159), (r"ultra\s*[579]\s*2\d5\b", 182),
    # Intel 12th to 14th gen desktop
    (r"i9-1[34]900ks", 253), (r"i[79]-1[34][79]00k", 253), (r"i5-1[34]600k", 181), (r"i[79]-1[34][79]00\b", 219),
    (r"i5-1[34][45]00", 154), (r"i3-1[34]100", 110), (r"i9-12900k", 241), (r"i7-12700k", 190), (r"i5-12600k", 150),
    (r"i[79]-12[79]00\b", 180), (r"i5-12[45]00", 117), (r"i3-12100", 89),
    # Intel 10th and 11th gen desktop
    (r"i9-1[01]900k", 251), (r"i7-1[01]700k", 229), (r"i5-1[01]600k", 182), (r"i[3579]-1[01]\d00", 150),
]


def _round_up(watts, step=50):
    return int(math.ceil(watts / step) * step)


def gpu_watts(name: str):
    """(watts, matched) for one graphics adapter name. Integrated graphics draw from the CPU budget: 0."""
    n = (name or "").lower()
    from .native_sensors import _is_integrated
    if not n or _is_integrated(name) or re.search(r"basic (display|render)|remote|virtual|indirect", n):
        return 0, True
    for pattern, watts in GPU_TABLE:
        if re.search(pattern, n):
            return watts, True
    return UNKNOWN_GPU_W, False


def cpu_watts(name: str, threads: Optional[int] = None):
    """(watts, matched) for a CPU name; unknown chips get a thread-count estimate, flagged as unmatched."""
    n = (name or "").lower()
    for pattern, watts in CPU_TABLE:
        if re.search(pattern, n):
            return watts, True
    t = threads if isinstance(threads, int) and threads > 0 else 8
    return max(65, min(250, t * 8)), False


def estimate(cpu_name, gpu_names, threads=None) -> dict:
    """Pure: the full-load need and the recommended rating, with every part shown."""
    cpu_w, cpu_known = cpu_watts(cpu_name, threads)
    cards = []
    for g in gpu_names or []:
        w, known = gpu_watts(g)
        if w:
            cards.append({"name": g, "watts": w, "known": known})
    gpu_w = sum(c["watts"] for c in cards)
    need = cpu_w + gpu_w + REST_OF_SYSTEM_W
    return {"cpu": {"name": cpu_name, "watts": cpu_w, "known": cpu_known},
            "gpus": cards, "gpu_watts": gpu_w, "rest_watts": REST_OF_SYSTEM_W,
            "need_watts": need, "recommended_watts": _round_up(need * HEADROOM),
            "headroom_factor": HEADROOM}


def verdict(rated_watts, est: dict) -> dict:
    """Pure: good (comfortable margin), tight (covers the need but not the recommendation) or too_small."""
    if not isinstance(rated_watts, (int, float)) or isinstance(rated_watts, bool) or not 50 <= rated_watts <= 5000:
        return {"state": "no_rating", "rated_watts": None, **est,
                "title": "Enter your PSU's rated wattage", "text": f"This PC needs about {est['need_watts']} W at full load; "
                f"{est['recommended_watts']} W or more is recommended."}
    rated = float(rated_watts)
    need, rec = est["need_watts"], est["recommended_watts"]
    over = rated - need
    pct = round(over * 100 / need) if need else 0
    base = {"rated_watts": rated, "margin_watts": round(over), "margin_pct": pct, **est}
    guess = [] if est["cpu"]["known"] and all(c["known"] for c in est["gpus"]) else \
        ["One part isn't in Sentinel's power table, so its figure is an estimate."]
    if rated < need:
        short = round(need - rated)
        return {**base, "state": "too_small", "severity": "danger",
                "title": f"Too small: {short} W short",
                "text": f"A {rated:.0f} W unit is {short} W below the {need} W this CPU and graphics card can draw together at "
                        f"full load. Expect shutdowns or crashes in games and heavy work. Use at least {rec} W.",
                "notes": guess}
    if rated < rec:
        return {**base, "state": "tight", "severity": "warning",
                "title": f"Tight: {round(over)} W ({pct}%) over the need",
                "text": f"It covers the {need} W full-load estimate, but with less than the 20% spare that load spikes and "
                        f"ageing call for. {rec} W or more is recommended.", "notes": guess}
    return {**base, "state": "good", "severity": "ok",
            "title": f"Comfortable: {round(over)} W ({pct}%) of headroom",
            "text": f"{rated:.0f} W is {round(over)} W above the {need} W full-load estimate and meets the {rec} W recommendation.",
            "notes": guess}


def check(rated_watts=None, device=None) -> dict:
    if device is None:
        from .native_sensors import device_info
        device = device_info()
    if (device or {}).get("type") == "laptop":
        return {"state": "not_applicable", "title": "Laptops don't use a desktop PSU",
                "text": "Laptop power depends on the charger and the maker's limits."}
    est = estimate(device.get("cpu"), device.get("gpus") or [], device.get("threads"))
    return verdict(rated_watts, est)


def register(app):
    from fastapi import HTTPException
    from starlette.concurrency import run_in_threadpool

    @app.get("/api/power/psu-check")
    async def psu_check(watts: Optional[float] = None):
        if watts is not None and not (math.isfinite(watts) and 50 <= watts <= 5000):
            raise HTTPException(422, "watts must be a number from 50 to 5000.")
        if watts is None:
            from .power_context import load_context
            watts = load_context().get("rated_watts")
        return await run_in_threadpool(check, watts)
