// Page restoration, the page's side: remembers how far the page is scrolled and what was typed, and puts it back.
// restore.rs calls this with `tell` before the page's own scripts run; `put` is what a restored tab gets back.
(tell, put) => {
  // Never kept: passwords, cards, one-time codes and whatever is named like one.
  const secret = e => e.type === 'password' || e.type === 'hidden' || e.type === 'file' || /\b(cc-|one-time|current-p|new-p)/.test(e.autocomplete || '')
    || /pass|pwd|card|cvc|cvv|ccnum|iban|ssn|otp|2fa|\bpin\b|secret|token/i.test([e.name, e.id, e.placeholder, e.getAttribute('aria-label')].join(' '));
  const isField = e => e instanceof HTMLInputElement && !/^(button|submit|reset|image)$/.test(e.type) || e instanceof HTMLTextAreaElement || e instanceof HTMLSelectElement;
  const only = s => { try { return document.querySelectorAll(s).length === 1; } catch { return false; } };
  // A selector that finds exactly this element again.
  const path = e => {
    if (e.id && only('#' + CSS.escape(e.id))) return '#' + CSS.escape(e.id);
    if (e.name) { const s = `${e.localName}[name="${CSS.escape(e.name)}"]` + (e.type === 'radio' ? `[value="${CSS.escape(e.value)}"]` : ''); if (only(s)) return s; }
    const up = [];
    for (let n = e; n?.parentElement && up.length < 12; n = n.parentElement) {
      if (n !== e && n.id && only('#' + CSS.escape(n.id))) { up.unshift('#' + CSS.escape(n.id)); break; }
      up.unshift(`${CSS.escape(n.localName)}:nth-child(${[...n.parentElement.children].indexOf(n) + 1})`);
    }
    return up.join('>');
  };
  const typed = new Set(), boxes = new Set();
  let timer = 0, last = '', busy = false;
  const look = () => {
    clearTimeout(timer); timer = 0;
    if (busy) return; // still putting things back: this is not the user's doing
    const f = [];
    let room = 40000;
    for (const e of typed) {
      if (!e.isConnected || secret(e)) continue;
      const v = e.type === 'checkbox' || e.type === 'radio' ? e.checked : e.value;
      if ((room -= String(v).length) > 0 && f.length < 60) f.push([path(e), v]);
    }
    const s = [...boxes].filter(b => b.isConnected && b.scrollTop > 0).slice(-3).map(b => [path(b), Math.round(b.scrollTop)]);
    const now = JSON.stringify({u: location.href, y: Math.round(scrollY), x: Math.round(scrollX), s, f});
    if (now !== last) tell(last = now);
  };
  const soon = () => { timer ||= setTimeout(look, 600); };
  addEventListener('scroll', e => {
    // Many sites scroll a box, not the page.
    if (e.target instanceof Element && e.target.clientHeight > innerHeight / 3) { boxes.delete(e.target); boxes.add(e.target); }
    soon();
  }, {capture: true, passive: true});
  for (const t of ['input', 'change']) addEventListener(t, e => { const x = e.composedPath()[0]; if (e.isTrusted && isField(x) && x.getRootNode() === document) { typed.add(x); soon(); } }, true);
  addEventListener('submit', () => { typed.clear(); soon(); }, true); // sent, so nothing left to lose
  addEventListener('pagehide', look, true);
  addEventListener('visibilitychange', () => document.hidden && look(), true);

  if (!put || put.u !== location.href) return;
  busy = true;
  let hands = false; // the user took over
  const mine = e => { if (e.isTrusted) hands = true; };
  const TAKE = ['wheel', 'touchstart', 'mousedown', 'keydown'];
  TAKE.forEach(t => addEventListener(t, mine, {capture: true, passive: true}));
  const set = (e, v) => {
    if (typeof v === 'boolean') { e.checked = v; return; }
    if (e instanceof HTMLSelectElement) { e.value = v; return; }
    // Through the prototype's setter, so that React and the like notice.
    Object.getOwnPropertyDescriptor(Object.getPrototypeOf(e), 'value').set.call(e, v);
    e.dispatchEvent(new Event('input', {bubbles: true}));
  };
  const end = performance.now() + 10000;
  let calm = 0, tall = 0; // `tall`: how tall the page was when it was last where it should be
  const step = () => {
    let left = 0;
    if (document.readyState !== 'loading') {
      for (const [p, v] of put.f || []) {
        let e = null; try { e = document.querySelector(p); } catch {}
        if (!e || !isField(e) || secret(e)) { left++; continue; }
        if ((typeof v === 'boolean' ? e.checked : e.value) !== v) { left++; set(e, v); }
        typed.add(e);
      }
      for (const [p, y] of put.s || []) {
        let b = null; try { b = document.querySelector(p); } catch {}
        if (!b) { left++; continue; }
        if (Math.abs(b.scrollTop - y) > 2) { left++; b.scrollTop = y; }
        boxes.add(b);
      }
      const there = () => Math.abs(scrollY - put.y) <= 2 && Math.abs(scrollX - put.x) <= 2, height = document.documentElement.scrollHeight;
      if (!there()) {
        // It was there and nothing grew since: dragged by the scrollbar, which sends no event.
        if (tall === height) hands = true;
        else { left++; scrollTo({left: put.x, top: put.y, behavior: 'instant'}); }
      }
      if (there()) tall = height;
    }
    // Pages grow and reset their fields while they load: done once all of it has held for a second.
    calm = left || document.readyState !== 'complete' ? 0 : calm + 1;
    if (!hands && calm < 10 && performance.now() < end) return void setTimeout(step, 100);
    TAKE.forEach(t => removeEventListener(t, mine, true));
    busy = false; soon();
  };
  step();
}
