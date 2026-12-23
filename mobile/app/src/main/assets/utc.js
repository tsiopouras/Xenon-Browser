// Maximum privacy: websites see UTC as the phone's time zone. Android's web view has no setting for that, so everything of
// Date that answers in local time answers in UTC. Checked by test/utc.mjs.
(() => {
  const D = Date, P = D.prototype, F = Intl.DateTimeFormat, put = (o, k, value) => Object.defineProperty(o, k, {value, writable: true, configurable: true});
  for (const n of ['Date', 'Day', 'FullYear', 'Hours', 'Milliseconds', 'Minutes', 'Month', 'Seconds'])
    for (const w of ['get', 'set']) { const utc = P[w + 'UTC' + n]; if (utc) put(P, w + n, {[w + n](...a) { return utc.apply(this, a); }}[w + n]); }
  put(P, 'getTimezoneOffset', function getTimezoneOffset() { return isNaN(this.getTime()) ? NaN : 0; });
  put(P, 'getYear', function getYear() { return this.getUTCFullYear() - 1900; });
  const parts = d => { const [w, day, m, y, t] = d.toUTCString().split(/,? /); return [`${w} ${m} ${day} ${y}`, `${t} GMT+0000 (Coordinated Universal Time)`]; };
  const text = f => function () { return isNaN(this.getTime()) ? 'Invalid Date' : f(parts(this)); };
  put(P, 'toString', text(p => p.join(' '))); put(P, 'toDateString', text(p => p[0])); put(P, 'toTimeString', text(p => p[1]));
  const zone = o => ({...o, timeZone: o?.timeZone ?? 'UTC'});
  for (const n of ['toLocaleString', 'toLocaleDateString', 'toLocaleTimeString']) { const own = P[n]; put(P, n, function (l, o) { return own.call(this, l, zone(o)); }); }
  Intl.DateTimeFormat = new Proxy(F, {construct: (t, [l, o], n) => Reflect.construct(t, [l, zone(o)], n === Intl.DateTimeFormat ? t : n), apply: (t, _, [l, o]) => t(l, zone(o))});
  // A text without a zone means local time, except a date alone in ISO form, which is UTC anyway.
  const parse = s => { s = String(s); if (/(Z|GMT|UTC?|[+-]\d\d:?\d\d)\s*(\(.*\))?$/i.test(s) || /^\d{4}(-\d\d){0,2}$/.test(s)) return D.parse(s); const t = D.parse(s + (/^\d{4}-\d\d-\d\dT/.test(s) ? 'Z' : ' UTC')); return isNaN(t) ? D.parse(s) : t; };
  const same = v => typeof v === 'object' && v !== null && !(v instanceof D) ? v[Symbol.toPrimitive]?.('default') ?? v.valueOf() : v;
  const New = new Proxy(D, {
    construct(t, a, n) {
      if (a.length > 1) a = [D.UTC(...a)]; else if (a.length === 1) { const v = same(a[0]); a = [typeof v === 'string' ? parse(v) : v]; }
      return Reflect.construct(t, a, n === New ? t : n);
    },
    apply: () => new New().toString(),
    get: (t, k) => k === 'parse' ? parse : Reflect.get(t, k),
  });
  put(P, 'constructor', New); window.Date = New;
})();
