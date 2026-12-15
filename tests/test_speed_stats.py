from unittest import IsolatedAsyncioTestCase
from unittest.mock import patch, AsyncMock
from pc_sentinel.backend import speedtest as st


class TestSpeedStats(IsolatedAsyncioTestCase):
    def test_summary(self):
        self.assertEqual(st.latency_stats([10, 16, 12]), {'median_ms': 12, 'jitter_ms': 5, 'p95_ms': 16, 'samples': 3})
        self.assertIsNone(st.latency_stats([])['median_ms'])
        self.assertIsNone(st.latency_stats([42])['jitter_ms'])
        self.assertEqual(st.grade(13, 445, 37), 'F')

    async def test_idle_no_sample(self):
        with patch.object(st, '_tcp_rtt', AsyncMock(return_value=None)):
            self.assertEqual((await st.idle_probe())['samples'], 0)

    async def test_transfer(self):
        async def transfer(counter, stop):
            counter['bytes'] += 1024
            await stop.wait()
        with patch.object(st, '_tcp_rtt', AsyncMock(return_value=25)), patch.object(st, 'TICK', .01):
            _, result = await st._throughput('download', transfer, 2, .03, AsyncMock())
            self.assertEqual(result['bytes'], 2048)
            self.assertEqual(result['streams'], 2)
            self.assertEqual(result['median_ms'], 25)
            with self.assertRaises(RuntimeError):
                await st._throughput('download', transfer, 0, .02, AsyncMock())
