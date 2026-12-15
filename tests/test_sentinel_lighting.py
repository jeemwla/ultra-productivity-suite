"""No actual controller access in these tests."""
import asyncio
import struct
import unittest
from unittest.mock import patch,MagicMock

from pc_sentinel.backend import lighting as rgb


class TestLighting(unittest.TestCase):
    def test_protocol_size_bounds_order_and_offset(self):
        frames=list(rgb.packets(0,48,'#123456',(1,0,2)))
        self.assertEqual([len(f) for f in frames],[64]*3)
        self.assertEqual([struct.unpack_from('<BBHB',f) for f in frames],
                         [(204,88,0,57),(204,88,57,57),(204,88,114,30)])
        self.assertEqual(frames[0][5:8],bytes.fromhex('341256'))
        for bad in (0,257):
            with self.assertRaises(rgb.LightingError):
                list(rgb.packets(1,bad,'#000000',(0,1,2)))

    def test_invalid_calibration_refused(self):
        first=bytearray(64);first[:2]=bytes([204,1]);first[12:27]=b'IT5711-GIGABYTE';first[56:60]=bytes.fromhex('00c01157')
        second=bytearray(64);second[0]=204
        first[44:52]=bytes.fromhex('0200010002000100');second[4:8]=bytes.fromhex('02000100')
        self.assertEqual(rgb.orders(first,second),[(1,0,2)]*3)
        second[4]=1
        with self.assertRaises(rgb.LightingError):rgb.orders(first,second)

    def test_unknown_board_never_opens_hardware(self):
        with patch.object(rgb,'board_matches',return_value=False),patch.object(rgb,'Hid') as hid:
            self.assertEqual(rgb.list_devices(),[])
            with self.assertRaises(rgb.LightingError):rgb.apply('x',0,'#000000')
            hid.assert_not_called()

    def test_stale_or_busy_controller_never_written(self):
        with patch.object(rgb,'board_matches',return_value=True),patch.object(rgb,'Hid') as hid,patch.object(rgb,'find_controller',return_value='path'),patch.object(rgb,'state',return_value={}):
            with self.assertRaises(rgb.LightingError):rgb.apply('other',0,'#abcdef')
            hid.return_value.open.side_effect=PermissionError()
            with self.assertRaises(PermissionError):rgb.apply(rgb.describe('path')['id'],0,'#abcdef')
            hid.return_value.write.assert_not_called()

    def test_api_hides_internal_errors(self):
        from pc_sentinel.backend import main
        payload=main.LightingPayload(device='native:test',zone=0,color='#123456')
        for failure in (OSError,rgb.LightingError,RuntimeError):
            with self.subTest(failure=failure),patch.object(rgb,'board_matches',side_effect=failure('private detail')):
                read=asyncio.run(main.get_lighting());write=asyncio.run(main.set_lighting(payload))
                self.assertEqual(read['devices'],[]);self.assertFalse(write['ok'])
                self.assertNotIn('private detail',str((read,write)))
