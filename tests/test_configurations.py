import os
import unittest
import tempfile
from pathlib import Path
from unittest.mock import patch
from fastapi import FastAPI
from fastapi.testclient import TestClient
from pc_sentinel.backend import configurations as conf


def client():
    app = FastAPI()
    conf.register(app)
    return TestClient(app)


class Profiles(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.path = Path(directory.name)
        env = patch.dict(os.environ, {'ULTRASUITE_CONF': str(self.path/'Public')})
        env.start()
        self.addCleanup(env.stop)
        self.data = {'schema':1, 'local':{'sentinel.fanNames':'{"fan":"Rear"}', 'fan.monitor.refs':'[["fan",1700]]'}, 'prefs':{'pages':{'network':True}}, 'lights':[]}
        self.base = '/api/configurations'

    def test_names_survive_new_app_and_are_separate_by_edition(self):
        self.assertEqual(client().post(self.base,json={'name':'Quiet','data':self.data}).status_code,200)
        self.assertEqual(client().post(self.base,json={'name':' quiet ','data':self.data}).status_code,409)
        self.assertEqual(client().get(self.base+'/1').json()['data'],self.data)
        self.assertEqual(client().post(self.base+'/1/rename',json={'name':'Night'}).status_code,200)
        with patch.dict(os.environ, {'ULTRASUITE_CONF':str(self.path/'Dev')}):
            self.assertEqual(client().get(self.base).json(),[])
        self.assertEqual(client().get(self.base).json()[0]['name'],'Night')

    def test_reject_unrelated_keys_and_unsupported_formats(self):
        for changes in ({'schema':2},{'local':{'token':'true'}},{'prefs':{'router_vpn':True}}):
            r=client().post(self.base,json={'name':'Bad','data':{**self.data,**changes}})
            self.assertEqual(r.status_code,422)
        self.assertEqual(client().get(self.base).json(),[])
