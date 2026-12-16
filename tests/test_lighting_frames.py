"""Live frames, with no real HID, registry, preferences or clock access."""
from contextlib import contextmanager
import struct
import unittest
from unittest.mock import patch

from pc_sentinel.backend import lighting as rgb


class TestFrames(unittest.TestCase):
    def setUp(self):
        def replace(name, **kwargs):
            p = patch.object(rgb, name, **kwargs)
            self.addCleanup(p.stop)
            return p.start()

        replace('_next_frame', new=0.)
        replace('_frame_cache', new=None)
        self.clock = replace('time').monotonic
        self.clock.return_value = 10.
        self.board = replace('board_matches', return_value=True)
        self.scan = replace('interfaces', return_value=['path'])
        self.saved = {}
        replace('state', return_value=self.saved)
        replace('save_state', side_effect=AssertionError('persistent write'))
        self.device = rgb.describe('path')['id']
        self.driver = replace('Hid').return_value
        self.driver.open.side_effect = self.open
        self.driver.caps.return_value = (204, 0xff89, 64)
        self.handles = []
        self.first = bytearray(64)
        self.first[:2] = b'\xcc\x01'
        self.first[12:27] = b'IT5711-GIGABYTE'
        self.first[44:52] = bytes.fromhex('02010000 02000100')
        self.first[56:60] = bytes.fromhex('00c01157')
        self.second = bytearray(64)
        self.second[0] = 204
        self.second[4:8] = bytes.fromhex('01000200')
        self.driver.query.side_effect = lambda h, code: {96:self.first, 97:self.second}[code]

    @contextmanager
    def open(self, path, write=False):
        self.assertTrue(rgb.LOCK.locked())
        handle = object()
        if write:
            self.handles.append(handle)
        yield handle

    def send(self, zone=0, pixels='123abc'*48):
        rgb.apply_frame(self.device, zone, pixels)

    def reports(self):
        return [c.args[1] for c in self.driver.write.call_args_list]

    def test_mirror_prefix_channel_order_and_padding(self):
        self.saved.update({'0':{'count':20}, '1':{'count':2}, '2':{'count':1}})
        self.send(-1, '123aBCabcdef' + '000000'*17 + 'aabbcc')
        mode, *reports = self.reports()
        self.assertEqual(mode, bytes.fromhex('cc320b') + bytes(61))
        self.assertEqual([struct.unpack_from('<BBHB', r) for r in reports],
                         [(204,88,0,57),(204,88,57,3),(204,89,0,6),(204,98,0,3)])
        for r, payload in zip(reports, ['123abcabcdef','aabbcc','3a12bccdabef','3abc12']):
            self.assertEqual(r[5:], bytes.fromhex(payload).ljust(59, b'\0'))

    def test_linked_headers_sample_the_whole_ring_in_one_transaction(self):
        self.saved.update({'0': {'count': 4}, '1': {'count': 2}, '2': {'count': 3}})
        rgb.apply_frame(self.device, -1, '000000303030606060909090', sync_rings=True)
        _, full, half, thirds = self.reports()
        self.assertEqual(len(self.handles), 1)
        self.assertEqual(full[5:17], bytes.fromhex('000000303030606060909090'))
        self.assertEqual(half[5:11], bytes.fromhex('000000606060'))
        self.assertEqual(thirds[5:14], bytes.fromhex('000000404040808080'))

    def test_ring_resampling_wraps_without_dimming(self):
        self.assertEqual(rgb._ring_pixels(bytes.fromhex('000000ffffff'), 4),
                         bytes.fromhex('000000808080ffffff808080'))
        for count in (1, 2, 17, 256):
            self.assertEqual(rgb._ring_pixels(b'abc' * 256, count), b'abc' * count)

    def test_max_single_and_default_count(self):
        self.saved['1'] = {'count':256}
        self.send(1, '123abc'*256)
        blocks = self.reports()[1:]
        self.assertEqual(len(blocks), 14)
        self.assertEqual(struct.unpack_from('<BBHB', blocks[-1]), (204,89,741,27))
        self.assertEqual(b''.join(b[5:5+b[4]] for b in blocks), bytes.fromhex('3a12bc')*256)
        self.clock.return_value += .2
        self.send()
        self.assertEqual(self.reports()[-1][4], 30)

    def test_bad_inputs_before_discovery(self):
        for z in (True, 0., -2, 3, '0'):
            with self.assertRaises(rgb.LightingError):
                self.send(z)
        for data in (None, 1, '', '12345', '000000'*257, '00  00', '#12345', '１２３４５６'):
            with self.assertRaises(rgb.LightingError):
                self.send(0, data)
        self.board.return_value = False
        with self.assertRaises(rgb.LightingError):
            self.send()
        self.scan.assert_not_called()

    def test_size_identity_and_ambiguity_before_write_open(self):
        self.saved['2'] = {'count':49}
        for zone in (-1, 2):
            with self.assertRaises(rgb.LightingError):
                self.send(zone)
            self.clock.return_value += .2
        for device in ('native:'+'0'*24, self.device+':led_c', 'skyloong:x', 'dimm:x'):
            with self.assertRaises(rgb.LightingError):
                rgb.apply_frame(device, 0, '000000'*48)
            self.clock.return_value += .2
        self.scan.return_value.append('other')
        with self.assertRaises(rgb.LightingError):
            self.send()
        self.assertFalse(self.handles)

    def test_global_limit_fresh_handles_and_fixed_expiry(self):
        self.send()
        self.clock.return_value += .099
        with self.assertRaises(rgb.LightingError):
            self.send(1)
        self.assertEqual(len(self.handles), 1)
        self.clock.return_value = 10.1
        self.send(1)
        self.scan.assert_called_once()
        self.clock.return_value = 11.
        self.send(2)
        self.assertEqual(self.scan.call_count, 2)
        a,b,c = self.handles
        self.assertEqual([call.args for call in self.driver.query.call_args_list],
                         [(a,96),(a,97),(b,96),(c,96),(c,97)])
        self.assertEqual([call.args[0] for call in self.driver.write.call_args_list],
                         [a]*4 + [b]*3 + [c]*4)

    def test_changed_identity_caps_or_calibration_fails_closed(self):
        self.send()
        self.driver.write.reset_mock()
        self.clock.return_value += .2
        self.first[12] = 0
        with self.assertRaises(rgb.LightingError):
            self.send()
        self.first[12] = ord('I')
        self.second[4] = 0
        self.clock.return_value += .2
        with self.assertRaises(rgb.LightingError):
            self.send()
        self.assertEqual(self.scan.call_count, 2)
        self.driver.caps.side_effect = [(204,0xff89,64), (0,0,0)]
        self.clock.return_value += .2
        with self.assertRaises(rgb.LightingError):
            self.send()
        self.driver.write.assert_not_called()

    def test_write_failure_drops_cache_no_retry(self):
        self.send()
        self.clock.return_value += .2
        self.driver.write.reset_mock()
        self.driver.write.side_effect = OSError()
        with self.assertRaises(OSError):
            self.send()
        self.driver.write.assert_called_once()
        self.assertIsNone(rgb._frame_cache)
