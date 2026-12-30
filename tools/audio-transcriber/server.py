"""Private bounded Whisper fallback; no network access or user-controlled paths."""
import hashlib,hmac,http.server,io,json,os,pathlib,selectors,subprocess,tempfile,threading,time,wave
MODEL_SHA='1be3a9b2063867b937e64e2ec7483364a79917e157fa98c5d94b5c1fffea987b'
BIN_SHA='d88d69f26a5673144c12ef111da85a29072d1070c0d2fb5aeed421809ac10ef4'
MAX_BYTES=2*1024*1024
def pcm_frames(body):
    if len(body)>MAX_BYTES:raise ValueError('audio_limit')
    with wave.open(io.BytesIO(body),'rb')as w:
        n=w.getnframes()
        if w.getnchannels()!=1 or w.getsampwidth()!=2 or w.getframerate()!=16000 or w.getcomptype()!='NONE' or not 0<n<=31*16000:raise ValueError('invalid_pcm')
        if len(w.readframes(n+1))!=n*2:raise ValueError('truncated_pcm')
    return n
def run_bounded(args,timeout=120,cap=65536):
    child=subprocess.Popen(args,stdin=subprocess.DEVNULL,stdout=subprocess.PIPE,stderr=subprocess.PIPE,start_new_session=True)
    output=bytearray();errors=bytearray();selector=selectors.DefaultSelector();deadline=time.monotonic()+timeout
    try:
        for pipe in [child.stdout,child.stderr]:os.set_blocking(pipe.fileno(),False);selector.register(pipe,selectors.EVENT_READ)
        while selector.get_map():
            left=deadline-time.monotonic()
            if left<=0:raise TimeoutError('asr_timeout')
            for key,_ in selector.select(min(.2,left)):
                data=os.read(key.fd,8192)
                if not data:selector.unregister(key.fileobj);continue
                target=output if key.fileobj is child.stdout else errors
                if len(target)+len(data)>cap:raise ValueError('asr_output_limit')
                target.extend(data)
        if child.wait(timeout=max(.01,deadline-time.monotonic()))!=0:raise ValueError('asr_failed')
        return bytes(output)
    finally:
        selector.close()
        if child.poll()is None:child.kill()
        child.wait();child.stdout.close();child.stderr.close()
def file_sha(path):
    h=hashlib.sha256()
    with path.open('rb')as f:
        for b in iter(lambda:f.read(1048576),b''):h.update(b)
    return h.hexdigest()
def create_engine(root):
    model=root/'ggml-small.bin';binary=root/'whisper-cli'
    if file_sha(model)!=MODEL_SHA or file_sha(binary)!=BIN_SHA:raise ValueError('runtime_checksum_mismatch')
    def engine(body):
        n=pcm_frames(body)
        with tempfile.TemporaryDirectory(prefix='rustpan-asr-')as tmp:
            base=pathlib.Path(tmp);source=base/'audio.wav';source.write_bytes(body);prefix=base/'result'
            run_bounded([str(binary),'-m',str(model),'-f',str(source),'-l','auto','-t','2','-p','1','-ng','-np','-nt','-oj','-of',str(prefix)])
            result=prefix.with_suffix('.json')
            if not result.is_file()or result.stat().st_size>65536:raise ValueError('asr_result_limit')
            data=json.loads(result.read_text());rows=data.get('transcription',[])
            text=''.join(x.get('text','')for x in rows).strip();language=data.get('result',{}).get('language','')
            if len(text)>16000 or not isinstance(language,str)or not language.isascii()or not language.isalpha()or not 2<=len(language)<=5:raise ValueError('asr_result_invalid')
        return {'version':1,'sourceSha256':hashlib.sha256(body).hexdigest(),'modelSha256':MODEL_SHA,'sampleRate':16000,'durationSeconds':n/16000,'language':language,'transcript':text}
    return engine
def make_server(engine,token,port=17889):
    if len(token)<32:raise ValueError('token_missing')
    busy=threading.Lock()
    class Handler(http.server.BaseHTTPRequestHandler):
        def log_message(self,*args):pass
        def reply(self,status,value):
            body=json.dumps(value,ensure_ascii=False).encode();self.send_response(status);self.send_header('Content-Type','application/json');self.send_header('Content-Length',str(len(body)));self.send_header('Cache-Control','no-store');self.end_headers();self.wfile.write(body)
        def do_GET(self):self.reply(200,{'ready':True,'version':1,'modelSha256':MODEL_SHA})if self.path=='/health'else self.reply(404,{'error':'not_found'})
        def do_POST(self):
            if self.path!='/v1/transcribe':self.reply(404,{'error':'not_found'});return
            if not hmac.compare_digest(self.headers.get('Authorization','').encode(),('Bearer '+token).encode()):self.reply(401,{'error':'unauthorised'});return
            try:length=int(self.headers.get('Content-Length','0'))
            except ValueError:length=0
            if self.headers.get('Content-Type')!='audio/wav' or not 0<length<=MAX_BYTES or self.headers.get('Transfer-Encoding'):self.reply(413,{'error':'invalid_payload'});return
            if not busy.acquire(False):self.reply(429,{'error':'asr_busy'});return
            try:
                self.connection.settimeout(10);body=self.rfile.read(length)
                if len(body)!=length:raise ValueError('incomplete_body')
                pcm_frames(body);self.reply(200,engine(body))
            except (BrokenPipeError,ConnectionResetError):pass
            except Exception:self.reply(422,{'error':'asr_incomplete'})
            finally:busy.release()
    server=http.server.ThreadingHTTPServer(('127.0.0.1',port),Handler);server.daemon_threads=True
    return server
if __name__=='__main__':
    os.umask(0o077);root=pathlib.Path(__file__).resolve().parent
    server=make_server(create_engine(root),os.environ.get('RUSTPAN_AUDIO_OBSERVER_TOKEN',''))
    server.serve_forever()
