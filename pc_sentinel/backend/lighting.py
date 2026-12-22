"""PC Sentinel native Windows lighting: a narrow, volatile IT5711 HID driver.

No background service, sockets, profile flash writes, or firmware updates. Only
explicit color requests open a write handle. The controller has no color
readback; keep last-sent colors distinct from measured hardware state.
"""
import ctypes as ct
from ctypes import wintypes as wt
import hashlib
import json
import os
import re
import struct
import tempfile
import threading
import time
import uuid
from contextlib import contextmanager

from . import preferences

BOARD = "B850M EAGLE WIFI6E ICE"
USB_ID = "vid_048d&pid_5711"
CHANNELS = (0x58, 0x59, 0x62)
MASKS = (1, 2, 8)
SIZE = 64
LOCK = threading.Lock()
_next_frame = 0.0
_frame_cache = None


class LightingError(Exception):
    pass


# Lighting tools that open the same controller exclusively. Matched by process
# image name only; Sentinel reports them and never closes them.
OTHER_TOOLS = {
    'signalrgb.exe': 'SignalRGB',
    'openrgb.exe': 'OpenRGB',
    'icue.exe': 'Corsair iCUE',
    'rgbfusion.exe': 'RGB Fusion',
}


def other_tools(names=None):
    """Display names of running lighting tools that can hold the controller."""
    if names is None:
        try:
            import psutil
            names = [p.info.get('name') for p in psutil.process_iter(['name'])]
        except Exception:
            return []
    running = {name.lower() for name in names if isinstance(name, str)}
    return sorted({label for exe, label in OTHER_TOOLS.items() if exe in running})


def busy_message(default, tools=None):
    tools = other_tools() if tools is None else tools
    if not tools:
        return default
    if len(tools) == 1:
        return f'{tools[0]} is controlling your lights. Close it, then select Refresh.'
    return f'{", ".join(tools[:-1])} and {tools[-1]} are controlling your lights. Close them, then select Refresh.'


def board_matches():
    if os.name != "nt":
        return False
    import winreg
    with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, r"HARDWARE\DESCRIPTION\System\BIOS") as key:
        def read(field):
            return winreg.QueryValueEx(key, field)[0].strip().upper()
        return read("BaseBoardProduct") == BOARD and read("BaseBoardManufacturer").startswith("GIGABYTE")


def interfaces():
    # Configuration Manager returns present HID interfaces only (MULTI_SZ).
    cfg = ct.WinDLL('cfgmgr32', use_last_error=True)
    guid = ct.create_string_buffer(uuid.UUID('4d1e55b2-f16f-11cf-88cb-001111000030').bytes_le)
    size = wt.ULONG()
    if cfg.CM_Get_Device_Interface_List_SizeW(ct.byref(size), guid, None, 0) or not 1 <= size.value <= 1048576:
        raise LightingError('Cannot enumerate lights')
    data = ct.create_unicode_buffer(size.value)
    if cfg.CM_Get_Device_Interface_ListW(guid, None, data, size, 0):
        raise LightingError('Device list changed')
    return [path for path in data[:].split(chr(0)) if USB_ID in path.lower()]


class Hid:
    def __init__(self):
        self.k = ct.WinDLL('kernel32', use_last_error=True)
        self.h = ct.WinDLL('hid', use_last_error=True)
        self.k.CreateFileW.argtypes = [wt.LPCWSTR, wt.DWORD, wt.DWORD, ct.c_void_p, wt.DWORD, wt.DWORD, wt.HANDLE]
        self.k.CreateFileW.restype = wt.HANDLE
        self.k.CloseHandle.argtypes = [wt.HANDLE]
        self.h.HidD_GetPreparsedData.argtypes = [wt.HANDLE, ct.POINTER(ct.c_void_p)]
        self.h.HidD_FreePreparsedData.argtypes = [ct.c_void_p]
        self.h.HidP_GetCaps.argtypes = [ct.c_void_p, ct.c_void_p]
        for f in (self.h.HidD_GetFeature, self.h.HidD_SetFeature):
            f.argtypes = [wt.HANDLE, ct.c_void_p, wt.ULONG]
            f.restype = ct.c_ubyte

    @contextmanager
    def open(self, path, write=False):
        handle = self.k.CreateFileW(path, 0xc0000000 if write else 0, 0 if write else 3, None, 3, 0, None)
        if handle == wt.HANDLE(-1).value:
            raise ct.WinError(ct.get_last_error())
        try:
            yield handle
        finally:
            self.k.CloseHandle(handle)

    def caps(self, handle):
        descriptor = ct.c_void_p()
        if not self.h.HidD_GetPreparsedData(handle, ct.byref(descriptor)):
            raise LightingError('HID descriptor unavailable')
        try:
            data = (ct.c_ushort * 32)()
            if self.h.HidP_GetCaps(descriptor, data) != 0x110000:
                raise LightingError('Invalid HID descriptor')
            return data[0], data[1], data[4]
        finally:
            self.h.HidD_FreePreparsedData(descriptor)

    def write(self, handle, report):
        if len(report) != SIZE or report[0] != 0xcc or report[1] not in (0x60,0x61,0x32,0x24,0x28,*CHANNELS):
            raise LightingError('Invalid report')
        if not self.h.HidD_SetFeature(handle, ct.create_string_buffer(report, SIZE), SIZE):
            raise ct.WinError(ct.get_last_error())

    def query(self, handle, code):
        self.write(handle, bytes((0xcc,code)).ljust(SIZE,bytes(1)))
        buf = ct.create_string_buffer(bytes([0xcc]), SIZE)
        if not self.h.HidD_GetFeature(handle, buf, SIZE):
            raise ct.WinError(ct.get_last_error())
        return buf.raw


