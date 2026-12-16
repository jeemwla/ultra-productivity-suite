"""Windows Skyloong GK68HE Pro: one global Direct color, no mode changes.

Wire reference: CalcProgrammer1/OpenRGB, Controllers/RoyuanKeyboardController.
Setting the effect separately may auto-save parameters. Never do that here;
the keyboard may need to be in Direct mode already. No color readback.
"""
import ctypes as ct
from ctypes import wintypes as wt
from contextlib import contextmanager
import hashlib
import os
import re
import threading
import uuid

from .lighting import LightingError


_LOCK = threading.Lock()
_HID = uuid.UUID('4d1e55b2-f16f-11cf-88cb-001111000030')
_PREFIX = r'\\?\hid#vid_3151&pid_5029&mi_02#'
_COUNT = 67
_SIZE = 65


def _interfaces():
    if os.name != 'nt':
        return []
    cm = ct.WinDLL('cfgmgr32')
    guid = ct.create_string_buffer(_HID.bytes_le)
    length = wt.ULONG()
    if (cm.CM_Get_Device_Interface_List_SizeW(ct.byref(length), guid, None, 0)
            or not 0 < length.value <= 1048576):
        raise LightingError('Cannot enumerate HID devices')
    paths = ct.create_unicode_buffer(length.value)
    if cm.CM_Get_Device_Interface_ListW(guid, None, paths, length, 0):
        raise LightingError('HID devices changed during enumeration')
    return paths[:].split('\0')


def _paths():
    suffix = '#{' + str(_HID) + '}'
    for path in _interfaces():
        key = path.lower()
        if key.startswith(_PREFIX) and key.endswith(suffix) and key.count('#') == 3:
            identity = hashlib.sha256(key.encode()).hexdigest()[:24]
            yield 'skyloong:' + identity, path


@contextmanager
def _open(path, write=False):
    kernel = ct.WinDLL('kernel32', use_last_error=True)
    create = kernel.CreateFileW
    create.argtypes = (wt.LPCWSTR, wt.DWORD, wt.DWORD, ct.c_void_p, wt.DWORD, wt.DWORD, wt.HANDLE)
    create.restype = wt.HANDLE
    kernel.CloseHandle.argtypes = (wt.HANDLE,)
    handle = create(path, 0xc0000000 if write else 0, 0 if write else 3, None, 3, 0, None)
    if handle == wt.HANDLE(-1).value:
        raise ct.WinError(ct.get_last_error())
    try:
        yield wt.HANDLE(handle)
    finally:
        kernel.CloseHandle(handle)


def _matches(handle):
    hid = ct.WinDLL('hid')
    product = ct.create_unicode_buffer(126)
    hid.HidD_GetProductString.restype = ct.c_ubyte
    if not hid.HidD_GetProductString(handle, product, ct.sizeof(product)) or product.value != 'R68HE':
        return False
    descriptor = ct.c_void_p()
    hid.HidD_GetPreparsedData.restype = ct.c_ubyte
    if not hid.HidD_GetPreparsedData(handle, ct.byref(descriptor)):
        return False
    try:
        # HIDP_CAPS starts with usage, page, input/output/feature sizes.
        caps = (ct.c_ushort * 32)()
        return (hid.HidP_GetCaps(descriptor, caps) == 0x110000
                and caps[:5] == [2, 0xffff, 0, 0, _SIZE])
    finally:
        hid.HidD_FreePreparsedData(descriptor)


def _direct(handle, rgb):
    # Report ID zero; checksum complements the low byte of the seven-byte header.
    header = b'\x0e' + rgb + bytes(3)
    report = (b'\0' + header + bytes([~sum(header) & 255])).ljust(_SIZE, b'\0')
    send = ct.WinDLL('hid', use_last_error=True).HidD_SetFeature
    send.restype = ct.c_ubyte
    if not send(handle, ct.create_string_buffer(report, _SIZE), _SIZE):
        raise ct.WinError(ct.get_last_error())


def devices():
    result = []
    with _LOCK:
        for identity, path in _paths():
            zone = dict(id=0, name='Keyboard', count=_COUNT, min=_COUNT, max=_COUNT, color=None)
            row = dict(id=identity, name='Skyloong GK68HE Pro', type=5, mode='Direct',
                       zones=[zone], controllable=False)
            try:
                with _open(path) as handle:
                    row['controllable'] = _matches(handle)
                if not row['controllable']:
                    row['reason'] = 'Unsupported Skyloong HID descriptor'
            except OSError:
                row['reason'] = 'Skyloong interface unavailable'
            result.append(row)
    return result


def apply(device_id, zone_id, color, count=None):
    if (type(zone_id) is not int or zone_id not in (-1, 0)
            or (count is not None and (type(count) is not int or count != _COUNT))):
        raise LightingError('Unsupported keyboard zone or size')
    if not isinstance(color, str) or not re.fullmatch(r'#[0-9a-fA-F]{6}', color):
        raise LightingError('Expected #RRGGBB')
    rgb = bytes.fromhex(color[1:])
    with _LOCK:
        paths = [path for identity, path in _paths() if identity == device_id]
        if len(paths) != 1:
            raise LightingError('Keyboard missing or ambiguous')
        try:
            with _open(paths[0], write=True) as handle:
                if not _matches(handle):
                    raise LightingError('Unsupported Skyloong HID descriptor')
                _direct(handle, rgb)
        except OSError as exc:
            raise LightingError('Skyloong direct color unavailable') from exc
