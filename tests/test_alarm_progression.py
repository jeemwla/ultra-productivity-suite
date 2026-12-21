"""Check the speaker waveform with no audio libraries, mixer or real clock."""
import ast
from contextlib import nullcontext
import math
import os
from pathlib import Path
import struct
from types import SimpleNamespace
import unittest
from unittest.mock import Mock


source = Path(__file__).resolve().parents[1] / 'code_red_alarm/backend/audio_enforcer.py'
tree = ast.parse(source.read_text(encoding='utf8'))
tree.body = [n for n in tree.body if isinstance(n, ast.FunctionDef) and n.name in {'ring_level', 'tone_pcm'}]
ns = {'math': math, 'struct': struct}
exec(compile(tree, str(source), 'exec'), ns)
level, tone = ns['ring_level'], ns['tone_pcm']


class GradualRing(unittest.TestCase):
    def test_real_playback_loops_with_a_virtual_clock_and_no_devices(self):
        source_tree = ast.parse(source.read_text(encoding='utf8'))
        siren = next(n for n in source_tree.body if isinstance(n, ast.ClassDef) and n.name == 'Siren')
        for method in ('_play_sd', '_play_fallback'):
            clock = [0.0]
            levels = []
            def advance(seconds):
                clock[0] = round(clock[0] + seconds, 3)
            def fake_pcm(sr, current):
                levels.append(current)
                return bytes(sr * 4)
            stream = SimpleNamespace(write=lambda part: advance(.1))
            device = SimpleNamespace(query_devices=lambda **kwargs: {'name': 'fake', 'default_samplerate': 8000},
                                     RawOutputStream=lambda **kwargs: nullcontext(stream))
            fallback = SimpleNamespace(PlaySound=Mock(), SND_FILENAME=1, SND_ASYNC=2, SND_LOOP=4, SND_NODEFAULT=8)
            fake = SimpleNamespace(started_at=0, duration=60, preview=False, playing=False,
                                   stop_event=SimpleNamespace(is_set=lambda: False, wait=advance),
                                   _sound_started=Mock())
            sandbox = dict(os=os, time=SimpleNamespace(time=lambda: clock[0]), sd=device, winsound=fallback,
                           ring_level=level, tone_pcm=fake_pcm)
            fn = next(n for n in siren.body if isinstance(n, ast.FunctionDef) and n.name == method)
            exec(compile(ast.Module([fn], type_ignores=[]), 'offline-playback', 'exec'), sandbox)
            if method == '_play_sd':
                sandbox[method](fake, None, 60)
            else:
                sandbox[method](fake, 60)
                fallback.PlaySound.assert_called_with(None, 0)
            self.assertEqual(levels, list(range(1, 11)))
            self.assertEqual(clock[0], 60)

    def test_every_transition_and_hold(self):
        for seconds in (10, 30, 60, 120, 300, 600, 900, 1800, 2700, 3600):
            for step in range(1, 10):
                at = seconds * step / 15
                self.assertEqual(level(at - .001, seconds), step)
                self.assertEqual(level(at, seconds), step + 1)
            self.assertEqual(level(seconds * .6, seconds), 10)
            self.assertEqual(level(seconds, seconds), 10)
        self.assertEqual([level(t, 60) for t in [0, 12, 16, 20, 36, 59]], [1, 4, 5, 6, 10, 10])

    def test_sound_checks_stay_gentle(self):
        self.assertEqual(level(2.9, 3), 1)
        self.assertEqual(level(29, 30, preview=True), 1)

    def test_stereo_samples_never_clip_and_get_louder(self):
        peaks = []
        for step in range(1, 11):
            pcm = tone(12000, step)
            self.assertEqual(len(pcm), 48000)
            samples = list(struct.iter_unpack('<hh', pcm))
            self.assertTrue(all(a == b for a, b in samples))
            peaks.append(max(abs(a) for a, b in samples))
            self.assertLessEqual(peaks[-1], step * 3000)
            self.assertEqual(samples[0][0], 0)
            self.assertEqual(samples[6000][0], 0)
        self.assertTrue(all(a < b for a, b in zip(peaks, peaks[1:])), peaks)
