"""Speaker helper fixes from the Copilot review: request checks, a start that reports real sound, and stops that
name their alarm. Runs the real code from audio_enforcer.py with fake outputs; no speaker, device or network."""
import ast
import asyncio
import hmac
import importlib
import importlib.util
import os
import sys
import tempfile
import threading
import time
import unittest
from pathlib import Path
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1]
SOURCE = (ROOT / "code_red_alarm/backend/audio_enforcer.py").read_text(encoding="utf-8")
WANTED = {"_StartSignal", "Siren", "request_allowed", "LOOPBACK_HOSTS", "START_CONFIRM_SEC"}


def _load(**names):
    tree = ast.parse(SOURCE)
    keep = []
    for node in tree.body:
        if isinstance(node, (ast.ClassDef, ast.FunctionDef)) and node.name in WANTED:
            keep.append(node)
        elif isinstance(node, ast.Assign) and any(getattr(t, "id", None) in WANTED for t in node.targets):
            keep.append(node)
    code = compile(ast.fix_missing_locations(ast.Module(body=keep, type_ignores=[])), "audio-enforcer-parts", "exec")
    namespace = {"threading": threading, "time": time, "hmac": hmac, "DEFAULT_DURATION": 600,
                 "SD_OK": True, "PYCAW_OK": False, "IS_WINDOWS": False,
                 "load_config": lambda: {"output": "default"}, "_sd_device_for": lambda name: None, "_PCM_CACHE": {}}
    namespace.update(names)
    exec(code, namespace)
    return namespace


class RequestChecks(unittest.TestCase):
    def setUp(self):
        self.allowed = _load()["request_allowed"]

    def test_a_set_token_must_match(self):
        self.assertTrue(self.allowed("secret", {"X-Bridge-Token": "secret", "Origin": "https://evil.example"}))
        self.assertFalse(self.allowed("secret", {"X-Bridge-Token": "wrong", "Host": "127.0.0.1:8091"}))
        self.assertFalse(self.allowed("secret", {"Host": "127.0.0.1:8091"}))

    def test_without_a_token_only_local_programs_get_in(self):
        for host in ("127.0.0.1:8091", "localhost:18091", "[::1]:8091", "127.0.0.1"):
            self.assertTrue(self.allowed("", {"Host": host}), host)

    def test_without_a_token_web_pages_and_rebinding_are_refused(self):
        self.assertFalse(self.allowed("", {"Host": "127.0.0.1:8091", "Origin": "https://evil.example"}))
        self.assertFalse(self.allowed("", {"Host": "127.0.0.1:8091", "Sec-Fetch-Site": "cross-site"}))
        self.assertFalse(self.allowed("", {"Host": "evil.example:8091"}))
        self.assertFalse(self.allowed("", {}))


class SirenStart(unittest.TestCase):
    def make(self, play, **names):
        ns = _load(**names)
        siren = ns["Siren"]()
        siren._play_sd = lambda dev, deadline: play(siren, deadline)
        self.addCleanup(siren.stop)
        return siren

    @staticmethod
    def plays(siren, deadline):
        siren.device_used = "Speakers"
        siren._sound_started()
        while not siren.stop_event.is_set() and time.time() < deadline:
            time.sleep(0.01)

    @staticmethod
    def fails(siren, deadline):
        raise RuntimeError("device gone")

    def test_start_reports_true_once_sound_plays(self):
        siren = self.make(self.plays)
        self.assertTrue(siren.start("a1", 30, False, confirm_sec=2))
        self.assertTrue(siren.playing)
        self.assertEqual(siren.device_used, "Speakers")

    def test_start_reports_false_when_every_output_fails(self):
        siren = self.make(self.fails)
        began = time.time()
        self.assertFalse(siren.start("a1", 30, False, confirm_sec=2))
        self.assertLess(time.time() - began, 1.5, "a failed ring should answer at once, not after the full wait")
        self.assertIn("device gone", siren.last_error)

    def test_start_reports_false_when_the_ring_crashes_before_playing(self):
        def broken_config():
            raise OSError("config unreadable")
        siren = self.make(self.plays, load_config=broken_config)
        self.assertFalse(siren.start("a1", 30, False, confirm_sec=2))
        for _ in range(100):
            if not siren.is_ringing:
                break
            time.sleep(0.01)
        self.assertFalse(siren.is_ringing, "a crashed ring must not block every later alarm")
        self.assertIn("config unreadable", siren.last_error)
        siren._play_sd = lambda dev, deadline: self.plays(siren, deadline)
        self.assertFalse(siren.start("a2", 30, False, confirm_sec=0.5))  # config still broken: still reported

    def test_a_slow_output_still_counts_as_started(self):
        def slow(siren, deadline):
            siren.stop_event.wait(5)
        siren = self.make(slow)
        self.assertTrue(siren.start("a1", 30, False, confirm_sec=0.2))

    def test_a_short_ring_that_played_is_still_reported_as_started(self):
        def short(siren, deadline):
            siren._sound_started()
        siren = self.make(short)
        self.assertTrue(siren.start("a1", 1, False, confirm_sec=2))


