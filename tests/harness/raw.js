// Page-level CDP evaluate without touching browser-wide settings: node raw.js <url-substring> <js>
(async () => {
  const targets = await (await fetch('http://127.0.0.1:9222/json')).json();
  const t = targets.find(t => t.type === 'page' && t.url.includes(process.argv[2]));
  if (!t) { console.log('no target', targets.map(t => t.url)); process.exit(1); }
  const ws = new WebSocket(t.webSocketDebuggerUrl);
  ws.onopen = () => ws.send(JSON.stringify({id: 1, method: 'Runtime.evaluate', params: {expression: process.argv[3], returnByValue: true, awaitPromise: true}}));
  ws.onmessage = m => { const r = JSON.parse(m.data); if (r.id === 1) { console.log(JSON.stringify(r.result?.result?.value ?? r.result)); process.exit(0); } };
})();
