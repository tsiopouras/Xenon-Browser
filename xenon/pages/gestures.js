// Mouse gestures, in every frame while they are switched on: hold the right button, drag, release.
// `tell` is the way to the browser process; the page can neither reach it nor pass off made-up events
// (isTrusted cannot be faked, and the other getters are kept from before the page's own scripts ran).
(tell, text) => {
  const {apply} = Reflect, get = (C, k) => { const g = Object.getOwnPropertyDescriptor(C.prototype, k).get; return e => apply(g, e, []); };
  const button = get(MouseEvent, 'button'), buttons = get(MouseEvent, 'buttons'), shift = get(MouseEvent, 'shiftKey');
  const cx = get(MouseEvent, 'clientX'), cy = get(MouseEvent, 'clientY'), sx = get(MouseEvent, 'screenX'), sy = get(MouseEvent, 'screenY');
  const kind = get(PointerEvent, 'pointerType'), time = get(Event, 'timeStamp');
  const {abs} = Math, STEP = 24, ARROW = {L: '←', R: '→', U: '↑', D: '↓'};
  let cfg = JSON.parse(text), drag = null, eat = -1e9, replay = 0, asked = 0;
  const stop = e => { e.preventDefault(); e.stopImmediatePropagation(); };

  function draw(x, y) {
    if (!drag.host) {
      const el = (n, css, ns = 'http://www.w3.org/1999/xhtml') => { const e = document.createElementNS(ns, n); e.style.cssText = css; return e; };
      const svg = 'http://www.w3.org/2000/svg';
      const host = drag.host = el('div', 'all:initial!important;position:fixed!important;inset:0!important;width:100vw!important;height:100vh!important;background:none!important;pointer-events:none!important;z-index:2147483647!important;overflow:hidden!important');
      const root = host.attachShadow({mode: 'closed'}), s = el('svg', 'position:absolute;inset:0;width:100%;height:100%;transition:opacity .12s', svg);
      drag.line = el('polyline', 'fill:none;stroke-width:3;stroke-linecap:round;stroke-linejoin:round', svg);
      drag.line.style.stroke = cfg.accent;
      drag.tip = el('div', 'position:absolute;left:0;top:0;white-space:nowrap;padding:6px 11px;border-radius:10px;background:#1b1c20;color:#ececef;box-shadow:0 0 0 1px #ffffff1f,0 6px 20px #0004;font:13px/1.3 "Segoe UI Variable Text","Segoe UI",system-ui,sans-serif');
      drag.tip.setAttribute('role', 'status');
      s.append(drag.line); root.append(s, drag.tip);
      host.popover = 'manual'; // the top layer: also above dialogs and full-screen elements
      document.documentElement.append(host);
      try { host.showPopover(); } catch {}
      drag.svg = s;
    }
    drag.pts += ` ${x},${y}`;
    drag.line.setAttribute('points', drag.pts);
    const name = drag.dirs && cfg.names[drag.dirs], tip = drag.tip;
    drag.svg.style.opacity = name ? 1 : .35;
    tip.hidden = !name; tip.style.display = name ? '' : 'none';
    if (name) {
      tip.textContent = `${[...drag.dirs].map(d => ARROW[d]).join('')}  ${name}`;
      const w = tip.offsetWidth, h = tip.offsetHeight;
      tip.style.transform = `translate(${Math.max(6, Math.min(x + 18, innerWidth - w - 6))}px,${Math.max(6, Math.min(y + 20, innerHeight - h - 6))}px)`;
    }
  }
  function clear() {
    const h = drag && drag.host;
    if (h) { if (cfg?.still) h.remove(); else { h.animate({opacity: [1, 0]}, 140).onfinish = () => h.remove(); } }
    removeEventListener('keydown', key, true);
  }
  function key(e) {
    if (e.key !== 'Escape' || !e.isTrusted) return;
    stop(e); clear(); drag.off = true; drag.host = null;
  }

  addEventListener('pointerdown', e => {
    if (!e.isTrusted) return;
    if (replay === 1 && time(e) - asked < 800) { replay = 2; return stop(e); } // our own click for the menu: the page already had the real one
    replay = 0;
    if (drag) { clear(); drag = null; }
    // Shift hands the right button to the page (maps, 3D viewers).
    if (!cfg || kind(e) !== 'mouse' || button(e) !== 2 || buttons(e) !== 2 || shift(e) || document.pointerLockElement) return;
    const x = cx(e), y = cy(e);
    drag = {x0: x, y0: y, x, y, dirs: '', last: '', pts: `${x},${y}`, moved: false, off: false, held: false};
  }, true);
  addEventListener('mousedown', e => { if (e.isTrusted && replay === 2) stop(e); }, true);
  addEventListener('mouseup', e => { if (e.isTrusted && replay === 2) stop(e); }, true);

  addEventListener('pointermove', e => {
    if (!drag || !e.isTrusted) return;
    if (!(buttons(e) & 2)) { clear(); drag = null; return; } // released where we could not see it
    if (drag.off) return;
    const x = cx(e), y = cy(e), dx = x - drag.x, dy = y - drag.y, ax = abs(dx), ay = abs(dy);
    if (ax >= STEP || ay >= STEP) {
      if (!drag.moved) { drag.moved = true; addEventListener('keydown', key, true); }
      const d = ax > ay * 1.5 ? (dx < 0 ? 'L' : 'R') : ay > ax * 1.5 ? (dy < 0 ? 'U' : 'D') : '';
      if (d && d !== drag.last) { drag.dirs += d; drag.last = d; }
      drag.x = x; drag.y = y;
    }
    if (drag.dirs && abs(x - drag.x0) < 14 && abs(y - drag.y0) < 14) { drag.dirs = drag.last = ''; drag.x = x; drag.y = y; } // back at the start: cancelled
    if (drag.moved) draw(x, y);
  }, true);

  addEventListener('pointerup', e => {
    if (!e.isTrusted) return;
    if (replay === 2) return stop(e);
    if (!drag || buttons(e) & 2) return;
    const {moved, off, dirs, held} = drag;
    clear(); drag = null;
    if (moved) {
      eat = time(e);
      if (!off && dirs) tell(dirs);
    } else if (held) { // a plain right-click whose menu we held back: have the browser click again for it
      replay = 1; asked = time(e);
      tell(`menu:${sx(e)},${sy(e)}`);
    }
  }, true);
  addEventListener('pointercancel', () => { if (drag) { clear(); drag = null; } }, true);

  // Windows asks for the menu when the button comes up: drop it after a drag. Linux asks when it goes down: hold it until we know.
  addEventListener('contextmenu', e => {
    if (!e.isTrusted) return;
    if (drag) { drag.held = true; stop(e); }
    else if (time(e) - eat < 400) { eat = -1e9; stop(e); }
  }, true);

  return text => { cfg = JSON.parse(text); if (!cfg && drag) { clear(); drag = null; } };
}
