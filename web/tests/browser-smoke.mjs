// Against `npm run preview -- --port 4321` after building the game and site.
import assert from 'node:assert/strict';
import {mkdtemp,readFile,rename,rm,writeFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join,resolve} from 'node:path';
import {once} from 'node:events';
import {setTimeout as wait} from 'node:timers/promises';
import {captureScene,differences} from './visual-reference.mjs';
import {launchChromium} from './chromium-launch.mjs';
import {serveOfflineUpdate} from './offline-update-fixture.mjs';
import {benchmarkRestoreDraw,instrumentRestoreDraw} from './restore-draw-bench.mjs';

const pacing=process.argv.includes('--draw-pacing');
const restoreDraw=process.argv.includes('--restore-draw');
const visual=process.argv.includes('--visual-reference');
const printReference=process.argv.includes('--print-visual-reference');
const desktop=process.argv.includes('--desktop-controls');
const background=process.argv.includes('--touch-background');
const landscape=process.argv.includes('--touch-landscape');
const specialized=[pacing,restoreDraw,visual,printReference,desktop,background,landscape].some(Boolean);
if([pacing,restoreDraw,visual,printReference,desktop,background,landscape].filter(Boolean).length>1) throw new Error('Select one specialized browser check');
const nativePath=process.env.TEST_NATIVE_BACKUP;
if(nativePath && specialized) throw new Error('Choose native backup or a specialized browser mode');
const cutover=process.argv.includes('--offline-update');
if(cutover&&(specialized||nativePath||process.env.TEST_URL)) throw new Error('Offline update uses its own loopback fixture');
let base=process.env.TEST_URL || 'http://127.0.0.1:4321/';
const loopback=['127.0.0.1','localhost'].includes(new URL(base).hostname) && new URL(base).protocol==='http:';
if((specialized||nativePath) && !loopback)
  throw new Error('Specialized browser checks require a loopback preview URL');
const nativeBackup=nativePath ? await readFile(resolve(nativePath)) : null;
if(nativeBackup && (nativeBackup.length!==55324 || nativeBackup.toString('ascii',0,4)!=='OCR1'))
  throw new Error('Native backup fixture must be a complete OCR1 file');
