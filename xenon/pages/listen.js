// "Listen to this page": reads the article (or the selected text) aloud with the voices of the computer, sentence by
// sentence, and marks the sentence it is at. Runs in the web page; the controls are a small bar at the bottom.
(tell, text) => {
  // Already reading: the same command ends it. Reader mode hands over its article and the dialog the bar has to be in.
  let inside = null, ended = false;
  for (const h of document.querySelectorAll('html>xenon-listen,html>xenon-reader')) h.dispatchEvent(new CustomEvent('xenon', {detail: {give: (article, dialog) => { inside = {article, dialog}; }, end: () => { ended = true; }}}));
  if (ended) return;

  const prefs = JSON.parse(text), speech = window.speechSynthesis;
  if (!speech) return tell('novoice:');

  // ---- What to read: a list of ranges, one per sentence
  const BLOCKS = 'p,h1,h2,h3,h4,h5,h6,li,blockquote,dd,dt,figcaption,pre,td,div,section,article';
  const lang = () => (inside?.article.lang || document.documentElement.lang || prefs.lang || '').split(/[-_]/)[0].toLowerCase();
  const sentences = (block, out, limit) => {
    const nodes = [], walk = document.createTreeWalker(block, NodeFilter.SHOW_TEXT);
    let all = '';
    for (let n; (n = walk.nextNode());) {
      // Text of a block inside this one is read as its own block.
      if (n.parentElement.closest(BLOCKS) !== block || n.parentElement.closest('script,style,noscript,sup,button,select,textarea,[aria-hidden=true]') || !n.parentElement.checkVisibility?.()) continue;
      if (limit && !limit.intersectsNode(n)) continue;
      const from = limit?.startContainer === n ? limit.startOffset : 0, to = limit?.endContainer === n ? limit.endOffset : n.data.length;
      nodes.push([all.length, n, from]); all += n.data.slice(from, to);
    }
    if (!/[\p{L}\p{N}]/u.test(all)) return;
    const at = i => { const [start, n, from] = nodes.findLast(x => x[0] <= i); return [n, i - start + from]; };
    let begin = 0;
    const add = end => {
      const raw = all.slice(begin, end), said = raw.trim().replace(/\s+/g, ' ');
      if (/[\p{L}\p{N}]/u.test(said)) {
        const r = document.createRange(), a = begin + raw.search(/\S/), b = begin + raw.trimEnd().length;
        r.setStart(...at(a)); const [n, o] = at(b - 1); r.setEnd(n, o + 1);
        out.push({said, range: r});
      }
      begin = end;
    };
    // Some voices give up on very long texts, so an endless sentence is cut at a comma or space.
    for (const s of new Intl.Segmenter(lang() || undefined, {granularity: 'sentence'}).segment(all)) {
      let end = s.index + s.segment.length;
      // "Dr. Smith", "J. Bach", "e.g. this" go on.
      if (end < all.length && /(^|[\s(])(\p{Lu}|Dr|Mr|Mrs|Ms|Prof|St|Sr|Jr|vs|No|Nr|Fig|approx|e\.g|i\.e|z\.B|d\.h|κ|π\.χ)\.\s*$/u.test(s.segment)) continue;
      while (end - begin > 400) add(begin + Math.max(80, all.slice(begin, begin + 350).search(/[,;:\s][^,;:]*$/) + 1));
      add(end);
    }
  };

  const list = [], sel = getSelection();
  if (!inside && sel && !sel.isCollapsed && String(sel).trim().length > 1) {
    const r = sel.getRangeAt(0), top = r.commonAncestorContainer.nodeType === 1 ? r.commonAncestorContainer : r.commonAncestorContainer.parentElement;
    const root = top.closest(BLOCKS) || document.body;
    for (const b of [root, ...root.querySelectorAll(BLOCKS)]) if (r.intersectsNode(b)) sentences(b, list, r);
    sel.removeAllRanges();
  } else if (inside) {
    for (const b of [inside.article, ...inside.article.querySelectorAll(BLOCKS)]) sentences(b, list);
  } else {
    // Readability works on a copy. Every element of the copy carries the number of the real one.
    const real = [...document.querySelectorAll('*')], doc = document.cloneNode(true);
    [...doc.querySelectorAll('*')].forEach((e, i) => e.setAttribute('data-xenon-n', i));
    let art = null;
    try { art = new Readability(doc, {serializer: e => e}).parse(); } catch (e) { console.warn('Listen:', e); }
    if (!art || art.length < 200) return tell('none');
    const blocks = [...art.content.querySelectorAll(BLOCKS)].map(e => real[e.getAttribute('data-xenon-n') ?? -1]).filter(Boolean);
    const title = [...document.querySelectorAll('h1')].find(h => h.textContent.trim().length > 5 && art.title?.startsWith(h.textContent.trim().replace(/\s+/g, ' ')));
    if (title && !blocks.includes(title)) blocks.unshift(title);
    for (const b of new Set(blocks)) sentences(b, list);
  }
  if (!list.length) return tell('none');

  // ---- The bar
  const make = (tag, props, ...kids) => { const e = Object.assign(document.createElement(tag), props); e.append(...kids); return e; };
  const icon = d => { const s = document.createElementNS('http://www.w3.org/2000/svg', 'svg'), p = document.createElementNS('http://www.w3.org/2000/svg', 'path'); s.setAttribute('viewBox', '0 0 16 16'); p.setAttribute('d', d); s.append(p); return s; };
  const PLAY = 'M5 3.2v9.6L12.8 8z', PAUSE = 'M5.5 3.5v9M10.5 3.5v9';
  const css = new CSSStyleSheet();
  css.replaceSync(`:host{all:initial!important}
div{position:fixed;inset:auto auto 22px 50%;transform:translateX(-50%);margin:0;border:0;display:flex;align-items:center;gap:2px;padding:5px;border-radius:22px;color-scheme:light dark;
  background:light-dark(#fff,#26282e);color:light-dark(#16171c,#ededf0);box-shadow:0 0 0 1px light-dark(#0001,#fff2),0 6px 24px #0003;font:13px/1 "Segoe UI Variable Text","Segoe UI",system-ui,sans-serif}
div.dark{color-scheme:dark}div.light{color-scheme:light}
button,select{all:unset;box-sizing:border-box;height:34px;min-width:34px;padding:0 8px;border-radius:17px;display:grid;place-items:center;text-align:center;cursor:default}
select{max-width:130px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;padding:0 10px}select option{background:light-dark(#fff,#26282e);color:inherit}
button:hover,select:hover{background:light-dark(#0000000f,#ffffff17)}button:focus-visible,select:focus-visible{outline:2px solid var(--accent);outline-offset:-2px}
button.main{background:var(--accent);color:#fff}
svg{width:16px;height:16px;fill:none;stroke:currentColor;stroke-width:1.6;stroke-linecap:round;stroke-linejoin:round}.main svg.play{fill:currentColor}`);
  const button = (kid, label, onclick) => { const b = make('button', {type: 'button', onclick, title: label}, kid); b.ariaLabel = label; return b; };
  const host = document.createElement('xenon-listen'), root = host.attachShadow({mode: 'closed'}), signal = new AbortController();
  root.adoptedStyleSheets = [css];
  const main = button('', 'Pause', () => playing ? pause() : play());
  main.className = 'main';
  const rate = button('', 'Speed', () => { const r = [1, 1.25, 1.5, 1.75, 2, 0.75]; prefs.rate = r[(r.indexOf(prefs.rate) + 1) % r.length]; save(); if (playing) play(); });
  const voices = make('select', {title: 'Voice', onchange: () => { prefs.voice = voices.value; save(); if (playing) play(); }});
  voices.ariaLabel = 'Voice';
  const bar = make('div', {popover: 'manual', className: prefs.dark ? 'dark' : 'light', role: 'toolbar', ariaLabel: 'Listen'},
    button(icon('M10 3.5L5.5 8l4.5 4.5'), 'Previous sentence', () => step(-1)), main, button(icon('M6 3.5L10.5 8 6 12.5'), 'Next sentence', () => step(1)), rate, voices, button(icon('M4.5 4.5l7 7M11.5 4.5l-7 7'), 'Stop listening', () => close()));
  bar.style.setProperty('--accent', prefs.accent);
  root.append(bar);

  // The sentence being read.
  const NAME = 'xenon-listen', sheet = new CSSStyleSheet(), mark = `::highlight(${NAME}){background-color:color-mix(in srgb,${prefs.accent} 28%,transparent)}`;
  sheet.replaceSync(mark);
  const where = inside ? inside.dialog.getRootNode() : document;
  where.adoptedStyleSheets = [...where.adoptedStyleSheets, sheet];

  // ---- Speaking
  let at = 0, playing = false, turn = 0, usable = [];
  const save = () => { rate.textContent = prefs.rate + '×'; tell(JSON.stringify({rate: prefs.rate, voice: prefs.voice})); };
  const pick = () => {
    // Only voices of this computer: others would send the text to a server.
    // (eSpeak on Linux also lists each of them in a hundred variants, "English+Adam".)
    const local = speech.getVoices().filter(v => v.localService && !v.name.includes('+')), l = lang();
    usable = l ? local.filter(v => v.lang.split(/[-_]/)[0].toLowerCase() === l) : local;
    voices.replaceChildren(...usable.map(v => new Option(v.name.replace(/^Microsoft /, '').replace(/ - .*/, ''), v.voiceURI, false, v.voiceURI === prefs.voice)));
    voices.hidden = usable.length < 2;
    voices.style.display = voices.hidden ? 'none' : '';
    return local.length;
  };
  const voice = () => usable.find(v => v.voiceURI === prefs.voice) || usable.find(v => v.default) || usable[0];
  const look = () => {
    main.replaceChildren(icon(playing ? PAUSE : PLAY)); main.firstChild.setAttribute('class', playing ? '' : 'play');
    main.title = main.ariaLabel = playing ? 'Pause' : 'Play';
  };
  const show = () => {
    const r = list[at].range;
    CSS.highlights?.set(NAME, new Highlight(r));
    const b = r.getBoundingClientRect(), h = innerHeight;
    if (b.top < 60 || b.bottom > h - 100) r.startContainer.parentElement?.scrollIntoView({block: 'center', behavior: prefs.still ? 'instant' : 'smooth'});
  };
  const play = () => {
    const mine = ++turn;
    playing = true;
    speech.cancel();
    look(); show();
    const u = new SpeechSynthesisUtterance(list[at].said), v = voice();
    if (v) { u.voice = v; u.lang = v.lang; }
    u.rate = prefs.rate;
    u.onend = () => { if (mine !== turn) return; if (at + 1 < list.length) { at++; play(); } else close(); };
    u.onerror = e => { if (mine === turn && !/interrupted|canceled/.test(e.error)) { close(); tell('failed'); } };
    speech.speak(u);
  };
  // Not speech.pause(): several Windows voices never come back from it. The sentence starts over instead.
  const pause = () => { turn++; playing = false; speech.cancel(); look(); };
  const step = by => { at = Math.max(0, Math.min(list.length - 1, at + by)); if (playing) play(); else show(); };
  const close = () => {
    if (signal.signal.aborted) return;
    signal.abort(); turn++; speech.cancel();
    CSS.highlights?.delete(NAME);
    where.adoptedStyleSheets = where.adoptedStyleSheets.filter(s => s !== sheet);
    host.remove();
  };
  const on = (t, type, f) => t?.addEventListener(type, f, {signal: signal.signal});
  const address = () => location.href.split('#')[0], opened = address();
  on(host, 'xenon', e => { e.detail?.end?.(); close(); });
  on(window, 'pagehide', close);
  on(window.navigation, 'currententrychange', () => { if (address() !== opened) close(); });
  if (inside) {
    // Leaving reader mode takes the article away.
    const gone = new MutationObserver(() => { if (!inside.dialog.isConnected) close(); });
    gone.observe(document.documentElement, {childList: true});
    signal.signal.addEventListener('abort', () => gone.disconnect());
  }
  for (const t of ['keydown', 'keyup', 'click', 'mousedown', 'mouseup', 'pointerdown', 'pointerup', 'wheel']) on(host, t, e => e.stopPropagation());

  const begin = () => {
    if (!pick()) return false;
    if (!usable.length) { close(); tell('novoice:' + lang()); return true; }
    (inside?.dialog || document.documentElement).append(host);
    bar.showPopover();
    rate.textContent = prefs.rate + '×';
    play();
    return true;
  };
  // The list of voices arrives a moment after it is first asked for.
  if (!begin()) {
    let done = false;
    const late = setTimeout(() => { if (!done) { done = true; close(); tell('novoice:'); } }, 10000);
    on(speech, 'voiceschanged', () => { if (!done && begin()) { done = true; clearTimeout(late); } });
  }
}
