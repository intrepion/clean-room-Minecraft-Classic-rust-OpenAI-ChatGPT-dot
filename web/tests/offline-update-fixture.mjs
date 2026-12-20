// Two local releases of the production build, sharing an origin and save format.
import {once} from 'node:events';
import {readFile,readdir} from 'node:fs/promises';
import {createServer} from 'node:http';

const dist=new URL('../dist/',import.meta.url);
const mount='/clean-room-Minecraft-Classic-rust-OpenAI-ChatGPT-dot/';
const types={'.js':'application/javascript','.css':'text/css','.wasm':'application/wasm'};
export async function serveOfflineUpdate(){
  const html=await readFile(new URL('index.html',dist),'utf8');
  if(!html.includes(mount+'_astro/'))throw new Error('Build with PAGES_BASE='+mount);
  const core=new Map(await Promise.all(['game.wasm','offline.js'].map(async name=>[
    name,await readFile(new URL(name,dist)),
  ])));
  const assets=new Map(await Promise.all((await readdir(new URL('_astro/',dist),{withFileTypes:true}))
    .filter(entry=>entry.isFile()).map(async ({name})=>[name,await readFile(new URL('_astro/'+name,dist))])));
  const pages=[1,2].map(version=>html.replace('<html ',`<html data-test-release="${version}" `)
    .replaceAll(mount+'_astro/',mount+`_astro/v${version}/`));
  let version=1;
  const server=createServer((req,res)=>{
    const route=new URL(req.url,'http://127.0.0.1').pathname.slice(mount.length);
    const prefix=`_astro/v${version}/`;
    const body=req.url.startsWith(mount)
      ? route===''?pages[version-1]:core.get(route)??(route.startsWith(prefix)?assets.get(route.slice(prefix.length)):null)
      : null;
    if(body==null){res.writeHead(404).end();return;}
    res.writeHead(200,{'Content-Type':route===''?'text/html':types[route.slice(route.lastIndexOf('.'))]??'application/octet-stream',
      'Cache-Control':'no-store'}).end(body);
  });
  server.listen(0,'127.0.0.1');
  await once(server,'listening');
  return {
    url:`http://127.0.0.1:${server.address().port}${mount}`,
    advance(){version=2;},
    close(){server.close();server.closeAllConnections();},
  };
}
