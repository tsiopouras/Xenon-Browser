// Uses the app on an emulator like a person would: finds things by the names a screen reader reads and taps them; looks
// into pages through WebView's DevTools socket (test builds only). node phone.mjs <app-debug.apk> <folder for results>
import {spawn, spawnSync} from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';

const [apk, out] = process.argv.slice(2), APP = 'app.xenon.browser', SITE = '10.0.2.2:8903'; // the computer the emulator runs on; block lists leave localhost alone
fs.mkdirSync(out, {recursive: true});
const lines = [], sleep = ms => new Promise(r => setTimeout(r, ms));
const say = s => { lines.push(s); console.log(s); fs.writeFileSync(path.join(out, 'results.txt'), lines.join('\n') + '\n'); };
let bad = 0;
const ck = (name, got, want = true) => { const ok = JSON.stringify(got) === JSON.stringify(want); if (!ok) bad++; say(`${ok ? 'ok  ' : 'FAIL'} ${name}${ok ? '' : `: got ${JSON.stringify(got)} want ${JSON.stringify(want)}`}`); return ok; };
const part = async (name, f) => { say(`\n== ${name}`); try { await f(); } catch (e) { bad++; say(`FAIL ${name}: ${e?.stack || e}`); shot('error-' + name.replace(/\W+/g, '-')); } };
const until = async (f, ms = 15000) => { const end = Date.now() + ms; for (;;) { let v; try { v = await f(); } catch {} if (v || Date.now() > end) return v; await sleep(300); } };
const adb = (...a) => { const r = spawnSync('adb', a, {maxBuffer: 1e8, timeout: 120000}); return r.stdout; };
const sh = (...a) => adb('shell', ...a).toString().trim();
const shot = n => fs.writeFileSync(path.join(out, n + '.png'), adb('exec-out', 'screencap', '-p'));
const alive = () => !!sh('pidof', APP);

