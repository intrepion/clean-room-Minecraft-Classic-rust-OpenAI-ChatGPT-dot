import {spawn} from 'node:child_process';
import {mkdtemp,readFile,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {setTimeout as wait} from 'node:timers/promises';

const flags=[
  '--headless=new','--no-first-run','--no-default-browser-check',
  '--disable-background-networking','--use-gl=angle','--use-angle=swiftshader',
  '--enable-unsafe-swiftshader','--remote-debugging-port=0',
];

export async function launchChromium({
  executable=process.env.CHROMIUM || 'chromium',
  args=flags, timeoutMs=10_000, attempts=2, warn=console.warn,
}={}) {
  const failures=[];
  for(let i=1;i<=attempts;i++){
    const dir=await mkdtemp(join(tmpdir(),'ochre-browser-'));
    const browser=spawn(executable,[...args,`--user-data-dir=${dir}`,'about:blank'],
      {stdio:['ignore','ignore','pipe']});
    let stderr='',spawnError=null;
    let stopped=false;
    const closed=new Promise(resolve=>{
      browser.once('close',()=>{stopped=true;resolve();});
    });
    browser.once('error',error=>{spawnError=error;});
    browser.stderr.setEncoding('utf8');
    browser.stderr.on('data',chunk=>{stderr=(stderr+chunk).slice(-4096);});

    async function close(){
      if(!stopped && browser.pid){
        browser.kill('SIGTERM');
        const timer=setTimeout(()=>browser.kill('SIGKILL'),1000).unref();
        try { await closed; } finally { clearTimeout(timer); }
      } else await closed;
      await rm(dir,{recursive:true,force:true,maxRetries:3});
    }

    const start=performance.now();
    let reason=`no DevTools endpoint after ${timeoutMs} ms`;
    while(performance.now()-start < timeoutMs){
      if(spawnError || browser.exitCode!==null || browser.signalCode!==null || stopped){
        reason=spawnError?.message || `process exited (code=${browser.exitCode}, signal=${browser.signalCode})`;
        break;
      }
      try {
        const hint=await readFile(join(dir,'DevToolsActivePort'),'utf8');
        const token=hint.split(/\r?\n/)[0];
        const port=Number(token);
        if(/^\d+$/.test(token) && port>=1 && port<=65535)
          return {port,close};
        reason='DevToolsActivePort was present but did not contain a valid port';
      } catch(error) {
        if(error.code!=='ENOENT'){reason=error.message;break;}
      }
      await wait(50);
    }
    await close();
    const diagnostic=`Chromium startup attempt ${i}/${attempts}: ${reason}`+
      (stderr.trim() ? `\nChromium stderr (tail):\n${stderr.trim()}` : '');
    failures.push(diagnostic);
    if(spawnError || i===attempts) break;
    warn(diagnostic);
  }
  throw new Error(failures.join('\n'));
}
