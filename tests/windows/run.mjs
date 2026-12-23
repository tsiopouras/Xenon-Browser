// Drives an installed Xenon on a real Windows with real mouse and keyboard input, looks inside through the DevTools
// port, and takes pictures of the screen. node run.mjs <Xenon-Setup.exe> <folder for results>
import {spawn, spawnSync} from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import http from 'node:http';
import path from 'node:path';

const [setup, out] = [path.resolve(process.argv[2]), path.resolve(process.argv[3])];
const {LOCALAPPDATA, APPDATA, USERPROFILE} = process.env;
const APP = path.join(LOCALAPPDATA, 'Programs', 'Xenon'), EXE = path.join(APP, 'Xenon.exe'), DATA = path.join(LOCALAPPDATA, 'Xenon', 'Profiles', 'Default'), PORT = 9222;
fs.mkdirSync(out, {recursive: true});
const lines = [], sleep = ms => new Promise(r => setTimeout(r, ms));
const say = s => { lines.push(s); console.log(s); fs.writeFileSync(path.join(out, 'results.txt'), lines.join('\n') + '\n'); };
let bad = 0;
const ck = (name, got, want = true) => { const ok = JSON.stringify(got) === JSON.stringify(want); if (!ok) bad++; say(`${ok ? 'ok  ' : 'FAIL'} ${name}${ok ? '' : `: got ${JSON.stringify(got)} want ${JSON.stringify(want)}`}`); return ok; };
const part = async (name, f) => { say(`\n== ${name}`); try { await f(); } catch (e) { bad++; say(`FAIL ${name}: ${e?.stack || e}`); await shot('error-' + name.replace(/\W+/g, '-')).catch(() => {}); } };
const until = async (f, ms = 15000, step = 250) => { const end = Date.now() + ms; for (;;) { let v; try { v = await f(); } catch {} if (v || Date.now() > end) return v; await sleep(step); } };

