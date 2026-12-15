"""Referral collection against InsightsCase's temporary database and in-process clients."""
from unittest.mock import AsyncMock, patch

from tests.test_insights import InsightsCase


class ReferralTests(InsightsCase):
    def send(self, path="/v1/event", **changes):
        body = dict(type="referral", app="sentinel", reason="friend", version="3.0.1")
        return self.collector.post(path, json={**body, **changes})

    def test_private_period_counts_and_event_isolation(self):
        self.add("install", anon="existing")
        before = self.m.summarize("day")
        for path in ("/v1/event", "/ultrasuite/v1/event"):
            self.assertEqual(self.send(path).status_code, 200)
        self.assertEqual(self.send(app="dock", reason="search").status_code, 200)
        with self.m.db() as c:
            c.execute("UPDATE referrals SET minute=minute-2880 WHERE app='dock'")
        self.assertEqual([r[1] for r in self.rows("PRAGMA table_info(referrals)")],
                         ["minute", "app", "source", "n"])
        self.assertEqual(self.collector.get("/api/stats").status_code, 404)
        with patch.object(self.m, "github_stats", AsyncMock(return_value={})):
            day = self.dash.get("/api/stats?range=day").json()
        sentinel = {"app": "sentinel", "source": "friend", "count": 2}
        self.assertEqual(day["referrals"], [sentinel])
        self.assertEqual(self.m.summarize("week")["referrals"],
                         [{"app": "dock", "source": "search", "count": 1}, sentinel])
        for key in ("counts", "alltime", "net_installs", "active_7d", "recent", "feedback", "versions", "reasons"):
            self.assertEqual(day[key], before[key])
        self.assertEqual(len(self.rows()), 1)

    def test_exact_fields_sources_and_limits(self):
        for changes in (dict(id="private"), dict(message="text"), dict(reason="Friend"),
                        dict(reason="friend\n"), dict(reason=[]), dict(reason="ad"),
                        dict(app="../bad"), dict(app="a" * 33), dict(version="<bad>"),
                        dict(version="0" * 20), dict(version="1..0"), dict(version="1.2.3.4"),
                        dict(version="1.2.\u0663")):
            self.assertEqual(self.send(**changes).status_code, 400, changes)
        self.assertEqual(self.send(app="x" * 4096).status_code, 413)
        self.assertFalse(self.rows("SELECT * FROM referrals"))
        for source in ("friend", "search", "video", "reddit", "social", "github", "other"):
            for app in ("alarm", "suite", "new-app2"):
                self.assertEqual(self.send(app=app, reason=source).status_code, 200)
        for _ in range(9):
            self.assertEqual(self.send().status_code, 200)
        self.assertEqual(self.send("/ultrasuite/v1/event").status_code, 429)
        self.assertEqual(self.rows("SELECT SUM(n) FROM referrals"), [(30,)])
        self.assertFalse(self.rows())
