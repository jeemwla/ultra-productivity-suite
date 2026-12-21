"""Standalone service ownership and release selection. No real backends or GitHub calls."""
import asyncio
import hashlib
import os
import socket
import sys
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

from fastapi import FastAPI
from fastapi.testclient import TestClient

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'core'))
import suite_core as core
import devtools


class Services(unittest.TestCase):
    def test_concurrent_first_run_preserves_first_settings(self):
        with tempfile.TemporaryDirectory() as folder, mock.patch.object(core, '_gateway', return_value=''):
            path = Path(folder) / 'settings.env'
            core.create_settings(path)
            original = path.read_bytes()
            core.create_settings(path)
            self.assertIn(b'BRIDGE_TOKEN=', original)
            self.assertEqual(path.read_bytes(), original)
            self.assertEqual(list(path.parent.iterdir()), [path])

    def test_public_choice_only(self):
        public = core.editions.get_profile('Public')
        dev = core.editions.get_profile('Dev')
        self.assertEqual(core.selected_app(public, {}), 'suite')
        for name in ('alarm', 'sentinel', 'suite'):
            env = {'ULTRASUITE_APP': name}
            self.assertEqual(core.selected_app(public, env), name)
            self.assertEqual(core.selected_app(dev, env), 'suite')
        with self.assertRaises(SystemExit):
            core.selected_app(public, {'ULTRASUITE_APP': 'other'})

    def test_only_selected_backend_even_on_owner_machine(self):
        for name in ('sentinel', 'alarm'):
            backend = name + '_backend'
            with self.subTest(name=name), mock.patch.object(core, 'APP', name), \
                    mock.patch.object(core, 'PORTS', {name: 0, 'audio': 0}), \
                    mock.patch.dict(os.environ, ULTRASUITE_OWNER='1'), \
                    mock.patch.object(core, 'load_package') as package, \
                    mock.patch.object(core, 'load_module') as module, \
                    mock.patch.object(core, 'start_local_addons') as addon, \
                    mock.patch.object(core, 'install_stop_signals', return_value=[]), \
                    mock.patch.object(core, 'supervise', return_value=0) as supervise, \
                    mock.patch.dict(sys.modules, {backend + '.main': SimpleNamespace(app=FastAPI())}):
                self.assertEqual(core.run_services(), 0)
                package.assert_called_once()
                self.assertEqual(package.call_args.args[0], backend)
                addon.assert_not_called()
                if name == 'sentinel':
                    module.assert_not_called()
                else:
                    module.assert_called_once()
                    self.assertEqual(module.call_args.args[0], 'ultra_audio_bridge')
                groups = supervise.call_args.args[0]
                self.assertEqual([len(g.servers) for g in groups], [1])
                self.assertEqual(groups[0].servers[0].sock.fileno(), -1)

    def test_even_bound_not_listening_blocks_before_import(self):
        with socket.socket() as other, mock.patch.object(core, 'serve_selected') as serve:
            other.bind(('127.0.0.1', 0))
            for name, busy in [('alarm', 'audio'), ('alarm', 'alarm'), ('sentinel', 'sentinel'),
                               ('suite', 'alarm'), ('suite', 'sentinel'), ('suite', 'audio')]:
                ports = dict.fromkeys(('alarm', 'sentinel', 'audio'), 0)
                ports[busy] = other.getsockname()[1]
                with mock.patch.object(core, 'APP', name), mock.patch.object(core, 'PORTS', ports):
                    self.assertEqual(core.run_services(), 1)
            serve.assert_not_called()

    def test_reserved_socket_runs_uvicorn_and_stays_owned_until_cleanup(self):
        with socket.socket() as sock:
            core.exclusive(sock)
            sock.bind(('127.0.0.1', 0))
            group = core.ServiceLoop('fake', [core.BoundServer(FastAPI(), sock)])
            try:
                self.assertTrue(group.start(5), group.error)
            finally:
                self.assertTrue(group.stop(5))
            with socket.socket() as other, self.assertRaises(OSError):
                other.bind(sock.getsockname())


class Picker(unittest.TestCase):
    def test_only_sentinel_install_can_proceed_without_alarm(self):
        if __package__:
            from .test_update_safety import fake_client_factory
        else:
            from test_update_safety import fake_client_factory
        body = b'fake download'
        asset = {'browser_download_url': 'https://example.invalid/test',
                 'digest': 'sha256:' + hashlib.sha256(body).hexdigest()}
        for name in ('alarm', 'sentinel'):
            events = []
            fake = fake_client_factory({}, None, None, body, events=events)
            app = FastAPI()
            with tempfile.TemporaryDirectory() as folder, mock.patch.dict(os.environ, ULTRASUITE_APP=name), \
                    mock.patch.dict(devtools._upd), mock.patch.object(devtools.httpx, 'AsyncClient', fake), \
                    mock.patch.object(devtools.tempfile, 'gettempdir', return_value=folder), \
                    mock.patch.object(devtools, 'update_release', return_value=('99.0.0', {}, asset)), \
                    mock.patch.object(devtools.subprocess, 'Popen') as launch:
                devtools.add_shared_routes(app, folder)
                with TestClient(app, base_url='http://127.0.0.1') as client:
                    result = client.post('/api/update/install')
                if name == 'sentinel':
                    self.assertEqual(result.status_code, 200)
                    self.assertEqual(events, ['download'])
                    launch.assert_called_once()
                else:
                    self.assertEqual(result.status_code, 409)
                    self.assertEqual(events, ['next', 'ring'])
                    launch.assert_not_called()

    def pick(self, product, names, tag='apps-v2.3.4'):
        assets = [{'name': n} for n in names]
        latest = {'tag_name': 'v2.3.4', 'assets': assets}
        apps = {'tag_name': tag, 'assets': assets}
        client = mock.Mock(get=mock.AsyncMock())
        client.get.side_effect = [mock.Mock(json=lambda: latest), mock.Mock(json=lambda: apps)]
        _, _, result = asyncio.run(devtools.update_release(client, product))
        paths = ['latest'] if product == 'suite' else ['latest', 'tags/apps-v2.3.4']
        self.assertEqual([c.args[0].split('/releases/')[1] for c in client.get.call_args_list], paths)
        return result and result['name']

    def test_mixed_assets_exact_only(self):
        names = {'suite': 'UltraSuite-Setup-2.3.4-x64.exe', 'alarm': 'CodeRedAlarm-Setup-2.3.4-x64.exe',
                 'sentinel': 'PCSentinel-Setup-2.3.4-x64.exe'}
        for app, expected in names.items():
            wrong = [n for n in names.values() if n != expected]
            wrong += [expected.lower(), expected + '.exe', expected.replace('2.3.4', '2.3.5'),
                      'Laptop-' + expected, 'Other.exe']
            self.assertEqual(self.pick(app, wrong + [expected]), expected)
            self.assertIsNone(self.pick(app, wrong))
            self.assertIsNone(self.pick(app, [expected, expected]))

    def test_wrong_release_rejected(self):
        with self.assertRaises(ValueError):
            self.pick('sentinel', ['PCSentinel-Setup-2.3.4-x64.exe'], 'apps-v2.3.5')
