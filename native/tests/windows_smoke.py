"""Exercise actual Win32 message loops on a private desktop, without audio or RGB writes.
Run with 64-bit Python on Windows after cargo build --release. Requires psutil.
"""
import ctypes as c
from ctypes import wintypes as w
import os
from pathlib import Path
import shutil
import tempfile
import time
import uuid
import psutil


def api(name, result, *args):
    fn = getattr(c.windll.user32, name)
    fn.restype, fn.argtypes = result, args
    return fn


create = api('CreateDesktopW', w.HANDLE, w.LPCWSTR, w.LPCWSTR, c.c_void_p, w.DWORD, w.DWORD, c.c_void_p)
attach = api('SetThreadDesktop', w.BOOL, w.HANDLE)
current = api('GetThreadDesktop', w.HANDLE, w.DWORD)
close = api('CloseDesktop', w.BOOL, w.HANDLE)
find = api('FindWindowW', w.HWND, w.LPCWSTR, w.LPCWSTR)
child = api('GetDlgItem', w.HWND, w.HWND, c.c_int)
send = api('SendMessageTimeoutW', w.LPARAM, w.HWND, w.UINT, w.WPARAM, w.LPARAM, w.UINT, w.UINT, c.POINTER(c.c_size_t))
post = api('PostMessageW', w.BOOL, w.HWND, w.UINT, w.WPARAM, w.LPARAM)
owner = api('GetWindowThreadProcessId', w.DWORD, w.HWND, c.POINTER(w.DWORD))


class Startup(c.Structure):
    _fields_ = [('size', w.DWORD), ('reserved', w.LPWSTR), ('desktop', w.LPWSTR),
                ('title', w.LPWSTR), ('fields', w.DWORD * 8), ('show', w.WORD),
                ('count', w.WORD), ('extra', c.c_void_p), ('handles', w.HANDLE * 3)]


class ProcessInfo(c.Structure):
    _fields_ = [('process', w.HANDLE), ('thread', w.HANDLE), ('pid', w.DWORD), ('tid', w.DWORD)]


def start(path, desktop, tmp):
    info = Startup(size=c.sizeof(Startup), desktop=desktop)
    result = ProcessInfo()
    env = {**os.environ, 'LOCALAPPDATA': tmp, 'APPDATA': tmp}
    block = c.create_unicode_buffer('\0'.join(f'{k}={v}' for k, v in sorted(env.items())) + '\0')
    if not c.windll.kernel32.CreateProcessW(path, None, None, None, False, 0x400,
                                           block, tmp, c.byref(info), c.byref(result)):
        raise c.WinError()
    for handle in (result.thread, result.process):
        c.windll.kernel32.CloseHandle(w.HANDLE(handle))
    return psutil.Process(result.pid)


def message(hwnd, msg, a=0, b=0):
    out = c.c_size_t()
    if not hwnd or not send(hwnd, msg, a, b, 2, 3000, c.byref(out)):
        raise RuntimeError(f'Window did not respond to {msg}')
    return c.c_ssize_t(out.value).value


def main():
    root = Path(__file__).resolve().parents[1]
    source = root / 'target/release/ultra-v4.exe'
    apps = {'suite': 'UltraSuite4', 'alarm': 'CodeRedAlarm4', 'sentinel': 'PCSentinel4', 'dock': 'UltraDock4'}
    desktop = 'UltraTest' + uuid.uuid4().hex
    previous = current(c.windll.kernel32.GetCurrentThreadId())
    desk = create(desktop, None, None, 0, 0x1ff, None)
    if not desk or not attach(desk):
        raise c.WinError()
    processes, windows = {}, {}
    with tempfile.TemporaryDirectory() as tmp:
        try:
            for app, name in apps.items():
                path = shutil.copyfile(source, Path(tmp, name + '.exe'))
                p = processes[app] = start(str(path), desktop, tmp)
                for _ in range(80):
                    hwnd = find('UltraSuite4Alpha.' + app, None)
                    if hwnd and child(hwnd, 10):
                        break
                    if not p.is_running():
                        raise RuntimeError(f'{name} exited early. Close running alpha copies first.')
                    time.sleep(0.05)
                else:
                    raise RuntimeError(f'Missing window: {name}')
                pid = w.DWORD()
                owner(hwnd, c.byref(pid))
                assert pid.value == p.pid
                windows[app] = hwnd
                message(hwnd, 0)
            alarm = windows['alarm']
            # Exercise persistence, timer creation and removal far from a ring.
            field = c.create_unicode_buffer('86400')
            message(child(alarm, 20), 12, 0, c.addressof(field))
            message(child(alarm, 15), 0xf5)
            time.sleep(0.2)
            assert message(child(alarm, 11), 0x18b) == 1, 'Timer not created'
            message(child(alarm, 11), 0x186, 0)
            message(child(alarm, 18), 0xf5)
            time.sleep(0.2)
            assert message(child(alarm, 11), 0x18b) == 0, 'Timer not removed'
            assert message(child(windows['sentinel'], 11), 0x18b) > 0, 'No system readings'
            assert message(child(windows['dock'], 11), 0x18b) > 0, 'No grouped windows'
            print('All four windows responsive; timer add/remove, telemetry and grouped list passed.')
            procs = {k: psutil.Process(v.pid) for k, v in processes.items()}
            for p in procs.values():
                p.cpu_percent()
            interval = 20
            time.sleep(interval)
            for k, p in procs.items():
                message(windows[k], 0)
                cpu = p.cpu_percent() / psutil.cpu_count()
                mem = p.memory_info()
                print(f'{k}: {interval}s avg CPU {cpu:.3f}%, RSS {mem.rss/2**20:.2f} MiB, private bytes {mem.private/2**20:.2f} MiB')
        finally:
            for hwnd in windows.values():
                post(hwnd, 0x10, 0, 0)
            failures = []
            for p in processes.values():
                try:
                    if p.wait(timeout=3) not in (None, 0):
                        failures.append(p.pid)
                except psutil.TimeoutExpired:
                    p.terminate()  # Only the disposable process created above.
                    p.wait(timeout=5)
                    failures.append(p.pid)
            attach(previous)
            close(desk)
            if failures:
                raise RuntimeError(f'Alpha apps did not shut down cleanly: {failures}')


if __name__ == '__main__':
    main()