def find_controller(driver):
    matches = []
    for path in interfaces():
        with driver.open(path) as handle:
            if driver.caps(handle) == (0xcc, 0xff89, SIZE):
                matches.append(path)
    if len(matches) != 1:
        raise LightingError('No unique compatible controller')
    return matches[0]


def orders(first, second):
    # Read calibration, never write or assume the RGB byte order.
    if (len(first) != SIZE or len(second) != SIZE or first[:2] != bytes((0xcc, 1)) or second[0] != 0xcc
            or not first[12:40].startswith(b'IT5711-GIGABYTE') or first[56:60] != bytes.fromhex('00c01157')):
        raise LightingError('Unrecognized lighting controller')
    result = []
    for field in (first[44:48], first[48:52], second[4:8]):
        if sorted(field[:3]) != [0, 1, 2] or field[3]:
            raise LightingError('Invalid header calibration')
        result.append(tuple(field[2::-1]))
    return result


def packets(index, count, color, order):
    if index not in range(len(CHANNELS)) or not 1 <= count <= 256 or sorted(order) != [0, 1, 2]:
        raise LightingError('Invalid light settings')
    rgb = bytes.fromhex(color[1:])
    if not color.startswith('#') or len(rgb) != 3:
        raise LightingError('Invalid color')
    pixel = bytearray(3)
    for position, channel in zip(order, rgb):
        pixel[position] = channel
    for start in range(0, count, 19):
        block = pixel * min(19, count - start)
        header = struct.pack('<BBHB', 0xcc, CHANNELS[index], 3 * start, len(block))
        yield (header + block).ljust(SIZE, bytes(1))


def state_path():
    return preferences.path().with_name('sentinel_lights.json')


def state(identity):
    try:
        path = state_path()
        if path.stat().st_size <= 4096:
            saved = json.loads(path.read_text('utf8'))
            if isinstance(saved, dict) and saved.get('id') == identity:
                return saved
    except (ValueError, OSError, RecursionError):
        pass
    return {'id': identity}


def describe(path):
    identity = 'native:' + hashlib.sha256((BOARD + path.lower()).encode()).hexdigest()[:24]
    saved = state(identity)
    zones = []
    for index in range(3):
        row = saved.get(str(index))
        if not isinstance(row, dict):
            row = {}
        count = row.get('count')
        if type(count) is not int or not 1 <= count <= 256:
            count = 48
        color = row.get('color')
        if not isinstance(color, str) or len(color) != 7 or color[0] != '#' or any(ch not in '0123456789abcdefABCDEF' for ch in color[1:]):
            color = None
        zones.append({'id': index, 'name': f'ARGB_V2_{index+1}', 'min': 1, 'max': 256, 'count': count, 'color': color})
    return {'name': BOARD, 'type': 0, 'id': identity, 'mode': 'Direct', 'zones': zones}


def rgb_header_packets(color):
    # IT5711 LED_C is hardware output 4, distinct from all three digital strips.
    # Address only its zone bit for the volatile static effect and commit.
    if len(color) != 7 or color[0] != '#':
        raise LightingError('Invalid color')
    bgr = bytes.fromhex(color[1:])[::-1]
    if len(bgr) != 3:
        raise LightingError('Invalid color')
    frame = bytearray(SIZE)
    frame[:3] = bytes((0xcc, 0x24, 0x10))
    frame[11:14] = bytes((1, 255, 0))
    frame[14:17] = bgr
    return bytes(frame), bytes((0xcc, 0x28, 0x10)).ljust(SIZE, bytes(1))


