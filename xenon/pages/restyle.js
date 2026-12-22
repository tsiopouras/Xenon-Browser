// "Restyle this site": the site's saved style, from before its first paint, and the small panel to change it. Runs in the
// web page; the panel sits in a closed shadow root. It only sends choices and selectors: the CSS itself is made and
// checked in the browser process (restyle.rs).
tell => {
  const sheet = new CSSStyleSheet();
  const put = () => { if (!document.adoptedStyleSheets.includes(sheet)) document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet]; };
  put();
  // A page may set its own list of style sheets while it starts.
  addEventListener('DOMContentLoaded', put, {once: true});
  addEventListener('load', put, {once: true});

  // ---- a selector that still fits tomorrow: an id or class a person wrote, else the way down from one
  const named = s => /^[a-z][\w-]{1,40}$/i.test(s) && !/\d{3}|^(css|sc|jsx|svelte)-/.test(s) && !/[a-z]\d+[A-Z]|\d[a-z]+\d/.test(s);
  const one = s => document.querySelectorAll(s).length === 1;
  const own = e => {
    if (e.id && named(e.id) && one('#' + CSS.escape(e.id))) return '#' + CSS.escape(e.id);
    const c = [...e.classList].filter(named).slice(0, 3).map(c => '.' + CSS.escape(c));
    for (const s of [...c, c.join('')]) if (s && one(e.localName + s)) return e.localName + s;
    return '';
  };
  const selector = e => {
    let path = '';
    for (let at = e; at && at !== document.documentElement; at = at.parentElement) {
      const s = at === document.body ? 'body' : own(at);
      if (s) return s + path;
      const same = [...(at.parentElement?.children ?? [])].filter(x => x.localName === at.localName);
      path = '>' + CSS.escape(at.localName) + (same.length > 1 ? `:nth-of-type(${same.indexOf(at) + 1})` : '') + path;
    }
    return '';
  };
  // Not the page itself: nearly all of its text, unless it only floats over it.
  const all = e => {
    if (e === document.body || e === document.documentElement) return true;
    for (let at = e; at && at !== document.body; at = at.parentElement) if (/fixed|sticky/.test(getComputedStyle(at).position)) return false;
    const text = document.body.innerText.length;
    return text > 200 && (e.innerText ?? '').length > text * .7;
  };

  // ---- the panel
  const make = (tag, props = {}, ...kids) => { const e = Object.assign(document.createElement(tag), props); e.append(...kids); return e; };
  const TINTS = [['', 'No tint'], ['#fff0d2', 'Warm'], ['#ffe3e8', 'Rose'], ['#dcf3e3', 'Mint'], ['#dcebff', 'Sky'], ['#eae2ff', 'Lilac']];
  const LINKS = [['', 'The site’s own'], ['#e5484d', 'Red'], ['#e07b00', 'Orange'], ['#1f9d55', 'Green'], ['#0a7cff', 'Blue'], ['#8a5cf6', 'Purple']];
  const FONTS = [['', 'The site’s own'], ['sans', 'Plain'], ['serif', 'Book'], ['easy', 'Easy to read'], ['mono', 'Typewriter'], ['comic', 'Comic']];
  const CSS_TEXT = `
:host{all:initial!important;position:fixed!important;inset:0!important;width:100vw!important;height:100vh!important;background:none!important;overflow:hidden!important;pointer-events:none!important}
*{box-sizing:border-box}
.card,.bar{--bg:#fff;--fg:#16171c;--muted:#6e7180;--line:rgba(20,20,40,.1);--hover:rgba(20,20,40,.06);color-scheme:only light;pointer-events:auto;position:absolute;background:var(--bg);color:var(--fg);border-radius:14px;box-shadow:0 0 0 1px var(--line),0 12px 40px rgba(0,0,0,.18);
  font:13px/1.35 "Segoe UI Variable Text","Segoe UI",system-ui,sans-serif;user-select:none;cursor:default}
.dark{--bg:#1e1f24;--fg:#ededf0;--muted:#9a9daa;--line:rgba(255,255,255,.1);--hover:rgba(255,255,255,.08);color-scheme:only dark}
.card{top:14px;right:14px;width:276px;max-height:calc(100vh - 28px);overflow:auto;padding:12px 14px 14px;animation:in .16s ease-out}
.bar{left:50%;bottom:20px;transform:translateX(-50%);display:flex;align-items:center;gap:4px;padding:7px 8px 7px 16px;white-space:nowrap}
@keyframes in{from{opacity:0;transform:translateY(-6px)}}
.still{animation:none}
header{display:flex;align-items:center;gap:8px;margin-bottom:10px}
header b{flex:1;min-width:0;font-weight:600;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.k{color:var(--muted);font-size:12px;margin:12px 0 6px}
.row{display:flex;align-items:center;gap:8px}
button,select{font:inherit;color:inherit;border:0;background:var(--hover);border-radius:9px;height:30px;padding:0 11px;cursor:default}
select{width:100%;color-scheme:inherit}select option{background:var(--bg);color:var(--fg)}
button:hover:not(:disabled){filter:brightness(.94)}.dark button:hover:not(:disabled){filter:brightness(1.25)}
button:disabled{opacity:.4}
:focus-visible{outline:2px solid var(--accent);outline-offset:2px}
.sw{width:26px;height:26px;padding:0;border-radius:50%;box-shadow:inset 0 0 0 1px var(--line);flex:none}
.sw.none{background:linear-gradient(135deg,transparent 46%,#e5484d 47%,#e5484d 53%,transparent 54%)}
.sw[aria-pressed=true]{outline:2px solid var(--accent);outline-offset:2px}
.x{width:28px;height:28px;padding:0;background:none;font-size:15px}
.grow{flex:1}.num{min-width:46px;text-align:center;font-variant-numeric:tabular-nums}
.main{background:var(--accent);color:#fff}
.link{background:none;color:var(--accent);padding:0 6px}
input[type=checkbox]{appearance:none;width:32px;height:19px;margin:0;border-radius:10px;background:var(--line);position:relative;transition:background .15s;flex:none}
input[type=checkbox]::after{content:"";position:absolute;left:2px;top:2px;width:15px;height:15px;border-radius:50%;background:#fff;transition:transform .15s;box-shadow:0 1px 2px rgba(0,0,0,.3)}
input[type=checkbox]:checked{background:var(--accent)}input[type=checkbox]:checked::after{transform:translateX(13px)}
.shield{position:absolute;inset:0;pointer-events:auto;cursor:crosshair}
.mark{position:absolute;border-radius:4px;background:color-mix(in srgb,var(--accent) 22%,transparent);box-shadow:0 0 0 2px var(--accent);pointer-events:none}`;

  let ui = null, st = null;
  const send = () => tell(JSON.stringify(st));
  const change = c => { Object.assign(st, c); send(); draw(); };

  function draw(focus) {
    const {root, box, host} = ui, keep = focus ?? root.activeElement?.dataset?.k;
    const button = (k, text, onclick, props = {}) => { const b = make('button', {type: 'button', textContent: text, onclick, ...props}); b.dataset.k = k; return b; };
    const swatches = (key, list) => make('div', {className: 'row'}, ...list.map(([c, name]) => {
      const b = button(key + c, '', () => change(key === 'tint' ? {tint: c, dark: isDark()} : {[key]: c}), {className: c ? 'sw' : 'sw none', title: name, ariaLabel: name, ariaPressed: String(st[key] === c)});
      b.style.backgroundColor = c;
      return b;
    }));
    const font = make('select', {ariaLabel: 'Font', onchange: () => change({font: font.value})}, ...FONTS.map(([v, t]) => new Option(t, v, false, v === st.font)));
    font.dataset.k = 'font';
    const on = make('input', {type: 'checkbox', checked: st.on, ariaLabel: 'Use this style', title: 'Use this style', onchange: () => change({on: on.checked})});
    on.setAttribute('role', 'switch'); on.dataset.k = 'on';
    const n = st.hide.length, plain = !st.tint && !st.links && !st.font && st.size === 100 && !n;
    const card = make('section', {className: `card${ui.dark ? ' dark' : ''}${ui.still || ui.shown ? ' still' : ''}`, ariaLabel: 'Restyle ' + host},
      make('header', {}, make('b', {textContent: host, title: host}), on, button('close', '✕', close, {className: 'x', title: 'Close (Esc)', ariaLabel: 'Close'})),
      make('div', {className: 'k', textContent: 'Page colour'}), swatches('tint', TINTS),
      make('div', {className: 'k', textContent: 'Links and buttons'}), swatches('links', LINKS),
      make('div', {className: 'k', textContent: 'Font'}), font,
      make('div', {className: 'k', textContent: 'Text size'}),
      make('div', {className: 'row'}, button('less', '−', () => change({size: st.size - 10}), {disabled: st.size <= 80, ariaLabel: 'Smaller text'}), make('span', {className: 'num', textContent: st.size + '%'}), button('more', '+', () => change({size: st.size + 10}), {disabled: st.size >= 200, ariaLabel: 'Larger text'})),
      make('div', {className: 'k', textContent: 'Hide parts of the page'}),
      make('div', {className: 'row'}, button('pick', n ? 'Hide more…' : 'Choose what to hide…', pick, {className: 'grow'}), ...n ? [button('undo', `Undo (${n})`, () => change({hide: st.hide.slice(0, -1)}))] : []),
      make('div', {className: 'k'}),
      button('reset', 'Back to the original', () => change({tint: '', links: '', font: '', size: 100, hide: [], on: true}), {disabled: plain, style: 'width:100%'}));
    card.style.setProperty('--accent', ui.accent);
    box.replaceChildren(card);
    ui.shown = true;
    if (keep) (box.querySelector(`[data-k="${keep}"]:not(:disabled)`) ?? card.querySelector('button')).focus({preventScroll: true});
  }
  const isDark = () => {
    for (const e of [document.body, document.documentElement]) {
      const m = e && getComputedStyle(e).backgroundColor.match(/[\d.]+/g);
      if (m && m[3] !== '0') return m[0] * .3 + m[1] * .59 + m[2] * .11 < 110;
    }
    return matchMedia('(prefers-color-scheme:dark)').matches && /dark/.test(getComputedStyle(document.documentElement).colorScheme);
  };

  // A layer over the page takes the pointer, so what is under it does not react, and frames (most ads) can be chosen too.
  function pick() {
    let at = null, up = 0;
    const mark = make('div', {className: 'mark', hidden: true}), shield = make('div', {className: 'shield'});
    const hint = make('span', {}), bar = make('div', {className: `bar${ui.dark ? ' dark' : ''}`, role: 'status'});
    const undo = make('button', {type: 'button', className: 'link', textContent: 'Undo', onclick: () => { st.hide = st.hide.slice(0, -1); send(); say(); }});
    const say = why => { hint.textContent = why ?? 'Click what you want to hide. ↑ takes more.'; undo.disabled = !st.hide.length; };
    bar.append(hint, undo, make('button', {type: 'button', className: 'main', textContent: 'Done', onclick: () => ui.stop()}));
    for (const e of [mark, bar]) e.style.setProperty('--accent', ui.accent);
    const chosen = () => { let e = at; for (let i = 0; e && i < up; i++) if (e.parentElement && !all(e.parentElement)) e = e.parentElement; return e; };
    const show = () => {
      const e = chosen();
      mark.hidden = !e;
      if (!e) return;
      const r = e.getBoundingClientRect();
      Object.assign(mark.style, {left: r.x + 'px', top: r.y + 'px', width: r.width + 'px', height: r.height + 'px'});
    };
    const find = e => { const hit = document.elementsFromPoint(e.clientX, e.clientY).find(x => x !== ui.el) ?? null; if (hit !== at) { at = hit; up = 0; } show(); };
    shield.addEventListener('pointermove', find);
    shield.addEventListener('click', e => {
      if (!e.isTrusted) return;
      find(e);
      const target = chosen(), s = target && !all(target) && selector(target);
      if (!s) return say('That is nearly the whole page. Choose a smaller part.');
      st.hide = [...st.hide.filter(x => x !== s), s];
      at = null; mark.hidden = true;
      send(); say();
    });
    const key = e => {
      if (e.key === 'ArrowUp') up++; else if (e.key === 'ArrowDown') up = Math.max(0, up - 1); else return;
      e.preventDefault(); show();
    };
    const again = () => show();
    ui.root.addEventListener('keydown', key);
    addEventListener('scroll', again, true);
    ui.stop = () => { ui.root.removeEventListener('keydown', key); removeEventListener('scroll', again, true); ui.stop = null; draw('pick'); };
    say();
    ui.box.replaceChildren(shield, mark, bar);
    bar.lastChild.focus({preventScroll: true});
  }

  function close() {
    if (!ui) return;
    ui.stop?.();
    ui.el.remove();
    ui = null;
    tell('closed');
  }
  function open(m) {
    const el = document.createElement('div'), root = el.attachShadow({mode: 'closed'}), css = new CSSStyleSheet(), box = make('div');
    css.replaceSync(CSS_TEXT);
    root.adoptedStyleSheets = [css];
    root.append(box);
    // The page's own shortcuts and click handlers do not apply here.
    for (const t of ['keydown', 'keypress', 'keyup', 'click', 'auxclick', 'dblclick', 'mousedown', 'mouseup', 'pointerdown', 'pointerup', 'pointermove', 'mousemove', 'contextmenu', 'change', 'input', 'focusin']) box.addEventListener(t, e => e.stopPropagation());
    st = m.style;
    ui = {el, root, box, host: m.host, dark: m.dark, accent: m.accent, still: m.still, shown: false, stop: null};
    el.popover = 'manual'; // the top layer: above dialogs too
    document.documentElement.append(el);
    try { el.showPopover(); } catch {}
    draw('close');
  }

  return text => {
    const m = JSON.parse(text);
    if (m.css != null) { sheet.replaceSync(m.css); put(); }
    if (m.op === 'open') ui ? close() : open(m);
    if (m.op === 'escape') ui?.stop ? ui.stop() : close();
  };
}
