import unittest
from unittest.mock import patch, AsyncMock
from fastapi import FastAPI
from fastapi.testclient import TestClient
from pc_sentinel.backend import sensor_helper as helper


class Calibration(unittest.TestCase):
    def test_only_valid_hardware_results_can_be_saved(self):
        self.assertEqual(helper.fan_result((5 << 16) | 1760), {'id': '/lpc/it8696e/0/fan/4', 'rpm': 1760})
        for code in (0,1,2,3,4,5,6,-1,1 << 16,17 << 16 | 1800,2 << 16 | 65000):
            self.assertNotIn('rpm',helper.fan_result(code))

    def test_fails_closed_before_launch(self):
        app=FastAPI()
        helper.register(app)
        client=TestClient(app)
        with patch.object(helper,'run_fan_test') as launch:
            for headers in ({},{'Origin':'https://example.com','X-Sentinel-Action':'fan-test'}):
                self.assertEqual(client.post('/api/cooling/calibrate',headers=headers).status_code,403)
            launch.assert_not_called()