def memory_info(data):
    # SMBIOS type 17. Do not probe SPD or guess a lighting bus address from slot order.
    result = []
    pos = 8
    while pos + 4 <= len(data):
        kind, size = data[pos:pos+2]
        if size < 4 or pos + size > len(data) or kind == 127:
            break
        end = data.find(bytes(2), pos+size)
        if end < 0:
            break
        if kind == 17 and size >= 27:
            strings = [b''] + data[pos+size:end].split(bytes(1))
            def text(offset):
                idx = data[pos+offset]
                return strings[idx].decode('ascii', 'replace').strip().upper() if idx < len(strings) else ''
            maker, part = text(23), text(26)
            mb, = struct.unpack_from('<H',data,pos+12)
            if mb == 0x7fff:
                mb = (struct.unpack_from('<I', data, pos+28)[0] & 0x7fffffff) if size >= 32 else 0
            elif mb == 0xffff:
                mb = 0
            elif mb & 0x8000:
                mb = (mb & 0x7fff) / 1024
            if mb:
                label = f'Memory {len(result)+1}'
                token = data[pos+2:pos+4].hex()
            # Only RGB-specific Corsair part-number families: Vengeance RGB (CMH)
            # and Dominator Platinum RGB (CMT). Do not infer lighting from vendor.
            known = maker == 'CORSAIR' and re.fullmatch(r'CM[HT]\d{2}GX[45]M\d[A-Z0-9]+', part)
            if known:
                name = 'Corsair Vengeance RGB' if part.startswith('CMH') else 'Corsair Dominator Platinum RGB'
                reason = 'RGB memory detected. No verified direct lighting connection.'
                result.append({'id':'dimm:'+token, 'type':1, 'mode':'Detected', 'controllable':False,
                               'name':f'{name} · {mb/1024:g} GB', 'model':part,
                               'label':label, 'reason':reason,
                               'zones':[{'id':0,'name':label,'count':0,'min':0,'max':0,'color':None}]})
        pos = end+2
    return result


def memory_devices():
    if os.name != 'nt':
        return []
    query = ct.WinDLL('kernel32').GetSystemFirmwareTable
    tag = int.from_bytes(b'RSMB','big')
    n = query(tag,0,None,0)
    if not 8 <= n <= 1048576:
        return []
    buf = ct.create_string_buffer(n)
    return memory_info(buf.raw) if query(tag,0,buf,n)==n else []


def board_devices():
    if not board_matches():
        return []
    with LOCK:
        device = describe(find_controller(Hid()))
        value = state(device['id']).get('rgb_c')
        if not isinstance(value,str) or len(value)!=7 or not value.startswith('#') or any(c not in '0123456789abcdefABCDEF' for c in value[1:]):
            value = None
        return [device, {**device, 'id':device['id']+':led_c', 'label':'Motherboard',
                         'zones':[{'id':0,'name':'LED_C','min':1,'max':1,'count':1,
                                   'color':value}]}]


def list_devices():
    from . import skyloong
    found = []
    for scan in (board_devices, memory_devices, skyloong.devices):
        try:
            found.extend(scan())
        except (LightingError, OSError):
            continue  # A busy USB device must not hide other controllers.
    return found


def save_state(config):
    destination = state_path()
    destination.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(mode='w', dir=destination.parent, delete=False, encoding='utf8') as out:
        json.dump(config, out)
    os.replace(out.name, destination)


def _frame_packets(index, rgb, order):
    data = bytearray(len(rgb))
    for channel, position in enumerate(order):
        data[position::3] = rgb[channel::3]
    for offset in range(0, len(data), 57):
        block = data[offset:offset+57]
        header = struct.pack('<BBHB', 0xcc, CHANNELS[index], offset, len(block))
        yield (header + block).ljust(SIZE, bytes(1))


