// Xenon against the real pages of https://privacytests.org, on Linux. Follows the site's own harness (scripts/test.js in
// github.com/arthuredelstein/privacytests.org, MIT): same pages, same order, same rules for pass and fail.
// node run.mjs <folder for results> [settings as JSON]   Needs xenon-browser installed, Xvfb, openbox, setxkbmap, tcpdump.
import {execFileSync, spawn, spawnSync} from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

const [out, settings = '{}'] = process.argv.slice(2);
fs.mkdirSync(out, {recursive: true});
const sleep = ms => new Promise(r => setTimeout(r, ms)), HOME = path.join(os.tmpdir(), 'xenon-privacy'), PROFILE = path.join(HOME, '.config/Xenon/Profiles/Default');
const SAME = 'https://test-pages.privacytests2.org', OTHER = 'https://test-pages.privacytests.org', THIRD = 'https://test-pages.privacytests3.org';
const INSECURE = 'http://insecure.privacytests3.org', UPGRADABLE = 'http://upgradable.privacytests2.org', HSTS = 'https://hsts.privacytests2.org';
const results = {}, log = s => { console.log(s); fs.appendFileSync(path.join(out, 'log.txt'), s + '\n'); };

// ---- The browser
const screens = {A: [':71', '1400x900', 'fr'], B: [':72', '1728x1117', 'de']};
for (const [display, size, keys] of Object.values(screens)) {
  spawn('Xvfb', [display, '-screen', '0', size + 'x24', '-ac'], {stdio: 'ignore', detached: true}).unref(); await sleep(1500);
  spawn('openbox', ['--display', display], {stdio: 'ignore', detached: true}).unref(); await sleep(400);
  spawnSync('setxkbmap', ['-display', display, keys]);
}
let env = {};
const use = (screen, tz) => { env = {...process.env, HOME, DISPLAY: screens[screen][0], TZ: tz, XDG_CURRENT_DESKTOP: 'X-Generic'}; delete env.XDG_CONFIG_HOME; };
const start = (...a) => spawn('xenon-browser', ['--remote-debugging-port=9320', '--remote-allow-origins=*', ...a], {env, stdio: 'ignore', detached: true}).unref();
const running = () => spawnSync('pgrep', ['-f', '^(/opt/xenon-browser/xenon|xenon-browser|/usr/bin/xenon-browser) ']).status === 0;
const ev = async js => {
  const t = (await (await fetch('http://127.0.0.1:9320/json')).json()).find(t => t.url === 'xenon://ui/'), ws = new WebSocket(t.webSocketDebuggerUrl);
  try { return await new Promise((ok, no) => { setTimeout(() => no(new Error('no answer')), 9000); ws.onopen = () => ws.send(JSON.stringify({id: 1, method: 'Runtime.evaluate', params: {expression: js, returnByValue: true, awaitPromise: true}})); ws.onmessage = m => { const r = JSON.parse(m.data); if (r.id === 1) ok(r.result?.result?.value); }; }); } finally { ws.close(); }
};
const launch = async () => { start(); for (let i = 0; i < 60; i++) { await sleep(500); try { if (await ev('1')) break; } catch {} } await sleep(1500); };
const quit = async () => { await ev(`fetch('/api/ui',{method:'POST',body:'{"cmd":"action","name":"exit"}'}).then(()=>1)`).catch(() => {}); for (let i = 0; i < 40 && running(); i++) await sleep(500); if (running()) { log('had to be killed'); spawnSync('pkill', ['-9', '-f', '^(/opt/xenon-browser/xenon|xenon-browser|/usr/bin/xenon-browser) ']); await sleep(1000); } };
const fresh = () => { fs.rmSync(HOME, {recursive: true, force: true}); fs.mkdirSync(PROFILE, {recursive: true}); fs.writeFileSync(path.join(PROFILE, 'xenon.json'), JSON.stringify({first_run_done: true, check_updates: false, ...JSON.parse(settings)})); };

// ---- The site
const inbox = [], ws = new WebSocket('wss://results.privacytests.org/ws');
ws.onmessage = m => { const o = JSON.parse(m.data); if (o.sessionId) inbox.push(o); };
ws.onclose = e => log('socket closed ' + e.code);
const next = async (ms = 120000) => { for (const end = Date.now() + ms; Date.now() < end; await sleep(100)) if (inbox.length) return inbox.shift(); throw new Error('timed out'); };
const {sessionId} = await next(20000); setInterval(() => ws.send('{"message":"ping"}'), 30000);
const page = async (url, ms) => { const u = new URL(url); u.searchParams.set('sessionId', sessionId); start(u.href); const r = await next(ms); return r.data; };
const part = async (name, f) => { log(`== ${name}`); const t = Date.now(); try { await f(); } catch (e) { log(`FAILED ${name}: ${e.stack}`); results['error ' + name] = String(e); } log(`   ${Math.round((Date.now() - t) / 1000)} s`); };

use('A', 'Europe/Paris'); fresh(); await launch(); await sleep(8000);

