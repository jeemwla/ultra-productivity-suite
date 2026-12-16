"""No real HID handles or devices are used in these tests."""
import unittest
from unittest.mock import patch

from pc_sentinel.backend import skyloong as sk


PATH = r'\\?\HID#VID_3151&PID_5029&MI_02#test&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}'


class SkyloongTests(unittest.TestCase):
    def setUp(self):
        self.paths = self.enterContext(patch.object(sk, '_interfaces', return_value=[PATH]))
        self.open = self.enterContext(patch.object(sk, '_open'))
        self.hid = self.enterContext(patch.object(sk.ct, 'WinDLL', create=True)).return_value
        self.hid.HidD_GetProductString.side_effect = self.product
        self.hid.HidP_GetCaps.side_effect = self.caps
        self.send = self.hid.HidD_SetFeature
        self.send.return_value = 1
        self.name = 'R68HE'
        self.descriptor = [2, 65535, 0, 0, 65]
        self.identity = next(sk._paths())[0]

    def product(self, handle, buf, size):
        buf.value = self.name
        return 1

    def caps(self, descriptor, buf):
        buf[:5] = self.descriptor
        return 0x110000

    def test_read_only_exact_interface(self):
        self.paths.return_value += [PATH.replace(a, b) for a, b in (
            ('3151', '3152'), ('5029', '50290'), ('MI_02', 'MI_01'),
            ('MI_02', 'MI_02&COL01'), ('MI_02', 'MI_00'))]
        self.assertEqual(sk.devices(), [dict(
            id=self.identity, type=5, name='Skyloong GK68HE Pro', mode='Direct', controllable=True,
            zones=[dict(id=0, name='Keyboard', count=67, min=67, max=67, color=None)])])
        self.open.assert_called_once_with(PATH)
        self.send.assert_not_called()
        self.hid.HidD_GetFeature.assert_not_called()

    def test_one_direct_report_only(self):
        for zone, count, color, prefix in [
            (0, 67, '#1234aB', '00 0e 12 34 ab 00 00 00 00'),
            (-1, None, '#FFFFFF', '00 0e ff ff ff 00 00 00 f4'),
            (0, None, '#000000', '00 0e 00 00 00 00 00 00 f1'),
        ]:
            self.send.reset_mock()
            sk.apply(self.identity, zone, color, count)
            self.open.assert_called_with(PATH, write=True)
            self.send.assert_called_once()
            _, buf, size = self.send.call_args.args
            self.assertEqual(size, 65)
            self.assertEqual(buf.raw, bytes.fromhex(prefix) + bytes(56))

    def test_descriptor_mismatch(self):
        for index in range(5):
            self.descriptor[index] += 1
            row, = sk.devices()
            self.assertFalse(row['controllable'])
            self.assertTrue(row['reason'])
            with self.assertRaises(sk.LightingError):
                sk.apply(self.identity, 0, '#112233')
            self.descriptor[index] -= 1
        self.name = 'Other'
        with self.assertRaises(sk.LightingError):
            sk.apply(self.identity, 0, '#112233')
        self.send.assert_not_called()

    def test_invalid_request_never_opens(self):
        for args in [(1, '#112233'), (False, '#112233'), (0, '#112233', 68),
                     (0, '#112233', 67.0), (0, '#123'), (0, '#112233\n'),
                     (0, None), (0, '112233'), (0, '#xxxxxx')]:
            with self.assertRaises(sk.LightingError):
                sk.apply(self.identity, *args)
        for paths in [[], [PATH, PATH], [PATH.replace('test', 'other')]]:
            self.paths.return_value = paths
            with self.assertRaises(sk.LightingError):
                sk.apply(self.identity, 0, '#ff0000')
        self.open.assert_not_called()
        self.send.assert_not_called()

    def test_inaccessible_device(self):
        self.open.side_effect = PermissionError()
        self.assertFalse(sk.devices()[0]['controllable'])
        with self.assertRaises(sk.LightingError):
            sk.apply(self.identity, 0, '#112233')
        self.send.assert_not_called()

    def test_transfer_error_no_fallback(self):
        self.send.side_effect = OSError()
        with self.assertRaises(sk.LightingError):
            sk.apply(self.identity, 0, '#112233')
        self.send.assert_called_once()
        self.open.return_value.__exit__.assert_called_once()
