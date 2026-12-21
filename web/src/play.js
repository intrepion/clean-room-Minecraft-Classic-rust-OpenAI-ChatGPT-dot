import { editAudio } from './edit-audio.js';

const vertex = `#version 300 es
layout(location=0) in vec3 p;
layout(location=1) in vec3 c;
uniform vec3 eye, forward, right, up;
uniform vec2 scale;
out vec3 color, pos;
out float distanceToEye;
void main(){
 vec3 rel=p-eye; float z=dot(rel,forward);
 gl_Position=vec4(dot(rel,right)*scale.x,dot(rel,up)*scale.y,z*1.0005-0.10,z);
 color=c; pos=p; distanceToEye=length(rel);
}`;
const fragment = `#version 300 es
precision highp float;
in vec3 color,pos;
in float distanceToEye;
out vec4 pixel;
void main(){
 vec3 texel=floor((pos+0.0003)*11.0);
 float grain=fract(sin(dot(texel,vec3(12.9898,33.512,78.233)))*43758.5453);
 float vein=step(0.66,fract(pos.y*0.83+floor(pos.x*8.0)*0.016));
 vec3 stone=color*(0.91+grain*0.16+vein*0.065);
 pixel=vec4(mix(stone,vec3(0.58,0.73,0.71),smoothstep(12.0,53.0,distanceToEye)),1.0);
}`;

const cross = ([a,b,c],[x,y,z]) => [b*z-c*y,c*x-a*z,a*y-b*x];
const unit = v => v.map(x=>x/(Math.hypot(...v)||1));
const saveKey = 'ochre-reach:world:v1';
const recoveryKey = saveKey + ':unreadable';
const soundKey = 'ochre-reach:edit-sounds:v1';
const sensitivityKey = 'ochre-reach:mouse-sensitivity:v1';
const fixedStep = 1000 / 60;
const keyboardLookStep=8;
const lookKeys=new Set(['ArrowLeft','ArrowRight','ArrowUp','ArrowDown']);

