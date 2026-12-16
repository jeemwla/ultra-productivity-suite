import unittest
from unittest.mock import patch
from pathlib import Path
from tempfile import TemporaryDirectory
from fastapi import FastAPI
from fastapi.testclient import TestClient
from pc_sentinel.backend import preferences as prefs


class ConsumerView(unittest.TestCase):
    def test_dev_and_consumers_ignore_saved_router_settings(self):
        with TemporaryDirectory() as d, patch.object(prefs, 'path', return_value=Path(d)/'settings.json'):
            prefs.save({'router_vpn': True, 'router_ping': True})
            app = FastAPI()
            prefs.register(app)
            client = TestClient(app)
            for edition, owner in [('Dev', '1'), ('Dev', '0'), ('Public', '0'), ('Public', '1')]:
                allowed = edition == 'Public' and owner == '1'
                with self.subTest(edition=edition, owner=owner), patch.dict('os.environ', {'ULTRASUITE_OWNER':owner,'ULTRASUITE_EDITION':edition}):
                    data = client.get('/api/preferences').json()
                    for field in ('owner_tools','router_vpn','router_ping'):
                        self.assertEqual(data[field],allowed)
                    self.assertEqual(client.post('/api/preferences',json={'router_vpn':True}).status_code,200 if allowed else 403)
                    self.assertEqual(client.post('/api/preferences',json={'pages':{'network':True}}).json()['router_ping'],allowed)
                    self.assertTrue(prefs.load()['router_ping'])