// ---- Windows itself
const ps = s => { const r = spawnSync('powershell', ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-Command', s], {encoding: 'utf8', timeout: 60000}); if (r.stderr?.trim()) console.log('ps:', r.stderr.trim().slice(0, 400)); return (r.stdout || '').trim(); };
const INPUT = `Add-Type -AssemblyName System.Windows.Forms; Add-Type @'
using System; using System.Runtime.InteropServices;
public static class U {
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, uint d, UIntPtr e);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  public struct RECT { public int L, T, R, B; }
}
'@; [void][U]::SetProcessDPIAware();`;
const click = (x, y, button = 'left') => { const [d, u] = button === 'right' ? [8, 16] : [2, 4]; ps(`${INPUT} [void][U]::SetCursorPos(${Math.round(x)},${Math.round(y)}); Start-Sleep -m 120; [U]::mouse_event(${d},0,0,0,[UIntPtr]::Zero); Start-Sleep -m 40; [U]::mouse_event(${u},0,0,0,[UIntPtr]::Zero)`); };
const keys = s => ps(`${INPUT} [System.Windows.Forms.SendKeys]::SendWait('${s.replaceAll("'", "''")}')`);
const shot = async name => ps(`Add-Type -AssemblyName System.Windows.Forms,System.Drawing; ${INPUT} $b=[System.Windows.Forms.SystemInformation]::VirtualScreen; $m=New-Object System.Drawing.Bitmap $b.Width,$b.Height; $g=[System.Drawing.Graphics]::FromImage($m); $g.CopyFromScreen($b.Left,$b.Top,0,0,$m.Size); $m.Save('${path.join(out, name + '.png')}')`);
const windowRect = () => JSON.parse(ps(`${INPUT} $p=Get-Process Xenon -EA SilentlyContinue | ? {$_.MainWindowHandle -ne 0} | select -First 1; $r=New-Object U+RECT; [void][U]::GetWindowRect($p.MainWindowHandle,[ref]$r); "[$($r.L),$($r.T),$($r.R),$($r.B),$([U]::GetDpiForWindow($p.MainWindowHandle))]"`));
const toFront = () => ps(`${INPUT} $p=Get-Process Xenon -EA SilentlyContinue | ? {$_.MainWindowHandle -ne 0} | select -First 1; [void][U]::SetForegroundWindow($p.MainWindowHandle)`);
const processes = () => +ps('(Get-Process Xenon -EA SilentlyContinue | measure).Count') || 0;
const killAll = async () => { ps('Get-Process Xenon,arti -EA SilentlyContinue | Stop-Process -Force'); await sleep(1500); };

// ---- Inside Xenon
const targets = () => fetch(`http://127.0.0.1:${PORT}/json`).then(r => r.json());
const ev = async (url, js) => {
  const t = (await targets()).find(t => t.url === url) || (await targets()).find(t => t.url.includes(url));
  if (!t) throw new Error(`no page ${url}`);
  const ws = new WebSocket(t.webSocketDebuggerUrl);
  try {
    return await new Promise((ok, no) => {
      setTimeout(() => no(new Error('no answer from ' + url)), 30000);
      ws.onerror = () => no(new Error('socket'));
      ws.onopen = () => ws.send(JSON.stringify({id: 1, method: 'Runtime.evaluate', params: {expression: js, returnByValue: true, awaitPromise: true, userGesture: true}}));
      ws.onmessage = m => { const r = JSON.parse(m.data); if (r.id === 1) r.result?.exceptionDetails ? no(new Error(JSON.stringify(r.result.exceptionDetails).slice(0, 300))) : ok(r.result?.result?.value); };
    });
  } finally { ws.close(); }
};
const UI = 'xenon://ui/';
const api = (p, b = {}) => ev(UI, `fetch('/api/${p}',{method:'POST',body:JSON.stringify(${JSON.stringify(b)})}).then(r=>r.json())`);
const act = name => api('ui', {cmd: 'action', name});
const S = () => ev(UI, 'S'), title = async () => (await S()).tabs.find(t => t.active)?.title, settings = () => ev(UI, "fetch('/api/state').then(r=>r.json())");
const go = async (url, tab = true) => { await api('ui', tab ? {cmd: 'open_new_tab', url} : {cmd: 'navigate', text: url}); await until(async () => { const s = await S(); return !s.page.loading && s.page.url && s; }, 25000); await sleep(700); };
const start = async (...args) => {
  const t = Date.now();
  spawn(EXE, [`--remote-debugging-port=${PORT}`, '--remote-allow-origins=*', ...args], {detached: true, stdio: 'ignore'}).unref();
  const ok = await until(() => ev(UI, 'typeof S === "object" && !!S && !!S.win'), 60000, 100);
  const ms = Date.now() - t;
  await sleep(2500);
  return ok ? ms : 0;
};
/** Click something of the toolbar page with the real mouse. */
const press = async (sel, page = UI, button = 'left') => {
  const [l, t] = windowRect(), r = await ev(page, `(()=>{const r=document.querySelector(${JSON.stringify(sel)}).getBoundingClientRect();return [r.left+r.width/2,r.top+r.height/2]})()`);
  click(l + r[0], t + r[1], button); await sleep(600);
};
const quit = async () => { await act('exit').catch(() => {}); await until(async () => processes() === 0, 15000); };
const patch = j => { const f = path.join(DATA, 'xenon.json'); fs.mkdirSync(DATA, {recursive: true}); let o = {}; try { o = JSON.parse(fs.readFileSync(f)); } catch {} fs.writeFileSync(f, JSON.stringify({...o, ...j})); };

// ---- A small website
const text = 'The harbour of the town was one of the most important places for trading grain in the nineteenth century, and the old warehouses still remind people of that time today. ';
const long = Array.from({length: 200}, (_, i) => `<p>Line ${i} lorem ipsum dolor sit amet</p>`).join('');
const PAGES = {
  '/': `<!doctype html><title>Home</title><h1>Home</h1><a id=l href=/long>long</a>`, '/long': `<!doctype html><title>Long page</title><h1>Long</h1>${long}`,
  '/form': '<!doctype html><title>Form</title><textarea id=m rows=4 cols=60></textarea><input type=password id=p>',
  '/art': `<!doctype html><html lang=en><title>Harbour story</title><h1>Harbour story</h1><article>${`<p>${text.repeat(3)}</p>`.repeat(8)}</article>`,
  '/tall': '<!doctype html><title>Tall</title><style>body{margin:0}div{height:900px}</style><div style="background:red"></div><div style="background:lime"></div><div style="background:blue"></div>',
};
const server = http.createServer((q, r) => { const p = PAGES[q.url.split('?')[0]]; r.writeHead(p ? 200 : 404, {'content-type': 'text/html'}); r.end(p || ''); }).listen(8210, '127.0.0.1');
const W = 'http://127.0.0.1:8210';
// Used by test builds only, and signs with a key that only they accept.
const signer = await crypto.subtle.importKey('jwk', {"kty":"OKP","crv":"Ed25519","d":"uknnwJ11vSxff6NeWYRIOpyJy8VCpXmWka8xuiGzLdc","x":"PpqlUu4iWxZssajplxMU_9SiO8bGCWexRTBkDl6X1xs"}, 'Ed25519', false, ['sign']);
http.createServer((q, r) => { let b = ''; q.on('data', d => { b += d; }).on('end', async () => {
  if (!q.url.endsWith('/api/key')) { r.writeHead(404); return r.end(); }
  const a = JSON.parse(b), n = Buffer.from([0, 0, 0, 42]); r.writeHead(200, {'content-type': 'application/json'});
  r.end(JSON.stringify(a.do === 'use' ? {pass: Buffer.concat([n, Buffer.from(await crypto.subtle.sign('Ed25519', signer, Buffer.concat([Buffer.from('xenon pass '), n, Buffer.from(a.device, 'hex')])))]).toString('hex')} : {ok: true}));
}); }).listen(8211, '127.0.0.1');

say(ps("$o=Get-CimInstance Win32_OperatingSystem; \"$($o.Caption) $($o.Version), $([math]::Round($o.TotalVisibleMemorySize/1MB)) GB\""));
ps('Set-DisplayResolution -Width 1920 -Height 1080 -Force -EA SilentlyContinue');
await sleep(2000);

await part('Install', async () => {
  const t = Date.now(), r = spawnSync(setup, ['/S'], {timeout: 600000});
  say(`   took ${Math.round((Date.now() - t) / 1000)} s`);
  ck('setup ends well', r.status, 0); ck('program is there', fs.existsSync(EXE));
  const v = ps(`(Get-Item '${EXE}').VersionInfo | % { "$($_.ProductName)|$($_.ProductVersion)" }`); say('   ' + v); ck('version on the program', /^Xenon\|1\.9\.1/.test(v));
  ck('start menu and desktop', [fs.existsSync(path.join(APPDATA, 'Microsoft/Windows/Start Menu/Programs/Xenon.lnk')), fs.existsSync(path.join(USERPROFILE, 'Desktop/Xenon.lnk'))], [true, true]);
  ck('listed in installed apps', ps("(Get-ItemProperty 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Xenon').DisplayVersion"), '1.9.1');
  ck('registered as a browser', !!ps("(Get-ItemProperty 'HKCU:\\Software\\RegisteredApplications').Xenon"));
});

await part('First start', async () => {
  const ms = await start(); ck('starts', ms > 0); say(`   ready after ${ms} ms`);
  await shot('01-first-start'); say(`   window ${windowRect()}`);
  const s = await S(); say(`   ${JSON.stringify(s.tabs.map(t => t.title))} ${s.win.platform}`);
  ck('setup page shows', (await targets()).some(t => t.url.startsWith('xenon://welcome')));
  await quit(); ck('closes completely', processes(), 0);
});

patch({first_run_done: true});
await part('Real mouse and keyboard', async () => {
  const ms = await start(); say(`   warm start ${ms} ms`); toFront(); await sleep(500); await shot('02-start-page');
  await press('#addr'); keys(`127.0.0.1:8210/long{ENTER}`); ck('typed address opens', !!(await until(async () => await title() === 'Long page'))); await shot('03-page');
  keys('^t'); await sleep(900); ck('Ctrl+T', (await S()).tabs.length, 2);
  keys('^w'); await sleep(900); ck('Ctrl+W closes one tab and not Xenon', [(await S()).tabs.length, processes() > 0], [1, true]);
  await press('#menu'); await sleep(500); ck('menu opens with its items', (await ev('xenon://ui/menu', "document.querySelectorAll('.it').length")) > 10); await shot('04-menu');
  keys('{ESC}'); await sleep(400);
  const [l, t, r] = windowRect(); click((l + r) / 2, t + 500, 'right'); await sleep(900); await shot('05-right-click'); keys('{ESC}');
  await act('command_bar'); await sleep(900); await shot('06-command-bar'); keys('{ESC}');
});

await part('Real websites', async () => {
  await go('https://example.com'); ck('https page', await title(), 'Example Domain'); ck('secure', (await S()).page.secure, 'secure');
  const hit = await ev('https://example.com', "Promise.all(['https://securepubads.g.doubleclick.net/tag/js/gpt.js','https://www.google-analytics.com/analytics.js','https://example.com/?x'].map(u=>fetch(u,{mode:'no-cors'}).then(()=>'loads',()=>'blocked')))"); ck('ads and trackers blocked, the site is not', hit, ['blocked', 'blocked', 'loads']);
  await go('https://en.wikipedia.org/wiki/Xenon'); await sleep(2500); ck('Wikipedia', /Xenon/.test(await title())); await shot('07-wikipedia');
  await go('https://www.youtube.com/watch?v=aqz-KE-bpKQ'); await sleep(9000); say('   YouTube: ' + JSON.stringify([await title(), await ev('youtube.com/watch', "(()=>{const v=document.querySelector('video');return v?[v.readyState,v.paused,Math.round(v.currentTime)]:null})()").catch(e => String(e))])); await shot('08-youtube');
  ck('nothing of Google runs inside', (await targets()).filter(t => t.type === 'service_worker' && t.url.startsWith('chrome-extension')).length, 0);
});

await part('Page restoration and Windows encryption', async () => {
  await go(W + '/form'); await ev(W + '/form', 'm.focus()'); toFront(); const r = await ev(W + '/form', '(()=>{const r=m.getBoundingClientRect();return [r.left+30,r.top+20,outerHeight-innerHeight]})()'); const [l, t] = windowRect(), bar = await ev(UI, 'innerHeight');
  click(l + r[0], t + bar + r[1]); keys('half a letter'); ck('typed with the keyboard', await ev(W + '/form', 'm.value'), 'half a letter');
  await go(W + '/long'); await ev(W + '/long', 'scrollTo(0,2222)'); await sleep(7000);
  const raw = fs.readFileSync(path.join(DATA, 'session.json'), 'utf8'); ck('typed text is on disk only encrypted', [raw.includes('half a letter'), /"locked":"[0-9a-f]{40,}/.test(raw)], [false, true]);
  await killAll(); await start(); const bars = (await S()).infobars; ck('after a crash the tabs are offered', bars[0]?.text, 'Your tabs from last time are still here.'); await shot('09-after-crash');
  await api('ui', {cmd: 'infobar', id: bars[0].id, action: 'restore'}); await sleep(3500);
  ck('scrolled where it was', !!(await until(async () => Math.abs(await ev(W + '/long', 'scrollY') - 2222) < 3)));
  const tab = (await S()).tabs.find(t => t.title === 'Form'); await api('ui', {cmd: 'tab_select', id: tab.id}); ck('text is back, decrypted by Windows', await until(async () => await ev(W + '/form', 'm.value') || null), 'half a letter');
});

await part('This page', async () => {
  await go(W + '/art');
  await act('listen'); const voices = await until(() => ev(W + '/art', 'speechSynthesis.speaking && speechSynthesis.getVoices().map(v=>v.name)'), 12000); say('   voices ' + JSON.stringify(voices)); ck('a Windows voice reads', !!voices); await sleep(1500); await shot('10-listen'); await act('listen');
  await act('send_to_phone'); await sleep(1000); await shot('11-send-to-phone'); keys('{DOWN}{ENTER}'); await sleep(800); ck('address copied to the Windows clipboard', ps('Get-Clipboard'), W + '/art');
  await ev(W + '/art', "(()=>{const t=document.querySelector('p').firstChild,r=document.createRange();r.setStart(t,0);r.setEnd(t,23);getSelection().removeAllRanges();getSelection().addRange(r)})()"); await act('highlight'); await sleep(900); ck('highlight', await ev(W + '/art', "[...CSS.highlights.get('xenon-mark-0')].map(String)"), ['The harbour of the town']); await shot('12-highlight'); keys('{ESC}');
  await act('save_offline'); await sleep(2500); ck('kept for offline', fs.readdirSync(path.join(DATA, 'offline')).length, 1); await api('action/offline_open', {id: 1}); await sleep(2500); const off = await S(); ck('offline copy opens', [off.page.saved, await title()], [true, 'Harbour story']);
  await go(W + '/tall'); await act('screenshot'); ck('screenshot of the whole page', !!(await until(() => ev('xenon://screenshot', 'crop && crop.h >= 2700'), 20000))); await shot('13-screenshot');
  await ev('xenon://screenshot', "document.getElementById('save').click()"); await sleep(1500); ck('saved in Downloads', fs.existsSync(path.join(USERPROFILE, 'Downloads', 'Tall.png')));
});

await part('Look', async () => {
  await api('settings', {tint: '#2b7fb8', accent: '#0a84ff'}); await go('xenon://settings#appearance'); await sleep(1200); await shot('14-theme');
  await api('settings', {theme: 'dark', vertical_tabs: true}); await sleep(1500); await shot('15-dark-side-tabs'); await go(W + '/long'); await sleep(800); ck('plain page is readable in dark mode', await ev(W + '/long', 'getComputedStyle(document.documentElement).backgroundColor'), 'rgb(255, 255, 255)'); await shot('15b-plain-page-dark'); await api('settings', {theme: 'system', vertical_tabs: false, tint: '', accent: ''});
  await act('new_incognito_window'); await sleep(2500); await shot('16-private-window');
});

await part('Phone, leaks, music: the real services', async () => {
  await go('xenon://settings'); const on = (n, o = {}) => ev('xenon://settings', `fetch('/api/action/${n}',{method:'POST',body:JSON.stringify(${JSON.stringify(o)})}).then(r=>r.json())`);
  const listens = () => ps('(Get-NetTCPConnection -LocalPort 47911 -State Listen -EA SilentlyContinue | measure).Count');
  ck('nothing listens before pairing', listens(), '0'); ck('a code to pair', (await on('phone_pair')).size > 30); ck('then it listens', listens(), '1');
  const hi = await new Promise(ok => { const c = net.connect(47911, '127.0.0.1'); c.once('data', d => { ok(d); c.destroy(); }); c.once('error', () => ok('')); }); ck('says hello', [hi.length, hi.toString('latin1', 0, 6)], [22, 'XENON1']);
  ck('the key is locked by Windows', JSON.parse(fs.readFileSync(path.join(DATA, 'phone.json'))).sealed); await on('phone_forget'); await sleep(2500); ck('unpaired: it stops', listens(), '0');
  await on('vault_create', {master: 'correct horse 9'}); await sleep(3000); await on('vault_save', {id: 0, origin: 'https://a.test/', username: 'a', password: 'password', note: ''}); await on('vault_save', {id: 0, origin: 'https://b.test/', username: 'b', password: 'xT9$kqLm2!vRz7#pWd4', note: ''});
  const l = await on('vault_leaks'); say('   ' + JSON.stringify(l)); ck('Have I Been Pwned knows "password", not the random one', [l.length, l[0]?.times > 1000000], [1, true]);
  const m = await on('music_search', {q: ''}), n = await on('music_search', {q: 'lofi'}); say('   ' + JSON.stringify(n).slice(0, 300)); ck('Audius: popular and search', [JSON.stringify(m).length > 500, JSON.stringify(n).length > 500], [true, true]);
});

await part('Supporter pack', async () => {
  // Builds with the feature "test-key" believe the key server below; one that people get asks the real one, which knows no such key.
  await go('xenon://settings'); const on = (n, o = {}) => ev('xenon://settings', `fetch('/api/${n}',{method:'POST',body:JSON.stringify(${JSON.stringify(o)})}).then(r=>r.json())`);
  const r = await on('action/supporter_key', {key: 'ABABABAB-ABABABAB-ABABABAB-ABABABAB'}); say('   ' + JSON.stringify(r));
  const icon = () => ps(`$s=New-Object -ComObject WScript.Shell; (@('${path.join(USERPROFILE, 'Desktop/Xenon.lnk')}','${path.join(APPDATA, 'Microsoft/Windows/Start Menu/Programs/Xenon.lnk')}') | % { $l=$s.CreateShortcut($_); "$($l.IconLocation)|$($l.TargetPath)" }) -join ';'`);
  if (r.error) { say('   a build for people'); ck('the real key server refuses it, and the looks stay locked', [/not valid/.test(r.error), !!(await on('settings', {app_icon: 'neon'})).error], [true, true]); return; }
  say('   a TEST build, not for people'); const before = icon(); say('   ' + before);
  await on('settings', {app_icon: 'neon', living: 'day', start_scene: 'aurora', clock_style: 'thin', start_clock: true}); await sleep(4000);
  const now = icon(); say('   ' + now); ck('both shortcuts have the icon', (now.match(/icon-neon\.ico,0/g) || []).length, 2); ck('and still start Xenon', (now.match(/Xenon\.exe/gi) || []).length, 2); ck('the icon file is there', fs.existsSync(path.join(DATA, 'icon-neon.ico')));
  await go('xenon://start'); await sleep(1500); await shot('17a-pack'); ps('(New-Object -ComObject Shell.Application).MinimizeAll()'); await sleep(2000); await shot('17b-desktop'); ps('(New-Object -ComObject Shell.Application).UndoMinimizeAll()'); await sleep(1500);
  await go('xenon://settings'); await on('settings', {app_icon: '', living: '', start_scene: '', clock_style: ''}); await sleep(3000); ck('back to its own', /neon/.test(icon()), false);
});

await part('Tor', async () => {
  await act('tor_window'); const ready = await until(async () => (await settings()).tor.status.state === 'ready', 150000, 1500); say('   ' + JSON.stringify((await settings()).tor)); ck('connects to the Tor network', !!ready);
  await shot('17-tor'); const run = +ps('(Get-Process arti -EA SilentlyContinue | measure).Count'); ck('Tor helper runs', run, 1);
  if (ready) {
    const tor = (await targets()).filter(t => t.url === UI);
    for (const t of tor) { const ws = new WebSocket(t.webSocketDebuggerUrl); await new Promise(r => { ws.onopen = () => ws.send(JSON.stringify({id: 1, method: 'Runtime.evaluate', params: {expression: "S.win.kind==='tor'&&(fetch('/api/ui',{method:'POST',body:JSON.stringify({cmd:'navigate',text:'https://check.torproject.org/api/ip'})}),1)"}})); ws.onmessage = r; setTimeout(r, 5000); }); ws.close(); }
    const ip = await until(() => ev('check.torproject.org', 'document.body.innerText'), 90000, 1500); say('   ' + String(ip).replace(/\d+\.\d+\.\d+/, 'x.x.x')); ck('the page comes through Tor', /"IsTor":\s*true/.test(ip || '')); await shot('18-tor-page');
  }
  const main = +ps("(Get-CimInstance Win32_Process -Filter \"Name='Xenon.exe'\" | ? {$_.CommandLine -notmatch '--type='} | select -First 1).ProcessId"); ps(`Stop-Process -Id ${main} -Force`); await sleep(3000);
  ck('Xenon killed: Tor and the rest end too', [+ps('(Get-Process arti -EA SilentlyContinue | measure).Count'), processes()], [0, 0]);
});

const memory = name => { const v = ps(`$n=(Get-Process ${name} -EA SilentlyContinue).Id; $p=Get-CimInstance Win32_PerfRawData_PerfProc_Process | ? {$n -contains $_.IDProcess}; "$(($p|measure).Count) processes, $([math]::Round((($p|measure WorkingSetPrivate -Sum).Sum)/1MB)) MB private memory"`); return v; };
await part('Memory, for information', async () => {
  await killAll(); await start(); await api('ui', {cmd: 'infobar', id: (await S()).infobars[0]?.id ?? 0, action: 'close'}).catch(() => {}); await sleep(18000); say(`   Xenon, 1 tab: ${memory('Xenon')}`);
  for (const p of ['/', '/long', '/form', '/art']) await go(W + p); await sleep(15000); say(`   Xenon, 5 tabs: ${memory('Xenon')}`); await quit();
  for (const [name, exe] of [['chrome', 'C:/Program Files/Google/Chrome/Application/chrome.exe'], ['msedge', 'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe']]) {
    if (!fs.existsSync(exe)) continue;
    ps(`Get-Process ${name} -EA SilentlyContinue | Stop-Process -Force`); const prof = path.join(process.env.TEMP, 'prof-' + name), run = a => spawn(exe, [`--user-data-dir=${prof}`, '--no-first-run', '--no-default-browser-check', '--window-size=1280,820', ...a], {detached: true, stdio: 'ignore'}).unref();
    run([]); await sleep(20000); say(`   ${name}, 1 tab: ${memory(name)}`); run(['/', '/long', '/form', '/art'].map(p => W + p)); await sleep(18000); say(`   ${name}, 5 tabs: ${memory(name)}`); await shot('19-' + name); ps(`Get-Process ${name} -EA SilentlyContinue | Stop-Process -Force`);
  }
});

const who = () => ps("Get-CimInstance Win32_Process | ? {$_.Name -match 'Xenon|arti' -and $_.CommandLine -notmatch '--type='} | % { \"$($_.ProcessId) $($_.Name) $($_.CommandLine)\" }").replaceAll(APP, '');
await part('Update the way Xenon does it', async () => {
  await start(); await go(W + '/art'); await go(W + '/long'); await ev(W + '/long', 'scrollTo(0,1500)'); await sleep(6500);
  // update.rs starts the setup and then closes Xenon.
  const t = Date.now(), s = spawn(setup, ['/S', '/UPDATE'], {env: {...process.env, XENON_UPDATE_PROFILE: 'Default'}, stdio: 'ignore'}); let code = null; s.on('exit', c => { code = c; say(`   setup ended after ${Math.round((Date.now() - t) / 1000)} s`); });
  await sleep(700); await shot('20-updating'); await act('exit').catch(() => {}); await until(async () => !/Xenon\.exe/.test(who()), 15000); ck('Xenon closed', !/Xenon\.exe/.test(who()));
  await until(async () => /Xenon\.exe/.test(who()), 120000); say(`   Xenon is back after ${Math.round((Date.now() - t) / 1000)} s`); await sleep(6000); await shot('21-after-update'); say('   running: ' + who().replace(/\r?\n/g, ' ; '));
  await until(() => code !== null, 60000); ck('setup ends well', code, 0); if (code === null) { say('   windows: ' + ps("Get-Process | ? {$_.MainWindowTitle} | % { \"$($_.ProcessName): $($_.MainWindowTitle)\" }").replace(/\r?\n/g, ' ; ')); s.kill(); }
  ck('new files are in place, old ones gone', [fs.existsSync(EXE), fs.existsSync(path.join(APP, '.old')), fs.existsSync(path.join(APP, '.new'))], [true, false, false]);
  await killAll(); await start('--restore-session'); ck('tabs are there after the update', (await S()).tabs.map(t => t.title).sort().filter(t => /Harbour|Long/.test(t)), ['Harbour story', 'Long page']); await killAll();
});

await part('Uninstall', async () => {
  spawnSync(path.join(APP, 'Uninstall.exe'), ['/S', `_?=${APP}`], {timeout: 120000}); await sleep(3000);
  ck('program is gone', fs.existsSync(EXE), false); ck('no longer registered', [ps("(Get-ItemProperty 'HKCU:\\Software\\RegisteredApplications' -EA SilentlyContinue).Xenon"), fs.existsSync(path.join(USERPROFILE, 'Desktop/Xenon.lnk'))], ['', false]); ck('your data is kept', fs.existsSync(path.join(DATA, 'xenon.json')));
});

say(`\n${bad ? bad + ' FAILED' : 'ALL PASSED'}`);
server.close();
process.exit(bad ? 1 : 0);
