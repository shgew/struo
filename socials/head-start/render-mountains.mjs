import fs from 'node:fs';
import path from 'node:path';
import http from 'node:http';
import assert from 'node:assert/strict';
import {execFileSync, spawn} from 'node:child_process';
import {once} from 'node:events';
import {createHash} from 'node:crypto';

const root=path.resolve(import.meta.dirname,'../..');
const configPath=process.argv.find(a=>a.startsWith('--config='))?.split('=')[1]||'socials/head-start/helix-recovery-mountains.json';
const config=JSON.parse(fs.readFileSync(path.join(root,configPath)));
const sourceFiles=['mountains.html','mountains-engine.js','mountains-terrain.js','mountains-flight.js','render-mountains.mjs'].map(f=>'socials/head-start/'+f);
const assets=['web/priv/static/fonts/GeistMono-latin.woff2','web/priv/static/fonts/GeistPixel-Line.woff2','web/priv/static/images/struo-mark.webp'];
const tools=config.format==='tools',summaryPath=config.results+(tools?'/summary.json':'/accepted-summary.json'),checksPath=config.results+'/check.json';
const evidence=tools?[summaryPath]:[summaryPath,checksPath,config.warm_controls,config.private_controls];
if(process.argv.includes('--serve')){
 const allowed=new Set([...sourceFiles,configPath,...evidence,...assets]);
 const mime={'.html':'text/html','.js':'text/javascript','.mjs':'text/javascript','.json':'application/json','.woff2':'font/woff2','.webp':'image/webp'};
 http.createServer((req,res)=>{
  const file=new URL(req.url,'http://localhost').pathname.slice(1);
  if(!allowed.has(file)){res.writeHead(404);res.end();return;}
  res.writeHead(200,{'Content-Type':mime[path.extname(file)],'Cache-Control':'no-store'});
  fs.createReadStream(path.join(root,file)).pipe(res);
 }).listen(Number(process.env.PORT||8107),'0.0.0.0');
}else{
 const out=path.resolve(root,config.output||'.amp/in/artifacts/helix-cache-mountains');
 fs.mkdirSync(out,{recursive:true});
 const part=process.argv.find(a=>a.startsWith('--part='))?.split('=')[1]||'0/1';
 const [index,total]=part.split('/').map(Number);
 assert(Number.isInteger(index)&&Number.isInteger(total)&&index>=0&&index<total);
 const session='mountain-'+index;
 const endpoint=execFileSync('agent-browser',['--session',session,'get','cdp-url'],{encoding:'utf8'}).trim().replace(/^"|"$/g,'');
 const pages=await (await fetch(`http://${new URL(endpoint).host}/json/list`)).json();
 const page=pages.find(p=>p.type==='page'&&p.url.includes('/mountains.html'));
 assert(page,'Open '+session+' on mountains.html first');
 const ws=new WebSocket(page.webSocketDebuggerUrl);
 await once(ws,'open');
 let id=0;
 const pending=new Map();
 ws.addEventListener('message',event=>{const m=JSON.parse(event.data);if(m.method==='Inspector.targetCrashed'){for(const p of pending.values())p.reject(Error('Renderer crashed'));return;}const p=pending.get(m.id);if(!p)return;pending.delete(m.id);clearTimeout(p.timer);if(m.error)p.reject(Error(JSON.stringify(m.error)));else p.resolve(m.result);});
 function call(method,params){return new Promise((resolve,reject)=>{const n=++id,timer=setTimeout(()=>{pending.delete(n);reject(Error('CDP timeout: '+method));},90000);pending.set(n,{resolve,reject,timer});ws.send(JSON.stringify({id:n,method,params}));});}
 async function evaluate(expression){const r=await call('Runtime.evaluate',{expression,returnByValue:true,awaitPromise:true});if(r.exceptionDetails)throw Error(JSON.stringify(r.exceptionDetails));return r.result.value;}
 try{
  assert(await evaluate('window.READY'),'Renderer not ready');
  const info=await evaluate('window.RENDER_INFO');
  const summary=JSON.parse(fs.readFileSync(path.join(root,summaryPath)));
  for(const r of info.runs)for(const tool of ['cargo','struo']){
   const cell=tools?summary.cells[tool==='cargo'&&r.cargo_scenario||r.scenario][tool]:summary[config.variant][r.scenario][tool];
   assert.equal(r[tool][0],cell.median);
   assert.equal(cell.n,config.sample_count);
  }
  const checks=await evaluate(`(()=>{const result=[],paint=drawLand;drawLand=()=>{};try{for(const b of BLOCKS)for(const side of ['cargo','struo']){const i=PEAKS.findIndex(p=>p.run===b.i&&p.side===side),pk=PEAKS[i],end=b.go+pk.sec/b.run.speed;drawFlight(end-.00001);const before=climberAt(i).done;drawFlight(end+.00001);const after=climberAt(i).done;if(!(before<1&&after===1))throw Error('Finish boundary '+side+' '+b.i);result.push({scenario:b.run.scenario,side,seconds:pk.sec,videoFinish:end,before,after});}return result;}finally{drawLand=paint;}})()`);
  if(index===0){
   fs.writeFileSync(path.join(out,'render-info.json'),JSON.stringify({...info,config,sourceHashes:Object.fromEntries([...sourceFiles,configPath,...evidence,...assets].map(f=>[f,createHash('sha256').update(fs.readFileSync(path.join(root,f))).digest('hex')]))},null,2)+'\n');
   fs.writeFileSync(path.join(out,'clock-checks.json'),JSON.stringify(checks,null,2)+'\n');
  }
  const states=[['opening',1.2],...info.blocks.flatMap((b,i)=>[[`race-${i}-mid`,b.go+.5*Math.max(info.runs[i].cargo[0],info.runs[i].struo[0])/b.speed],[`race-${i}-finish`,b.end-.7]]),['aerial',info.climbed+.7],['conditions',info.controls+2],['end-card',info.seconds-1]];
  const selected=new Map(states.map(([name,t])=>[Math.round(t*info.fps),name]));
  const save=(n,data)=>{if(selected.has(n))fs.writeFileSync(path.join(out,selected.get(n)+'.jpg'),data);};
  if(process.argv.includes('--stills')){
   for(const[n,name]of selected){const url=await evaluate(`(TILES.clear(),window.renderFrame(${n}))`);save(n,Buffer.from(url.split(',')[1],'base64'));console.log('still',n,name);}
  }else{
   const range=process.argv.find(a=>a.startsWith('--range='))?.split('=')[1];
   const [from,to]=range?range.split(':').map(Number):[Math.floor(info.frames*index/total),Math.floor(info.frames*(index+1)/total)];
   assert(Number.isInteger(from)&&Number.isInteger(to)&&from>=0&&from<to&&to<=info.frames);
   const name=range?`range-${from}-${to}`:`part-${index}`;
   const log=fs.openSync(path.join(out,`ffmpeg-${name}.log`),'w');
   const encoder=spawn('ffmpeg',['-hide_banner','-loglevel','error','-y','-f','image2pipe','-framerate',String(info.fps),'-i','pipe:0','-an','-c:v','libx264','-threads','2','-preset','veryfast','-crf','22','-pix_fmt','yuv420p','-movflags','+faststart',path.join(out,`${name}.mp4`)],{stdio:['pipe','ignore',log]});
   const finished=once(encoder,'close'),began=Date.now();
   try{
    for(let n=from;n<to;n++){
     const url=await evaluate(`${n%60===0?'TILES.clear();':''}window.renderFrame(${n})`),data=Buffer.from(url.split(',')[1],'base64');
     save(n,data);
     if(!encoder.stdin.write(data))await once(encoder.stdin,'drain');
     if(n%30===0)console.log(`${n}/${to} · ${((Date.now()-began)/1000).toFixed(1)}s`);
    }
    encoder.stdin.end();const[code]=await finished;assert.equal(code,0,'ffmpeg failed');
    fs.writeFileSync(path.join(out,`${name}.json`),JSON.stringify({from,to,frames:to-from,checks},null,2)+'\n');
   }catch(error){encoder.stdin.destroy();encoder.kill('SIGTERM');throw error;}finally{fs.closeSync(log);}
  }
 }finally{ws.close();}
}
