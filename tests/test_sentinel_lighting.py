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
            self.assertEqual(rgb.board_devices(),[])
            with self.assertRaises(rgb.LightingError):rgb.apply('x',0,'#000000')
            hid.assert_not_called()

    def test_stale_or_busy_controller_never_written(self):
        with patch.object(rgb,'board_matches',return_value=True),patch.object(rgb,'Hid') as hid,patch.object(rgb,'find_controller',return_value='path'),patch.object(rgb,'state',return_value={}):
            with self.assertRaises(rgb.LightingError):rgb.apply('other',0,'#abcdef')
            hid.return_value.open.side_effect=PermissionError()
            with self.assertRaises(PermissionError):rgb.apply(rgb.describe('path')['id'],0,'#abcdef')
            hid.return_value.write.assert_not_called()

    def test_board_rgb_output_never_targets_fan_commands(self):
        frame, commit = rgb.rgb_header_packets('#123456')
        self.assertEqual((len(frame), len(commit)), (64, 64))
        self.assertEqual(frame[:3], bytes.fromhex('cc2410'))
        self.assertEqual(frame[14:17], bytes.fromhex('563412'))
        self.assertEqual(commit[:3], bytes.fromhex('cc2810'))

    def test_two_equal_memory_modules_do_not_collapse_into_one(self):
        table = bytearray(8)
        for slot in (1, 3):
            row = bytearray(27)
            row[:4] = bytes([17, 27, slot, 0])
            row[12:14] = bytes([0,64])
            row[23], row[26] = 1, 2
            table.extend(row + b'CORSAIR\0CMH32GX5M2E6000C36\0\0')
        devices=rgb.memory_info(table)
        self.assertEqual(len(devices),2)
        self.assertNotEqual(devices[0]['id'],devices[1]['id'])
        self.assertFalse(any(d['controllable'] for d in devices))
        with patch.object(rgb, 'Hid') as hid, self.assertRaises(rgb.LightingError):
            rgb.apply(devices[0]['id'],0,'#123456')
        hid.assert_not_called()

    def test_inventory_shows_only_precisely_known_rgb_memory_models(self):
        table = bytearray(8)
        modules = [(1, 'Kingston', 'EXAMPLE', 8192), (2, 'G.Skill', 'EXAMPLE', 0x7fff),
                   (3, 'CORSAIR', 'CMK32GX5M2B6000C36', 8192),
                   (4, 'CORSAIR', 'CMH32GX5M2E6000C36', 8192),
                   (5, 'CORSAIR', 'CMT32GX5M2X7200C34', 8192),
                   (6, 'unknown', 'EXAMPLE', 0xffff)]
        for handle, manufacturer, part, size in modules:
            row = bytearray(32)
            struct.pack_into('<BBH', row, 0, 17, len(row), handle)
            struct.pack_into('<H', row, 12, size)
            struct.pack_into('<I', row, 28, 65536)
            row[23], row[26] = 1, 2
            table.extend(row + manufacturer.encode() + b'\0' + part.encode() + b'\0\0')
        rows = rgb.memory_info(table)
        self.assertEqual([d['name'] for d in rows], [
            'Corsair Vengeance RGB · 8 GB', 'Corsair Dominator Platinum RGB · 8 GB'])
        self.assertEqual([d['model'] for d in rows], [modules[3][2], modules[4][2]])
        self.assertTrue(all(not d['controllable'] and not d['zones'][0]['count'] for d in rows))
        self.assertEqual(rgb.memory_info(table[:24]), [])

    def test_busy_board_does_not_hide_keyboard(self):
        with patch.object(rgb, 'board_devices', side_effect=PermissionError()), patch.object(rgb, 'memory_devices', return_value=[]), patch('pc_sentinel.backend.skyloong.devices',return_value=[{'id':'test'}]):
            self.assertEqual(rgb.list_devices(),[{'id':'test'}])

    def test_api_hides_internal_errors(self):
        from pc_sentinel.backend import main
        payload=main.LightingPayload(device='native:test',zone=0,color='#123456')
        for failure in (OSError,rgb.LightingError,RuntimeError):
            with self.subTest(failure=failure), patch.object(rgb,'list_devices',side_effect=failure('private detail')), patch.object(rgb,'apply',side_effect=failure('private detail')):
                read=asyncio.run(main.get_lighting());write=asyncio.run(main.set_lighting(payload))
                self.assertEqual(read['devices'],[]);self.assertFalse(write['ok'])
                self.assertNotIn('private detail',str((read,write)))

    def test_other_lighting_tools_named_by_image_only(self):
        self.assertEqual(rgb.other_tools(['SignalRgb.exe','signal.exe','SignalRgbService.exe',None,'OpenRGB.EXE']),
                         ['OpenRGB','SignalRGB'])
        self.assertEqual(rgb.other_tools(['chrome.exe']),[])
        self.assertEqual(rgb.busy_message('fallback',[]),'fallback')
        self.assertEqual(rgb.busy_message('fallback',['SignalRGB']),
                         'SignalRGB is controlling your lights. Close it, then select Refresh.')
        self.assertIn('OpenRGB and SignalRGB are controlling',rgb.busy_message('fallback',['OpenRGB','SignalRGB']))
        with patch('psutil.process_iter',side_effect=RuntimeError('denied')):
            self.assertEqual(rgb.other_tools(),[])

    def test_preview_never_offers_or_writes_physical_lights(self):
        from pc_sentinel.backend import main
        payload = main.LightingPayload(device='native:test', zone=-1, color='#ffffff')
        with patch.dict(main.os.environ, SENTINEL_PREVIEW='1'), patch.object(rgb, 'list_devices') as scan, \
             patch.object(rgb, 'apply') as write:
            self.assertTrue(asyncio.run(main.get_lighting())['preview'])
            self.assertFalse(asyncio.run(main.set_lighting(payload))['ok'])
            scan.assert_not_called()
            write.assert_not_called()

    def test_api_names_tool_holding_controller(self):
        from pc_sentinel.backend import main
        payload=main.LightingPayload(device='native:test',zone=0,color='#123456')
        frame=main.FanFrame(device='native:'+'a'*24,zone=0,pixels='123456')
        with patch.object(rgb,'other_tools',return_value=['SignalRGB']), patch.object(rgb,'list_devices',return_value=[]), \
             patch.object(rgb,'apply',side_effect=OSError(32,'sharing violation')), patch.object(rgb,'apply_frame',side_effect=OSError(32,'x')):
            read=asyncio.run(main.get_lighting());write=asyncio.run(main.set_lighting(payload));fan=asyncio.run(main.set_fan_frame(frame))
        self.assertEqual(read['other_tools'],['SignalRGB'])
        for result in (write,fan):
            self.assertFalse(result['ok']);self.assertTrue(result['error'].startswith('SignalRGB is controlling'))
        with patch.object(rgb,'other_tools',return_value=[]), patch.object(rgb,'apply',side_effect=OSError()):
            self.assertIn('busy or unavailable',asyncio.run(main.set_lighting(payload))['error'])
