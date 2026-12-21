"""Exercise actual Win32 message loops on a private desktop, without audio or RGB writes.
Run with 64-bit Python on Windows after cargo build --release. Requires psutil.
"""
import argparse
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
    env = {**os.environ, 'LOCALAPPDATA': tmp, 'APPDATA': tmp, 'ULTRA_V4_STANDALONE': '1'}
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


def get_text(hwnd):
    buf=c.create_unicode_buffer(600)
    message(hwnd,13,len(buf),c.addressof(buf))
    return buf.value


def main():
    root = Path(__file__).resolve().parents[1]
    parser = argparse.ArgumentParser()
    parser.add_argument('--silent', action='store_true', help='Require a dedicated build with audio compiled out')
    silent = parser.parse_args().silent
    import re
    version = re.search(r'^version = "([^"]+)"', (root / 'app/Cargo.toml').read_text(), re.M)[1]
    source = root / ('target/silent/debug/ultra-v4.exe' if silent else 'target/release/ultra-v4.exe')
    prefix = 'UltraSuite4SilentTest.' if silent else 'UltraSuite4Alpha.'
    if silent and b'PlaySoundW' in source.read_bytes():
        raise RuntimeError('Refusing to exercise expiry with audio imports')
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
                    hwnd = find(prefix + app, None)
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
                badge = child(hwnd, 8)
                assert badge and c.windll.user32.IsWindowVisible(badge), f'{app}: missing version'
                assert get_text(badge) == ('TEST v' if silent else 'v') + version, app
            print(f'All four native windows show v{version}.')
            alarm = windows['alarm']
            hub = windows['suite']
            assert all(child(hub,k) for k in (101,102,103)), 'Missing summary cards'
            assert not any(child(hub,k) for k in (14,15,40,41,42,201,202,203)), 'Hub must not own tools'
            sentinel = windows['sentinel']
            assert all(c.windll.user32.IsWindowVisible(child(sentinel,k)) for k in range(60,66))
            assert not c.windll.user32.IsWindowVisible(child(sentinel,40)), 'Fan effect leaked into overview'
            for tab, expected in [(53,40),(52,11),(51,60)]:
                message(child(sentinel,tab),0xf5)
                time.sleep(.18)
                assert c.windll.user32.IsWindowVisible(child(sentinel,expected))
                assert bool(c.windll.user32.IsWindowVisible(child(sentinel,40))) == (tab==53)
                if silent and tab == 53:
                    assert c.windll.user32.IsWindowVisible(child(sentinel,70))
                    assert 'Preview only' in get_text(child(sentinel,10))
                    message(child(sentinel,40),0xf5)
                    time.sleep(.1)
                    assert get_text(child(sentinel,40)) == 'Confirm start'
                    # Any edit, here the Speed chip, cancels a pending start.
                    message(child(sentinel,117),0xf5)
                    time.sleep(.1)
                    assert get_text(child(sentinel,40)) == 'Start fans'
                    assert get_text(child(sentinel,117)) == 'Speed: Fast'
                    assert get_text(child(sentinel,12)) == '00008B', 'Fan color changed memory'
                    assert child(sentinel,87) and not c.windll.user32.IsWindowEnabled(child(sentinel,87)), 'Silent build exposed RAM writes'
                    def shown(k):
                        return bool(c.windll.user32.IsWindowVisible(child(sentinel,k)))
                    def key(k, vk, times=1):
                        for _ in range(times):
                            message(child(sentinel,k),0x100,vk)
                        time.sleep(.15)
                    gallery, circles = 41, 125
                    assert shown(gallery) and shown(circles) and shown(110)
                    assert get_text(child(sentinel,gallery)) == 'Ripple'
                    key(gallery, 0x27)
                    assert get_text(child(sentinel,gallery)) == 'Orbit'
                    assert get_text(child(sentinel,circles)).startswith('2 colors')
                    key(circles, 0x6B)
                    assert get_text(child(sentinel,circles)).startswith('3 colors'), 'Plus did not add a color'
                    # Scenes bring their own palette: no circles, no wheel, no size; speed stays.
                    key(gallery, 0x27, 6)
                    assert get_text(child(sentinel,gallery)) == 'Rainbow wave'
                    assert get_text(child(sentinel,circles)) == 'Built-in colors'
                    assert not shown(110) and not shown(126) and shown(117) and shown(76)
                    key(gallery, 0x25, 6)
                    assert get_text(child(sentinel,gallery)) == 'Orbit'
                    assert shown(110) and get_text(child(sentinel,circles)).startswith('3 colors')
                    # Setup swaps the chips for fan count and LED count.
                    message(child(sentinel,120),0xf5)
                    time.sleep(.15)
                    assert shown(127) and shown(43) and not shown(117)
                    message(child(sentinel,127),0xf5)
                    time.sleep(.1)
                    assert get_text(child(sentinel,127)) == 'Fans per header: 2'
                    message(child(sentinel,120),0xf5)
                    time.sleep(.15)
                    assert shown(117) and not shown(127)
                    assert shown(110) and not any(shown(k) for k in (71,72,73,74,12,87))
                    if shown(111):
                        message(child(sentinel,111),0xf5)
                        time.sleep(.2)
                        assert all(shown(i) for i in [110,114,122,123,124,87]) and not shown(70)
                        for stick in [123,124,122]:
                            message(child(sentinel,stick),0xf5)
                            time.sleep(.06)
                            assert not c.windll.user32.IsWindowEnabled(child(sentinel,87))
                    message(child(sentinel,113),0xf5)
                    time.sleep(.15)
                    assert shown(19) and shown(110) and not any(shown(k) for k in (87,122,123,124))
            print('Status-only hub, separate app windows, six Sentinel cards and isolated lighting passed.')
            # Exercise persistence, timer creation and removal far from a ring.
            message(child(alarm,161),0xf5)
            time.sleep(.1)
            assert c.windll.user32.IsWindowVisible(child(alarm,163))
            message(child(alarm,163),0xf5)
            time.sleep(.1)
            assert get_text(child(alarm,20))=='300'
            field = c.create_unicode_buffer('86400')
            message(child(alarm, 20), 12, 0, c.addressof(field))
            message(child(alarm, 15), 0xf5)
            time.sleep(0.2)
            assert message(child(alarm, 11), 0x18b) == 1, 'Timer not created'
            def first_row(h):
                box = child(h, 11)
                text = c.create_unicode_buffer(2048)
                assert message(box, 0x18a, 0) in range(len(text))
                message(box, 0x189, 0, c.addressof(text))
                return text.value
            for expected in (True, False):
                message(child(alarm, 11), 0x186, 0)
                message(child(alarm, 25), 0xf5)
                time.sleep(0.15)
                assert ('paused' in first_row(alarm).lower()) == expected
            message(child(alarm, 11), 0x186, 0)
            message(child(alarm, 18), 0xf5)
            time.sleep(0.2)
            assert message(child(alarm, 11), 0x18b) == 0, 'Timer not removed'
            if silent:
                # Separate class name and binary without the sound module. A real build
                # cannot enter the expiry path, even if copied into the wrong folder.
                if find('UltraSuite4SilentTest.alarm', None) != alarm:
                    raise RuntimeError('Wrong window for silent test')
                for action in (17,16):
                    field = c.create_unicode_buffer('1')
                    message(child(alarm, 20), 12, 0, c.addressof(field))
                    message(child(alarm, 15), 0xf5)
                    time.sleep(1.5)
                    assert c.windll.user32.IsWindowEnabled(child(alarm, 16)), 'No dismissal prompt'
                    message(child(alarm, action), 0xf5)
                    time.sleep(.15)
                    if action == 17:
                        assert message(child(alarm, 11), 0x18b) == 1
                        message(child(alarm, 11), 0x186, 0)
                        message(child(alarm, 18), 0xf5)
                        time.sleep(.15)
                    assert message(child(alarm, 11), 0x18b) == 0
                print('Silent expiry, snooze and dismissal passed; sound module excluded.')
            assert 'Memory' in get_text(child(sentinel,61)), 'No memory reading'
            message(child(windows['sentinel'], 28), 0xf5)
            time.sleep(.95)
            assert 'MiB' in first_row(windows['sentinel']), 'No process readings'
            message(child(windows['sentinel'], 28), 0xf5)
            assert message(child(windows['dock'], 11), 0x18b) > 0, 'No grouped windows'
            dock = windows['dock']
            message(child(dock, 11), 0x186, 0)
            message(child(dock, 16), 0xf5)
            time.sleep(.25)
            assert message(child(dock, 11), 0x188) >= 0, 'Dock lost selection on refresh'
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
