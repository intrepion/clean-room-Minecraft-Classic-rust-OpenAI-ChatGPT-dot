import assert from 'node:assert/strict';
import {readFile,readdir} from 'node:fs/promises';
import {relative,join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {createServer} from 'node:http';
import {once} from 'node:events';
import {setTimeout as wait} from 'node:timers/promises';
import {gzipSync} from 'node:zlib';
import {launchChromium} from './chromium-launch.mjs';

const encoding=process.argv[2] ?? 'gzip';
assert.ok(['gzip','identity'].includes(encoding),'Use gzip or identity');
const base=process.env.PAGES_BASE ?? '/';
assert.match(base,/^\/(?:[\w.-]+\/)*$/);
const dist=new URL('../dist/',import.meta.url);
const distPath=fileURLToPath(dist);
const types={html:'text/html; charset=utf-8',js:'text/javascript; charset=utf-8',
  wasm:'application/wasm',css:'text/css; charset=utf-8'};
const files=new Map();
for(const path of (await readdir(dist,{recursive:true,withFileTypes:true}))
  .filter(entry=>entry.isFile())
  .map(entry=>relative(distPath,join(entry.parentPath,entry.name)).replaceAll('\\','/'))){
  const extension=path.split('.').at(-1);
  assert.ok(Object.hasOwn(types,extension),`Unexpected startup fixture file type: ${path}`);
  const mime=types[extension];
  const raw=await readFile(join(distPath,path));
  files.set(base+(path==='index.html'?'':path),{mime,raw,body:encoding==='gzip'?gzipSync(raw,{level:6}):raw});
}

const ledger=[];
const server=createServer((req,res)=>{
  const file=files.get(req.url);
  if(req.method!=='GET'||!file){res.writeHead(404).end();return;}
  if(encoding==='gzip'&&!req.headers['accept-encoding']?.split(/,\s*/).includes('gzip')){
    res.writeHead(406).end();return;
  }
  res.once('finish',()=>ledger.push({path:req.url,bodyBytes:file.body.length,decodedBytes:file.raw.length}));
  res.writeHead(200,{
    'Content-Type':file.mime,'Content-Length':file.body.length,'Cache-Control':'public, max-age=3600',
    ...(encoding==='gzip'?{'Content-Encoding':'gzip','Vary':'Accept-Encoding'}:{}),
  }).end(file.body);
});

let browser,socket;
try{
  server.listen(0,'127.0.0.1');
  await once(server,'listening');
  browser=await launchChromium();
  const tabs=await (await fetch(`http://127.0.0.1:${browser.port}/json/list`,
    {signal:AbortSignal.timeout(5000)})).json();
  socket=new WebSocket(tabs.find(tab=>tab.type==='page').webSocketDebuggerUrl);
  await once(socket,'open',{signal:AbortSignal.timeout(5000)});
  const pending=new Map();
  let latest=0;
  socket.addEventListener('message',({data})=>{
    const {id,error,result}=JSON.parse(data), complete=pending.get(id);
    if(complete)complete(error,result);
  });
  function send(method,params={}){
    const id=++latest;
    return new Promise((resolve,reject)=>{
      const timer=setTimeout(()=>{pending.delete(id);reject(new Error(`DevTools timeout: ${method}`));},5000);
      pending.set(id,(error,result)=>{
        clearTimeout(timer);pending.delete(id);
        if(error)reject(new Error(error.message));else resolve(result);
      });
      socket.send(JSON.stringify({id,method,params}));
    });
  }
  async function until(expression,label){
    for(let i=0;i<200;i++){
      const result=await send('Runtime.evaluate',{expression,returnByValue:true});
      if(result.result.value===true)return;
      await wait(25);
    }
    throw new Error(label);
  }
  const url=`http://127.0.0.1:${server.address().port}${base}`;
  const version=await send('Browser.getVersion');
  const navigation=await send('Page.navigate',{url});
  assert.ok(!navigation.errorText,navigation.errorText);
  await until("document.querySelector('#enter')?.disabled === false",'Play never became available');
  const ready=ledger.slice();
  await until("document.querySelector('#game')?.hasAttribute('data-offline-ready') === true",'Offline cache never became ready');
  const offline=ledger.slice();
  for(const path of [base,`${base}game.wasm`]){
    assert.ok(ready.some(request=>request.path===path),`No initial response for ${path}`);
  }
  assert.ok(ready.some(request=>request.path.startsWith(`${base}_astro/`)&&request.path.endsWith('.js')),
    'No initial game script response');
  assert.ok(offline.some(request=>request.path===`${base}offline.js`),'No service-worker script response');
  const summarize=responses=>({
    bodyBytes:responses.reduce((sum,{bodyBytes})=>sum+bodyBytes,0),
    decodedBytes:responses.reduce((sum,{decodedBytes})=>sum+decodedBytes,0),
    responses:[...responses].sort((a,b)=>a.path.localeCompare(b.path)),
  });
  console.log(JSON.stringify({chromium:version.product,node:process.version,encoding,base,playAvailable:summarize(ready),offlineReady:summarize(offline)},null,2));
}finally{
  socket?.close();
  try {await browser?.close();} finally {
    await new Promise((resolve,reject)=>server.close(error=>{
      if(error&&error.code!=='ERR_SERVER_NOT_RUNNING')reject(error);else resolve();
    }));
  }
}