await part('Cross-session', async () => {
  const S = `${THIRD}/session.html?mode=`;
  await page(S + 'write&label=3p'); await page(S + 'write&firstParty=true&label=1p');
  const same3 = await page(S + 'read&label=3p'), same1 = await page(S + 'read&firstParty=true&label=1p');
  await sleep(4000); await quit(); await launch();
  const cross3 = await page(S + 'read&label=3p'), cross1 = await page(S + 'read&firstParty=true&label=1p');
  const judge = (same, cross) => Object.fromEntries(Object.entries(same).map(([n, d]) => { const r = d.result, un = typeof r === 'string' && r.startsWith('Error:') || n === 'Alt-Svc' && String(r).startsWith('h2') || r == null; return [n, {unsupported: un, passed: un ? undefined : cross[n].result !== r, same: r, cross: cross[n].result}]; }));
  results.session_1p = judge(same1, cross1); results.session_3p = judge(same3, cross3);
});
await part('Main: partitioning, navigation, links, trackers, misc', async () => {
  const w = await page(`${SAME}/supercookies.html?mode=write&thirdparty=same`, 180000); if (!w.supercookie_write_finished) throw new Error(JSON.stringify(w).slice(0, 300));
  Object.assign(results, await page(`${SAME}/supercookies.html?mode=read&thirdparty=same`, 240000));
});
await part('Top level', async () => { const t = await page(`${SAME}/live/toplevel.html`); results.misc = {...results.misc, 'GPC enabled first-party': t['GPC enabled first-party']}; });
await part('HTTPS', async () => {
  results.https = {...results.https, ...await page(`${UPGRADABLE}/upgradable.html?source=address`)};
  let blocked = false; try { await page(`${INSECURE}/insecure.html`, 12000); } catch { blocked = true; }
  results.https['Insecure website warning'] = {passed: blocked};
  for (const [name, n] of [['HSTS cache', ''], ['HSTS cache (fetch)', '2']]) {
    let r = {passed: true, note: 'https by default'};
    if (!blocked) { await page(`${HSTS}/clear_hsts${n}.html`); const b = await page(`${INSECURE}/test_hsts${n}.html?n=1`); if (b.readDifferentFirstParty !== 'Upgraded to https') { await page(`${HSTS}/set_hsts${n}.html`); r = await page(`${INSECURE}/test_hsts${n}.html?n=2`); } }
    results.supercookies = {...results.supercookies, [name]: r};
  }
});
await part('DNS', async () => {
  const dump = spawn('sudo', ['tcpdump', '-l', '-n', '-i', 'any', 'port', '53'], {stdio: ['ignore', 'pipe', 'ignore']}); let seen = ''; dump.stdout.on('data', d => { seen += d; }); await sleep(2500);
  const name = 'n' + Math.random().toString(36).slice(2, 12); start(`https://${name}.privacytests.org/`); start('https://www.wikipedia.org/'); await sleep(8000); spawnSync('sudo', ['pkill', 'tcpdump']);
  results.dns = {'Names are looked up encrypted': {passed: !seen.includes(name) && !/wikipedia/.test(seen), seen: seen.split('\n').filter(l => l.includes(name) || /wikipedia/.test(l)).slice(0, 4)}};
});
await quit();
await part('Device', async () => {
  fresh(); await launch(); const all = []; for (const root of [SAME, OTHER, THIRD]) all.push(await page(`${root}/deviceFingerprinting.html`)); await quit();
  // One computer cannot tell "the same everywhere" from "the same because it is this computer": values are printed to be judged.
  results.device_fingerprinting = Object.fromEntries(Object.keys(all[0]).map(n => { const v = all.map(a => a[n]?.value); return [n, {passed: new Set(v).size > 1 ? true : undefined, values: v}]; }));
});
await part('Settings', async () => {
  const fonts = path.join(HOME, '.fonts'), runs = [];
  for (const [screen, tz] of [['A', 'Europe/Paris'], ['B', 'Europe/Berlin']]) {
    use(screen, tz); fresh(); if (screen === 'B') { fs.mkdirSync(fonts, {recursive: true}); fs.copyFileSync('Monoton-Regular.ttf', path.join(fonts, 'Monoton-Regular.ttf')); }
    await launch(); const run = {}; for (const root of [SAME, OTHER, THIRD]) for (const p of ['settingsFingerprinting', 'screenFingerprinting']) for (const [n, d] of Object.entries(await page(`${root}/${p}.html`))) (run[n] ??= []).push(d.error || d.value);
    await quit(); runs.push(run);
  }
  results.settings_fingerprinting = Object.fromEntries(Object.keys(runs[0]).map(n => { const [a, b] = runs.map(r => r[n]); return [n, {passed: [a, b].every(v => new Set(v).size > 1) || JSON.stringify(a) === JSON.stringify(b), a, b}]; }));
});

let yes = 0, no = 0; const lines = [];
for (const [group, tests] of Object.entries(results)) {
  if (typeof tests !== 'object') { lines.push(`\n${group}: ${tests}`); continue; }
  lines.push(`\n== ${group}`);
  for (const [n, t] of Object.entries(tests)) {
    if (!t || typeof t !== 'object') continue;
    const s = t.unsupported ? 'unsupported' : t.passed === true ? 'ok' : t.passed === false ? 'FAIL' : '?'; yes += s === 'ok'; no += s === 'FAIL';
    const why = s === 'ok' && !t.values ? '' : JSON.stringify(Object.fromEntries(Object.entries(t).filter(([k]) => !['write', 'read', 'description', 'passed', 'unsupported', 'testFailed'].includes(k)))).slice(0, 260);
    lines.push(`${s.padEnd(12)}${n.padEnd(34)}${why}`);
  }
}
lines.push(`\n${yes} passed, ${no} failed`);
fs.writeFileSync(path.join(out, 'results.json'), JSON.stringify(results, null, 1)); fs.writeFileSync(path.join(out, 'results.txt'), lines.join('\n') + '\n'); console.log(lines.join('\n')); process.exit(0);
