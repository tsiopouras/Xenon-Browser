// Fingerprinting protection, injected by Xenon before a page's own scripts. What would describe this computer has the same
// answer for everyone. Readouts that sites use to
// fingerprint the device (canvas pixels, WebGL pixels, audio samples) get tiny noise that differs per
// site and per browser session, so a fingerprint cannot be matched across sites or across restarts.
// Pages still look and sound the same: only rarely chosen lowest bits change.
(function (key) {
  'use strict';
  let host = '';
  try { host = location.hostname || (window.parent !== window ? parent.location.hostname : ''); } catch (e) {}
  // Registrable domain, approximately (a.b.example.co.uk -> example.co.uk).
  const parts = host.split('.');
  const take = parts.length > 2 && parts[parts.length - 2].length <= 3 && parts[parts.length - 1].length === 2 ? 3 : 2;
  const site = parts.slice(-take).join('.');
  let seed = key >>> 0;
  for (let i = 0; i < site.length; i++) seed = Math.imul(seed ^ site.charCodeAt(i), 16777619) >>> 0;
  // Pick roughly 1 in 64 positions, deterministically for this site and session.
  const pick = i => ((Math.imul((i + seed) | 0, 2654435761) >>> 0) & 63) === 0;

  const noisePixels = data => {
    for (let i = 0; i < data.length; i += 4) if (pick(i >> 2)) data[i] ^= 1;
    return data;
  };
  const wrap = (proto, name, make) => {
    const orig = proto && proto[name];
    if (typeof orig !== 'function') return;
    Object.defineProperty(proto, name, {value: make(orig), writable: true, configurable: true});
  };
  const MAX = 4096 * 4096; // very large canvases are drawings, not fingerprints: left alone

  wrap(CanvasRenderingContext2D.prototype, 'getImageData', orig => function (...a) {
    const img = orig.apply(this, a);
    if (img.width * img.height <= MAX) noisePixels(img.data);
    return img;
  });
  // toDataURL / toBlob: export a noised copy, never touch the page's own canvas.
  const noisedCopy = canvas => {
    if (!canvas.width || !canvas.height || canvas.width * canvas.height > MAX) return canvas;
    const c = document.createElement('canvas');
    c.width = canvas.width; c.height = canvas.height;
    const x = c.getContext('2d');
    x.drawImage(canvas, 0, 0);
    const img = CanvasRenderingContext2D.prototype.getImageData.call(x, 0, 0, c.width, c.height); // already noised
    x.putImageData(img, 0, 0);
    return c;
  };
  wrap(HTMLCanvasElement.prototype, 'toDataURL', orig => function (...a) { return orig.apply(noisedCopy(this), a); });
  wrap(HTMLCanvasElement.prototype, 'toBlob', orig => function (...a) { return orig.apply(noisedCopy(this), a); });

  for (const GL of [self.WebGLRenderingContext, self.WebGL2RenderingContext]) {
    if (!GL) continue;
    wrap(GL.prototype, 'readPixels', orig => function (...a) {
      orig.apply(this, a);
      const out = a[6];
      if (out && out.length !== undefined && out.length <= MAX * 4) noisePixels(out);
    });
  }

  // Audio: a tiny offset on chosen samples (far below anything audible).
  const noiseFloats = arr => {
    for (let i = 0; i < arr.length; i++) if (pick(i)) arr[i] += 1e-7;
    return arr;
  };
  if (self.AudioBuffer) {
    const done = new WeakSet();
    wrap(AudioBuffer.prototype, 'getChannelData', orig => function (...a) {
      const d = orig.apply(this, a);
      if (!done.has(d)) { done.add(d); noiseFloats(d); }
      return d;
    });
  }
  if (self.AnalyserNode) {
    wrap(AnalyserNode.prototype, 'getFloatFrequencyData', orig => function (arr) { orig.call(this, arr); noiseFloats(arr); });
  }

  const phone = /Android/.test(navigator.userAgent);
  // The computer itself: everyone reports the same, most common machine.
  const say = (proto, name, get) => {
    const d = proto && Object.getOwnPropertyDescriptor(proto, name);
    if (d && d.get) Object.defineProperty(proto, name, {get, set: d.set, enumerable: d.enumerable, configurable: true});
  };
  const always = (proto, name, value) => say(proto, name, () => value);
  always(Navigator.prototype, 'hardwareConcurrency', 8);
  always(Navigator.prototype, 'deviceMemory', 8);
  if (self.BaseAudioContext) always(AudioContext.prototype, 'baseLatency', 0.01);
  if (performance.memory) {
    const m = {totalJSHeapSize: 1e7, usedJSHeapSize: 1e7, jsHeapSizeLimit: 4294967296};
    always(Performance.prototype, 'memory', m);
    if (performance.memory !== m) Object.defineProperty(performance, 'memory', {get: () => m, configurable: true});
  }
  if (self.NavigatorUAData) {
    const usual = {architecture: phone ? '' : 'x86', bitness: phone ? '' : '64', model: '', wow64: false, platformVersion: navigator.userAgentData.platform === 'Windows' ? '15.0.0' : phone ? '10.0.0' : ''};
    wrap(NavigatorUAData.prototype, 'getHighEntropyValues', orig => function (...a) {
      return orig.apply(this, a).then(v => { for (const k in usual) if (k in v) v[k] = usual[k]; return v; });
    });
  }
  // Keys are named as on a US keyboard.
  if (self.Keyboard) {
    const keys = new Map([...'abcdefghijklmnopqrstuvwxyz'].map(c => ['Key' + c.toUpperCase(), c]).concat([...'0123456789'].map(c => ['Digit' + c, c]),
      Object.entries({Minus: '-', Equal: '=', BracketLeft: '[', BracketRight: ']', Backslash: '\\', Semicolon: ';', Quote: "'", Backquote: '`', Comma: ',', Period: '.', Slash: '/', IntlBackslash: '\\'})));
    wrap(Keyboard.prototype, 'getLayoutMap', () => function () { return Promise.resolve(new Map(keys)); });
  }
  // The graphics card, by name.
  for (const GL of [self.WebGLRenderingContext, self.WebGL2RenderingContext]) {
    if (GL) wrap(GL.prototype, 'getParameter', orig => function (p) {
      const v = orig.call(this, p);
      return !v ? v : phone && p === 37445 ? 'Qualcomm' : phone && p === 37446 ? 'Adreno (TM) 660' : p === 37445 ? 'Google Inc. (Intel)' : p === 37446 ? 'ANGLE (Intel, Intel(R) UHD Graphics (0x00009BC4) Direct3D11 vs_5_0 ps_5_0, D3D11)' : v;
    });
  }
  // The screen is as large as the window, give or take a few pixels that differ per site. In full screen it is exact:
  // players compare the two to know that they are.
  if (self.Screen) {
    const more = [seed & 7, (seed >>> 3) & 7], full = () => document.fullscreenElement || !phone && innerHeight >= outerHeight && innerWidth >= outerWidth;
    const w = () => full() ? innerWidth : outerWidth + more[0], h = () => full() ? innerHeight : outerHeight + more[1];
    for (const n of ['width', 'availWidth']) say(Screen.prototype, n, w);
    for (const n of ['height', 'availHeight']) say(Screen.prototype, n, h);
    for (const n of ['availLeft', 'availTop']) always(Screen.prototype, n, 0);
    // Where the window is on it.
    for (const [n, v] of [['screenX', more[0]], ['screenLeft', more[0]], ['screenY', more[1]], ['screenTop', more[1]]]) {
      const d = Object.getOwnPropertyDescriptor(self, n);
      if (d && d.get && d.configurable) Object.defineProperty(self, n, {get: () => v, set: d.set, enumerable: true, configurable: true});
    }
  }
})
