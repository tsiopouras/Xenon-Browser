// Fingerprinting protection, injected by Xenon before a page's own scripts. Readouts that sites use to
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

  // CPU cores: report at most 8, the most common value.
  try {
    const cores = Math.min(navigator.hardwareConcurrency || 4, 8);
    Object.defineProperty(Navigator.prototype, 'hardwareConcurrency', {get: () => cores, configurable: true});
  } catch (e) {}
})