def _ring_pixels(rgb: bytes, count: int) -> bytes:
    """Sample one complete circular frame, including the last-to-first seam."""
    source = len(rgb) // 3
    if count == source:
        return rgb
    result = bytearray(3 * count)
    for pixel in range(count):
        left, part = divmod(pixel * source, count)
        right = (left + 1) % source
        for c in range(3):
            value = rgb[3 * left + c] * (count - part) + rgb[3 * right + c] * part
            result[3 * pixel + c] = (value + count // 2) // count
    return bytes(result)


def apply_frame(device_id: str, zone_id: int, pixels: str, *, sync_rings=False):
    """One volatile frame. Older clients mirror a strip prefix, new ones align rings."""
    global _next_frame, _frame_cache
    if (type(device_id) is not str or not device_id.startswith('native:') or len(device_id) != 31
            or type(zone_id) is not int or zone_id not in (-1, 0, 1, 2)
            or type(pixels) is not str or not 6 <= len(pixels) <= 6 * 256 or len(pixels) % 6):
        raise LightingError('Invalid lighting frame')
    try:
        rgb = bytes.fromhex(pixels)
    except ValueError:
        raise LightingError('Invalid lighting frame') from None
    if len(rgb) * 2 != len(pixels):  # fromhex also accepts whitespace
        raise LightingError('Invalid lighting frame')

    with LOCK:
        now = time.monotonic()
        if now < _next_frame:
            raise LightingError('Frame rate exceeded')
        _next_frame = now + .1
        # One non-sliding, one-second entry. Restore only after successful close.
        cached, _frame_cache = _frame_cache, None
        if not board_matches():
            raise LightingError('Unsupported selection')
        driver = Hid()
        if cached and now < cached[0]:
            expires, path, fingerprint, order = cached
        else:
            cached = None
            expires, path = now + 1, find_controller(driver)
        device = describe(path)
        if device_id != device['id']:
            raise LightingError('Device changed')
        zones = device['zones'] if zone_id == -1 else [device['zones'][zone_id]]
        if len(rgb) != 3 * max(zone['count'] for zone in zones):
            raise LightingError('Frame length does not match configured LEDs')

        # Never cache a handle. Recheck the entire identity report on the
        # exclusive handle used for output, even when skipping discovery/0x61.
        with driver.open(path, True) as handle:
            if driver.caps(handle) != (0xcc, 0xff89, SIZE):
                raise LightingError('Device changed')
            first = bytes(driver.query(handle, 0x60))
            if cached:
                if first != fingerprint:
                    raise LightingError('Device changed')
            else:
                order = orders(first, driver.query(handle, 0x61))
                driver.write(handle, bytes((0xcc, 0x32, sum(MASKS))).ljust(SIZE, bytes(1)))
                time.sleep(.05)
            _next_frame = time.monotonic() + .1
            for zone in zones:
                index = zone['id']
                data = _ring_pixels(rgb, zone['count']) if sync_rings else rgb[:3 * zone['count']]
                for report in _frame_packets(index, data, order[index]):
                    driver.write(handle, report)
        _frame_cache = expires, path, first, order


def apply(device_id, zone_id, color, count=None):
    if device_id.startswith('skyloong:'):
        from . import skyloong
        return skyloong.apply(device_id, zone_id, color, count)
    if device_id.startswith('dimm:'):
        raise LightingError('Memory lighting not supported')
    if not board_matches() or zone_id not in (-1, 0, 1, 2) or (count is not None and (zone_id == -1 or not 1 <= count <= 256)):
        raise LightingError('Unsupported selection')
    with LOCK:
        driver = Hid()
        path = find_controller(driver)
        device = describe(path)
        if device_id == device['id']+':led_c':
            if zone_id not in (-1,0) or count is not None:
                raise LightingError('Invalid motherboard zone')
            config = state(device['id'])
            with driver.open(path,True) as handle:
                if driver.caps(handle) != (0xcc, 0xff89, SIZE):
                    raise LightingError('Device changed')
                orders(driver.query(handle,0x60), driver.query(handle,0x61))
                for report in rgb_header_packets(color):
                    driver.write(handle,report)
            config['rgb_c'] = color.lower()
            save_state(config)
            return
        if device['id'] != device_id:
            raise LightingError('Device changed')
        config = state(device_id)
        selected = range(3) if zone_id == -1 else [zone_id]
        with driver.open(path, True) as handle:
            if driver.caps(handle) != (0xcc, 0xff89, SIZE):
                raise LightingError('Device changed')
            order = orders(driver.query(handle, 0x60), driver.query(handle, 0x61))
            pending = []
            for i in selected:
                old_count = device['zones'][i]['count']
                length = count if count is not None else old_count
                if length < old_count:
                    pending.extend(packets(i, old_count, '#000000', order[i]))
                pending.extend(packets(i, length, color, order[i]))
                config[str(i)] = {'count': length, 'color': color.lower()}
            # Direct lighting mode for the three physical ARGB sockets. No RGB_C writes.
            driver.write(handle, bytes((0xcc, 0x32, sum(MASKS))).ljust(SIZE, bytes(1)))
            time.sleep(.05)
            for report in pending:
                driver.write(handle, report)
        save_state(config)
