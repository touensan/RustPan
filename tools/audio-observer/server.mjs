import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import {fileURLToPath} from 'node:url';
import {pipeline,env} from '@huggingface/transformers';
const root=path.dirname(fileURLToPath(import.meta.url));
const REVISION='249a1fbf0286b40e7f1ed687a8ae396997bf7dc6';
const MODEL_SHA='807d244b58a30eaa89f0a721fb841619c696857aabe4eac93769bd0b61497f61';
const MAX_BYTES=2*1024*1024;
export function pcmWave(bytes){
 if(bytes.length<44||bytes.toString('ascii',0,4)!=='RIFF'||bytes.toString('ascii',8,12)!=='WAVE')throw Error('invalid_wave');
 let format=null,data=null;
 for(let at=12;at+8<=bytes.length;){const kind=bytes.toString('ascii',at,at+4),size=bytes.readUInt32LE(at+4),end=at+8+size;if(end>bytes.length)throw Error('truncated_wave');if(kind==='fmt ')format=bytes.subarray(at+8,end);if(kind==='data')data=bytes.subarray(at+8,end);at=end+(size%2);}
 if(!format||format.length<16||format.readUInt16LE(0)!==1||format.readUInt16LE(2)!==1||format.readUInt32LE(4)!==16000||format.readUInt16LE(14)!==16||!data||data.length%2||data.length===0||data.length>16000*2*31)throw Error('unsupported_wave');
 const audio=new Float32Array(data.length/2);for(let i=0;i<audio.length;i++)audio[i]=data.readInt16LE(i*2)/32768;return audio;
}
export async function createObserver(){
 env.allowRemoteModels=false;env.localModelPath=path.join(root,'models/');env.useBrowserCache=false;
 const model=path.join(root,'models/ast/onnx/model_quantized.onnx');if(crypto.createHash('sha256').update(fs.readFileSync(model)).digest('hex')!==MODEL_SHA)throw Error('model_checksum_mismatch');
 const classify=await pipeline('audio-classification','ast',{dtype:'q8',device:'cpu',local_files_only:true,session_options:{intraOpNumThreads:2,interOpNumThreads:1}});
 return async bytes=>{
  const audio=pcmWave(bytes),windows=[];
  for(let at=0;at<audio.length;at+=160000){const sample=audio.slice(at,Math.min(audio.length,at+160000));const events=await classify(sample,{top_k:20});let squares=0,peak=0;for(const x of sample){squares+=x*x;peak=Math.max(peak,Math.abs(x));}windows.push({startSeconds:at/16000,durationSeconds:sample.length/16000,rms:Math.sqrt(squares/sample.length),peak,events});}
  return {version:2,model:'ast-audioset-q8',modelRevision:REVISION,modelSha256:MODEL_SHA,sourceSha256:crypto.createHash('sha256').update(bytes).digest('hex'),sampleRate:16000,durationSeconds:audio.length/16000,windows};
 };
}
export function makeServer(observe,token){
 if(!token||token.length<32)throw Error('observer_token_missing');let busy=false;
 const authorised=value=>{const a=Buffer.from(value||''),b=Buffer.from('Bearer '+token);return a.length===b.length&&crypto.timingSafeEqual(a,b)};
 const reply=(res,status,value)=>{res.writeHead(status,{'Content-Type':'application/json','Cache-Control':'no-store'});res.end(JSON.stringify(value))};
 const server=http.createServer(async(req,res)=>{
  if(req.method==='GET'&&req.url==='/health'){reply(res,200,{ready:true,version:2,modelRevision:REVISION});return;}
  if(req.method!=='POST'||req.url!=='/v1/observe'){reply(res,404,{error:'not_found'});return;}
  if(!authorised(req.headers.authorization)){reply(res,401,{error:'unauthorised'});return;}
  if(busy){reply(res,429,{error:'observer_busy'});return;}
  if(req.headers['content-type']!=='audio/wav'||Number(req.headers['content-length'])>MAX_BYTES){reply(res,413,{error:'invalid_audio_payload'});return;}
  busy=true;
  try{let size=0,chunks=[];for await(const chunk of req){size+=chunk.length;if(size>MAX_BYTES){reply(res,413,{error:'audio_limit'});return;}chunks.push(chunk)}const result=await observe(Buffer.concat(chunks));reply(res,200,result);}
  catch{reply(res,422,{error:'audio_observation_failed'});}
  finally{busy=false;}
 });server.requestTimeout=30000;server.headersTimeout=10000;server.maxConnections=4;return server;
}
if(process.argv[1]&&path.resolve(process.argv[1])===fileURLToPath(import.meta.url)){
 const observe=await createObserver(),server=makeServer(observe,process.env.RUSTPAN_AUDIO_OBSERVER_TOKEN);
 server.listen(Number(process.env.RUSTPAN_AUDIO_OBSERVER_PORT||17888),'127.0.0.1',()=>console.log('audio observer ready; offline model verified; loopback only'));
}
