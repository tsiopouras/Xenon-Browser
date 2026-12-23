// partition.js in a Chromium without its own storage partitioning, like Android's web view. node test/partition.cjs
const {chromium} = require('playwright'), http = require('http'), fs = require('fs'), path = require('path');
const JS = fs.readFileSync(path.join(__dirname, '../app/src/main/assets/partition.js'), 'utf8');
const WRITE = `(async()=>{localStorage.a='1';localStorage.setItem('b','2');sessionStorage.s='3';await new Promise((y,n)=>{const r=indexedDB.open('d',1);r.onupgradeneeded=()=>r.result.createObjectStore('x').put('4','k');r.onsuccess=y;r.onerror=n});await (await caches.open('c')).put('/q',new Response('5'));const d=await navigator.storage.getDirectory();await d.getFileHandle('f',{create:true})})()`;
const READ = `(async()=>{const db=(await indexedDB.databases()).map(d=>d.name),idb=db.includes('d')?await new Promise(y=>{const r=indexedDB.open('d');r.onsuccess=()=>{const g=r.result.transaction('x').objectStore('x').get('k');g.onsuccess=()=>y(r.result.name+g.result)}}):'';const f=[];for await(const n of (await navigator.storage.getDirectory()).keys())f.push(n);
return JSON.stringify([localStorage.a??null,localStorage.getItem('b'),localStorage.length,Object.keys(localStorage).sort().join(),'a' in localStorage,sessionStorage.s??null,idb,await (await caches.match('/q'))?.text()??null,(await caches.keys()).join(),f.join(),new BroadcastChannel('z').name,localStorage instanceof Storage])})()`;
(async () => {
  const srv = http.createServer((q, r) => { r.setHeader('content-type', 'text/html'); r.end(q.url === '/in' ? 'in' : '<iframe src="http://c.localhost:8977/in"></iframe>'); }).listen(8977);
  const b = await chromium.launch({args: ['--disable-features=ThirdPartyStoragePartitioning']}), c = await b.newContext(), run = async (top, js, shim = true) => { const p = await c.newPage(); if (shim) await p.addInitScript(JS); await p.goto(`http://${top}.localhost:8977/`); return p.frames().find(f => f.url().endsWith('/in')).evaluate(js); };
  let bad = 0; const ck = (n, g, w) => { const ok = g === w; bad += !ok; console.log(ok ? 'ok  ' : 'FAIL', n, ok ? '' : g + ' want ' + w); };
  const full = '["1","2",2,"a,b",true,SS,"d4","5","c","f","z",true]', none = '[null,null,0,"",false,null,"",null,"","","z",true]';
  await run('a', WRITE); ck('same place: all there', await run('a', READ), full.replace('SS', 'null')); ck('inside another site: nothing', await run('b', READ), none);
  await run('b', "localStorage.a='9'"); await run('b', 'localStorage.clear()'); ck('clearing there leaves this alone', await run('a', READ), full.replace('SS', 'null'));
  await run('a', WRITE.replace('localStorage.a', 'localStorage.w'), false); ck('without the script it would leak (the test can fail)', JSON.parse(await run('b', READ, false))[0] !== null || JSON.parse(await run('b', READ, false))[2] > 0, true);
  await b.close(); srv.close(); console.log(bad ? bad + ' FAILED' : 'all ok'); process.exit(bad ? 1 : 0);
})();