export async function boot(root) {
  const q = selector => root.querySelector(selector);
  const canvas = q('canvas');
  const gl = canvas.getContext('webgl2', {alpha:false,antialias:false,powerPreference:'low-power'});
  if (!gl) throw new Error('This browser could not start WebGL 2.');
  const response = await fetch(root.dataset.wasm);
  if (!response.ok) throw new Error('The island runtime could not be downloaded.');
  const {instance:{exports:api}} = await WebAssembly.instantiate(await response.arrayBuffer());
  api.game_reset(20261219);

  const msg = text => { q('#status').textContent=text; };
  const memory = () => api.memory.buffer;
  function stage(bytes){
    const cap=api.load_cap(), ptr=api.load_ptr();
    if(bytes.length!==cap) return false;
    new Uint8Array(memory(),ptr,cap).set(bytes);
    return true;
  }
  function encode(bytes){
    let encoded='';
    for(let i=0;i<bytes.length;i+=8192) encoded+=String.fromCharCode(...bytes.subarray(i,i+8192));
    return btoa(encoded);
  }
  let lastStored, unreadable=false;
  try {
    const stored = lastStored = localStorage.getItem(saveKey);
    if (stored!==null) {
      unreadable=true;
      const bytes = Uint8Array.from(atob(stored),c=>c.charCodeAt(0));
      if (!stage(bytes) || !api.load_save(bytes.length)) throw new Error('incompatible');
      unreadable=false;
      msg('Local world restored.');
    } else msg('Ready · worlds save on this device.');
  } catch {
    msg(unreadable ? 'Could not restore the local save. A fresh island opened; the old data has not been changed.'
                   : 'Could not read local storage. Starting a fresh island.');
  }
  let saveTimer=0;
  function worldBytes(){
    const ptr=api.save_ptr(), size=api.save_len();
    return new Uint8Array(memory(),ptr,size);
  }
  const staleSaveMessage='World changed in another tab. Back up this tab before reloading.';
  const recoverySaveMessage='Could not keep a recovery copy. The existing save was not changed. Use Backup to keep this island.';
  function writeWorld(bytes){
    const encoded=encode(bytes);
    // Catch already-committed changes without replacing the live world.
    // localStorage is not a transaction across truly simultaneous writers.
    if(localStorage.getItem(saveKey)!==lastStored) return staleSaveMessage;
    if(unreadable){
      try {
        const previous=localStorage.getItem(recoveryKey);
        // This is an exact copy of the old stored value, even if not valid base64.
        if(previous===null) localStorage.setItem(recoveryKey,lastStored);
        if(localStorage.getItem(recoveryKey)!==lastStored) return recoverySaveMessage;
      } catch { return recoverySaveMessage; }
      if(localStorage.getItem(saveKey)!==lastStored) return staleSaveMessage;
    }
    localStorage.setItem(saveKey,encoded);
    lastStored=encoded;
    unreadable=false;
    return null;
  }
  function save() {
    clearTimeout(saveTimer);
    saveTimer=0;
    try {
      const blocked=writeWorld(worldBytes());
      if(blocked) { msg(blocked);return; }
      msg('World saved on this device.');
    } catch { msg('Could not save to this browser. Use Backup to download your current island.'); }
  }
  function backup(){
    let url;
    const link=document.createElement('a');
    try {
      url=URL.createObjectURL(new Blob([worldBytes()],{type:'application/octet-stream'}));
      link.href=url;
      link.download='ochre-reach.ocr';
      root.append(link);
      link.click();
      msg('World backup download requested.');
    } catch { msg('Could not download a world backup.'); }
    finally {
      link.remove();
      if(url) setTimeout(()=>URL.revokeObjectURL(url),1000);
    }
  }
  function prepareGraphics(){
    const program=gl.createProgram();
    for(const [type,source] of [[gl.VERTEX_SHADER,vertex],[gl.FRAGMENT_SHADER,fragment]]) {
      const shader=gl.createShader(type);
      gl.shaderSource(shader,source); gl.compileShader(shader);
      if (!gl.getShaderParameter(shader,gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(shader));
      gl.attachShader(program,shader); gl.deleteShader(shader);
    }
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program,gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(program));
    gl.useProgram(program);
    gl.bindBuffer(gl.ARRAY_BUFFER,gl.createBuffer());
    for(const i of [0,1]) {gl.enableVertexAttribArray(i);gl.vertexAttribPointer(i,3,gl.FLOAT,false,24,i*12);}
    gl.clearColor(0.58,0.73,0.71,1);
    gl.enable(gl.DEPTH_TEST);
    gl.viewport(0,0,canvas.width,canvas.height);
    return ['eye','forward','right','up','scale'].map(n=>gl.getUniformLocation(program,n));
  }
  let uniforms=gl.isContextLost()?null:prepareGraphics();
  let initiallyAudible=true;
  try { initiallyAudible=localStorage.getItem(soundKey)!=='off'; }
  catch { /* Preferences must not prevent play. */ }
  const audio=editAudio(initiallyAudible), sound=q('#sound');
  sound.setAttribute('aria-pressed',String(initiallyAudible));
  function toggleSound(){
    const enabled=audio.toggle();
    sound.setAttribute('aria-pressed',String(enabled));
    try { localStorage.setItem(soundKey,enabled?'on':'off'); }
    catch { /* The current session still honors the button. */ }
  }
  sound.addEventListener('click',toggleSound);
  const sensitivityControl=q('#mouse-sensitivity');
  function lookScale(value){
    return value==='0.5'?0.5:value==='2'?2:1;
  }
  let sensitivity=1,pendingLookX=0,pendingLookY=0;
  try { sensitivity=lookScale(localStorage.getItem(sensitivityKey)); }
  catch { /* Preferences must not prevent play. */ }
  sensitivityControl.value=String(sensitivity);
  sensitivityControl.addEventListener('change',()=>{
    sensitivity=lookScale(sensitivityControl.value);
    sensitivityControl.value=String(sensitivity);
    pendingLookX=pendingLookY=0;
    try {localStorage.setItem(sensitivityKey,String(sensitivity));}
    catch { /* The current session still uses the new speed. */ }
  });
  const coarse=matchMedia('(pointer: coarse)').matches;
  const keys=new Set(), buttonHolds=new Map();
  const moving=key=>keys.has(key)||!!buttonHolds.get(key)?.size;
  function clearMovement(){
    keys.clear();
    for(const held of buttonHolds.values())held.clear();
  }
  let active=false, block=1, previous=0, lag=0, count=0, seen=-1, scheduled=0, dirty=true, jump=false;
  function setPlaying(value){
    active=value&&!!uniforms;
    root.toggleAttribute('data-playing',active);
    q('#intro').hidden=active;
    if (!active) {clearMovement();previous=0;lag=0;pendingLookX=pendingLookY=0;jump=false;touch=null;}
    queue();
  }
  function select(value){
    block=value;
    for(const b of root.querySelectorAll('[data-block]')) b.setAttribute('aria-pressed',String(+b.dataset.block===value));
  }
  function edit(action){
    if (active && api.game_edit(action,block)){ audio.play(action); dirty=true; queue(); clearTimeout(saveTimer); saveTimer=setTimeout(save,450); }
  }
  function queue(){if(uniforms && !scheduled && !document.hidden)scheduled=requestAnimationFrame(frame);}
  const lastCamera=new Float32Array(6).fill(NaN);
  function frame(now) {
    scheduled=0;
    if (!uniforms) return;
    if (active) {
      lag=Math.min(lag+(previous? now-previous:0),fixedStep*5);
      for(;lag>=fixedStep;lag-=fixedStep){
        const x=+moving('KeyD')-+moving('KeyA'),z=+moving('KeyW')-+moving('KeyS');
        const turnX=Math.trunc(pendingLookX),turnY=Math.trunc(pendingLookY);
        pendingLookX-=turnX;pendingLookY-=turnY;
        const lookX=turnX+keyboardLookStep*(+keys.has('ArrowRight')-+keys.has('ArrowLeft'));
        const lookY=turnY+keyboardLookStep*(+keys.has('ArrowDown')-+keys.has('ArrowUp'));
        if(lookX||lookY)api.game_look(lookX,lookY);
        api.game_tick(x,z,+jump);
        jump=false;
      }
      previous=now;
    }
    const ratio=Math.min(devicePixelRatio,1.5);
    const width=Math.max(1,Math.round(canvas.clientWidth*ratio)),height=Math.max(1,Math.round(canvas.clientHeight*ratio));
    if (canvas.width!==width||canvas.height!==height) {canvas.width=width;canvas.height=height;gl.viewport(0,0,width,height);dirty=true;}
    const revision=api.mesh_revision();
    if(revision!==seen){
      const ptr=api.mesh_ptr(),size=api.mesh_len();
      gl.bufferData(gl.ARRAY_BUFFER,new Float32Array(memory(),ptr,size),gl.STATIC_DRAW);
      count=size/6;seen=revision;dirty=true;
    }
    const camera=new Float32Array(memory(),api.camera_ptr(),6);
    if(dirty||camera.some((value,i)=>value!==lastCamera[i])){
      // An older cached WASM can still play while the offline bundle updates.
      root.toggleAttribute('data-break-target',Boolean(api.game_has_break_target?.()));
      lastCamera.set(camera);
      const eye=camera.subarray(0,3),forward=unit(camera.subarray(3,6));
      const right=unit(cross([0,1,0],forward)),up=cross(forward,right);
      gl.uniform3fv(uniforms[0],eye); gl.uniform3fv(uniforms[1],forward); gl.uniform3fv(uniforms[2],right); gl.uniform3fv(uniforms[3],up);
      gl.uniform2f(uniforms[4],1.43*height/width,1.43);
      gl.clear(gl.COLOR_BUFFER_BIT|gl.DEPTH_BUFFER_BIT); gl.drawArrays(gl.TRIANGLES,0,count);
      dirty=false;
    }
    if(active)queue();
  }
  const enter=q('#enter'), confirmation=q('#restore-dialog');
  q('#touch-pause').addEventListener('click',()=>{
    if(!coarse||!active)return;
    setPlaying(false);
    enter.focus({preventScroll:true});
  });
  let touch=null,touchX=0,touchY=0;
  let recoveringTouch=false,resumePress=null;
  function graphicsLost(){
    recoveringTouch=false;resumePress=null;
    uniforms=null;
    cancelAnimationFrame(scheduled);
    scheduled=0;
    clearTimeout(saveTimer);
    saveTimer=0;
    enter.disabled=true;
    setPlaying(false);
    if(document.pointerLockElement===canvas)document.exitPointerLock();
    msg('Graphics paused. You can still save or back up your world.');
  }
  canvas.addEventListener('webglcontextlost',event=>{
    event.preventDefault();
    graphicsLost();
  });
  canvas.addEventListener('webglcontextrestored',()=>{
    try {
      uniforms=prepareGraphics();
    } catch {
      msg('Graphics could not restart. Save or back up before reloading.');
      return;
    }
    // GPU objects were discarded, but the WASM world and its revision remain.
    seen=-1;dirty=true;
    recoveringTouch=coarse;
    enter.disabled=false;
    msg('Graphics restored. Enter the island to continue.');
    queue();
  });
  document.addEventListener('pointerlockchange',()=>{
    if(coarse)return;
    const locked=document.pointerLockElement===canvas;
    if(locked&&confirmation.open)document.exitPointerLock();
    setPlaying(locked&&!confirmation.open);
  });
  document.addEventListener('pointerlockerror',()=>msg('Mouse lock unavailable. Check your browser permissions.'));
  function resumeTouch(){
    if (active||enter.disabled||confirmation.open) return;
    recoveringTouch=false;resumePress=null;
    audio.unlock();
    setPlaying(true);
  }
  enter.addEventListener('click',()=>{
    if(confirmation.open)return;
    if(coarse){resumeTouch();return;}
    audio.unlock();
    try {canvas.requestPointerLock()?.catch(()=>msg('Mouse lock unavailable.'));} catch {msg('Mouse lock unavailable.');}
  });
  // After graphics recovery, Chromium can deliver a touch pair without a click.
  // Track only a primary tap that begins and ends on the enabled button.
  enter.addEventListener('pointerdown',e=>{
    if(recoveringTouch&&!enter.disabled&&e.isPrimary&&e.pointerType==='touch')
      resumePress={id:e.pointerId,x:e.clientX,y:e.clientY};
  });
  function resumeDrag(e){
    return Math.hypot(e.clientX-resumePress.x,e.clientY-resumePress.y)>10;
  }
  enter.addEventListener('pointermove',e=>{
    if(resumePress?.id===e.pointerId&&resumeDrag(e)) resumePress=null;
  });
  for(const kind of ['pointercancel','lostpointercapture']) enter.addEventListener(kind,e=>{
    if(resumePress?.id===e.pointerId) resumePress=null;
  });
  enter.addEventListener('pointerup',e=>{
    if(resumePress?.id!==e.pointerId)return;
    const tapped=!resumeDrag(e)&&document.elementFromPoint(e.clientX,e.clientY)===enter;
    resumePress=null;
    if(tapped) resumeTouch();
  });
  const picker=q('#restore-file'), restoreError=q('#restore-error');
  let restoreBytes=null, restoreRequest=0;
  q('#restore').addEventListener('click',()=>picker.click());
  picker.addEventListener('change',async()=>{
    const file=picker.files?.[0], request=++restoreRequest;
    picker.value='';
    if(!file) return;
    try {
      if(file.size!==api.load_cap()) throw new Error('size');
      const bytes=new Uint8Array(await file.arrayBuffer());
      if(request!==restoreRequest) return;
      if(!stage(bytes)||!api.check_save(bytes.length)) throw new Error('invalid');
      restoreBytes=bytes;
      restoreError.textContent='';
      // The file read can finish after the player has reentered the island.
      setPlaying(false);
      if(document.pointerLockElement===canvas)document.exitPointerLock();
      confirmation.showModal();
    } catch {
      if(request===restoreRequest) msg('Not a valid world backup. Your world was not changed.');
    }
  });
  confirmation.addEventListener('close',()=>{
    // A previous close notification can arrive after another file reopened the dialog.
    if(!confirmation.open) restoreBytes=null;
  });
  q('#restore-confirm').addEventListener('click',()=>{
    const bytes=restoreBytes;
    if(!confirmation.open||!bytes) return;
    // Re-stage the same bytes on each attempt. Confirmation can be retried
    // if local storage temporarily refuses the write.
    if(!stage(bytes)||!api.check_save(bytes.length)){
      confirmation.close();
      msg('Not a valid world backup. Your world was not changed.');
      return;
    }
    try {
      const blocked=writeWorld(bytes);
      if(blocked) { confirmation.close();msg(blocked);return; }
    } catch {
      restoreError.textContent='Your world was not changed. Check browser storage and try again, or cancel.';
      return;
    }
    restoreBytes=null;
    api.load_save(bytes.length);
    clearTimeout(saveTimer);
    saveTimer=0;
    setPlaying(false);
    dirty=true;
    confirmation.close();
    msg('Backup restored and saved on this device.');
  });
  q('#save').addEventListener('click',save);
  q('#backup').addEventListener('click',backup);
  for(const b of root.querySelectorAll('[data-block]'))b.addEventListener('click',()=>select(+b.dataset.block));
  window.addEventListener('keydown',e=>{
    if(!active)return;
    if(!coarse && !e.altKey && !e.ctrlKey && !e.metaKey){
      if(lookKeys.has(e.code)){
        e.preventDefault();
        if(!e.repeat)keys.add(e.code);
        return;
      }
      if(e.code==='KeyF'||e.code==='KeyG'){
        e.preventDefault();
        if(!e.repeat)edit(e.code==='KeyF'?0:1);
        return;
      }
    }
    if(e.code==='KeyM'&&!e.repeat){e.preventDefault();toggleSound();return;}
    if (/^Digit[1-5]$/.test(e.code)){select(+e.code.at(-1));return;}
    if(['KeyW','KeyA','KeyS','KeyD','Space'].includes(e.code)){
      e.preventDefault(); if(e.code==='Space'&&!e.repeat)jump=true;else keys.add(e.code);
    }
    if(e.code==='Escape'&&coarse)setPlaying(false);
  });
  window.addEventListener('keyup',e=>keys.delete(e.code));
  window.addEventListener('blur',()=>{clearMovement(); pendingLookX=pendingLookY=0;jump=false;});
  document.addEventListener('visibilitychange',()=>{
    previous=0;lag=0;
    if(document.hidden){
      if(coarse) setPlaying(false);
      if(saveTimer) save();
    }
    queue();
  });
  canvas.addEventListener('contextmenu',e=>e.preventDefault());
  canvas.addEventListener('pointerdown',e=>{
    if(!active)return;
    if(e.pointerType==='touch'){
      if(touch!==null)return;
      touch=e.pointerId;touchX=e.clientX;touchY=e.clientY;
      canvas.setPointerCapture(touch);
    }
    else if(e.button===0||e.button===2)edit(e.button===0?0:1);
  });
  canvas.addEventListener('pointermove',e=>{
    if(!active)return;
    if(e.pointerType==='touch'){
      if(e.pointerId!==touch)return;
      pendingLookX+=Math.round(e.clientX-touchX)*sensitivity;
      pendingLookY+=Math.round(e.clientY-touchY)*sensitivity;
      touchX=e.clientX;touchY=e.clientY;
    }
    else if(!coarse){pendingLookX+=Math.round(e.movementX)*sensitivity;pendingLookY+=Math.round(e.movementY)*sensitivity;}
  });
  for(const evt of ['pointerup','pointercancel','lostpointercapture'])canvas.addEventListener(evt,e=>{if(e.pointerId===touch)touch=null;});
  for(const button of root.querySelectorAll('[data-key]')){
    const key=button.dataset.key, held=new Set();
    if(key!=='Space')buttonHolds.set(key,held);
    button.addEventListener('pointerdown',e=>{
      if(!active)return;
      button.setPointerCapture(e.pointerId);
      if(key==='Space')jump=true;else held.add(e.pointerId);
    });
    for(const evt of ['pointerup','pointercancel','lostpointercapture'])button.addEventListener(evt,e=>held.delete(e.pointerId));
  }
  for(const b of root.querySelectorAll('[data-edit]'))b.addEventListener('click',()=>edit(+b.dataset.edit));
  window.addEventListener('resize',()=>{dirty=true;queue();});
  q('#save').disabled=false;q('#backup').disabled=false;q('#restore').disabled=false;
  if(uniforms)enter.disabled=false;else graphicsLost();
  queue();
}
