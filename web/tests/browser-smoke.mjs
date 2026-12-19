// Against `npm run preview -- --port 4321` after building the game and site.
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {mkdtemp,readFile,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {once} from 'node:events';
import {setTimeout as wait} from 'node:timers/promises';

const dir=await mkdtemp(join(tmpdir(),'ochre-browser-'));
const browser=spawn(process.env.CHROMIUM || 'chromium',[
  '--headless=new','--no-first-run','--no-default-browser-check',
  '--disable-background-networking','--use-gl=angle','--use-angle=swiftshader','--enable-unsafe-swiftshader',
  '--remote-debugging-port=0',`--user-data-dir=${dir}`,'about:blank',
],{stdio:'ignore'});
const base=process.env.TEST_URL || 'http://127.0.0.1:4321/';
let socket;
async function retry(fn,label){
  let error;
  for(let i=0;i<100;i++){try{const value=await fn();if(value)return value;}catch(e){error=e;}await wait(100);}
  throw new Error(label,{cause:error});
}
try {
  const port=(await retry(()=>readFile(join(dir,'DevToolsActivePort'),'utf8'),'Chromium failed to start')).split('\n')[0];
  const pages=await (await fetch(`http://localhost:${port}/json/list`)).json();
  socket=new WebSocket(pages.find(x=>x.type==='page').webSocketDebuggerUrl);
  await once(socket,'open');
  let next=0;
  const requests=new Map();
  const failures=[];
  socket.addEventListener('message',e=>{
    const m=JSON.parse(e.data);
    if(m.method==='Runtime.exceptionThrown')failures.push(m.params.exceptionDetails.text);
    const p=requests.get(m.id);
    if(p){requests.delete(m.id);m.error?p.reject(new Error(m.error.message)):p.resolve(m.result);}
  });
  function send(method,params={}){
    const id=++next;
    return new Promise((resolve,reject)=>{requests.set(id,{resolve,reject});socket.send(JSON.stringify({id,method,params}));});
  }
  async function evaluate(expression){
    const result=await send('Runtime.evaluate',{expression,returnByValue:true});
    if(result.exceptionDetails)throw new Error(result.exceptionDetails.exception?.description||result.exceptionDetails.text);
    return result.result.value;
  }
  const ready=()=>evaluate("document.querySelector('#enter')?.disabled === false");
  await send('Runtime.enable');
  await send('Page.addScriptToEvaluateOnNewDocument',{source:`
    const draw = WebGL2RenderingContext.prototype.drawArrays;
    WebGL2RenderingContext.prototype.drawArrays = function(...args) {
      draw.apply(this,args);
      if(window.__ochreTerrainDrawn)return;
      const pixel=new Uint8Array(4), clear=this.getParameter(this.COLOR_CLEAR_VALUE);
      let visible=0;
      for(let y=1;y<10;y++)for(let x=1;x<12;x++){
        this.readPixels(Math.floor(this.drawingBufferWidth*x/12),Math.floor(this.drawingBufferHeight*y/10),1,1,this.RGBA,this.UNSIGNED_BYTE,pixel);
        if(pixel.some((value,i)=>i<3&&Math.abs(value-Math.round(clear[i]*255))>12))visible++;
      }
      window.__ochreSample = {visible,count:args[2],pixel:[...pixel],error:this.getError(),size:[this.drawingBufferWidth,this.drawingBufferHeight],uniforms:['eye','forward','right','up','scale'].map(n=>[n,[...this.getUniform(this.getParameter(this.CURRENT_PROGRAM),this.getUniformLocation(this.getParameter(this.CURRENT_PROGRAM),n))]])};
      if(visible>=4)window.__ochreTerrainDrawn=true;
    };
  `});
  await send('Emulation.setTouchEmulationEnabled',{enabled:true});
  await send('Page.navigate',{url:base});
  try {await retry(ready,'Game did not boot');} catch(e){throw new Error((await evaluate("document.querySelector('#status')?.textContent"))||e.message,{cause:e});}
  await retry(()=>evaluate('window.__ochreTerrainDrawn'),'Terrain did not render any non-sky pixels').catch(async e=>{console.error(await evaluate('window.__ochreSample'),failures);throw e;});
  assert.equal(await evaluate('document.title'), 'Ochre Reach · Island Workshop');
  assert.equal(await evaluate("document.querySelector('canvas').getContext('webgl2').getError()"),0);
  assert.equal(await evaluate("document.querySelector('#enter').click();document.querySelector('#game').hasAttribute('data-playing')"),true);
  assert.equal(await evaluate("document.querySelector('[data-block=\"4\"]').click();document.querySelector('[data-block=\"4\"]').getAttribute('aria-pressed')"),'true');
  await evaluate("document.querySelector('#save').click()");
  assert.ok(await evaluate("localStorage.getItem('ochre-reach:world:v1').length>20"));
  // Save encoding v1 stores voxel IDs after its 28-byte header.
  const voxels = () => evaluate("atob(localStorage.getItem('ochre-reach:world:v1')).slice(28)");
  const beforeEdit=await voxels();
  await send('Input.dispatchTouchEvent',{type:'touchStart',touchPoints:[{x:60,y:120}]});
  await send('Input.dispatchTouchEvent',{type:'touchMove',touchPoints:[{x:60,y:350}]});
  await send('Input.dispatchTouchEvent',{type:'touchEnd',touchPoints:[]});
  await wait(100);
  await evaluate("document.querySelector('[data-edit=\"0\"]').click()");
  const afterEdit=await retry(async()=>{
    const edited=await voxels();
    return edited!==beforeEdit&&edited;
  },'Breaking a block did not change the saved voxels');
  assert.equal([...afterEdit].filter((v,i)=>v!==beforeEdit[i]).length,1);
  await evaluate('window.__ochreBeforeReload = true');
  await send('Page.reload');
  await retry(()=>evaluate("!window.__ochreBeforeReload && document.querySelector('#enter')?.disabled === false"),'Game did not reload');
  assert.equal(await evaluate("document.querySelector('#status').textContent"),'Local world restored.');
  await evaluate("document.querySelector('#save').click()");
  assert.equal(await voxels(),afterEdit);
  await retry(()=>evaluate("document.querySelector('#game')?.hasAttribute('data-offline-ready')"),'Offline assets did not cache');
  await send('Network.enable');
  await send('Network.emulateNetworkConditions',{offline:true,latency:0,downloadThroughput:0,uploadThroughput:0});
  await evaluate('window.__ochreBeforeReload = true');
  await send('Page.reload');
  await retry(()=>evaluate("!window.__ochreBeforeReload && document.querySelector('#enter')?.disabled === false"),'Game did not boot offline');
  assert.equal(await evaluate("document.querySelector('#status').textContent"),'Local world restored.');
  await evaluate("document.querySelector('#save').click()");
  assert.equal(await voxels(),afterEdit);
  assert.deepEqual(failures,[]);
  console.log('Browser smoke passed: WASM boot, WebGL 2, touch entry, visible terrain, block edit, saves, online and offline reload.');
} finally {
  socket?.close();
  if(browser.exitCode===null){browser.kill();await once(browser,'exit');}
  await rm(dir,{recursive:true,force:true,maxRetries:3});
}