const nodes = () => {
  sh('rm', '-f', '/sdcard/u.xml'); sh('uiautomator', 'dump', '/sdcard/u.xml'); // it gives up while something moves; never read the map before
  const x = sh('cat', '/sdcard/u.xml'), text = s => s.replace(/&quot;/g, '"').replace(/&#10;/g, ' ').replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&amp;/g, '&');
  return [...x.matchAll(/<node ([^>]*?)\/?>/g)].map(m => { const a = Object.fromEntries([...m[1].matchAll(/([\w-]+)="([^"]*)"/g)].map(p => [p[1], text(p[2])])); const [l, t, r, b] = a.bounds.match(/\d+/g).map(Number); return {name: a['content-desc'] || a.text, l, t, r, b, tap: a.clickable === 'true', cls: a.class}; });
};
const find = name => until(() => {
  const all = nodes(), wait = all.some(n => n.name === 'Close app') && all.find(n => n.name === 'Wait'); // the emulator's home screen is slow to start
  if (wait) sh('input', 'tap', String((wait.l + wait.r) >> 1), String((wait.t + wait.b) >> 1));
  return all.find(n => name.endsWith('$') ? n.name === name.slice(0, -1) : n.name?.startsWith(name)); // $: nothing after it
}, 15000);
const tap = async name => { let n = await find(name); for (let i = 0, m; n && i < 5 && (m = await find(name)) && m.t !== n.t; i++) n = m; // a sheet may still be sliding in
  if (!n) throw new Error(`nothing called "${name}" on the screen: ${nodes().map(n => n.name).filter(Boolean).slice(0, 30).join(' | ')}`); sh('input', 'tap', String((n.l + n.r) >> 1), String((n.t + n.b) >> 1)); await sleep(900); return n; };
const type = s => sh('input', 'text', s.replaceAll(' ', '%s'));
const key = async k => { sh('input', 'keyevent', String(k)); await sleep(700); };

// ---- Into the pages
const pages = async () => { const pid = sh('pidof', APP); adb('forward', 'tcp:9333', `localabstract:webview_devtools_remote_${pid}`); return (await fetch('http://127.0.0.1:9333/json')).json(); };
const ev = async (url, js) => {
  const t = (await pages()).find(t => t.type === 'page' && t.url.includes(url)); if (!t) throw new Error('no page ' + url);
  const ws = new WebSocket(t.webSocketDebuggerUrl);
  try { return await new Promise((ok, no) => { setTimeout(() => no(new Error('no answer')), 20000); ws.onerror = () => no(new Error('socket')); ws.onopen = () => ws.send(JSON.stringify({id: 1, method: 'Runtime.evaluate', params: {expression: js, returnByValue: true, awaitPromise: true, userGesture: true}})); ws.onmessage = m => { const r = JSON.parse(m.data); if (r.id === 1) ok(r.result?.result?.value); }; }); } finally { ws.close(); }
};
const go = async (text, wait) => { await tap(await find('Address:') ? 'Address:' : 'Search or enter'); type(text); await key(66); ck('keyboard is gone, bar is there', !!(await find('Menu'))); await until(async () => (await pages()).some(t => t.url.includes(wait || text)), 30000); await sleep(2500); };

const text = 'The harbour of the town was one of the most important places for trading grain in the nineteenth century, and the old warehouses still remind people of that time today. ';
const P = {
  '/ads.html': `<!doctype html><html lang=en><meta name=viewport content="width=device-width"><title>Harbour story</title><h1>Harbour story</h1><a id=l href="/two.html?utm_source=x&b=1">Second page</a><div class=ad_banner id=ad>AD</div><article>${`<p>${text.repeat(3)}</p>`.repeat(8)}</article><script>window.log=[];for(const u of ['https://securepubads.g.doubleclick.net/tag/js/gpt.js','/own.js']){const s=document.createElement('script');s.src=u;s.onload=()=>log.push('loaded');s.onerror=()=>log.push('blocked');document.head.append(s)}</script>`,
  '/own.js': '1', '/two.html': '<!doctype html><meta name=viewport content="width=device-width"><title>Second</title><h1>Second page</h1><p>cookie <b id=c></b></p><script>c.textContent=document.cookie||"none"</script>',
  '/set.html': '<!doctype html><title>Set</title><h1>Set</h1><script>document.cookie="who=me; max-age=9999"</script>',
};
http.createServer((q, r) => { const p = P[q.url.split('?')[0]]; r.writeHead(p ? 200 : 404, {'content-type': q.url.endsWith('.js') ? 'text/javascript' : 'text/html'}); r.end(p || ''); }).listen(8903, '127.0.0.1');
sh('settings', 'put', 'global', 'hide_error_dialogs', '1');
say(`Android ${sh('getprop', 'ro.build.version.release')}, WebView ${sh('dumpsys webviewupdate').match(/Current WebView package.*: \((.*)\)/)?.[1]}`);

await part('Start', async () => {
  ck('installs', /Success/.test(adb('install', '-r', apk).toString()));
  const t = sh('am', 'start', '-W', '-n', `${APP}/app.xenon.Browser`); say('   ' + t.match(/TotalTime: \d+/)?.[0]); await sleep(2500); ck('runs', alive()); shot('01-start');
});
await part('A web page', async () => {
  await go(SITE + '/ads.html', '/ads.html'); ck('opens', await ev('/ads.html', 'document.title'), 'Harbour story'); shot('02-page');
  ck('ad script blocked, own script runs', (await ev('/ads.html', 'log')).sort(), ['blocked', 'loaded']); if (!ck('ad box hidden', await ev('/ads.html', 'getComputedStyle(ad).display'), 'none')) say('   ' + await ev('/ads.html', "JSON.stringify([document.adoptedStyleSheets.map(s=>s.cssRules.length),document.adoptedStyleSheets.flatMap(s=>[...s.cssRules]).filter(r=>r.cssText.includes('ad_banner')).map(r=>r.cssText.slice(0,80)),location.origin])"));
  ck('the page cannot see Xenon', await ev('/ads.html', 'typeof window.__xenon'), 'undefined');
  ck('not known as an embedded view', await ev('/ads.html', '/; wv|Version\\//.test(navigator.userAgent)'), false);
  await tap('Menu'); shot('03-menu'); ck('menu counts what was blocked', nodes().some(n => /[1-9]\d* blocked on this page/.test(n.name || ''))); await key(4);
  await ev('/ads.html', 'l.click()'); await sleep(2500); ck('link opens, tracking cut off', await ev('/two.html', 'location.search'), '?b=1');
  await key(4); await sleep(1500); ck('back', !!(await until(() => ev('/ads.html', '1'))));
});
await part('Reader mode, find, dark pages', async () => {
  await tap('Menu'); await tap('Reader mode'); await sleep(1500); ck('reader opens', await ev('/ads.html', "!!document.querySelector('html>xenon-reader')")); shot('04-reader'); await key(4); await sleep(800); ck('back leaves the reader, not the page', await ev('/ads.html', "document.querySelector('html>xenon-reader')?1:0"), 0);
  await tap('Menu'); await tap('Find in page'); type('warehouses'); await sleep(1200); shot('05-find'); ck('counts', nodes().some(n => /^1 of \d+/.test(n.name || ''))); await tap('Close find');
  await tap('Menu'); await tap('Dark pages'); await sleep(2500); shot('06-dark-page'); ck('still on the page', await ev('/ads.html', 'document.title'), 'Harbour story'); await tap('Menu'); await tap('Dark pages'); await sleep(1500);
});
await part('Listen', async () => {
  const menu = await tap('Menu'), item = await tap('Listen'); const mark = () => ev('/ads.html', "[...(CSS.highlights.get('xenon-listen')||[])].map(String).join('|')");
  const first = await until(mark, 25000); ck('reads and marks the sentence', !!first); await sleep(2500); shot('06b-listen');
  ck('the bar is on the screen', await ev('/ads.html', "(()=>{const h=document.querySelector('html>xenon-listen');return !!h&&h.isConnected})()")); say('   ' + await ev('/ads.html', "JSON.stringify([innerWidth,innerHeight,document.adoptedStyleSheets.map(s=>s.cssRules.length),[...document.adoptedStyleSheets].some(s=>[...s.cssRules].some(r=>r.cssText.includes('xenon-listen')))])")); say('   ' + first);
  ck('goes on to the next one', !!(await until(async () => { const m = await mark(); return m && m !== first; }, 30000)));
  for (const n of [menu, item]) { sh('input', 'tap', String((n.l + n.r) >> 1), String((n.t + n.b) >> 1)); await sleep(2500); } /* the page moves all the time now, so no new map */ await sleep(600); ck('same button ends it', await mark(), '');
});
await part('Tabs and private tabs', async () => {
  await go(SITE + '/set.html', '/set.html'); await go(SITE + '/two.html', '/two.html'); ck('cookies work', await ev('/two.html', 'c.textContent'), 'who=me');
  await tap('Tabs,'); await tap('New tab'); await tap('Tabs,'); shot('07-tabs'); ck('two tabs', nodes().filter(n => n.name?.startsWith('Close ')).length, 2);
  await tap('Private'); await sleep(1200); shot('08-private'); await go(SITE + '/two.html?p', '/two.html?p'); ck('private tab knows no cookies', await ev('/two.html?p', 'c.textContent'), 'none'); shot('09-private-page');
  await tap('Tabs,'); await tap('Close Second'); await sleep(1500); ck('leaves private mode', !!(await find('Search or enter')) || !!(await find('Address:'))); ck('alive', alive());
});
const LOOK = "(async()=>JSON.stringify([navigator.hardwareConcurrency,navigator.deviceMemory,/Android 10; K\\)/.test(navigator.userAgent),navigator.globalPrivacyControl,(await navigator.userAgentData?.getHighEntropyValues(['model','platformVersion'])||{}).model??'',Intl.DateTimeFormat().resolvedOptions().timeZone,new Date(2026,6,1).getTimezoneOffset()]))()";
await part('Hidden phone', async () => {
  sh('service', 'call', 'alarm', '3', 's16', 'Europe/Paris'); await go(SITE + '/two.html?look', '/two.html?look'); const l = JSON.parse(await ev('/two.html?look', LOOK)); say('   ' + JSON.stringify(l)); ck('same answers for every phone', l.slice(0, 5), [8, null, true, true, '']);
  await ev('/two.html?look', "name='secret';1"); await go('example.com'); ck('a tab name stays behind', await ev('example.com', 'name'), ''); ck('memory too, where sites may ask', await ev('example.com', 'navigator.deviceMemory'), 8);
  await go('http://neverssl.com/', 'neverssl'); await sleep(3000); shot('09b-http'); ck('not called secure', /not secure/.test((await find('Address:'))?.name)); ck('http only: asks first', nodes().some(n => /encryption|did not open/i.test(n.name || '')));
});
await part('Maximum privacy', async () => {
  await go(SITE + '/set.html?m', '/set.html?m'); await go(SITE + '/two.html?m1', '/two.html?m1'); ck('signed in', await ev('/two.html?m1', 'c.textContent'), 'who=me');
  await tap('Menu'); await tap('Settings'); await tap('Maximum privacy'); shot('09c-settings'); sh('am', 'force-stop', APP); sh('am', 'start', '-n', `${APP}/app.xenon.Browser`); await sleep(3500);
  await go(SITE + '/two.html?m2', '/two.html?m2'); ck('signed out after a new start', await ev('/two.html?m2', 'c.textContent'), 'none'); const l = JSON.parse(await ev('/two.html?m2', LOOK)); ck('sites see UTC', l.slice(5), ['UTC', 0]);
  await tap('Menu'); await tap('Settings'); await tap('Maximum privacy'); sh('am', 'force-stop', APP); sh('am', 'start', '-n', `${APP}/app.xenon.Browser`); await sleep(3500); await go(SITE + '/two.html', '/two.html');
});
await part('With the PC', async () => {
  const code = 'ab'.repeat(32), pc = spawn('./pc', [code]); let heard = ''; pc.stdout.on('data', d => { heard += d; }); await sleep(800); const asked = () => heard.trim().split('\n').filter(Boolean).map(l => JSON.parse(l)); const view = u => sh('am', 'start', '-a', 'android.intent.action.VIEW', '-d', `'${u}'`, '-n', `${APP}/app.xenon.Browser`);
  try {
    sh('locksettings', 'set-pin', '1234'); await sleep(1500);
    view(`https://xenonbrowser.pages.dev/pair#10.0.2.2:47911:${code}`); await sleep(1500); shot('11a-pair'); ck('nothing before the question is answered', heard, '');
    await tap('PAIR'); await sleep(3500); const q = asked()[0]; ck('PC hears the tabs', (q?.tabs || []).some(t => t.u.includes(SITE))); ck('no private tabs', !/two.html\?p/.test(heard));
    await tap('Menu'); await tap('Bookmarks'); await sleep(500); shot('11b-bookmarks'); ck('bookmarks of the PC are here', nodes().some(n => /from-pc.test/.test(n.name || ''))); await key(4);
    await tap('Tabs,'); await tap('Tabs on TestPC'); await sleep(500); ck('tabs of the PC are here', nodes().some(n => n.name === 'Open on the PC')); await key(4);
    P['/login.html'] = '<!doctype html><meta name=viewport content="width=device-width"><title>Sign in</title><form><input name=u autocomplete=username><br><input name=p type=password></form>';
    await go(SITE + '/login.html', '/login.html'); await tap('Menu'); await tap('Bookmark$'); await sleep(3500); ck('a new bookmark goes to the PC', asked().at(-1)?.bookmarks.some(b => b.u.includes('/login.html')));
    await tap('Menu'); await tap('Passwords'); await sleep(1500); shot('11c-pin'); ck('asks for the PIN first', !nodes().some(n => /other.test/.test(n.name || ''))); type('1234'); await key(66); await sleep(2000); shot('11d-passwords');
    await tap('10.0.2.2:8903'); await sleep(1200); ck('fills in the login', await ev('/login.html', "document.querySelector('[name=u]').value+'/'+document.querySelector('[name=p]').value"), 'ann/sesame');
    const raw = sh('su', '0', 'cat', `/data/data/${APP}/files/passwords`); ck('encrypted on disk', raw.includes('"k"') && !/sesame/.test(raw));
    pc.kill(); await sleep(500); await tap('Menu'); await tap('Settings'); shot('11e-settings'); await tap('Sync with TestPC'); await sleep(6500); ck('PC off: the app goes on', alive());
  } finally { pc.kill(); sh('locksettings', 'clear', '--old', '1234'); }
  await go(SITE + '/two.html', '/two.html');
});
await part('Tor', async () => {
  let hits = []; const spy = http.createServer((q, r) => { hits.push(q.url); r.writeHead(200, {'content-type': 'text/plain', 'access-control-allow-origin': '*'}); r.end('x'); }).listen(8904, '127.0.0.1');
  const state = () => nodes().map(n => n.name || '').find(n => /^(Connected\.|Connecting|Tor failed|Tor is off)/.test(n)) || '';
  const reach = () => ev('check.torproject.org', `(async()=>{const u='http://10.0.2.2:8904/';const v=document.createElement('video');v.src=u+'a.m3u8';document.body.append(v);v.play().catch(()=>0);const w=document.createElement('video');w.src=u+'b.mp4';document.body.append(w);w.play().catch(()=>0);new Image().src=u+'img';try{new WebSocket('ws://10.0.2.2:8904/ws')}catch{}navigator.sendBeacon(u+'beacon');await fetch(u+'fetch',{mode:'no-cors'}).catch(()=>0);return typeof RTCPeerConnection})()`);
  await tap('Menu'); await tap('Tor$'); await sleep(1500); shot('12a-tor-start');
  const t0 = Date.now(); const ok = await until(() => state().startsWith('Connected.'), 180000); ck('connects', !!ok || state()); say(`   after ${Math.round((Date.now() - t0) / 1000)} s`); shot('12b-tor-ready');
  await go('https://check.torproject.org/', 'check.torproject.org'); const says = await until(async () => { const s = await ev('check.torproject.org', 'document.body.innerText'); return /Congratulations|not using Tor/.test(s) && s; }, 60000); shot('12c-tor-check'); ck('the Tor Project agrees', /Congratulations/.test(says || ''));
  ck('no calls between browsers', await reach(), 'undefined'); await sleep(5000); ck('nothing goes past Tor', hits, []);
  await go('https://duckduckgogg42xjoc72x3sjasowoarfbgcmvfimaftt6twagswzczad.onion/', '.onion'); ck('an onion site opens', /DuckDuckGo/i.test(await until(() => ev('.onion', 'document.title'), 90000) || '')); shot('12d-onion');
  sh('am', 'start', '-a', 'android.intent.action.VIEW', '-d', SITE + '/two.html?fromapp', '-n', `${APP}/app.xenon.Browser`); await sleep(6000); ck('a link from another app stays inside too', !(await pages()).some(t => t.title === 'Second'));
  await go('https://check.torproject.org/', 'check.torproject.org'); await until(async () => /Congratulations/.test(await ev('check.torproject.org', 'document.body.innerText')), 60000);
  sh('su', '0', 'pkill', '-9', 'libarti'); await sleep(1500); ck('Arti is gone', sh('su', '0', 'pidof', 'libarti.so'), ''); hits = [];
  await reach(); await sleep(5000); ck('Tor dead: still nothing goes past it', hits, []); await tap('Menu'); await tap('Reload'); await sleep(4000); shot('12e-tor-dead'); ck('Tor dead: no way around is offered', nodes().some(n => /without encryption/i.test(n.name || '')), false); ck('Tor dead: the page does not load', !/Congratulations|not using Tor/.test(await ev('', 'document.body.innerText').catch(() => '')));
  await tap('Menu'); await tap('Leave Tor'); await sleep(2500); await go(SITE + '/two.html?after', '/two.html?after'); ck('normal tabs work again', await ev('/two.html?after', 'document.title'), 'Second'); shot('12f-after');
  await ev('/two.html?after', "fetch('http://10.0.2.2:8904/proof',{mode:'no-cors'}).then(()=>1)"); ck('the spy does hear direct connections', hits.includes('/proof')); spy.close();
});
await part('Restart', async () => {
  await tap('Tabs,'); await tap('Second'); await sleep(1500); sh('am', 'force-stop', APP); sh('am', 'start', '-n', `${APP}/app.xenon.Browser`); await sleep(3500); ck('tabs are back', !!(await until(() => ev('/two.html', '1')))); shot('10-after-restart');
});
await part('Real websites', async () => {
  await go('example.com'); ck('https page', await ev('example.com', 'document.title'), 'Example Domain'); ck('shown as secure', !/not secure/.test((await find('Address:'))?.name)); shot('11-example');
  await go('en.wikipedia.org/wiki/Xenon', 'wikipedia.org'); await sleep(3000); shot('12-wikipedia'); ck('Wikipedia', /Xenon/.test(await ev('wikipedia.org', 'document.title')));
  await go('youtube.com', 'youtube.com'); await sleep(6000); shot('13-youtube'); ck('alive', alive());
  await go('expired.badssl.com', 'badssl'); await sleep(2500); shot('14-bad-certificate'); ck('and not shown as secure', /not secure/.test((await find('Address:'))?.name)); ck('a wrong certificate is refused', /not safe/i.test(await ev('badssl', 'document.body.innerText').catch(() => '') || nodes().map(n => n.name).join(' ')));
});
await part('Screens for everyone', async () => {
  sh('settings', 'put', 'system', 'font_scale', '2.0'); sh('cmd', 'uimode', 'night', 'yes'); await sleep(2500); await tap('Menu'); shot('15-large-dark-menu'); await key(4); await tap('Menu'); await tap('Settings'); shot('16-large-dark-settings');
  const d = +sh('wm', 'density').match(/\d+/)[0] / 160, small = nodes().filter(n => n.tap && n.cls !== 'android.webkit.WebView' && n.b > n.t && Math.min(n.r - n.l, n.b - n.t) / d < 47).map(n => `${n.name} ${Math.round((n.r - n.l) / d)}x${Math.round((n.b - n.t) / d)}`); ck('everything to tap is large enough', small, []);
});
const crash = adb('logcat', '-d', '-b', 'crash').toString().split('\n').filter(l => /FATAL EXCEPTION|xenon|Fatal signal|Exception:|Error:/.test(l)).filter(l => !l.includes('EXCEPTION: UiAutomation')).slice(-6); ck('no crashes in the log', crash, []);
say(`\n${bad ? bad + ' FAILED' : 'ALL PASSED'}`); process.exit(bad ? 1 : 0);
