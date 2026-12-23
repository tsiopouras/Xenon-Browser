// Reader mode: shows the article in a modal dialog above the untouched page. Runs in the web page itself (never in
// xenon://), so everything the article needs is built node by node from an allow-list: no HTML parsing, no page styles.
(tell, text) => {
  let prefs = JSON.parse(text);
  const KEEP = new Set(('a abbr address b bdi bdo blockquote br caption cite code col colgroup dd del details dfn div dl dt em figcaption figure h1 h2 h3 h4 h5 h6 ' +
    'hr i img ins kbd li mark ol p picture pre q rp rt ruby s samp section small source span strong sub summary sup table tbody td tfoot th thead time tr u ul var wbr').split(' '));
  const MATH = new Set('math mfrac mi mn mo mover mpadded mroot mrow ms mspace msqrt mstyle msub msubsup msup mtable mtd mtext mtr munder munderover semantics'.split(' '));
  const DROP = new Set(('script style template noscript iframe frame object embed input button select textarea svg canvas video audio link meta title annotation annotation-xml').split(' '));
  const ATTRS = {'*': ['id', 'dir', 'lang', 'title'], img: ['alt', 'width', 'height', 'srcset', 'sizes', 'referrerpolicy'], source: ['srcset', 'sizes', 'media', 'type'],
    td: ['colspan', 'rowspan', 'headers'], th: ['colspan', 'rowspan', 'scope'], col: ['span'], colgroup: ['span'], ol: ['start', 'reversed', 'type'], li: ['value'], time: ['datetime'], details: ['open'], math: ['display']};
  const link = (value, allowed) => { try { const u = new URL(value, document.baseURI); return allowed.test(u.protocol) ? u.href : ''; } catch { return ''; } };

  /** A clean copy of `from`'s children inside `to`. */
  const copy = (from, to) => {
    for (const n of from.childNodes) {
      if (n.nodeType === 3) to.append(n.data);
      if (n.nodeType !== 1) continue;
      const tag = n.localName;
      if (DROP.has(tag)) continue;
      const math = MATH.has(tag);
      if (!KEEP.has(tag) && !math) { copy(n, to); continue; }
      const e = math ? document.createElementNS('http://www.w3.org/1998/Math/MathML', tag) : document.createElement(tag);
      for (const a of [...ATTRS['*'], ...(ATTRS[tag] || [])]) if (n.hasAttribute(a)) e.setAttribute(a, n.getAttribute(a));
      if (tag === 'a' && n.hasAttribute('href')) { const u = link(n.getAttribute('href'), /^(https?|mailto|tel|file):$/); if (u) { e.href = u; e.rel = 'noopener'; } }
      if (tag === 'img') { const u = link(n.getAttribute('src') ?? '', /^(https?|data|blob|file):$/); if (n.getAttribute('src') && u) e.src = u; else if (!n.hasAttribute('srcset')) continue; }
      copy(n, e);
      to.append(e);
    }
    return to;
  };
  const make = (tag, props, ...kids) => { const e = Object.assign(document.createElement(tag), props); e.append(...kids); return e; };

  const doc = document.cloneNode(true);
  // Lazy images often keep the real one in <noscript>, which is plain text in a page that runs scripts.
  for (const n of doc.querySelectorAll('noscript')) {
    const src = /^\s*<img\b[^>]*?\ssrc\s*=\s*["']([^"']+)["'][^>]*>\s*$/i.exec(n.textContent)?.[1];
    if (src) { const i = doc.createElement('img'); i.setAttribute('src', src.replaceAll('&amp;', '&')); n.replaceChildren(i); }
  }
  let art = null;
  try { art = new Readability(doc, {serializer: e => e}).parse(); } catch (e) { console.warn('Reader mode:', e); }
  if (!art || art.length < 200) return tell('none');

  const words = e => e.textContent.trim().replace(/\s+/g, ' ');
  // "Headline | Site name": the page's own heading is the headline.
  const title = [...document.querySelectorAll('h1')].map(words).find(t => t.length > 5 && art.title?.startsWith(t)) || art.title || document.title;
  // The author is in the header already.
  if (art.byline) [...art.content.querySelectorAll('*')].find(e => words(e).replace(/^by:? /i, '') === art.byline.trim().replace(/^by:? /i, ''))?.remove();
  // Readability leaves a repeated headline in when it is not in Latin script.
  const first = art.content.querySelector('h1,h2');
  if (first && words(first) === title.trim()) first.remove();

  const css = new CSSStyleSheet();
  css.replaceSync(`
:host{all:initial!important;display:contents!important}
:host::before,:host::after{content:none!important}
dialog{--bg:#fbfbfc;--fg:#1b1c21;--muted:#6b6e78;--line:#e3e4e9;--soft:#f1f2f5;--link:var(--accent);color-scheme:light;
  position:fixed;inset:0;width:100%;height:100%;max-width:none;max-height:none;margin:0;padding:0;border:0;outline:0;overflow:auto;overscroll-behavior:contain;scrollbar-color:var(--muted) var(--bg);background:var(--bg);color:var(--fg);
  font:var(--size)/1.65 Georgia,"Times New Roman",serif;user-select:text;cursor:auto;-webkit-font-smoothing:antialiased;animation:in .2s ease-out}
dialog.sans{font-family:"Segoe UI Variable Text","Segoe UI",system-ui,sans-serif}
dialog.sepia{--bg:#f7f0e1;--fg:#3b3024;--muted:#7b6b55;--line:#e3d8c1;--soft:#efe5d0;--link:color-mix(in srgb,var(--accent) 75%,#3b3024)}
dialog.dark{--bg:#141518;--fg:#d8d9de;--muted:#9a9ca6;--line:#2c2e35;--soft:#1f2025;--link:color-mix(in srgb,var(--accent) 65%,#fff);color-scheme:dark}
dialog::backdrop{display:none}
@keyframes in{from{opacity:0}}
article{box-sizing:border-box;max-width:calc(var(--width) + 120px);margin:0 auto;padding:56px 60px 120px;overflow-wrap:break-word}
header{margin-bottom:1.8em;padding-bottom:1.2em;border-bottom:1px solid var(--line)}
h1,h2,h3,h4,h5,h6{line-height:1.25;letter-spacing:-.01em;margin:1.7em 0 .6em;text-wrap:balance}
h2{font-size:1.35em}h3{font-size:1.15em}h4,h5,h6{font-size:1em}
article a+a{margin-inline-start:.5em}header h1{font-size:1.9em;margin:0 0 .4em}article h1{font-size:1.6em}
header p{margin:0;font:.78em/1.5 "Segoe UI Variable Text","Segoe UI",system-ui,sans-serif;color:var(--muted)}
p,ul,ol,dl,blockquote,pre,table,figure{margin:0 0 1.1em}
ul,ol{padding-inline-start:1.5em}li{margin:.3em 0}
a:any-link{color:var(--link);text-decoration:underline;text-decoration-thickness:1px;text-underline-offset:.16em}
:focus-visible{outline:2px solid var(--accent);outline-offset:2px;border-radius:3px}
dialog:focus-visible{outline:0}
img{max-width:100%;height:auto;border-radius:6px}
figure>img,p>img:only-child{display:block;margin-inline:auto}
figcaption,caption{font-size:.8em;line-height:1.45;color:var(--muted);margin-top:.5em;text-align:start}
blockquote{margin-inline:0;padding-inline-start:1.1em;border-inline-start:3px solid var(--line);color:var(--muted)}
code,kbd,samp,pre{font-family:ui-monospace,"Cascadia Mono",Consolas,monospace;font-size:.86em}
code,kbd,samp{background:var(--soft);padding:.12em .35em;border-radius:4px}
pre{direction:ltr;text-align:left;background:var(--soft);padding:.9em 1.1em;border-radius:8px;overflow-x:auto;line-height:1.5;tab-size:4}
pre code,pre samp{font-size:1em;background:none;padding:0}
table{display:block;width:fit-content;max-width:100%;overflow-x:auto;border-collapse:collapse;font-size:.86em;line-height:1.45}
th,td{padding:.45em .8em;border-bottom:1px solid var(--line);text-align:start;vertical-align:top}th{font-weight:600}
hr{border:0;border-top:1px solid var(--line);margin:2em 0}
mark{background:color-mix(in srgb,var(--accent) 25%,transparent);color:inherit}
nav{position:fixed;right:14px;top:50%;transform:translateY(-50%);display:flex;flex-direction:column;gap:2px;max-height:100%;overflow:auto;scrollbar-width:none;padding:4px;border-radius:12px;background:var(--bg);box-shadow:0 0 0 1px var(--line);opacity:.5;transition:opacity .15s;user-select:none}
nav:hover,nav:focus-within{opacity:1}
nav button{all:unset;box-sizing:border-box;flex:none;width:28px;height:28px;border-radius:8px;display:grid;place-items:center;color:var(--fg);font:15px/1 "Segoe UI Variable Text","Segoe UI",system-ui,sans-serif}
nav button:hover{background:var(--soft)}nav button:focus-visible{outline:2px solid var(--accent);outline-offset:-2px}nav button:disabled{opacity:.35}
nav svg{width:16px;height:16px;fill:none;stroke:currentColor;stroke-width:1.5;stroke-linecap:round;stroke-linejoin:round}
.still,.still *{animation:none!important;transition:none!important}
@media (prefers-reduced-motion:reduce){dialog,nav{animation:none;transition:none}}
@media (max-width:560px){article{padding-inline:22px 54px}nav{right:8px}}
@media print{dialog{position:static;height:auto;overflow:visible;animation:none;--bg:#fff!important;--fg:#000!important;--muted:#555!important;--line:#ccc!important;--soft:#f4f4f4!important;--link:#000!important;font-size:11.5pt}
  nav{display:none}article{max-width:none;padding:0}pre{white-space:pre-wrap}img,figure,tr{break-inside:avoid}h1,h2,h3{break-after:avoid}}`);
  // The page behind: no second scrollbar, and not on paper.
  const page = new CSSStyleSheet();
  page.replaceSync('@media screen{html{overflow:hidden!important}}@media print{html>:not(xenon-reader){display:none!important}html{background:#fff!important;overflow:visible!important;height:auto!important}}');

  const host = document.createElement('xenon-reader');
  const root = host.attachShadow({mode: 'closed'});
  root.adoptedStyleSheets = [css];
  const when = new Date(art.publishedTime || NaN);
  const by = [art.byline, art.siteName || location.hostname, isNaN(when) ? '' : when.toLocaleDateString(undefined, {dateStyle: 'long'})].filter(Boolean).join(' · ');
  const article = copy(art.content, make('article', {}, make('header', {}, make('h1', {textContent: title}), make('p', {textContent: by}))));
  article.dir = art.dir || getComputedStyle(document.body || document.documentElement).direction;
  article.lang = art.lang || document.documentElement.lang;

  const icon = d => { const s = document.createElementNS('http://www.w3.org/2000/svg', 'svg'), p = document.createElementNS('http://www.w3.org/2000/svg', 'path'); s.setAttribute('viewBox', '0 0 16 16'); p.setAttribute('d', d); s.append(p); return s; };
  const THEMES = ['auto', 'light', 'sepia', 'dark'], COLOURS = {auto: 'like Xenon', light: 'light', sepia: 'sepia', dark: 'dark'}, WIDTHS = ['narrow', 'medium', 'wide'];
  const set = change => { Object.assign(prefs, change); style(); tell(JSON.stringify({theme: prefs.theme, size: prefs.size, width: prefs.width, sans: prefs.sans})); };
  const button = (kid, onclick) => make('button', {type: 'button', onclick}, kid);
  const bigger = button('A', () => set({size: Math.min(32, prefs.size + 2)}));
  const smaller = button(make('small', {textContent: 'A', style: 'font-size:11px'}), () => set({size: Math.max(14, prefs.size - 2)}));
  const width = button(icon('M2 3v10M14 3v10M4.5 8h7M6.5 6l-2 2 2 2M9.5 6l2 2-2 2'), () => set({width: (prefs.width + 1) % 3}));
  const face = button('Aa', () => set({sans: !prefs.sans}));
  const colour = button(icon('M8 2.5a5.5 5.5 0 1 0 0 11zM8 2.5a5.5 5.5 0 0 1 0 11M5.5 4v8M3.5 6v4'), () => set({theme: THEMES[(THEMES.indexOf(prefs.theme) + 1) % 4]}));
  const done = button(icon('M4.5 4.5l7 7M11.5 4.5l-7 7'), () => close());
  const dialog = make('dialog', {tabIndex: -1, ariaLabel: 'Reader mode'}, make('nav', {ariaLabel: 'Reading options'}, bigger, smaller, width, face, colour, done), article);
  const name = (b, label) => { b.title = label; b.ariaLabel = label; };
  const style = () => {
    const theme = prefs.theme === 'auto' ? (prefs.dark ? 'dark' : 'light') : prefs.theme;
    dialog.className = [theme, prefs.sans && 'sans', prefs.still && 'still'].filter(Boolean).join(' ');
    for (const [k, v] of [['--size', prefs.size + 'px'], ['--width', [560, 700, 920][prefs.width] + 'px'], ['--accent', prefs.accent]]) dialog.style.setProperty(k, v);
    face.style.fontFamily = prefs.sans ? '' : 'Georgia,serif';
    bigger.disabled = prefs.size >= 32; smaller.disabled = prefs.size <= 14;
    name(bigger, 'Larger text'); name(smaller, 'Smaller text'); name(done, 'Leave reader mode (Esc)');
    name(width, `Page width: ${WIDTHS[prefs.width]}`); name(face, prefs.sans ? 'Font: sans-serif' : 'Font: serif'); name(colour, `Colours: ${COLOURS[prefs.theme]}`);
  };
  style();

  const address = () => location.href.split('#')[0], opened = address(), at = [scrollX, scrollY], signal = new AbortController();
  const close = () => {
    if (signal.signal.aborted) return;
    signal.abort();
    host.remove();
    document.adoptedStyleSheets = document.adoptedStyleSheets.filter(s => s !== page);
    scrollTo({left: at[0], top: at[1], behavior: 'instant'});
    tell('1');
  };
  const on = (target, type, f) => target?.addEventListener(type, f, {signal: signal.signal});
  on(host, 'xenon', e => { if (!e.detail) return close(); if (e.detail.give) return e.detail.give(article, dialog); // to listen.js
    const {dark, accent, still} = JSON.parse(e.detail); Object.assign(prefs, {dark, accent, still}); style(); });
  on(dialog, 'close', close);
  on(window, 'pagehide', close);
  // The page went elsewhere without loading (single-page sites).
  on(window.navigation, 'currententrychange', () => { if (address() !== opened) close(); });
  on(article, 'click', e => {
    const a = e.target.closest('a');
    if (!a?.hash || a.href.split('#')[0] !== opened) return;
    const target = root.getElementById(decodeURIComponent(a.hash.slice(1)));
    if (!target) return close(); // it is outside the article: go there on the page itself
    e.preventDefault();
    target.scrollIntoView();
  });
  // Chromium's own Ctrl+A would select the page behind, which it cannot.
  on(dialog, 'keydown', e => { if ((e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey && e.key.toLowerCase() === 'a') { e.preventDefault(); getSelection().selectAllChildren(article); } });
  // The page's own shortcuts and click handlers do not apply here.
  for (const t of ['keydown', 'keypress', 'keyup', 'click', 'auxclick', 'dblclick', 'mousedown', 'mouseup', 'pointerdown', 'pointerup', 'contextmenu', 'selectstart', 'copy', 'wheel']) on(dialog, t, e => e.stopPropagation());

  // shortcut: a playing player embedded from another site keeps playing; mute its frame from the browser if that annoys.
  for (const m of document.querySelectorAll('video,audio')) m.pause();
  root.append(dialog);
  document.documentElement.append(host);
  document.adoptedStyleSheets = [...document.adoptedStyleSheets, page];
  dialog.showModal();
  dialog.focus(); // keys scroll the article, not press the first button
  tell('2');
}
