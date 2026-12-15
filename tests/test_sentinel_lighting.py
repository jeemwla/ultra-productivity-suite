import struct
import unittest
from unittest.mock import patch

from pc_sentinel.backend import lighting as rgb


class TestLighting(unittest.TestCase):
    def setUp(self):
        mock = patch.object(rgb, 'Client')
        self.client = mock.start().return_value
        self.addCleanup(mock.stop)
        self.device = {'id': '0:desk', 'mode': 'Direct', 'zones': [
            {'id': 0, 'min': 0, 'max': 30, 'count': 2}]}
        self.client.device.return_value = self.device, {'direct': b'mode'}

    def test_no_write_for_stale_device_or_bad_size(self):
        for args in [('0:other', 0, None), ('0:desk', 1, None), ('0:desk', 0, 31), ('0:desk', -1, 1)]:
            with self.assertRaises(rgb.LightingError):
                rgb.apply(args[0], args[1], '#abcdef', args[2])
        self.client._send.assert_not_called()

    def test_direct_zone_packet(self):
        rgb.apply('0:desk', 0, '#123456')
        self.client._send.assert_called_once_with(1051, struct.pack('<IiH', 18, 0, 2) + bytes.fromhex('12345600') * 2, 0)

    def test_unconfirmed_resize_stops_before_color(self):
        with self.assertRaises(rgb.LightingError):
            rgb.apply('0:desk', 0, '#ffffff', 4)
        self.client._send.assert_called_once_with(1000, struct.pack('<ii', 0, 4), 0)

    def test_invalid_packet(self):
        with self.assertRaises(rgb.LightingError):
            rgb.parse_device(0, b'bad')
