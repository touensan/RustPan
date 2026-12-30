import importlib.util,pathlib,unittest,io,wave,sys,time,urllib.request,urllib.error,threading
spec=importlib.util.spec_from_file_location('private_asr',pathlib.Path(__file__).with_name('server.py'));s=importlib.util.module_from_spec(spec);spec.loader.exec_module(s)
def wave_bytes():
    out=io.BytesIO()
    with wave.open(out,'wb')as w:w.setnchannels(1);w.setsampwidth(2);w.setframerate(16000);w.writeframes(b'\0\0'*160)
    return out.getvalue()
class Checks(unittest.TestCase):
    def test_pcm_and_child_boundaries(self):
        self.assertEqual(s.pcm_frames(wave_bytes()),160)
        for b in [b'not a wave',wave_bytes()[:-2],b'x'*(s.MAX_BYTES+1)]:
            with self.assertRaises(Exception):s.pcm_frames(b)
        with self.assertRaises(ValueError):s.run_bounded([sys.executable,'-c','print("x"*10000)'],cap=100)
        with self.assertRaises(TimeoutError):s.run_bounded([sys.executable,'-c','import time;time.sleep(5)'],timeout=.1)
    def test_auth_limits_and_single_request(self):
        entered=threading.Event();release=threading.Event()
        def engine(body):entered.set();release.wait(3);return {'version':1}
        server=s.make_server(engine,'x'*48,0);threading.Thread(target=server.serve_forever,daemon=True).start();base='http://127.0.0.1:'+str(server.server_port)
        def post(data,auth=True,declared=None):
            request=urllib.request.Request(base+'/v1/transcribe',data=data,headers={'Content-Type':'audio/wav',**({'Authorization':'Bearer '+'x'*48}if auth else{}),**({'Content-Length':str(declared)}if declared else{})})
            try:return urllib.request.urlopen(request,timeout=5).status
            except urllib.error.HTTPError as e:return e.code
        try:
            self.assertEqual(post(wave_bytes(),False),401);self.assertEqual(post(b'x',declared=s.MAX_BYTES+1),413)
            first=[];t=threading.Thread(target=lambda:first.append(post(wave_bytes())));t.start();self.assertTrue(entered.wait(1));self.assertEqual(post(wave_bytes()),429);release.set();t.join();self.assertEqual(first,[200])
        finally:release.set();server.shutdown();server.server_close()
if __name__=='__main__':unittest.main()
