export async function cacheOffline(root) {
  if (!('serviceWorker' in navigator) || !navigator.onLine) return;
  const wasm = new URL(root.dataset.wasm,location.href);
  const home = new URL('./',wasm);
  await navigator.serviceWorker.register(new URL('offline.js',home));
  const {active} = await navigator.serviceWorker.ready;
  const prefix = new URL('_astro/',home).href;
  const assets = performance.getEntriesByType('resource').map(x=>x.name).filter(url=>url.startsWith(prefix));
  const channel = new MessageChannel();
  channel.port1.onmessage = ({data}) => {
    if(data==='cached')root.dataset.offlineReady='';
    channel.port1.close();
  };
  active?.postMessage({type:'cache-assets',urls:[home.href,wasm.href,...assets]},[channel.port2]);
}
