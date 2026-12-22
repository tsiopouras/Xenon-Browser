// Translates a page in place. Runs in the web page itself, so it only ever moves the page's own nodes and sets text:
// what comes back from the translator is never parsed as HTML. The translator sees each stretch of text ("unit") with
// its inline elements as numbered tags. Every change is written down, so "Show original" can take it back exactly.
// shortcut: text in iframes, attributes (title, placeholder) and closed shadow roots stays as it is.
(tell) => {
  const SKIP = new Set('script style noscript template code pre kbd samp var textarea input select option datalist svg math canvas audio video object iframe embed img picture progress meter xenon-reader'.split(' '));
  const say = o => tell(JSON.stringify(o));
  const opaque = e => SKIP.has(e.localName) || e.translate === false || e.isContentEditable === true || e.classList.contains('notranslate');
  const display = e => getComputedStyle(e).display;
  const inline = e => /^(inline|contents|ruby)/.test(display(e));
  const hasBlock = e => [...e.children].some(c => !opaque(c) && (c.shadowRoot || !inline(c) || hasBlock(c)));
  const blank = n => n.nodeType === 8 || !n.textContent.trim();
  const up = n => n.parentElement ?? n.getRootNode().host ?? null;
  const banned = e => { for (; e; e = up(e)) if (opaque(e)) return true; return false; };

  let job = null, queue = new Set(), done = new Set(), waiting = null, mo, io, timer = 0, dirty = [], limit = 4000;
  let units = new WeakMap(); // parent element -> its units
  let owner = new WeakMap(); // text node or inline element -> its unit
  const cache = new Map();

  // ---- finding text
  const add = (p, nodes) => {
    while (nodes.length && blank(nodes[0])) nodes.shift();
    while (nodes.length && blank(nodes.at(-1))) nodes.pop();
    if (!nodes.length) return;
    // <li><a>Text</a></li>: the unit is what is inside the link.
    if (nodes.length === 1 && nodes[0].nodeType === 1) { if (!opaque(nodes[0])) add(nodes[0], [...nodes[0].childNodes]); return; }
    const texts = [];
    const mark = n => { if (n.nodeType === 3) texts.push(n); else if (n.nodeType === 1 && !opaque(n)) n.childNodes.forEach(mark); };
    nodes.forEach(mark);
    if (!texts.some(t => job.letters.test(t.data)) || texts.some(t => owner.has(t))) return;
    let box = p;
    while (box.parentElement && display(box) === 'contents') box = box.parentElement;
    const u = {p, nodes, texts, box, near: false, hidden: false};
    texts.forEach(t => owner.set(t, u));
    units.set(p, [...(units.get(p) || []), u]);
    units.set(box, [...new Set([...(units.get(box) || []), u])]);
    queue.add(u);
    io.observe(box);
  };
  const walk = parent => {
    let run = [];
    const flush = () => { if (run.length) add(parent.host ?? parent, run); run = []; };
    for (const n of [...parent.childNodes]) {
      if (n.nodeType !== 1) { run.push(n); continue; }
      if (opaque(n)) { if (inline(n)) run.push(n); else flush(); continue; }
      if (n.localName !== 'br' && !n.shadowRoot && inline(n) && !hasBlock(n)) { run.push(n); continue; }
      flush();
      if (n.localName !== 'br') visit(n);
    }
    flush();
  };
  const visit = e => {
    if (e.shadowRoot) { mo.observe(e.shadowRoot, WATCH); walk(e.shadowRoot); }
    walk(e);
  };

  // ---- to the translator and back
  const esc = s => s.replaceAll('\u00AD', '').replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;');
  const ENT = {amp: '&', lt: '<', gt: '>', quot: '"', apos: "'", '#39': "'", nbsp: '\u00A0'};
  const plain = s => s.replace(/&(amp|lt|gt|quot|apos|#39|nbsp);/g, (_, e) => ENT[e]);
  const source = u => {
    u.els = [null];
    u.gaps = new Set();
    const ser = n => {
      if (n.nodeType === 3) return esc(n.data);
      if (n.nodeType !== 1) return '';
      const k = u.els.push(n) - 1;
      if (n.nextSibling?.nodeType === 3 && /^\s/.test(n.nextSibling.data)) u.gaps.add(n);
      return opaque(n) || blank(n) ? `<img id=${k}>` : `<b id=${k}>${[...n.childNodes].map(ser).join('')}</b>`;
    };
    const html = u.nodes.map(ser).join('');
    const text = getComputedStyle(u.p).whiteSpace.startsWith('pre') ? html : html.replace(/[^\S\u00A0]+/g, ' ');
    [, u.lead, u.html, u.tail] = /^(\s*)(.*?)(\s*)$/s.exec(text);
    return u.html;
  };
  /** [text | {k, kids}], from the translator's numbered tags. */
  const parse = html => {
    const top = {k: 0, kids: []}, stack = [top];
    for (const [, close, tag, id, text] of html.matchAll(/<(\/?)(\w+)(?: id="?(\d+)"?)?[^>]*>|([^<]+)/g)) {
      const at = stack.at(-1);
      if (text != null) typeof at.kids.at(-1) === 'string' ? at.kids.push(at.kids.pop() + plain(text)) : at.kids.push(plain(text));
      else if (close) { if (stack.length > 1) stack.pop(); }
      else { const e = {k: +id, kids: []}; at.kids.push(e); if (tag !== 'img') stack.push(e); }
    }
    return top.kids;
  };
  /** Put the region's nodes in this order, moving as few as possible. */
  const order = (p, seq, end) => {
    let at = [...p.childNodes].find(n => seq.includes(n)) ?? end;
    for (const n of seq) if (n === at) at = at.nextSibling; else p.insertBefore(n, at);
  };
  const write = (u, n, s) => { u.wrote.push([n, n.data, s]); if (n.data !== s) n.data = s; };
  const apply = (u, html) => {
    queue.delete(u);
    if (u.dead || !u.nodes.every(n => n.parentNode === u.nodes[0].parentNode)) return;
    u.wrote = []; u.regions = []; u.made = [];
    const used = new Set();
    const fill = (p, nodes, kids) => {
      const pool = nodes.filter(n => n.nodeType === 3), seq = [];
      for (let i = 0; i < kids.length; i++) {
        const kid = kids[i];
        if (typeof kid === 'string') {
          let t = pool.shift();
          if (!t) u.made.push(t = document.createTextNode(''));
          owner.set(t, u);
          write(u, t, kid);
          seq.push(t);
          continue;
        }
        let e = u.els[kid.k];
        if (!e || used.has(e) && opaque(e)) continue;
        const again = used.has(e);
        if (again) { e = e.cloneNode(false); e.removeAttribute('id'); u.made.push(e); }
        used.add(e);
        // The translator loses spaces beside images and code.
        const text = kids[i + 1];
        if (opaque(e) && typeof text === 'string' && u.gaps.has(e) && !/^[\s.,;:!?)\]}»”]/.test(text)) kids[i + 1] = ' ' + text;
        seq.push(e);
        if (!opaque(e) && (again || !blank(e))) fill(e, [...e.childNodes], kid.kids);
      }
      for (const t of pool) { write(u, t, ''); seq.push(t); }
      for (const n of nodes) if (n.nodeType === 8 || n.nodeType === 1 && !used.has(n)) later.push([p, n, seq]);
      const same = nodes.every((n, i) => n === seq[i]) && nodes.length === seq.length;
      u.regions.push({p, nodes, seq, end: nodes.at(-1)?.nextSibling ?? null, same});
    };
    const later = [], kids = parse(html);
    if (u.lead) typeof kids[0] === 'string' ? kids[0] = u.lead + kids[0].trimStart() : kids.unshift(u.lead);
    if (u.tail) typeof kids.at(-1) === 'string' ? kids.push(kids.pop().trimEnd() + u.tail) : kids.push(u.tail);
    fill(u.nodes[0].parentNode, u.nodes, kids);
    // Whatever the translator dropped stays, at the end of where it was.
    for (const [, n, seq] of later) if (n.nodeType === 8 || !used.has(n)) seq.push(n);
    for (const r of u.regions) if (!r.same) order(r.p, r.seq, r.end);
    if (job.dir && u.p.style) { u.dir = u.p.getAttribute('dir'); u.p.setAttribute('dir', job.dir); }
    done.add(u);
  };
  const kill = u => {
    u.dead = true;
    queue.delete(u);
    u.texts.forEach(t => owner.delete(t));
    if (!done.delete(u)) return;
    for (const n of u.made) { owner.delete(n); n.remove(); }
    for (const [n, was, now] of u.wrote) if (n.data === now) n.data = was; // the page may have changed it since
    for (const r of u.regions) if (!r.same && r.nodes.every(n => n.parentNode === r.p)) order(r.p, r.nodes, null);
    if (job.dir && u.p.style && u.p.getAttribute('dir') === job.dir) u.dir == null ? u.p.removeAttribute('dir') : u.p.setAttribute('dir', u.dir);
  };

  // ---- what to translate next: what is on screen, then the rest from the top; hidden text once it shows
  const pump = () => {
    if (!job || waiting) return;
    if (done.size > limit) {
      for (const u of done) if (!u.p.isConnected) done.delete(u);
      limit = Math.max(4000, done.size * 2);
    }
    settle();
    const batch = [];
    let size = 0;
    const take = (u, max) => {
      const html = source(u), hit = cache.get(html);
      if (html.length > 50000) { queue.delete(u); return true; } // shortcut: one endless paragraph stays as it is, split at sentences if that ever matters
      if (hit != null) { apply(u, hit); mo.takeRecords(); return true; }
      batch.push(u);
      return (size += html.length) < max && batch.length < 40;
    };
    for (const u of queue) if (u.near && !take(u, 700)) break;
    if (!batch.length) for (const u of queue) {
      if (u.hidden || !u.near && (u.hidden = !u.box.checkVisibility())) continue;
      if (!take(u, 1500)) break;
    }
    if (!batch.length) { say({op: 'idle', run: job.run}); return; }
    waiting = batch;
    say({op: 'text', run: job.run, texts: batch.map(u => u.html)});
  };

  // ---- the page changes
  const WATCH = {childList: true, characterData: true, subtree: true};
  const settle = () => {
    dirty.push(...(mo?.takeRecords() ?? []));
    clearTimeout(timer); timer = 0;
    const records = dirty; dirty = [];
    const roots = new Set();
    for (const r of records) {
      const el = r.target.nodeType === 1 ? r.target : r.target.nodeType === 11 ? r.target.host : r.target.parentElement;
      const hit = new Set([owner.get(r.target), ...(units.get(el) || [])]);
      for (const n of [...r.addedNodes, ...r.removedNodes]) hit.add(owner.get(n));
      // An added block is a unit of its own: leave its neighbours alone.
      const blocks = r.type === 'childList' && [...r.addedNodes].every(n => n.nodeType === 1 && n.isConnected && !inline(n) || blank(n)) && ![...r.removedNodes].some(n => !blank(n));
      if (blocks) { for (const n of r.addedNodes) if (n.nodeType === 1) roots.add(n); continue; }
      for (const u of hit) if (u && !u.dead) kill(u);
      let e = el;
      while (e?.isConnected && up(e) && inline(e)) e = up(e);
      if (e?.isConnected) roots.add(e);
    }
    mo?.takeRecords(); // our own undoing
    for (const e of roots) if (e.isConnected && !banned(e)) visit(e);
  };

  const stop = () => {
    if (!job) return;
    dirty = []; clearTimeout(timer); timer = 0;
    mo.disconnect(); io.disconnect();
    for (const u of [...queue, ...done]) kill(u);
    if (document.documentElement.lang === job.to) job.lang == null ? document.documentElement.removeAttribute('lang') : document.documentElement.setAttribute('lang', job.lang);
    queue = new Set(); done = new Set(); units = new WeakMap(); owner = new WeakMap(); waiting = null; job = null;
  };
  const start = m => {
    stop();
    if (!document.body) return;
    if (m.pair !== cache.pair) { cache.clear(); cache.pair = m.pair; }
    job = {...m, letters: new RegExp(m.script ? `\\p{sc=${m.script}}` : '\\p{L}', 'u'), lang: document.documentElement.getAttribute('lang')};
    document.documentElement.setAttribute('lang', m.to);
    mo = new MutationObserver(records => { dirty.push(...records); timer ||= setTimeout(() => { settle(); pump(); }, 150); });
    mo.observe(document.body, WATCH);
    io = new IntersectionObserver(entries => {
      for (const e of entries) for (const u of units.get(e.target) || []) u.near = e.isIntersecting;
      pump();
    }, {rootMargin: '30% 0px'});
    if (!banned(document.body)) visit(document.body);
    setTimeout(pump, 300); // a page in the background is never on screen
  };
  // A page kept for the back button comes back untranslated, as the address bar will say.
  addEventListener('pagehide', e => { if (e.persisted) stop(); });

  return text => {
    const m = JSON.parse(text);
    if (m.op === 'start') start(m);
    if (m.op === 'stop') stop();
    if (m.op === 'done' && job && m.run === job.run && waiting) {
      const batch = waiting;
      waiting = null;
      settle();
      if (cache.size > 3000) cache.clear();
      batch.forEach((u, i) => { cache.set(u.html, m.texts[i]); apply(u, m.texts[i]); });
      mo.takeRecords();
      pump();
    }
  };
}
