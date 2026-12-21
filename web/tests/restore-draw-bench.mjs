import assert from 'node:assert/strict';
import {writeFile} from 'node:fs/promises';
import {join} from 'node:path';

// Installed only in the disposable benchmark browser, before the app opens WebGL.
export function instrumentRestoreDraw() {
  const proto=WebGL2RenderingContext.prototype;
  const locations=new WeakMap();
  const getLocation=proto.getUniformLocation;
  const setVector=proto.uniform3fv;
  const upload=proto.bufferData;
  const draw=proto.drawArrays;
  let restore=null;
  window.ochreResetRestoreSample=()=>{
    window.ochreRestoreDraw=null;
    restore=null;
  };
  document.addEventListener('click',event=>{
    if(event.isTrusted && event.target.closest?.('#restore-confirm') &&
       document.querySelector('#restore-dialog').open){
      restore={start:performance.now(),uploads:0,x:null};
    }
  },true);
  proto.getUniformLocation=function(program,name){
    const location=getLocation.call(this,program,name);
    if(location && name==='eye') locations.set(location,name);
    return location;
  };
  proto.uniform3fv=function(location,value,...rest){
    if(restore && this.canvas.id==='world' && locations.has(location))
      restore.x=value[0];
    return setVector.call(this,location,value,...rest);
  };
  proto.bufferData=function(...args){
    if(restore && this.canvas.id==='world' && args[0]===this.ARRAY_BUFFER) restore.uploads++;
    return upload.apply(this,args);
  };
  proto.drawArrays=function(...args){
    const result=draw.apply(this,args);
    if(restore && this.canvas.id==='world'){
      const ms=performance.now()-restore.start;
      const debug=this.getExtension('WEBGL_debug_renderer_info');
      window.ochreRestoreDraw={
        ms,x:restore.x,uploads:restore.uploads,vertices:args[2],
        canvas:[this.canvas.width,this.canvas.height],hidden:document.hidden,
        renderer:debug && this.getParameter(debug.UNMASKED_RENDERER_WEBGL),
      };
      restore=null;
    }
    return result;
  };
}

export async function benchmarkRestoreDraw({send,evaluate,tap,retry,fixtureDir}){
  const warmup=4, measured=24;
  const save=()=>evaluate("localStorage.getItem('ochre-reach:world:v1')");
  await tap('#save');
  const original=Buffer.from(await save(),'base64');
  assert.equal(original.length,55324);
  assert.equal(original.toString('ascii',0,4),'OCR1');
  const fixtures=[];
  // Use the same generated terrain, but alternate two distinct viewpoints
  // safely above it. Matching the eye uniform proves this is not a stale draw.
  for(const x of [23,25]){
    const bytes=Buffer.from(original);
    bytes.writeInt32LE(x*1024,4);
    bytes.writeInt32LE(26*1024,8);
    bytes.writeInt32LE(-500,24);
    const path=join(fixtureDir,`island-${x}.ocr`);
    await writeFile(path,bytes,{flag:'wx'});
    fixtures.push({path,base64:bytes.toString('base64'),x});
  }
  const samples=[];
  let graphics,canvas;
  for(let i=0;i<warmup+measured;i++){
    const fixture=fixtures[i%fixtures.length];
    const {root:{nodeId}}=await send('DOM.getDocument');
    const input=await send('DOM.querySelector',{nodeId,selector:'#restore-file'});
    await send('DOM.setFileInputFiles',{nodeId:input.nodeId,files:[fixture.path]});
    await retry(()=>evaluate("document.querySelector('#restore-dialog').open"),'Restore confirmation did not open');
    await evaluate('window.ochreResetRestoreSample()');
    await tap('#restore-confirm');
    const first=await retry(()=>evaluate('window.ochreRestoreDraw'),'No world draw followed the trusted confirmation');
    assert.equal(first.x,fixture.x,'The first draw used a stale camera');
    assert.equal(first.uploads,1,'The first draw did not upload exactly one restored mesh');
    assert.ok(first.vertices>0 && Number.isFinite(first.ms) && first.ms>0);
    assert.equal(first.hidden,false);
    assert.match(first.renderer,/SwiftShader/i);
    assert.equal(await save(),fixture.base64,'Restore did not persist the exact backup');
    assert.equal(await evaluate("document.querySelector('#restore-dialog').open"),false);
    assert.equal(await evaluate("document.querySelector('#world').getContext('webgl2').getError()"),0);
    if(graphics){
      assert.equal(first.renderer,graphics);
      assert.deepEqual(first.canvas,canvas);
    }else{
      graphics=first.renderer;
      canvas=first.canvas;
    }
    if(i>=warmup) samples.push(first.ms);
  }
  const sorted=samples.toSorted((a,b)=>a-b);
  const rank=p=>sorted[Math.ceil(sorted.length*p)-1];
  return {scope:'Trusted Replace click to restored WebGL draw call return, not presentation',
    graphics,canvas,warmup,samples_ms:samples,p50_ms:rank(.5),p95_ms:rank(.95)};
}
