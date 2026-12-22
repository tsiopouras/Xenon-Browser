// Highlights and notes, the page's side: paints the saved highlights without changing the page, makes new ones from the
// selection, and shows a small card for the one that was clicked. marks.rs keeps them.
tell => {
  const NAME = i => 'xenon-mark-' + i, COLOURS = [['yellow', '#ffd84d'], ['green', '#7ddf8f'], ['blue', '#7cc4ff'], ['pink', '#ff9ec4']];
  const sheet = new CSSStyleSheet();
  sheet.replaceSync(COLOURS.map(([, c], i) => `::highlight(${NAME(i)}){background-color:${c};color:#16171c}`).join(''));
  let marks = [], found = new Map(), look = {}, tries = 0, timer = 0;

  // ---- Finding a text again: the page's text without the differences in white space, and where each letter is
  const SKIP = 'script,style,noscript,textarea,select,xenon-mark,xenon-listen,xenon-reader';
  const read = () => {
    const walk = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT, n => n.parentElement?.closest(SKIP) ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT);
    let all = '';
    const at = [];
    for (let n; (n = walk.nextNode());) for (let i = 0; i < n.data.length; i++) if (!/\s/.test(n.data[i])) { all += n.data[i]; at.push(n, i); }
    return {all, at};
  };
  const dense = s => s.replace(/\s+/g, '');
  const place = (m, page) => {
    const text = dense(m.text), before = dense(m.before), after = dense(m.after);
    let best = -1, score = -1;
    for (let i = page.all.indexOf(text); i >= 0 && text; i = page.all.indexOf(text, i + 1)) {
      // The same words can be there more than once: the ones with the same neighbours are meant.
      let s = 0;
      while (s < before.length && page.all[i - 1 - s] === before[before.length - 1 - s]) s++;
      let e = 0;
      while (e < after.length && page.all[i + text.length + e] === after[e]) e++;
      if (s + e > score) { score = s + e; best = i; }
    }
    if (best < 0) return null;
    const r = document.createRange(), end = best + text.length - 1;
    r.setStart(page.at[best * 2], page.at[best * 2 + 1]); r.setEnd(page.at[end * 2], page.at[end * 2 + 1] + 1);
    return r;
  };
  const paint = () => {
    clearTimeout(timer);
    if (!document.body) return void (timer = setTimeout(paint, 100));
    if (marks.length && !document.adoptedStyleSheets.includes(sheet)) document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
    const page = marks.length ? read() : null;
    found = new Map();
    for (const m of marks) { const r = place(m, page); if (r) found.set(m.id, r); }
    COLOURS.forEach(([name], i) => {
      const rs = marks.filter(m => m.color === name && found.has(m.id)).map(m => found.get(m.id));
      if (rs.length) CSS.highlights.set(NAME(i), new Highlight(...rs)); else CSS.highlights.delete(NAME(i));
    });
    if (look.go && found.has(look.go)) { const r = found.get(look.go); look.go = 0; r.startContainer.parentElement?.scrollIntoView({block: 'center'}); }
    // Many pages bring their text later.
    if (found.size < marks.length && tries++ < 12) timer = setTimeout(paint, 250 * tries);
  };

  // ---- New ones
  const add = () => {
    const sel = getSelection();
    if (!sel || sel.isCollapsed || !sel.toString().trim()) return tell('{"op":"empty"}');
    const r = sel.getRangeAt(0), {all, at} = read(), edge = document.createRange();
    let a = -1, b = -1;
    for (let i = 0; i < all.length; i++) {
      const n = at[i * 2], o = at[i * 2 + 1];
      if (r.comparePoint(n, o) === 0 && r.comparePoint(n, o + 1) === 0) { if (a < 0) a = i; b = i; } else if (a >= 0) break;
    }
    if (a < 0) return tell('{"op":"empty"}');
    edge.setStart(at[a * 2], at[a * 2 + 1]); edge.setEnd(at[b * 2], at[b * 2 + 1] + 1);
    const text = edge.toString().replace(/\s+/g, ' ');
    if (text.length > 5000) return tell('{"op":"long"}');
    sel.removeAllRanges();
    tell(JSON.stringify({op: 'add', text, before: all.slice(Math.max(0, a - 40), a), after: all.slice(b + 1, b + 41)}));
  };

  // ---- The card
  let card = null;
  const make = (tag, props, ...kids) => { const e = Object.assign(document.createElement(tag), props); e.append(...kids); return e; };
  const shut = () => { card?.end(); card = null; };
  const show = m => {
    shut();
    const host = document.createElement('xenon-mark'), root = host.attachShadow({mode: 'closed'}), css = new CSSStyleSheet();
    css.replaceSync(`:host{all:initial!important}
div.card{position:fixed;margin:0;inset:auto;width:270px;box-sizing:border-box;border:0;padding:10px;border-radius:14px;color-scheme:${look.dark ? 'dark' : 'light'};background:light-dark(#fff,#26282e);color:light-dark(#16171c,#ededf0);
  box-shadow:0 0 0 1px light-dark(#0001,#fff2),0 8px 28px #0004;font:13px/1.45 "Segoe UI Variable Text","Segoe UI",system-ui,sans-serif}
textarea{all:unset;box-sizing:border-box;display:block;width:100%;min-height:58px;max-height:200px;field-sizing:content;overflow:auto;white-space:pre-wrap;overflow-wrap:anywhere;padding:8px 10px;border-radius:9px;background:light-dark(#f3f3f6,#1c1d21);cursor:text}
textarea:focus{box-shadow:0 0 0 2px ${look.accent}}textarea::placeholder{color:light-dark(#6e7180,#9a9daa)}
.row{display:flex;gap:6px;align-items:center;margin-top:9px}
button{all:unset;box-sizing:border-box;height:28px;padding:0 9px;border-radius:9px;display:grid;place-items:center;cursor:default}button:hover{background:light-dark(#0000000f,#ffffff17)}
button:focus-visible{outline:2px solid ${look.accent};outline-offset:1px}
.c{width:22px;height:22px;padding:0;border-radius:50%;background:var(--c)!important}.c[aria-checked=true]{box-shadow:0 0 0 2px light-dark(#fff,#26282e),0 0 0 4px ${look.accent}}
.gap{flex:1}`);
    root.adoptedStyleSheets = [css];
    const note = make('textarea', {placeholder: 'Add a note…', value: m.note, maxLength: 5000});
    note.ariaLabel = 'Note';
    let wait = 0;
    const save = () => { clearTimeout(wait); if (note.value !== m.note) { m.note = note.value; tell(JSON.stringify({op: 'set', id: m.id, note: m.note, color: m.color})); } };
    note.oninput = () => { clearTimeout(wait); wait = setTimeout(save, 700); };
    const dots = COLOURS.map(([name, c]) => {
      const b = make('button', {className: 'c', type: 'button', role: 'radio', title: name[0].toUpperCase() + name.slice(1), onclick: () => { m.color = name; dots.forEach(d => { d.ariaChecked = String(d === b); }); tell(JSON.stringify({op: 'set', id: m.id, note: note.value, color: name})); paint(); }});
      b.ariaLabel = b.title; b.ariaChecked = String(m.color === name); b.style.setProperty('--c', c);
      return b;
    });
    const box = make('div', {className: 'card', popover: 'manual', role: 'dialog', ariaLabel: 'Highlight'}, note,
      make('div', {className: 'row'}, ...dots, make('span', {className: 'gap'}), make('button', {type: 'button', textContent: 'Remove', onclick: () => { marks = marks.filter(x => x !== m); tell(JSON.stringify({op: 'remove', id: m.id})); card = {end: () => host.remove()}; shut(); paint(); }})));
    root.append(box);
    document.documentElement.append(host);
    box.showPopover();
    const r = [...found.get(m.id).getClientRects()].at(-1) || found.get(m.id).getBoundingClientRect(), h = box.offsetHeight;
    box.style.left = Math.max(8, Math.min(innerWidth - 278, r.left)) + 'px';
    box.style.top = (r.bottom + 8 + h < innerHeight ? r.bottom + 8 : Math.max(8, r.top - h - 8)) + 'px';
    if (!m.note) note.focus();
    for (const t of ['keydown', 'keyup', 'keypress', 'click', 'mousedown', 'mouseup', 'pointerdown', 'pointerup', 'wheel', 'input']) host.addEventListener(t, e => { if (e.key === 'Escape' && t === 'keydown') shut(); e.stopPropagation(); });
    card = {host, end: () => { save(); host.remove(); }};
  };
  addEventListener('mousedown', e => { if (card && e.target !== card.host) shut(); }, true);
  addEventListener('scroll', e => { if (card && e.target === document) shut(); }, {capture: true, passive: true});
  addEventListener('click', e => {
    // A link stays a link.
    if (!found.size || e.button || e.composedPath()[0]?.closest?.('a,button,input,select,textarea') || String(getSelection())) return;
    const m = marks.find(m => [...(found.get(m.id)?.getClientRects() || [])].some(r => e.clientX >= r.left && e.clientX <= r.right && e.clientY >= r.top && e.clientY <= r.bottom));
    if (m) { e.preventDefault(); e.stopPropagation(); show(m); }
  }, true);

  return text => {
    const m = JSON.parse(text);
    if (m.op === 'add') return add();
    look = {go: m.go || look.go, dark: m.dark, accent: m.accent};
    if (JSON.stringify(m.marks) !== JSON.stringify(marks)) { marks = m.marks; tries = 0; paint(); }
    const fresh = marks.find(x => x.id === m.show);
    if (fresh && found.has(fresh.id)) show(fresh);
  };
}