const browser=await launchChromium();
let socket,downloads,rollout;
async function retry(fn,label){
  let error;
  for(let i=0;i<100;i++){try{const value=await fn();if(value)return value;}catch(e){error=e;}await wait(100);}
  throw new Error(label,{cause:error});
}
try {
  if(cutover){rollout=await serveOfflineUpdate();base=rollout.url;}
  const pages=await (await fetch(`http://127.0.0.1:${browser.port}/json/list`,{signal:AbortSignal.timeout(5000)})).json();
  socket=new WebSocket(pages.find(x=>x.type==='page').webSocketDebuggerUrl);
  await once(socket,'open',{signal:AbortSignal.timeout(5000)});
  let next=0;
  const requests=new Map();
  const failures=[];
  let chooserNode;
  socket.addEventListener('message',e=>{
    const m=JSON.parse(e.data);
    if(m.method==='Page.fileChooserOpened')chooserNode=m.params.backendNodeId;
    if(m.method==='Runtime.exceptionThrown')failures.push(m.params.exceptionDetails.text);
    const p=requests.get(m.id);
    if(p){requests.delete(m.id);m.error?p.reject(new Error(m.error.message)):p.resolve(m.result);}
  });
  function send(method,params={},sessionId){
    const id=++next;
    return new Promise((resolve,reject)=>{requests.set(id,{resolve,reject});socket.send(JSON.stringify({id,method,params,sessionId}));});
  }
  async function evaluate(expression,sessionId){
    const result=await send('Runtime.evaluate',{expression,returnByValue:true},sessionId);
    if(result.exceptionDetails)throw new Error(result.exceptionDetails.exception?.description||result.exceptionDetails.text);
    return result.result.value;
  }
  const centerOf=selector=>evaluate(`(() => {
      const r=document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect();
      return {x:r.x+r.width/2,y:r.y+r.height/2};
    })()`);
  async function tap(selector) {
    const point=await centerOf(selector);
    await send('Input.dispatchTouchEvent',{type:'touchStart',touchPoints:[point]});
    await send('Input.dispatchTouchEvent',{type:'touchEnd',touchPoints:[]});
  }
  const sounds=()=>evaluate('window.ochreTestSounds');
  const ready=()=>evaluate("document.querySelector('#enter')?.disabled === false");
  await send('Runtime.enable');
  await send('Page.enable');
  if(pacing) await send('Page.addScriptToEvaluateOnNewDocument',{source:`
    const draw=WebGL2RenderingContext.prototype.drawArrays;
    let sample=null;
    window.startDrawPacing=(pointerId,x,y)=>{
      const canvas=document.querySelector('canvas');
      let remaining=150, timestamps=[], alternate=false;
      const move=()=>{
        alternate=!alternate;
        canvas.dispatchEvent(new PointerEvent('pointermove',{
          pointerType:'touch',pointerId,clientX:x+Number(alternate)*4,clientY:y,
        }));
      };
      sample=gl=>{
        if(gl.canvas!==canvas) return;
        timestamps.push(performance.now());
        if(--remaining===0 || document.hidden){
          sample=null;
          const info=gl.getExtension('WEBGL_debug_renderer_info');
          const renderer=info && gl.getParameter(info.UNMASKED_RENDERER_WEBGL);
          window.drawPacing={timestamps,width:canvas.width,height:canvas.height,hidden:document.hidden,renderer};
        } else move();
      };
      move();
    };
    WebGL2RenderingContext.prototype.drawArrays=function(...args){
      const output=draw.apply(this,args);
      sample?.(this);
      return output;
    };
    document.addEventListener('pointerdown',event=>{
      if(event.target instanceof HTMLCanvasElement && event.pointerType==='touch')
        window.pacingFinger=[event.pointerId,event.clientX,event.clientY];
    },true);
  `});
  else if(restoreDraw) await send('Page.addScriptToEvaluateOnNewDocument',{source:`(${instrumentRestoreDraw.toString()})()`});
  else await send('Page.addScriptToEvaluateOnNewDocument',{source:`
    window.ochreTestSounds=0;
    const start=AudioBufferSourceNode.prototype.start;
    AudioBufferSourceNode.prototype.start=function(...args){
      const output=start.apply(this,args);
      if(this.context.state==='running' && this.buffer?.duration>0) window.ochreTestSounds++;
      return output;
    };
    const originalGetContext=HTMLCanvasElement.prototype.getContext;
    HTMLCanvasElement.prototype.getContext=function(type,options){
      return originalGetContext.call(this,type,type==='webgl2'?{...options,preserveDrawingBuffer:true}:options);
    };
  `});
  if(desktop) await send('Page.addScriptToEvaluateOnNewDocument',{source:`
    const count = window.ochreTestFrames = {requests:0,callbacks:0,draws:0};
    const request=window.requestAnimationFrame;
    window.requestAnimationFrame=function(callback){
      count.requests++;
      return request.call(this,timestamp=>{
        count.callbacks++;
        callback(timestamp);
      });
    };
    const draw=WebGL2RenderingContext.prototype.drawArrays;
    WebGL2RenderingContext.prototype.drawArrays=function(...args){
      if(this.canvas===document.querySelector('#game canvas'))count.draws++;
      return draw.apply(this,args);
    };
  `});
  if(!desktop) await send('Emulation.setTouchEmulationEnabled',{enabled:true});
  await send('Emulation.setDeviceMetricsOverride',desktop
    ? {width:1000,height:680,deviceScaleFactor:1,mobile:false}
    : {width:landscape?568:390,height:landscape?280:740,deviceScaleFactor:1,mobile:true});
  await send('Page.navigate',{url:base});
  try {await retry(ready,'Game did not boot');} catch(e){throw new Error((await evaluate("document.querySelector('#status')?.textContent"))||e.message,{cause:e});}
  assert.equal(await evaluate('document.title'), 'Ochre Reach · Island Workshop');
  assert.equal(await evaluate("document.querySelector('#save').getBoundingClientRect().right <= innerWidth"),true);
  assert.equal(await evaluate("document.querySelector('canvas').getContext('webgl2').getError()"),0);
  const savedPose=(offsets=[4,12,20])=>evaluate(`(() => {
    document.querySelector('#save').click();
    const raw=atob(localStorage.getItem('ochre-reach:world:v1'));
    const view=new DataView(Uint8Array.from(raw,c=>c.charCodeAt(0)).buffer);
    return ${JSON.stringify(offsets)}.map(offset=>view.getInt32(offset,true));
  })()`);
  const position=()=>savedPose();
  const playing=()=>evaluate("document.querySelector('#game').hasAttribute('data-playing')");
  async function pauseAndResumeTouch(){
    assert.ok(await evaluate("document.querySelector('#touch-pause')?.getBoundingClientRect().width>0"),'Touch Pause is not visible while playing');
    await tap('#touch-pause');
    await retry(async()=>!(await playing()),'Tapping Pause did not open the menu');
    assert.equal(await evaluate("document.querySelector('#touch-pause').getBoundingClientRect().width"),0);
    assert.equal(await evaluate("document.querySelector('#intro').hidden"),false);
    await tap('#enter');
    await retry(playing,'Tapping the menu button did not resume touch play');
  }
  const moved=(a,b)=>a[0]!==b[0] || a[1]!==b[1];
  async function checkJump(label,press,release,repeat){
    const pose=()=>savedPose([4,8,12]);
    const ground=await pose();
    async function hop(){
      await press();
      const above=await retry(async()=>{
        const sample=await pose();
        return sample[1]>ground[1]&&sample;
      },`${label} did not jump`);
      assert.deepEqual([above[0],above[2]],[ground[0],ground[2]],`${label} moved sideways during a stationary jump`);
      await retry(async()=>(await pose())[1]===ground[1],`${label} did not land at its starting height`);
    }
    await hop();
    if(repeat)await repeat();
    for(let i=0;i<4;i++){
      await wait(45);
      assert.deepEqual(await pose(),ground,`${label} jumped again without a fresh press`);
    }
    await release();
    await hop();
    await release();
    console.log(`Browser ${label} jump passed: lift, landing, no automatic second jump, and a fresh jump.`);
  }
  if(restoreDraw){
    downloads=await mkdtemp(join(tmpdir(),'ochre-restore-draw-'));
    const report=await benchmarkRestoreDraw({send,evaluate,tap,retry,fixtureDir:downloads});
    assert.deepEqual(failures,[]);
    console.log(JSON.stringify(report));
  }else if(landscape){
    assert.equal(await evaluate("matchMedia('(pointer: coarse)').matches"),true);
    const targets=async selectors=>evaluate(`Array.from(document.querySelectorAll(${JSON.stringify(selectors)}),button=>{
      const {left,top,right,bottom,width,height}=button.getBoundingClientRect();
      const hit=document.elementFromPoint(left+width/2,top+height/2);
      return {name:button.getAttribute('aria-label')||button.id||button.textContent,
        fits:left>=0&&top>=0&&right<=innerWidth&&bottom<=innerHeight,
        hittable:button.contains(hit)};
    })`);
    const assertFits=async selectors=>{
      const buttons=await targets(selectors);
      assert.ok(buttons.length>0);
      assert.deepEqual(buttons.filter(x=>!x.fits||!x.hittable),[],'Landscape buttons must fit and receive touch');
    };
    await assertFits('#intro button, .header-actions button, #palette button');
    await tap('#enter');
    await retry(playing,'Landscape touch did not enter play');
    await pauseAndResumeTouch();
    await assertFits('.touch button, .header-actions button, #palette button');
    const touch=(type,touchPoints=[])=>send('Input.dispatchTouchEvent',{type,touchPoints});
    const jumpPoint={...await centerOf('[data-key="Space"]'),id:8};
    await checkJump('touch button',()=>touch('touchStart',[jumpPoint]),()=>touch('touchEnd'));
    const forward={...await centerOf('[data-key="KeyW"]'),id:1};
    const look=await evaluate(`(() => {
      const canvas=document.querySelector('#game canvas');
      for(let y=60;y<innerHeight;y+=16)
        for(let x=96;x<innerWidth-65;x+=16)
          if(document.elementFromPoint(x,y)===canvas && document.elementFromPoint(x+64,y)===canvas)
            return {x,y,id:2};
      return null;
    })()`);
    assert.ok(look,'No clear canvas area for a second finger');
    const spawn=await position();
    await touch('touchStart',[forward]);
    await retry(async()=>moved(await position(),spawn),'Landscape Forward did not move the player');
    const [yaw]=await savedPose([20]);
    await touch('touchStart',[forward,look]);
    const dragged={...look,x:look.x+64};
    await touch('touchMove',[forward,dragged]);
    await retry(async()=>(await savedPose([20]))[0]!==yaw,'Second finger did not turn the camera while Forward was held');
    const afterLook=await position();
    await retry(async()=>moved(await position(),afterLook),'Forward stopped while the look finger was down');
    // A named touchEnd releases only that finger in Chromium's WebTouch path.
    await touch('touchEnd',[dragged]);
    const walkingOnly=await position();
    await retry(async()=>moved(await position(),walkingOnly),'Lifting the look finger stopped Forward');
    assert.equal((await savedPose([20]))[0],walkingOnly[2],'Camera kept turning after its finger lifted');

    await touch('touchStart',[forward,look]);
    await touch('touchEnd',[forward]);
    const lookingOnly=await position();
    await touch('touchMove',[dragged]);
    await retry(async()=>(await savedPose([20]))[0]!==lookingOnly[2],'Lifting Forward stopped the look finger');
    assert.equal(moved(await position(),lookingOnly),false,'Walking continued after lifting Forward');
    await touch('touchStart',[forward,dragged]);
    await retry(async()=>moved(await position(),lookingOnly),'Fresh Forward did not work while the look finger was down');
    await touch('touchCancel');
    const cancelled=await position();
    await wait(160);
    assert.deepEqual(await position(),cancelled,'Walking continued after touch cancellation');
    await touch('touchStart',[forward]);
    await retry(async()=>moved(await position(),cancelled),'Fresh Forward did not work after touch cancellation');
    await touch('touchEnd');
    await send('Emulation.setDeviceMetricsOverride',{width:740,height:390,deviceScaleFactor:1,mobile:true});
    await retry(()=>evaluate('innerWidth===740&&innerHeight===390'),'Larger landscape viewport did not resize');
    await assertFits('.touch button, .header-actions button, #palette button');
    await tap('#touch-pause');
    await retry(async()=>!(await playing()),'Could not pause before changing look sensitivity');
    await send('Emulation.setDeviceMetricsOverride',{width:390,height:740,deviceScaleFactor:1,mobile:true});
    await retry(()=>evaluate('innerWidth===390&&innerHeight===740'),'Portrait viewport did not resize');
    await assertFits('#mouse-sensitivity');
    for(const [setting,expected] of [['0.5',48],['1',96],['2',192]]){
      await evaluate(`(() => {
        const setting=document.querySelector('#mouse-sensitivity');
        setting.value=${JSON.stringify(setting)};
        setting.dispatchEvent(new Event('change',{bubbles:true}));
      })()`);
      await tap('#enter');
      await retry(playing,'Touch play did not resume at the new sensitivity');
      const [before]=await savedPose([20]);
      const from={x:130,y:220,id:3}, to={...from,x:178};
      assert.equal(await evaluate("document.elementFromPoint(130,220)===document.querySelector('canvas')"),true);
      await touch('touchStart',[from]);
      await touch('touchMove',[to]);
      await touch('touchEnd');
      const after=await retry(async()=>{
        const [yaw]=await savedPose([20]);
        return yaw!==before&&[yaw];
      },'Touch drag did not turn the camera');
      assert.equal((after[0]-before+4096)%4096,expected,'Wrong yaw for a 48-pixel touch drag');
      await tap('#touch-pause');
    }
    assert.equal(await evaluate("localStorage.getItem('ochre-reach:mouse-sensitivity:v1')"),'2');
    await evaluate('window.__ochreBeforeReload = true');
    await send('Page.reload');
    await retry(()=>evaluate("!window.__ochreBeforeReload && document.querySelector('#enter')?.disabled===false"),
      'Game did not reopen with the touch preference');
    assert.equal(await evaluate("document.querySelector('#mouse-sensitivity').value"),'2');
    console.log('Browser touch sensitivity passed: matching drags turned half, normal and double speed, and Fast survived reload.');
    await tap('#enter');
    await retry(playing,'Touch play did not resume for the two-finger aim check');
    const firstAim={x:110,y:210,id:4}, otherAim={x:220,y:260,id:5};
    const firstMoved={...firstAim,x:142}, otherMoved={...otherAim,x:252};
    assert.equal(await evaluate(`[110,220].every((x,i)=>
      document.elementFromPoint(x,[210,260][i])===document.querySelector('canvas'))`),true);
    const [beforeExtra]=await savedPose([20]);
    await touch('touchStart',[firstAim]);
    await touch('touchStart',[firstAim,otherAim]);
    await touch('touchMove',[firstAim,otherMoved]);
    await wait(120);
    assert.equal((await savedPose([20]))[0],beforeExtra,'An extra canvas finger stole the camera');
    await touch('touchMove',[firstMoved,otherMoved]);
    await retry(async()=>((await savedPose([20]))[0]-beforeExtra+4096)%4096===128,
      'The original aiming finger stopped turning the camera');
    await touch('touchEnd',[firstMoved]);
    const [afterFirst]=await savedPose([20]);
    await touch('touchMove',[{...otherMoved,x:280}]);
    await wait(120);
    assert.equal((await savedPose([20]))[0],afterFirst,'An already-held finger took over after release');
    await touch('touchEnd');
    await touch('touchStart',[otherAim]);
    await touch('touchMove',[otherMoved]);
    await touch('touchEnd');
    await retry(async()=>((await savedPose([20]))[0]-afterFirst+4096)%4096===128,
      'A fresh aiming press did not turn the camera');
    console.log('Browser touch aim kept the original finger and accepted a fresh press after release.');
    const movementButton='[data-key="KeyW"]';
    const firstHeld={...await centerOf(movementButton),id:6};
    const extraHeld={...firstHeld,x:firstHeld.x+5,id:7};
    assert.equal(await evaluate(`document.elementFromPoint(${extraHeld.x},${extraHeld.y})?.closest('[data-key]')?.dataset.key`),'KeyW');
    const beforeHold=await position();
    await touch('touchStart',[firstHeld]);
    await retry(async()=>moved(await position(),beforeHold),'Forward did not start with the first finger');
    await touch('touchStart',[firstHeld,extraHeld]);
    await touch('touchEnd',[extraHeld]);
    const afterExtra=await position();
    await retry(async()=>moved(await position(),afterExtra),'Releasing one of two fingers on Forward stopped movement');
    await touch('touchEnd');
    const afterRelease=await position();
    await wait(160);
    assert.deepEqual(await position(),afterRelease,'Forward continued after the last finger lifted');

    const key=(type)=>send('Input.dispatchKeyEvent',{type,code:'KeyW',key:'w',windowsVirtualKeyCode:87});
    await touch('touchStart',[firstHeld]);
    await key('keyDown');
    await key('keyUp');
    const afterKey=await position();
    await retry(async()=>moved(await position(),afterKey),'Releasing W stopped the held touch button');
    await key('keyDown');
    await touch('touchEnd');
    const afterTouch=await position();
    await retry(async()=>moved(await position(),afterTouch),'Lifting the touch finger stopped held W');
    await key('keyUp');
    const afterBoth=await position();
    await wait(160);
    assert.deepEqual(await position(),afterBoth,'Forward continued after both inputs were released');
    console.log('Browser touch movement preserved overlapping finger and keyboard holds.');
    assert.deepEqual(failures,[]);
    console.log('Touch landscape check passed: Pause and resume worked, buttons fit, two fingers walked and turned together, releasing either left the other working, and input recovered after touch cancellation.');
  }else if(background){
    const hidden=()=>evaluate('document.hidden');
    const touch=(type,touchPoints=[])=>send('Input.dispatchTouchEvent',{type,touchPoints});
    const forward=()=>centerOf('[data-key="KeyW"]');
    const right=(type)=>send('Input.dispatchKeyEvent',{type,code:'KeyD',key:'d',windowsVirtualKeyCode:68});
    assert.equal(await evaluate("matchMedia('(pointer: coarse)').matches"),true);
    assert.equal(await hidden(),false);
    await tap('#enter');
    await retry(playing,'Touch did not start play');
    const spawn=await position();
    await touch('touchStart',[await forward()]);
    await retry(async()=>moved(await position(),spawn),'Holding the touch arrow did not move');
    const walking=await position();
    await right('keyDown');
    await retry(async()=>{const next=await position();return next[0]!==walking[0]&&next[1]!==walking[1];},
      'Touch Forward and keyboard D did not move diagonally together');
    const {targetId}=await send('Target.createTarget',{url:'about:blank',background:false});
    await send('Target.activateTarget',{targetId});
    await retry(hidden,'Switching tabs did not hide the game');
    await retry(async()=>!(await playing()),'Hidden touch tab did not pause');
    const paused=await position();
    await send('Target.closeTarget',{targetId});
    await send('Page.bringToFront');
    await retry(async()=>!(await hidden()),'Game did not become visible again');
    assert.equal(await playing(),false,'Touch game resumed without the player');
    assert.deepEqual(await position(),paused,'Position changed on returning to the paused game');
    // Neither stale input should drive simulation before its release arrives.
    await evaluate("document.querySelector('#enter').click()");
    await retry(playing,'Game did not resume');
    await wait(250);
    assert.deepEqual(await position(),paused,'Held movement leaked into resumed play');
    await right('keyUp');
    await touch('touchEnd');
    await right('keyDown');
    await retry(async()=>moved(await position(),paused),'Fresh keyboard movement did not work after resuming');
    await right('keyUp');
    const afterKey=await position();
    await touch('touchStart',[await forward()]);
    await retry(async()=>moved(await position(),afterKey),'Fresh touch did not move after resuming');
    await touch('touchEnd');
    assert.deepEqual(failures,[]);
    console.log('Touch background check passed: switching tabs paused play, cleared held movement, and accepted fresh touch after resume. Mixed touch and keyboard held inputs also cleared, and both worked after fresh presses.');
  }else if(desktop){
    const locked=()=>evaluate("document.pointerLockElement===document.querySelector('canvas')");
    const key=(type,code)=>send('Input.dispatchKeyEvent',{type,code,key:code.at(-1).toLowerCase()});
    const button=await evaluate(`(() => {
      const r=document.querySelector('#enter').getBoundingClientRect();
      return {x:r.x+r.width/2,y:r.y+r.height/2};
    })()`);
    async function enter(){
      await send('Input.dispatchMouseEvent',{type:'mouseMoved',...button});
      for(const type of ['mousePressed','mouseReleased'])
        await send('Input.dispatchMouseEvent',{type,...button,button:'left',clickCount:1});
      await retry(async()=>await locked() && await playing(),'Mouse click did not capture pointer and start play');
    }

    async function menuKey(key,windowsVirtualKeyCode){
      for(const type of ['keyDown','keyUp'])
        await send('Input.dispatchKeyEvent',{type,code:key,key,windowsVirtualKeyCode,
          ...(type==='keyDown' && key==='Enter' ? {text:'\r',unmodifiedText:'\r'} : {})});
    }
    const focused=()=>evaluate('document.activeElement?.id');
    async function tabTo(id){
      for(let i=0;i<16;i++){
        if(await focused()===id)return;
        await menuKey('Tab',9);
      }
      assert.equal(await focused(),id,`Tab did not reach ${id}`);
    }

    // A headless DevTools target needs browser focus for keyboard pointer
    // lock. Test entry before dispatching any mouse event that could focus it.
    await send('Page.bringToFront');
    await retry(()=>evaluate('document.hasFocus() && !document.hidden'),'Keyboard entry requires a focused game document');
    assert.equal(await evaluate("matchMedia('(pointer: coarse)').matches"),false);
    assert.equal(await evaluate("document.querySelector('#touch-pause')?.getBoundingClientRect().width"),0);
    const frameCounts=()=>evaluate('window.ochreTestFrames');
    await retry(async()=> (await frameCounts()).draws>0,'Opening panel did not render a terrain frame');
    const spawn=await position();
    await tabTo('enter');
    await menuKey('Enter',13);
    await retry(async()=>await locked() && await playing(),'Keyboard Enter did not start play');
    console.log('Browser keyboard entry passed: Tab and Enter started play and captured the pointer without a click.');
    const space=(type,autoRepeat=false)=>send('Input.dispatchKeyEvent',{type,code:'Space',key:' ',windowsVirtualKeyCode:32,autoRepeat});
    await checkJump('Space key',()=>space('keyDown'),()=>space('keyUp'),()=>space('keyDown',true));
    await key('keyDown','KeyW');
    await retry(async()=>moved(await position(),spawn),'W did not move the player under real pointer lock');
    await key('keyUp','KeyW');
    await wait(150);
    const released=await position();
    await wait(150);
    assert.deepEqual(await position(),released,'Movement continued after W release');

    const arrow=(type,code)=>send('Input.dispatchKeyEvent',{type,code,key:code,
      windowsVirtualKeyCode:{ArrowLeft:37,ArrowUp:38,ArrowRight:39,ArrowDown:40}[code]});
    const aim=()=>savedPose([20,24]);
    const startAim=await aim();
    await arrow('keyDown','ArrowRight');
    await retry(async()=> (await aim())[0]!==startAim[0],'Right arrow did not turn the camera');
    await arrow('keyUp','ArrowRight');
    await wait(100);
    const aimed=await aim();
    await wait(150);
    assert.deepEqual(await aim(),aimed,'Camera continued turning after arrow release');
    const breakTarget=()=>evaluate("getComputedStyle(document.querySelector('.crosshair'),'::after').content!=='none'");
    await arrow('keyDown','ArrowUp');
    await retry(async()=> (await aim())[1]>=450,'Up arrow did not tilt toward clear sky');
    await arrow('keyUp','ArrowUp');
    assert.equal(await breakTarget(),false,'The sky showed a break target');
    await arrow('keyDown','ArrowDown');
    await retry(async()=> (await aim())[1]<=-850,'Down arrow did not tilt toward the ground');
    await arrow('keyUp','ArrowDown');
    await retry(breakTarget,'Crosshair did not mark the breakable block');
    const voxels=async()=>{
      await aim();
      return evaluate("atob(localStorage.getItem('ochre-reach:world:v1')).slice(28)");
    };
    const changed=(before,after)=>Array.from(before,(value,i)=>value!==after[i]?i:-1).filter(i=>i>=0);
    const beforeBreak=await voxels();
    async function assertEditKeysIgnored(expected,label,modifiers=0){
      for(const code of ['KeyF','KeyG']){
        for(const type of ['keyDown','keyUp']){
          await send('Input.dispatchKeyEvent',{type,code,key:code.at(-1).toLowerCase(),modifiers});
        }
        assert.equal(await voxels(),expected,`${label}: ${code} edited the island`);
      }
    }
    // Alt, Control, and Meta are not edit commands.
    for(const modifiers of [1,2,4])await assertEditKeysIgnored(beforeBreak,'Modified shortcut',modifiers);
    await send('Input.dispatchKeyEvent',{type:'keyDown',code:'KeyF',key:'f',autoRepeat:true});
    await key('keyUp','KeyF');
    assert.equal(await voxels(),beforeBreak,'A repeated F keydown edited the island');
    await key('keyDown','KeyF');
    await key('keyUp','KeyF');
    const afterBreak=await voxels();
    const removed=changed(beforeBreak,afterBreak);
    assert.equal(removed.length,1,'F did not remove exactly one voxel');
    assert.equal(afterBreak.charCodeAt(removed[0]),0);
    await send('Input.dispatchKeyEvent',{type:'keyDown',code:'Digit4',key:'4'});
    await send('Input.dispatchKeyEvent',{type:'keyUp',code:'Digit4',key:'4'});
    await key('keyDown','KeyG');
    await key('keyUp','KeyG');
    const afterPlace=await voxels();
    assert.deepEqual(changed(afterBreak,afterPlace),removed,'G did not fill the removed voxel');
    assert.equal(afterPlace.charCodeAt(removed[0]),4,'Keyboard placement ignored the picked material');
    await arrow('keyDown','ArrowUp');
    await retry(async()=> (await aim())[1]>=-300,'Up arrow did not lift the camera');
    await arrow('keyUp','ArrowUp');
    console.log('Browser break target passed: clear sky stayed unmarked and the indicated terrain accepted the tested break.');
    console.log('Browser keyboard building passed: arrows aimed and stopped on release; F and G edited the same voxel without mouse input.');
    const beforeMouseYaw=(await aim())[0];
    // The first mouse move after keyboard entry establishes its origin.
    await send('Input.dispatchMouseEvent',{type:'mouseMoved',...button});
    await send('Input.dispatchMouseEvent',{type:'mouseMoved',x:button.x+35,y:button.y});
    await retry(async()=> (await position())[2]!==beforeMouseYaw,'Mouse move did not change the camera yaw');
    const beforeWalk=await frameCounts();
    await key('keyDown','KeyW');
    await retry(async()=> (await frameCounts()).draws>=beforeWalk.draws+3,
      'Moving did not produce enough fresh draws for the idle comparison');
    const moving=await frameCounts();
    assert.ok(moving.requests>beforeWalk.requests && moving.callbacks>beforeWalk.callbacks,
      'The frame probe did not observe the active animation loop');
    // Invoke the browser's real exit API; this does not test the physical Escape key.
    await evaluate('document.exitPointerLock()');
    await retry(async()=>!(await locked()) && !(await playing()),'Pointer release did not pause the game');
    const paused=await position();
    // Allow the last requested frame from the pause transition to finish.
    await wait(200);
    const steady=await frameCounts();
    const activeTab=()=>evaluate("!document.hidden && document.hasFocus()");
    assert.ok(await activeTab(),'Idle sample must keep the game visible and focused');
    const idleSampleMs=1000;
    await wait(idleSampleMs);
    const idle=await frameCounts();
    assert.ok(await activeTab(),'Game lost visibility or focus during idle sample');
    const pauseDelta=Object.fromEntries(Object.keys(steady).map(key=>[key,idle[key]-steady[key]]));
    assert.deepEqual(pauseDelta,{requests:0,callbacks:0,draws:0},'Paused browser scheduled or drew unnecessary frames');
    assert.deepEqual(await position(),paused,'Movement continued after pointer release');
    await enter();
    await wait(150);
    assert.deepEqual(await position(),paused,'Held movement leaked into resumed play');
    await key('keyUp','KeyW');
    await key('keyDown','KeyW');
    await retry(async()=>moved(await position(),paused),'Fresh W did not move after recapturing mouse');

    const beforeLeft=(await aim())[0];
    await arrow('keyDown','ArrowLeft');
    await retry(async()=> (await aim())[0]!==beforeLeft,'Left arrow did not turn the camera');
    // Keep movement and aim held through a real change of the active browser tab.
    const {targetId}=await send('Target.createTarget',{url:'about:blank',background:true});
    await send('Target.activateTarget',{targetId});
    await retry(()=>evaluate('document.hidden'),'Switching desktop tabs did not hide the game');
    await retry(async()=>!(await locked()) && !(await playing()),'Switching desktop tabs did not release the pointer and pause');
    const hiddenPose=await position();
    await send('Target.closeTarget',{targetId});
    await send('Page.bringToFront');
    await retry(activeTab,'Desktop game tab did not regain focus');
    assert.equal(await playing(),false,'Desktop game resumed on tab return without input');
    assert.deepEqual(await position(),hiddenPose,'World moved while the desktop tab was paused');
    await enter();
    await wait(180);
    assert.deepEqual(await position(),hiddenPose,'Held movement or aim leaked into play after a tab switch');
    await arrow('keyUp','ArrowLeft');
    await key('keyUp','KeyW');
    await key('keyDown','KeyW');
    await retry(async()=>moved(await position(),hiddenPose),'Fresh W did not move after switching tabs');
    await key('keyUp','KeyW');
    console.log('Browser desktop tab switch passed: play paused, pointer unlocked, held input cleared, and fresh movement worked after explicit resume.');
    await evaluate('document.exitPointerLock()');
    await retry(async()=>!(await locked()) && !(await playing()),'Pointer release did not reopen the menu');
    const saved=()=>evaluate("localStorage.getItem('ochre-reach:world:v1')");
    await tabTo('save');
    await evaluate(`document.querySelector('#save').addEventListener('click',e=>{
      window.keyboardSaved=e.isTrusted && e.detail===0;
    },{once:true})`);
    await menuKey('Enter',13);
    await retry(()=>evaluate('window.keyboardSaved===true'),'Keyboard Save did not activate');
    const original=await saved();
    assert.ok(original,'Keyboard save did not leave a snapshot');
    const replacement=Buffer.from(original,'base64');
    replacement.writeInt32LE((replacement.readInt32LE(20)+1)%4096,20);
    downloads=await mkdtemp(join(tmpdir(),'ochre-keyboard-restore-'));
    const fixture=join(downloads,'replacement.ocr');
    await writeFile(fixture,replacement);

    const dialogOpen=()=>evaluate("document.querySelector('#restore-dialog').open");
    await send('Page.setInterceptFileChooserDialog',{enabled:true});
    async function openRestore({waitForDialog=true}={}){
      await tabTo('restore');
      chooserNode=undefined;
      await menuKey('Enter',13);
      const backendNodeId=await retry(()=>chooserNode,'Keyboard Restore did not open a file chooser');
      await send('DOM.setFileInputFiles',{backendNodeId,files:[fixture]});
      if(!waitForDialog)return;
      await retry(dialogOpen,'Valid keyboard Restore did not open confirmation');
      assert.equal(await focused(),'restore-cancel','Confirmation must initially focus the safe action');
    }
    await openRestore();
    await menuKey('Enter',13);
    await retry(async()=>!(await dialogOpen()),'Enter did not cancel restore');
    assert.equal(await saved(),original,'Cancel changed the saved world');
    assert.equal(await focused(),'restore','Cancel did not return focus to Restore');

    await openRestore();
    await menuKey('Tab',9);
    assert.equal(await focused(),'restore-confirm','Tab did not reach Replace world');
    await menuKey('Enter',13);
    await retry(async()=>!(await dialogOpen()),'Enter did not close the confirmed restore');
    assert.equal(await saved(),replacement.toString('base64'),'Keyboard Replace did not commit the exact backup');
    console.log('Browser keyboard menu passed: Tab reached Restore, Cancel preserved the save and returned focus, and Replace restored exact bytes.');
    const beforePausedKeys=await voxels();
    await assertEditKeysIgnored(beforePausedKeys,'Paused menu');
    // Deliver a valid file through the chooser, but defer its asynchronous read.
    await evaluate(`(() => {
      const read=File.prototype.arrayBuffer;
      File.prototype.arrayBuffer=async function(){
        File.prototype.arrayBuffer=read;
        const bytes=await read.call(this);
        await new Promise(resolve=>{window.ochreFinishRestoreRead=resolve;});
        return bytes;
      };
    })()`);
    await openRestore({waitForDialog:false});
    await retry(()=>evaluate("typeof window.ochreFinishRestoreRead==='function'"),'Restore read did not reach its test barrier');
    assert.equal(await dialogOpen(),false);
    await enter();
    await evaluate('window.ochreFinishRestoreRead()');
    await retry(dialogOpen,'Delayed file did not open confirmation');
    await retry(async()=>!(await playing()) && !(await locked()),'Delayed Restore did not pause and release the mouse');
    assert.equal(await focused(),'restore-cancel','Delayed confirmation must initially focus Cancel');
    await assertEditKeysIgnored(beforePausedKeys,'Restore confirmation');
    await menuKey('Enter',13);
    await retry(async()=>!(await dialogOpen()),'Cancel did not close delayed confirmation');
    assert.equal(await playing(),false,'Cancel resumed play behind the menu');
    assert.equal(await voxels(),beforePausedKeys,'An edit key changed the island during confirmation');
    console.log('Browser restore input guard passed: modifiers and paused menus ignored edits, and a delayed backup paused active play before confirming.');


    const sensitivity=()=>evaluate("document.querySelector('#mouse-sensitivity')?.value");
    assert.equal(await sensitivity(),'1','First launch did not preserve normal mouse sensitivity');
    await tabTo('mouse-sensitivity');
    const tune=value=>evaluate(`(() => {
      const control=document.querySelector('#mouse-sensitivity');
      control.value=${JSON.stringify(value)};
      control.dispatchEvent(new Event('change',{bubbles:true}));
    })()`);
    const moveMouse=dx=>evaluate(`document.querySelector('#world').dispatchEvent(new PointerEvent(
      'pointermove',{pointerType:'mouse',movementX:${dx}}))`);
    for(const [setting,expected] of [['1',16],['0.5',8],['2',32]]){
      const originalSave=await saved();
      await tune(setting);
      assert.equal(await saved(),originalSave,'Changing sensitivity wrote the world save');
      await enter();
      const [yaw]=await aim();
      if(setting==='0.5'){
        await moveMouse(1);
        await wait(100);
        assert.equal((await aim())[0],yaw,'A half-step should wait for the next mouse move');
        await moveMouse(1);
        await retry(async()=> (await aim())[0]===(yaw+2)%4096,'Low sensitivity dropped fractional motion');
      }
      const [start]=await aim();
      await moveMouse(8);
      await retry(async()=> (await aim())[0]===(start+expected)%4096,`Unexpected mouse turn at ${setting}×`);
      await evaluate('document.exitPointerLock()');
      await retry(async()=>!(await locked()) && !(await playing()),'Sensitivity check did not return to menu');
    }
    await retry(()=>evaluate("document.querySelector('#game')?.hasAttribute('data-offline-ready')"),'Offline assets not ready for preference check');
    const worldBeforeReload=await saved();
    await send('Network.enable');
    await send('Network.emulateNetworkConditions',{offline:true,latency:0,downloadThroughput:0,uploadThroughput:0});
    await evaluate('window.ochreBeforeSensitivityReload=true');
    await send('Page.reload');
    await retry(async()=>!await evaluate('window.ochreBeforeSensitivityReload')&&await ready()&&await sensitivity()==='2',
      'Fast sensitivity did not survive offline reload');
    assert.equal(await saved(),worldBeforeReload);
    await evaluate("localStorage.setItem('ochre-reach:mouse-sensitivity:v1','unexpected')");
    await send('Page.reload');
    await retry(async()=>await ready()&&await sensitivity()==='1','Invalid preference did not fall back to Normal');
    console.log('Browser mouse sensitivity passed: all three turning speeds, fractional input, offline reload and invalid-value fallback.');
    assert.deepEqual(failures,[]);
    console.log('Browser desktop controls passed: pointer lock, keyboard move/release, mouse look, pause and fresh input.');
    console.log(`Visible paused browser (${idleSampleMs} ms): ${JSON.stringify(pauseDelta)}`);
  } else if(visual||printReference){
    // Sample before entering the island so physics have not advanced.
    const scene=await retry(()=>evaluate(`(${captureScene.toString()})()`),'Spawn view did not render');
    assert.deepEqual(failures,[]);
    if(printReference) console.log(JSON.stringify(scene));
    else {
      const reference=JSON.parse(await readFile(new URL('./spawn-visual-reference.json',import.meta.url),'utf8'));
      const comparison=differences(reference,scene);
      assert.ok(comparison.passed,`Spawn view changed: ${JSON.stringify(comparison)}`);
      console.log(`Spawn view matches reference (${scene.width}×${scene.height}; mean channel delta ${comparison.mean.toFixed(2)}, max ${comparison.max}).`);
    }
  } else {
  await tap('#enter');
  assert.equal(await evaluate("document.querySelector('#game').hasAttribute('data-playing')"),true);
  if(pacing){
    // Start a real touch through CDP so the game's normal pointer capture runs.
    await send('Input.dispatchTouchEvent',{type:'touchStart',touchPoints:[{x:60,y:360}]});
    await evaluate('startDrawPacing(...window.pacingFinger)');
    const report=await retry(()=>evaluate('window.drawPacing'),'Timed out waiting for 150 WebGL draws');
    await send('Input.dispatchTouchEvent',{type:'touchEnd',touchPoints:[]});
    assert.equal(report.hidden,false);
    assert.match(report.renderer,/SwiftShader/i);
    assert.equal(report.timestamps.length,150);
    const measured=report.timestamps.slice(29);
    const intervals=measured.slice(1).map((t,i)=>t-measured[i]);
    assert.ok(intervals.every(x=>Number.isFinite(x)&&x>0));
    const sorted=intervals.toSorted((a,b)=>a-b);
    const rank=p=>sorted[Math.ceil(sorted.length*p)-1];
    assert.deepEqual(failures,[]);
    console.log(JSON.stringify({
      scope:'WebGL draw call intervals, not displayed frames or GPU time',
      graphics:report.renderer,
      canvas:[report.width,report.height],warmup_intervals:29,
      intervals_ms:intervals,p50_ms:rank(.5),p95_ms:rank(.95),p99_ms:rank(.99),
    }));
  } else {
    await pauseAndResumeTouch();
    await retry(()=>evaluate(`(() => {
      const gl=document.querySelector('canvas').getContext('webgl2');
      const width=gl.drawingBufferWidth,height=gl.drawingBufferHeight;
      const pixels=new Uint8Array(width*height*4);
      gl.readPixels(0,0,width,height,gl.RGBA,gl.UNSIGNED_BYTE,pixels);
      const sky=gl.getParameter(gl.COLOR_CLEAR_VALUE);
      let visible=0;
      for(let y=1;y<10;y++)for(let x=1;x<12;x++){
        const offset=(Math.floor(height*y/10)*width+Math.floor(width*x/12))*4;
        if(pixels[offset+3]===255 && [0,1,2].some(i=>Math.abs(pixels[offset+i]-Math.round(sky[i]*255))>12))visible++;
      }
      return visible>=4;
    })()`),'Terrain did not render any non-sky pixels');
    assert.equal(await evaluate("document.querySelector('[data-block=\"4\"]').click();document.querySelector('[data-block=\"4\"]').getAttribute('aria-pressed')"),'true');
    await evaluate("document.querySelector('#save').click()");
    const startingSave=await evaluate("localStorage.getItem('ochre-reach:world:v1')");
    assert.ok(startingSave.length>20);
    // Save encoding v1 stores voxel IDs after its 28-byte header.
    const voxels = () => evaluate("atob(localStorage.getItem('ochre-reach:world:v1')).slice(28)");
    const beforeEdit=await voxels();
    // Aim high enough to miss the island. A rejected edit must stay silent.
    await send('Input.dispatchTouchEvent',{type:'touchStart',touchPoints:[{x:60,y:360}]});
    await send('Input.dispatchTouchEvent',{type:'touchMove',touchPoints:[{x:60,y:100}]});
    await send('Input.dispatchTouchEvent',{type:'touchEnd',touchPoints:[]});
    await wait(100);
    await tap('[data-edit="0"]');
    await evaluate("document.querySelector('#save').click()");
    assert.equal(await voxels(),beforeEdit);
    assert.equal(await sounds(),0);
    // Restore the initial pitch, then use the existing downward edit gesture.
    await send('Input.dispatchTouchEvent',{type:'touchStart',touchPoints:[{x:60,y:100}]});
    await send('Input.dispatchTouchEvent',{type:'touchMove',touchPoints:[{x:60,y:360}]});
    await send('Input.dispatchTouchEvent',{type:'touchEnd',touchPoints:[]});
    await wait(100);
    await send('Input.dispatchTouchEvent',{type:'touchStart',touchPoints:[{x:60,y:120}]});
    await send('Input.dispatchTouchEvent',{type:'touchMove',touchPoints:[{x:60,y:350}]});
    await send('Input.dispatchTouchEvent',{type:'touchEnd',touchPoints:[]});
    await wait(100);
    const beforeUnsaved=await evaluate("localStorage.getItem('ochre-reach:world:v1')");
    // Delay the edit's debounce so success cannot come from reloading a save.
    await evaluate(`(() => {
      const timeout=window.setTimeout;
      try {
        window.setTimeout=(callback,delay,...args)=>timeout(callback,delay===450?60_000:delay,...args);
        document.querySelector('[data-edit="0"]').click();
      } finally { window.setTimeout=timeout; }
      const canvas=document.querySelector('canvas');
      const gl=canvas.getContext('webgl2');
      window.ochreLoss=gl.getExtension('WEBGL_lose_context');
      if(!window.ochreLoss)throw new Error('Context-loss extension unavailable');
      window.ochreLoss.loseContext();
    })()`);
    await retry(()=>evaluate("document.querySelector('#enter').disabled && !document.querySelector('#game').hasAttribute('data-playing')"),'Graphics loss did not pause and disable entry');
    assert.equal(await evaluate("localStorage.getItem('ochre-reach:world:v1')"),beforeUnsaved);
    assert.ok(await evaluate("!document.querySelector('#save').disabled && !document.querySelector('#backup').disabled"));
    await evaluate("window.ochreLoss.restoreContext()");
    await retry(ready,'Graphics did not recover');
    await retry(()=>evaluate(`(${captureScene.toString()})()`),'Terrain did not redraw after graphics recovery');
    assert.equal(await evaluate("localStorage.getItem('ochre-reach:world:v1')"),beforeUnsaved);
    await evaluate("document.querySelector('#save').click()");
    const afterEdit=await voxels();
    assert.notEqual(afterEdit,beforeEdit,'Unsaved edit was lost during graphics recovery');
    assert.equal([...afterEdit].filter((v,i)=>v!==beforeEdit[i]).length,1);
    assert.equal(await sounds(),1);
    const resumed=()=>evaluate("document.querySelector('#game').hasAttribute('data-playing')");
    const center=await centerOf('#enter');
    await send('Input.dispatchTouchEvent',{type:'touchStart',touchPoints:[center]});
    assert.equal(await resumed(),false,'Touch resumed before release');
    await send('Input.dispatchTouchEvent',{type:'touchCancel',touchPoints:[]});
    assert.equal(await resumed(),false,'Cancelled touch resumed the game');
    await send('Input.dispatchTouchEvent',{type:'touchStart',touchPoints:[center]});
    await send('Input.dispatchTouchEvent',{type:'touchMove',touchPoints:[{...center,x:center.x+28}]});
    await send('Input.dispatchTouchEvent',{type:'touchMove',touchPoints:[center]});
    await send('Input.dispatchTouchEvent',{type:'touchEnd',touchPoints:[]});
    assert.equal(await resumed(),false,'Dragging on the button resumed the game');
    // Use Chromium's touch input rather than calling the click handler directly.
    await tap('#enter');
    await retry(resumed,'Game did not resume on the first tap after graphics recovery');
    await evaluate('window.__ochreBeforeReload = true');
    await send('Page.reload');
    await retry(()=>evaluate("!window.__ochreBeforeReload && document.querySelector('#enter')?.disabled === false"),'Game did not reload');
    assert.equal(await evaluate("document.querySelector('#status').textContent"),'Local world restored.');
    await evaluate("document.querySelector('#save').click()");
    assert.equal(await voxels(),afterEdit);
    await retry(()=>evaluate("document.querySelector('#game')?.hasAttribute('data-offline-ready')"),'Offline assets did not cache');
    if(loopback){
      // Simulate an incomplete rollout without requesting any fake assets on Pages.
      // Omit the old hashed assets: pruning before replacement would break offline.
      await evaluate(`(async()=>{
        try{
          const {active,scope}=await navigator.serviceWorker.ready;
          const cache=await caches.open('ochre-reach:static:v1:'+scope);
          const wasm=new URL('game.wasm',scope).href;
          const missing=new URL('_astro/ochre-test-missing-rollout.js',scope).href;
          if((await fetch(missing)).status!==404)throw new Error('Missing rollout asset must return 404');
          const snapshot=async()=>Promise.all((await cache.keys()).map(async request=>[
            request.url, new Uint8Array(await (await cache.match(request)).arrayBuffer()),
          ]));
          const before=new Map(await snapshot());
          if(!before.has(scope)||!before.has(wasm)||![...before.keys()].some(url=>url.startsWith(scope+'_astro/')))
            throw new Error('Original offline bundle was not fully cached');
          const channel=new MessageChannel();
          const reply=await new Promise(resolve=>{
            const timer=setTimeout(()=>resolve('timeout'),5000);
            channel.port1.onmessage=({data})=>{clearTimeout(timer);resolve(data);};
            active.postMessage({type:'cache-assets',urls:[scope,wasm,missing]},[channel.port2]);
          });
          channel.port1.close();
          if(reply!=='unavailable')throw new Error('Failed refresh reported '+reply);
          const after=await snapshot();
          if(after.length!==before.size||after.some(([url,bytes])=>{
            const original=before.get(url);
            return !original||original.length!==bytes.length||bytes.some((byte,i)=>byte!==original[i]);
          }))throw new Error('Failed refresh changed the cached bundle');
          window.ochreRefreshResult='preserved';
        }catch(error){window.ochreRefreshResult=error.message;}
      })();void 0`);
      assert.equal(await retry(()=>evaluate('window.ochreRefreshResult'),'Offline refresh check timed out'),'preserved');
    }
    const savedWorld=()=>evaluate("localStorage.getItem('ochre-reach:world:v1')");
    const beforeCutover=rollout?await savedWorld():null;
    if(rollout){
      const release=()=>evaluate('document.documentElement.dataset.testRelease');
      assert.equal(await release(),'1');
      rollout.advance();
      await send('Page.reload');
      await retry(async()=>await release()==='2'&&await ready(),'Updated game did not boot online');
      await retry(()=>evaluate("document.querySelector('#game')?.hasAttribute('data-offline-ready')"),'Updated offline assets did not cache');
      const assets=await retry(async()=>{
        await evaluate(`(async()=>{
          const {scope}=await navigator.serviceWorker.ready;
          const cache=await caches.open('ochre-reach:static:v1:'+scope);
          window.ochreCutoverAssets=(await cache.keys()).map(request=>new URL(request.url).pathname);
        })();void 0`);
        return evaluate('window.ochreCutoverAssets');
      },'Updated offline cache could not be inspected');
      assert.ok(assets.some(path=>path.includes('/_astro/v2/')),'Updated assets are not in the offline cache');
      assert.ok(!assets.some(path=>path.includes('/_astro/v1/')),'Obsolete assets remain after a complete update');
    }
    await send('Network.enable');
    await send('Network.emulateNetworkConditions',{offline:true,latency:0,downloadThroughput:0,uploadThroughput:0});
    await evaluate('window.__ochreBeforeReload = true');
    await send('Page.reload');
    await retry(()=>evaluate("!window.__ochreBeforeReload && document.querySelector('#enter')?.disabled === false"),'Game did not boot offline');
    assert.equal(await evaluate("document.querySelector('#status').textContent"),'Local world restored.');
    await evaluate("document.querySelector('#save').click()");
    assert.equal(await voxels(),afterEdit);
    if(rollout){
      assert.equal(await evaluate('document.documentElement.dataset.testRelease'),'2','Offline fallback did not load the updated release');
      assert.equal((await savedWorld())===beforeCutover,true,'Updated release changed the saved world bytes');
      console.log('Complete offline update replaced the old assets and reopened the edited world offline.');
    }else if(loopback)console.log('Incomplete offline update preserved the cached bundle and edited world.');
    await tap('#enter');
    await wait(100);
    await tap('[data-edit="1"]');
    const afterPlace=await retry(async()=>{
      const edited=await voxels();
      return edited!==afterEdit&&edited;
    },'Placing a block offline did not change the saved voxels');
    assert.equal([...afterPlace].filter((v,i)=>v!==afterEdit[i]).length,1);
    assert.equal(await sounds(),1);
    await tap('#sound');
    assert.equal(await evaluate("document.querySelector('#sound').getAttribute('aria-pressed')"),'false');
    await tap('[data-edit="0"]');
    await retry(async()=>await voxels()===afterEdit,'Muted edit did not update the world');
    assert.equal(await sounds(),1);
    downloads=await mkdtemp(join(tmpdir(),'ochre-download-'));
    await send('Browser.setDownloadBehavior',{behavior:'allow',downloadPath:downloads});
    if(loopback){
      const storedBeforeDenial=await savedWorld();
      const backupPath=join(downloads,'ochre-reach.ocr');
      await evaluate(`window.ochreNormalSaveWrite=Storage.prototype.setItem;
        Storage.prototype.setItem=function(key,value){
          if(key==='ochre-reach:world:v1')throw new DOMException('test quota','QuotaExceededError');
          return window.ochreNormalSaveWrite.call(this,key,value);
        }`);
      try {
        await tap('[data-edit="1"]');
        await evaluate("document.querySelector('#save').click()");
        assert.equal(await savedWorld(),storedBeforeDenial,'Failed browser save changed the stored bytes');
        assert.match(await evaluate("document.querySelector('#status').textContent"),
          /Use Backup to download your current island/, 'A failed save should point players to Backup');
        await tap('#backup');
        const unsaved=await retry(()=>readFile(backupPath),'Unsaved edit did not download');
        assert.equal(unsaved.length,55324);
        assert.equal(unsaved.toString('ascii',0,4),'OCR1');
        assert.deepEqual(unsaved.subarray(28),Buffer.from(afterPlace,'latin1'),
          'Backup did not include the new unsaved block');
        assert.equal(await savedWorld(),storedBeforeDenial);
        await rename(backupPath,join(downloads,'unsaved-after-quota.ocr'));
      } finally {
        await evaluate("Storage.prototype.setItem=window.ochreNormalSaveWrite");
      }
      await tap('[data-edit="0"]');
      await evaluate("document.querySelector('#save').click()");
      assert.equal(await voxels(),afterEdit,'World did not save again after storage was restored');
      console.log('Browser save failure pointed to Backup, which downloaded the unsaved block offline.');
    }
    // The download comes from the in-memory world, not local storage or the network.
    await evaluate("document.querySelector('#save').click()");
    const liveSave=await evaluate("localStorage.getItem('ochre-reach:world:v1')");
    assert.notEqual(liveSave,startingSave);
    await evaluate(`localStorage.setItem('ochre-reach:world:v1',${JSON.stringify(startingSave)})`);
    await tap('#backup');
    const backup=await retry(()=>readFile(join(downloads,'ochre-reach.ocr')),'Offline backup did not download');
    assert.equal(backup.length,55324);
    assert.equal(backup.toString('ascii',0,4),'OCR1');
    assert.deepEqual(backup,Buffer.from(liveSave,'base64'));
    assert.equal(await evaluate("localStorage.getItem('ochre-reach:world:v1')"),startingSave);
    // Reopen the pause screen with the old local save, then restore while offline.
    await evaluate('window.__ochreBeforeReload = true');
    await send('Page.reload');
    await retry(()=>evaluate("!window.__ochreBeforeReload && document.querySelector('#restore')?.disabled===false"),'Restore screen did not load offline');
    assert.equal(await evaluate("document.querySelector('#sound').getAttribute('aria-pressed')"),'false',
      'Mute did not survive offline reload');
    const saved=()=>evaluate("localStorage.getItem('ochre-reach:world:v1')");
    assert.equal(await saved(),startingSave);
    await evaluate("window.ochreOriginalPreferenceWrite=Storage.prototype.setItem;Storage.prototype.setItem=()=>{throw new Error('test preference write denial')}");
    try {
      await tap('#sound');
      assert.equal(await evaluate("document.querySelector('#sound').getAttribute('aria-pressed')"),'true',
        'The Sound button did not work when preference writes were blocked');
      await tap('#sound');
      assert.equal(await evaluate("document.querySelector('#sound').getAttribute('aria-pressed')"),'false');
    } finally {
      await evaluate("Storage.prototype.setItem=window.ochreOriginalPreferenceWrite");
    }
    assert.equal(await saved(),startingSave,'Changing sound altered the world save');
    console.log('Browser sound preference passed: mute survived an offline reload and blocked storage did not disable the toggle.');
    const chooseBackup=async name=>{
      const {root:{nodeId}}=await send('DOM.getDocument');
      const input=await send('DOM.querySelector',{nodeId,selector:'#restore-file'});
      await send('DOM.setFileInputFiles',{nodeId:input.nodeId,files:[join(downloads,name)]});
    };
    const corrupt=Buffer.from(backup);
    corrupt[28]=255;
    await writeFile(join(downloads,'corrupt.ocr'),corrupt);
    await chooseBackup('corrupt.ocr');
    await retry(()=>evaluate("document.querySelector('#status').textContent.includes('Not a valid world backup')"),'Corrupt backup was not rejected');
    assert.equal(await saved(),startingSave);
    const confirmOpen=()=>evaluate("document.querySelector('#restore-dialog').open");
    assert.equal(await confirmOpen(),false);
    await chooseBackup('ochre-reach.ocr');
    await retry(confirmOpen,'Valid backup did not ask for confirmation');
    await tap('#restore-cancel');
    assert.equal(await saved(),startingSave);
    assert.equal(await confirmOpen(),false);

    await chooseBackup('ochre-reach.ocr');
    await retry(confirmOpen,'Restore confirmation did not reopen');
    await evaluate("window.ochreSetItem=Storage.prototype.setItem;Storage.prototype.setItem=function(){throw new Error('test storage denial')}");
    await tap('#restore-confirm');
    assert.equal(await saved(),startingSave);
    assert.equal(await confirmOpen(),true,'Storage denial should keep the chosen backup open for retry');
    assert.match(await evaluate("document.querySelector('#restore-error').textContent"),/not changed.*try again/i);
    await evaluate("Storage.prototype.setItem=window.ochreSetItem;document.querySelector('#save').click()");
    assert.equal(await saved(),startingSave, 'Storage denial must preserve the live world too');

    // A separate top-level page opens the old save in the same browser profile.
    const {targetId}=await send('Target.createTarget',{url:'about:blank',background:true});
    const {sessionId}=await send('Target.attachToTarget',{targetId,flatten:true});
    const stale=expression=>evaluate(expression,sessionId);
    await send('Page.navigate',{url:base},sessionId);
    await retry(()=>stale("document.querySelector('#save')?.disabled===false"),'Second tab did not load the old save');
    assert.equal(await stale("localStorage.getItem('ochre-reach:world:v1')"),startingSave);
    await tap('#restore-confirm');
    assert.equal(await confirmOpen(),false);
    assert.equal(await saved(),liveSave);
    console.log('Browser backup retry restored the same selected file after a denied write.');
    await stale("document.querySelector('#save').click()");
    assert.ok((await saved())===liveSave,'An older tab overwrote the restored world');
    assert.match(await stale("document.querySelector('#status').textContent"),/another tab/);
    const {root:{nodeId}}=await send('DOM.getDocument',{},sessionId);
    const input=await send('DOM.querySelector',{nodeId,selector:'#restore-file'},sessionId);
    // A stale restore must also leave both worlds untouched.
    const oldBackup=join(downloads,'earlier.ocr');
    await writeFile(oldBackup,Buffer.from(startingSave,'base64'));
    await send('DOM.setFileInputFiles',{nodeId:input.nodeId,files:[oldBackup]},sessionId);
    await retry(()=>stale("document.querySelector('#restore-dialog').open"),'Second tab did not offer to restore');
    await stale("document.querySelector('#restore-confirm').click()");
    assert.ok((await saved())===liveSave,'A stale restore overwrote the newer save');
    assert.match(await stale("document.querySelector('#status').textContent"),/another tab/);
    // The old tab can still export its untouched live world.
    await rename(join(downloads,'ochre-reach.ocr'),join(downloads,'island-before-clear.ocr'));
    await stale("document.querySelector('#backup').click()");
    assert.deepEqual(await retry(()=>readFile(join(downloads,'ochre-reach.ocr')),'Older tab could not back up'),Buffer.from(startingSave,'base64'));
    await send('Target.closeTarget',{targetId});
    assert.equal(await confirmOpen(),false);
    await evaluate('window.__ochreBeforeReload = true');
    await send('Page.reload');
    await retry(()=>evaluate("!window.__ochreBeforeReload && document.querySelector('#save')?.disabled===false"),'Restored backup did not reload offline');
    await evaluate("document.querySelector('#save').click()");
    assert.equal(await saved(),liveSave);
    if(nativeBackup){
      // Use the actual visible button and the file chooser it opens. The process is
      // offline and must still be on our loopback fixture before receiving the file.
      assert.equal(await evaluate('location.origin'),new URL(base).origin);
      const expected=nativeBackup.toString('base64');
      assert.notEqual(expected,liveSave,'Native fixture must differ from the current browser world');
      const fixture=join(downloads,'native-desktop.ocr');
      await writeFile(fixture,nativeBackup);
      await send('Page.setInterceptFileChooserDialog',{enabled:true});
      await tap('#restore');
      const backendNodeId=await retry(()=>chooserNode,'Restore button did not open a file chooser');
      await send('DOM.setFileInputFiles',{backendNodeId,files:[fixture]});
      await retry(confirmOpen,'Native desktop export did not ask for confirmation');
      await tap('#restore-confirm');
      assert.equal(await saved(),expected,'Restore did not commit the exact native snapshot');
      await evaluate('window.__ochreBeforeReload = true');
      await send('Page.reload');
      await retry(()=>evaluate("!window.__ochreBeforeReload && document.querySelector('#save')?.disabled===false"),'Native snapshot did not reload offline');
      await evaluate("document.querySelector('#save').click()");
      assert.equal(await saved(),expected,'Offline startup did not load the native snapshot');
      console.log('Native desktop export restored through the browser UI and saved byte-for-byte after offline reload.');
    }
    // Corrupt only this disposable profile, while the game is offline.
    await writeFile(join(downloads,'recovery-fixture.ocr'),backup);
    const recoveryKey='ochre-reach:world:v1:unreadable';
    const recovery=()=>evaluate(`localStorage.getItem(${JSON.stringify(recoveryKey)})`);
    const status=()=>evaluate("document.querySelector('#status').textContent");
    async function reopenWithUnreadable(value) {
      await evaluate(`localStorage.setItem('ochre-reach:world:v1',${JSON.stringify(value)});window.__ochreBeforeReload=true`);
      await send('Page.reload');
      await retry(()=>evaluate("!window.__ochreBeforeReload && document.querySelector('#save')?.disabled===false"),'Unreadable-save fallback did not boot offline');
      assert.match(await status(),/Could not restore/);
      assert.ok((await saved())===value,'Startup must not change the unreadable data');
    }
    const unreadable='not base64 !';
    await reopenWithUnreadable(unreadable);
    assert.equal(await recovery(),null,'No unrelated recovery data should exist yet');
    // A real downward touch gesture lets a block break trigger normal autosave.
    await tap('#enter');
    await send('Input.dispatchTouchEvent',{type:'touchStart',touchPoints:[{x:60,y:120}]});
    await send('Input.dispatchTouchEvent',{type:'touchMove',touchPoints:[{x:60,y:350}]});
    await send('Input.dispatchTouchEvent',{type:'touchEnd',touchPoints:[]});
    await wait(100);
    await evaluate("document.querySelector('[data-edit=\"0\"]').click()");
    await retry(async()=>await saved()!==unreadable,'Block edit did not autosave');
    assert.equal(await recovery(),unreadable,'The first autosave did not preserve the original unreadable value');
    const editedFallback=Buffer.from(await saved(),'base64');
    const spawn=Buffer.from(startingSave,'base64');
    assert.equal(editedFallback.toString('ascii',0,4),'OCR1');
    assert.equal([...editedFallback.subarray(28)].filter((v,i)=>v!==spawn[i+28]).length,1);

    const invalidSnapshot=corrupt.toString('base64');
    await reopenWithUnreadable(invalidSnapshot);
    await evaluate("document.querySelector('#save').click()");
    assert.ok((await saved())===invalidSnapshot,'Saving overwrote unreadable data when the recovery slot was occupied');
    assert.equal(await recovery(),unreadable,'Saving replaced the earlier recovery copy');
    await chooseBackup('recovery-fixture.ocr');
    await retry(confirmOpen,'Restore did not open on the fallback world');
    if(loopback)await evaluate(`document.querySelector('#restore-dialog').addEventListener('close',event=>{
      // Preserve the browser's close notification, but deliver it after the next
      // file has opened the dialog to exercise an otherwise intermittent order.
      event.stopImmediatePropagation();
      window.ochreRestoreClose=()=>event.target.dispatchEvent(new Event(event.type));
    },{capture:true,once:true})`);
    await evaluate("document.querySelector('#restore-confirm').click()");
    assert.ok((await saved())===invalidSnapshot,'Restore bypassed the occupied recovery slot');
    assert.equal(await recovery(),unreadable,'Restore replaced the earlier recovery copy');

    // Simulate denial of the recovery write without disabling the normal save key.
    await evaluate(`localStorage.removeItem(${JSON.stringify(recoveryKey)});
      window.originalSetItem=Storage.prototype.setItem;
      Storage.prototype.setItem=function(key,value){
        if(key===${JSON.stringify(recoveryKey)})throw new DOMException('test quota','QuotaExceededError');
        return originalSetItem.call(this,key,value);
      }`);
    await evaluate("document.querySelector('#save').click()");
    assert.ok((await saved())===invalidSnapshot,'The original save changed despite a denied recovery write');
    assert.equal(await recovery(),null);
    await evaluate("Storage.prototype.setItem=window.originalSetItem");
    await chooseBackup('recovery-fixture.ocr');
    await retry(confirmOpen,'Restore did not reopen after resolving storage denial');
    if(loopback){
      await retry(()=>evaluate("typeof window.ochreRestoreClose==='function'"),'First restore did not dispatch close');
      await evaluate('window.ochreRestoreClose()');
      assert.equal(await confirmOpen(),true);
    }
    await evaluate("document.querySelector('#restore-confirm').click()");
    assert.ok((await saved())===liveSave,'Valid backup was not restored after preserving the unreadable value');
    assert.ok((await recovery())===invalidSnapshot,'Restore did not preserve the exact unreadable snapshot');
    console.log('Unreadable local save protection passed: autosave copied the original, blocked replacement preserved both values, and restore kept the original bytes.');

    if(loopback && !cutover && !nativeBackup){
      // Clear only the localhost origin in the test launcher’s disposable profile.
      const origin=new URL(base).origin;
      assert.equal(await evaluate('location.origin'),origin);
      await send('Page.navigate',{url:'about:blank'});
      await retry(()=>evaluate("location.href==='about:blank'"),'Test page did not leave the origin before clearing');
      await send('Storage.clearDataForOrigin',{origin,storageTypes:'all'});
      await send('Network.emulateNetworkConditions',{offline:false,latency:0,downloadThroughput:-1,uploadThroughput:-1});
      await send('Page.navigate',{url:base});
      await retry(ready,'Game did not reopen after clearing site data');
      assert.equal(await saved(),null,'Clearing site data did not remove the browser save');
      assert.equal(await recovery(),null,'Clearing site data did not remove the in-browser recovery copy');
      assert.deepEqual(await readFile(join(downloads,'island-before-clear.ocr')),backup);
      await chooseBackup('island-before-clear.ocr');
      await retry(confirmOpen,'Downloaded backup did not open after clearing site data');
      await tap('#restore-confirm');
      assert.ok((await saved())===liveSave,'Downloaded backup did not restore the exact edited world');
      console.log('Downloaded backup restored the exact edited island after clearing site data.');
    }

    await send('Emulation.setDeviceMetricsOverride',{width:320,height:740,deviceScaleFactor:1,mobile:true});
    await retry(()=>evaluate("innerWidth===320"),'Narrow view did not resize');
    assert.ok(await evaluate("document.querySelector('#backup').getBoundingClientRect().right <= innerWidth"));
    assert.deepEqual(failures,[]);
    console.log('Browser smoke passed: WASM boot, WebGL 2, touch entry, visible terrain, block edit, graphics reset with unsaved edit, saves, online/offline reload, edit audio scheduling, and exact offline backup, guarded restore, and stale-tab save protection.');
  }
  }
} finally {
  socket?.close();
  rollout?.close();
  try { await browser.close(); } finally {
    if(downloads) await rm(downloads,{recursive:true,force:true,maxRetries:3});
  }
}
