import assert from 'node:assert/strict';
import {test} from 'node:test';
import {access,mkdtemp,readFile,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {launchChromium} from './chromium-launch.mjs';

test('missing Chromium executable fails promptly without retrying',async()=>{
  const root=await mkdtemp(join(tmpdir(),'ochre-test-launch-'));
  try {
    const warnings=[];
    await assert.rejects(launchChromium({
      executable:join(root,'missing-chromium'),timeoutMs:1000,warn:x=>warnings.push(x),
    }),/attempt 1\/2: .*ENOENT/);
    assert.deepEqual(warnings,[]);
  } finally { await rm(root,{recursive:true,force:true}); }
});

test('reports startup stderr, retries one fresh profile and removes the profiles',async()=>{
  const root=await mkdtemp(join(tmpdir(),'ochre-test-launch-'));
  try {
    const tried=join(root,'tried');
    const notices=[];
    const code=`
      const fs=require('node:fs'),path=require('node:path');
      const dir=process.argv.find(x=>x.startsWith('--user-data-dir=')).split('=').at(-1);
      const tried=${JSON.stringify(tried)};
      if(!fs.existsSync(tried)){
        fs.writeFileSync(tried,dir);
        console.error('test startup failure');
        process.exit(42);
      }
      fs.appendFileSync(tried,'\\n'+dir);
      fs.writeFileSync(path.join(dir,'DevToolsActivePort'),'43123\\n');
      setInterval(()=>{},100);
    `;
    const browser=await launchChromium({
      executable:process.execPath,args:['-e',code,'--'],timeoutMs:2000,warn:x=>notices.push(x),
    });
    try {
      assert.equal(browser.port,43123);
      assert.equal(notices.length,1);
      assert.match(notices[0],/code=42/);
      assert.match(notices[0],/test startup failure/);
    } finally { await browser.close(); }
    const dirs=await readFile(tried,'utf8');
    const [first,second]=dirs.split('\n');
    assert.notEqual(first,second);
    await assert.rejects(access(first),{code:'ENOENT'});
    await assert.rejects(access(second),{code:'ENOENT'});
  } finally { await rm(root,{recursive:true,force:true}); }
});

test('bounds an unresponsive launch and names the missing endpoint',async()=>{
  await assert.rejects(launchChromium({
    executable:process.execPath,args:['-e','setInterval(()=>{},100)','--'],
    timeoutMs:150,attempts:1,
  }),/no DevTools endpoint after 150 ms/);
});
