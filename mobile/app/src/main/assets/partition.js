// Android's web view gives a site embedded in two others one and the same storage, so it could recognise you there. Here an
// embedded site gets its own compartment for every site it is embedded in, as in the desktop's Chromium: names carry that site.
// Checked by test/partition.cjs. shortcut: workers of an embedded site and blob: addresses are not covered.
(() => {
  const site = o => { try { const h = new URL(o).hostname; return /^[\d.]+$|:/.test(h) ? h : h.split('.').slice(-2).join('.'); } catch (e) { return ''; } };
  const up = location.ancestorOrigins, top = up && up.length ? site(up[up.length - 1]) : '';
  if (!top || top === site(self.origin)) return;
  const p = '@' + top + '|', put = (o, k, value) => Object.defineProperty(o, k, {value, writable: true, configurable: true});
  const first = (o, k) => { const own = o[k]; if (typeof own === 'function') put(o, k, function (n, ...a) { return own.call(this, p + n, ...a); }); };
  for (const [name, proto] of [['localStorage', Storage.prototype], ['sessionStorage', Storage.prototype]]) {
    let real; try { real = self[name]; } catch (e) { continue; }
    const get = proto.getItem.bind(real), set = proto.setItem.bind(real), drop = proto.removeItem.bind(real);
    const keys = () => Object.keys(real).filter(k => k.startsWith(p)).map(k => k.slice(p.length));
    const own = {getItem: k => get(p + k), setItem: (k, v) => set(p + k, v), removeItem: k => drop(p + k), clear: () => keys().forEach(k => drop(p + k)), key: i => keys()[i] ?? null};
    const box = new Proxy(Object.create(proto), {
      get: (t, k) => k === 'length' ? keys().length : typeof k === 'symbol' ? t[k] : own[k] || (get(p + k) ?? t[k] ?? undefined),
      set: (t, k, v) => { set(p + k, v); return true; }, deleteProperty: (t, k) => { drop(p + k); return true; },
      has: (t, k) => get(p + String(k)) !== null || k in t, ownKeys: keys,
      getOwnPropertyDescriptor: (t, k) => { const v = get(p + String(k)); return v === null ? undefined : {value: v, writable: true, enumerable: true, configurable: true}; },
    });
    Object.defineProperty(self, name, {get: () => box, configurable: true});
  }
  if (self.IDBFactory) {
    first(IDBFactory.prototype, 'open'); first(IDBFactory.prototype, 'deleteDatabase');
    const list = IDBFactory.prototype.databases; if (list) put(IDBFactory.prototype, 'databases', function () { return list.call(this).then(d => d.filter(x => x.name.startsWith(p)).map(x => ({...x, name: x.name.slice(p.length)}))); });
    const name = Object.getOwnPropertyDescriptor(IDBDatabase.prototype, 'name'); if (name) Object.defineProperty(IDBDatabase.prototype, 'name', {...name, get() { return name.get.call(this).replace(p, ''); }});
  }
  if (self.CacheStorage) {
    const C = CacheStorage.prototype, names = C.keys, open = C.open, mine = c => names.call(c).then(k => k.filter(n => n.startsWith(p)));
    for (const k of ['open', 'has', 'delete']) first(C, k);
    put(C, 'keys', function () { return mine(this).then(k => k.map(n => n.slice(p.length))); });
    put(C, 'match', async function (r, o) { for (const n of await mine(this)) { if (o?.cacheName !== undefined && n !== p + o.cacheName) continue; const hit = await (await open.call(this, n)).match(r, o); if (hit) return hit; } });
  }
  if (self.LockManager) first(LockManager.prototype, 'request');
  if (self.StorageManager?.prototype.getDirectory) { const dir = StorageManager.prototype.getDirectory; put(StorageManager.prototype, 'getDirectory', function () { return dir.call(this).then(d => d.getDirectoryHandle(encodeURIComponent(p), {create: true})); }); }
  if (self.BroadcastChannel) {
    const name = Object.getOwnPropertyDescriptor(BroadcastChannel.prototype, 'name'); Object.defineProperty(BroadcastChannel.prototype, 'name', {...name, get() { return name.get.call(this).replace(p, ''); }});
    self.BroadcastChannel = new Proxy(BroadcastChannel, {construct: (t, [n], c) => Reflect.construct(t, [p + n], c)});
  }
})();
