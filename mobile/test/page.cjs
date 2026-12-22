// The script Xenon puts into pages (PAGE_JS in Web.kt) and reader mode, in a real Chromium against the real Rust core.
// node test/page.cjs  (needs Playwright; builds the core's bridge first)
const fs = require('fs'), path = require('path'), {spawn, execSync} = require('child_process');
const {chromium} = require('playwright');
const here = path.join(__dirname, '..');
const KEY = 'xtest';
const PAGE_JS = fs.readFileSync(here + '/app/src/main/java/app/xenon/Web.kt', 'utf8').match(/PAGE_JS = """([\s\S]*?)"""/)[1].replaceAll('$KEY', KEY);
execSync('cargo build -q --release --example bridge', {cwd: here + '/core', stdio: 'inherit'});
const core = spawn((process.env.CARGO_TARGET_DIR || here + '/core/target') + '/release/examples/bridge');
let wait = [], buf = '';
core.stdout.on('data', d => { buf += d; for (let i; (i = buf.indexOf('\n')) >= 0; buf = buf.slice(i + 1)) wait.shift()(JSON.parse(buf.slice(0, i))); });
const ask = (...a) => new Promise(ok => { wait.push(ok); core.stdin.write(JSON.stringify(a) + '\n'); });
let bad = 0;
const is = (name, got, want) => { const ok = JSON.stringify(got) === JSON.stringify(want); if (!ok) bad++; console.log(ok ? 'ok  ' : 'FAIL', name, ok ? '' : `got ${JSON.stringify(got)} want ${JSON.stringify(want)}`); };

const text = 'The harbour of the town was one of the most important places for trading grain in the nineteenth century, and the old warehouses still remind people of that time today. ';
const article = `<!doctype html><html lang=en><title>Harbour</title><h1>Harbour</h1><div class="ad_banner" id=ad>AD</div><iframe src="/frame.html"></iframe><article>${`<p>${text.repeat(3)}</p>`.repeat(8)}</article>
<script>window.log = []; for (const u of ['https://securepubads.g.doubleclick.net/tag/js/gpt.js', '/own.js']) { const s = document.createElement('script'); s.src = u; s.onload = () => log.push('loaded'); s.onerror = () => log.push('blocked'); document.head.append(s); }</script>`;
const files = {'/': article, '/csp': article, '/frame.html': '<div class="ad_banner" id=ad>AD</div>', '/own.js': '1', '/blank': '<!doctype html><p>Hi'};

(async () => {
  const browser = await chromium.launch(), ctx = await browser.newContext(), page = await ctx.newPage(), reader = [];
  await ctx.route('**/*', async r => {
    const q = r.request(), u = new URL(q.url()), main = q.isNavigationRequest() && q.frame() === page.mainFrame();
    if (await ask('check', q.url(), page.url(), (await q.allHeaders()).accept || '*/*', main ? '1' : '0') === 'true') return r.fulfill({status: 403, body: ''});
    const body = files[u.pathname];
    r.fulfill({status: body == null ? 404 : 200, body: body || '', headers: {'content-type': u.pathname.endsWith('.js') ? 'text/javascript' : 'text/html', ...(u.pathname === '/csp' ? {'content-security-policy': "default-src 'self'; script-src 'self' 'unsafe-inline' https:; style-src 'none'"} : {})}});
  });
  // What WebMessageListener does: an object with postMessage and onmessage, answered by Client in Web.kt.
  await ctx.exposeBinding('__tell', async ({page, frame}, data) => {
    const o = JSON.parse(data);
    if ('reader' in o) { if (frame === page.mainFrame()) reader.push(o.reader); return ''; }
    if ('hello' in o) { const c = await ask('cosmetic', new URL(frame.url()).origin + '/'); if (!c) return ''; const j = JSON.parse(c); delete j.script; return JSON.stringify(j); }
    const css = await ask('generic', data); return css && JSON.stringify({css});
  });
  await ctx.addInitScript(`{ const tell = window.__tell; window.__xenon = {postMessage(d) { tell(d).then(a => a && this.onmessage({data: a})); }}; ${PAGE_JS} }`);
  const shown = (f, id = 'ad') => f.evaluate(id => getComputedStyle(document.getElementById(id)).display, id);

  for (const p of ['/', '/csp']) {
    await page.goto('https://news.example' + p); await page.waitForTimeout(700);
    is(p + ' ad script blocked, own script loaded', (await page.evaluate('log')).sort(), ['blocked', 'loaded']);
    is(p + ' ad box hidden', await shown(page), 'none');
    is(p + ' ad box in a frame hidden', await shown(page.frames()[1]), 'none');
    await page.evaluate(() => { const d = document.createElement('div'); d.className = 'x adsbygoogle-wrapper'; d.id = 'late'; d.textContent = 'AD'; document.body.append(d); }); await page.waitForTimeout(500);
    is(p + ' ad box added later hidden', await shown(page, 'late'), 'none');
    is(p + ' page cannot see the line to Xenon', await page.evaluate(k => [typeof window.__xenon, Object.keys(window).includes(k)], KEY), ['undefined', false]);
  }
  is('a site with its own rules gets a script', JSON.parse(await ask('cosmetic', 'https://www.youtube.com/')).script.length > 100, true);

  const read = n => fs.readFileSync(here + '/../xenon/pages/' + n, 'utf8');
  const js = `(()=>{let module;${read('Readability.js')}\nreturn (${read('reader.js')})})()(t=>window['${KEY}'](t),${JSON.stringify(JSON.stringify({theme: 'auto', size: 19, width: 1, sans: false, dark: false, accent: '#4A5AEF', still: true}))})`;
  await page.goto('https://news.example/'); await page.waitForTimeout(300); await page.evaluate(js); await page.waitForTimeout(500);
  is('reader opens on an article', [reader.at(-1), await page.evaluate("!!document.querySelector('html>xenon-reader')")], ['2', true]);
  await page.evaluate("document.querySelector('html>xenon-reader')?.dispatchEvent(new CustomEvent('xenon',{detail:''}))"); await page.waitForTimeout(500);
  is('reader closes', await page.evaluate("!!document.querySelector('html>xenon-reader')"), false);
  await page.goto('https://news.example/blank'); await page.evaluate(js); await page.waitForTimeout(500);
  is('no article: says so', reader.at(-1), 'none');
  console.log(bad ? bad + ' FAILED' : 'all passed'); process.exit(bad ? 1 : 0);
})();
