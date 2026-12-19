const storage=()=>'ochre-reach:static:v1:'+self.registration.scope;
const base=new URL(self.registration.scope);
const allowed=url=>url.origin===base.origin&&(
  url.pathname===base.pathname||url.pathname===base.pathname+'game.wasm'||
  url.pathname.startsWith(base.pathname+'_astro/')
);
self.addEventListener('install',event=>event.waitUntil(self.skipWaiting()));
self.addEventListener('activate',event=>event.waitUntil(self.clients.claim()));
self.addEventListener('message',event=>{
  if(event.data?.type!=='cache-assets'||!Array.isArray(event.data.urls)||!event.source?.url)return;
  if(!allowed(new URL(event.source.url)))return;
  event.waitUntil((async()=>{
    const urls=[...new Set(event.data.urls)].filter(item=>typeof item==='string'&&allowed(new URL(item)));
    const cache=await caches.open(storage());
    await cache.addAll(urls);
    for(const request of await cache.keys())if(!urls.includes(request.url))await cache.delete(request);
    event.ports[0]?.postMessage('cached');
  })().catch(()=>event.ports[0]?.postMessage('unavailable')));
});
self.addEventListener('fetch',event=>{
  const {request}=event;
  const url=new URL(request.url);
  if(request.method!=='GET'||!allowed(url))return;
  event.respondWith(fetch(request).catch(async()=>{
    const cache=await caches.open(storage());
    return (await cache.match(request))||Response.error();
  }));
});