class SirenStop(unittest.TestCase):
    def test_a_stop_for_another_alarm_is_ignored(self):
        ns = _load()
        siren = ns["Siren"]()
        siren._play_sd = lambda dev, deadline: SirenStart.plays(siren, deadline)
        self.addCleanup(siren.stop)
        self.assertTrue(siren.start("next-alarm", 30, False, confirm_sec=2))
        self.assertFalse(siren.stop("dismissed-alarm"))
        time.sleep(0.05)
        self.assertTrue(siren.is_ringing)
        self.assertTrue(siren.stop("next-alarm"))
        for _ in range(200):
            if not siren.is_ringing:
                break
            time.sleep(0.01)
        self.assertFalse(siren.is_ringing)

    def test_a_stop_without_an_alarm_id_always_stops(self):
        ns = _load()
        siren = ns["Siren"]()
        siren._play_sd = lambda dev, deadline: SirenStart.plays(siren, deadline)
        self.assertTrue(siren.start("x", 30, False, confirm_sec=2))
        self.assertTrue(siren.stop())


class EngineStopNamesTheAlarm(unittest.TestCase):
    def test_end_ring_sends_the_ending_alarm_id(self):
        (ROOT / "private").mkdir(exist_ok=True)
        fixture = tempfile.TemporaryDirectory(dir=ROOT / "private")
        self.addCleanup(fixture.cleanup)
        env = patch.dict(os.environ, {"ULTRASUITE_DATA": fixture.name,
                                      "HOST_AUDIO_BRIDGE_URL": "http://127.0.0.1:9", "BRIDGE_TOKEN": ""})
        env.start()
        self.addCleanup(env.stop)
        backend = ROOT / "code_red_alarm" / "backend"
        spec = importlib.util.spec_from_file_location("bridge_fix_pkg", backend / "__init__.py",
                                                      submodule_search_locations=[str(backend)])
        package = importlib.util.module_from_spec(spec)
        sys.modules[spec.name] = package
        spec.loader.exec_module(package)
        m = importlib.import_module("bridge_fix_pkg.main")
        posts = []

        class Client:
            def __init__(self, *a, **k):
                pass

            async def __aenter__(self):
                return self

            async def __aexit__(self, *a):
                return False

            async def post(self, url, json=None):
                posts.append((url, json))

        with patch.object(m.httpx, "AsyncClient", Client), patch.object(m, "ring_state", m.ActiveRingingState()):
            m.ring_state.is_ringing = True
            m.ring_state.alarm = {"id": "alarm-7"}
            asyncio.run(m._end_ring())
            self.assertFalse(m.ring_state.is_ringing)
            asyncio.run(m._end_ring())  # nothing ringing: a plain stop, as before
        self.assertEqual(posts, [("http://127.0.0.1:9/stop", {"alarm_id": "alarm-7"}), ("http://127.0.0.1:9/stop", {})])


if __name__ == "__main__":
    unittest.main()
