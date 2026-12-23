// The page script that hides the time zone: in Paris it has to answer exactly like a phone in UTC. node test/utc.mjs
import {execFileSync} from 'node:child_process';
import fs from 'node:fs';
import vm from 'node:vm';
const E = ['new Date(2026,6,1,12,30).getTime()', 'new Date(99,0).getTime()', 'new Date("2026-07-01T10:00").getTime()', 'new Date("2026-07-01").getTime()', 'new Date("July 1, 2026 10:00").getTime()', 'new Date("2026-07-01T10:00+02:00").getTime()', 'Date.parse("1 Jul 2026 10:00")', 'String(new Date(1e12))', 'new Date(1e12).toDateString()+new Date(1e12).toTimeString()', 'new Date(1e12).getHours()+" "+new Date(1e12).getTimezoneOffset()+" "+new Date(1e12).getDay()', '(d=>{d.setHours(3,4);return d.toISOString()})(new Date(1e12))', 'new Date(1e12).toLocaleString("de")', 'new Date(1e12).toLocaleTimeString("en",{hour:"numeric"})', 'Intl.DateTimeFormat().resolvedOptions().timeZone', 'new Intl.DateTimeFormat("en",{timeStyle:"long"}).format(1e12)', 'new Date(new Date(1e12)).getTime()', 'new Date(1e12) instanceof Date', 'typeof Date()', 'String(new Date(NaN))', 'new Date("x").getTime()', '(class A extends Date{}, new (class A extends Date{f(){return this.getHours()}})(1e12).f())', 'new Date(1e12).constructor===Date', 'new Date(2026,2,29,2,30).toISOString()', 'new Date(1e12).toLocaleString("en",{timeZone:"Asia/Tokyo"})'];
const run = shim => JSON.stringify(E.map(e => { const c = vm.createContext({}); vm.runInContext('var window=globalThis', c); if (shim) vm.runInContext(fs.readFileSync(new URL('../app/src/main/assets/utc.js', import.meta.url), 'utf8'), c); try { return vm.runInContext(e, c); } catch (x) { return String(x); } }));
if (process.argv[2]) console.log(run(process.argv[2] === 'shim'));
else {
  const go = (TZ, how) => JSON.parse(execFileSync(process.execPath, [new URL(import.meta.url).pathname, how], {env: {...process.env, TZ}}));
  const want = go('UTC', 'plain'), got = go('Europe/Paris', 'shim'); let bad = 0;
  E.forEach((e, i) => { if (want[i] !== got[i]) { bad++; console.log('FAIL', e, got[i], 'want', want[i]); } });
  console.log(bad ? bad + ' FAILED' : `${E.length} ok`); process.exit(bad ? 1 : 0);
}
