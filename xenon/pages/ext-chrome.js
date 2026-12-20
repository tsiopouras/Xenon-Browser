// The chrome.* API Xenon gives extensions. One factory serves content scripts (which talk to Xenon
// through a private native bridge) and extension pages (background, popup, options: through fetch).
// `call(op, payload)` returns a Promise of the result; `info` = {id, manifest, messages, where}.
// Events from Xenon arrive through the returned `dispatch`.
function __xenonMakeChrome(call, info) {
  'use strict';
  const page = info.where === 'page';
  const ev = () => {
    const ls = [];
    return {
      addListener: f => { if (typeof f === 'function' && !ls.includes(f)) ls.push(f); },
      removeListener: f => { const i = ls.indexOf(f); if (i >= 0) ls.splice(i, 1); },
      hasListener: f => ls.includes(f),
      hasListeners: () => ls.length > 0,
      _fire: (...a) => ls.map(f => { try { return f(...a); } catch (e) { console.error(e); } }),
      _ls: ls,
    };
  };
  // Callback style and promise style both work, as in Chrome.
  const api = (op, payload, cb) => {
    const p = call(op, payload || {}).then(r => {
      if (r && r.error) { chrome.runtime.lastError = {message: r.error}; if (cb) { cb(); chrome.runtime.lastError = undefined; return; } throw new Error(r.error); }
      const v = r ? r.result : undefined;
      if (cb) { try { cb(v); } catch (e) { console.error(e); } }
      return v;
    });
    return cb ? undefined : p;
  };
  const lastCb = args => (typeof args[args.length - 1] === 'function' ? args.pop() : undefined);

  const msg = (name, subs) => {
    const m = info.messages[String(name).toLowerCase()];
    if (!m) return '';
    let s = m.message || '';
    const ph = m.placeholders || {};
    subs = subs == null ? [] : [].concat(subs);
    s = s.replace(/\$([a-z0-9_@]+)\$/gi, (_, k) => { const p = ph[k.toLowerCase()]; return p ? p.content : ''; });
    return s.replace(/\$(\d)/g, (_, n) => subs[n - 1] ?? '');
  };

  const storageArea = area => ({
    get: (...a) => { const cb = lastCb(a); return api('storage.get', {area, keys: a[0] === undefined ? null : a[0]}, cb); },
    set: (items, cb) => api('storage.set', {area, items}, cb),
    remove: (keys, cb) => api('storage.remove', {area, keys: [].concat(keys)}, cb),
    clear: cb => api('storage.clear', {area}, cb),
    getBytesInUse: (...a) => { const cb = lastCb(a); return api('storage.bytes', {area}, cb); },
    setAccessLevel: () => Promise.resolve(),
    onChanged: ev(),
  });

  const onMessage = ev(), onChanged = ev(), onClicked = ev(), onAlarm = ev();
  const tabEvents = {onUpdated: ev(), onActivated: ev(), onRemoved: ev(), onCreated: ev()};
  const storage = {local: storageArea('local'), sync: storageArea('sync'), session: storageArea('session'), managed: storageArea('managed'), onChanged};

  const sendMessage = (...a) => {
    const cb = lastCb(a);
    if (typeof a[0] === 'string' && a.length >= 2 && /^[a-p]{32}$/.test(a[0])) a.shift(); // (extensionId, message)
    return api('runtime.sendMessage', {message: a[0]}, cb);
  };

  const chrome = {
    runtime: {
      id: info.id,
      lastError: undefined,
      getURL: p => `xenon://ext-${info.id}/${String(p).replace(/^\//, '')}`,
      getManifest: () => JSON.parse(JSON.stringify(info.manifest)),
      sendMessage,
      onMessage,
      onMessageExternal: ev(),
      onInstalled: ev(),
      onStartup: ev(),
      onSuspend: ev(),
      getPlatformInfo: cb => { const v = {os: 'win', arch: 'x86-64', nacl_arch: 'x86-64'}; if (cb) cb(v); return Promise.resolve(v); },
      openOptionsPage: cb => api('runtime.openOptionsPage', {}, cb),
      setUninstallURL: (u, cb) => { if (cb) cb(); return Promise.resolve(); },
      reload: () => api('runtime.reload', {}),
    },
    storage,
    i18n: {
      getMessage: msg,
      getUILanguage: () => navigator.language,
      getAcceptLanguages: cb => { const v = [...navigator.languages]; if (cb) cb(v); return Promise.resolve(v); },
      detectLanguage: (t, cb) => { const v = {isReliable: false, languages: []}; if (cb) cb(v); return Promise.resolve(v); },
    },
    extension: {getURL: p => chrome.runtime.getURL(p), inIncognitoContext: false},
  };

  if (page) {
    const action = {
      setBadgeText: (d, cb) => api('action.set', {badge: d && d.text != null ? String(d.text) : ''}, cb),
      getBadgeText: (d, cb) => api('action.get', {key: 'badge'}, cb),
      setBadgeBackgroundColor: (d, cb) => api('action.set', {badge_color: Array.isArray(d.color) ? `rgba(${d.color.slice(0, 3).join(',')},${(d.color[3] ?? 255) / 255})` : d.color}, cb),
      setBadgeTextColor: (d, cb) => api('action.set', {}, cb),
      setTitle: (d, cb) => api('action.set', {title: d.title || ''}, cb),
      getTitle: (d, cb) => api('action.get', {key: 'title'}, cb),
      setIcon: (d, cb) => api('action.set', {icon: typeof d.path === 'string' ? d.path : d.path ? Object.values(d.path).pop() : null}, cb),
      setPopup: (d, cb) => api('action.set', {popup: d.popup || ''}, cb),
      getPopup: (d, cb) => api('action.get', {key: 'popup'}, cb),
      enable: (t, cb) => api('action.set', {enabled: true}, cb),
      disable: (t, cb) => api('action.set', {enabled: false}, cb),
      openPopup: () => api('action.openPopup', {}),
      onClicked,
    };
    Object.assign(chrome, {
      action, browserAction: action, pageAction: action,
      tabs: {
        query: (q, cb) => api('tabs.query', {q: q || {}}, cb),
        get: (id, cb) => api('tabs.get', {tabId: id}, cb),
        getCurrent: cb => { if (cb) cb(undefined); return Promise.resolve(undefined); },
        create: (p, cb) => api('tabs.create', {p: p || {}}, cb),
        update: (...a) => { const cb = lastCb(a); const [id, p] = typeof a[0] === 'number' ? a : [null, a[0]]; return api('tabs.update', {tabId: id, p: p || {}}, cb); },
        remove: (ids, cb) => api('tabs.remove', {tabIds: [].concat(ids)}, cb),
        reload: (...a) => { const cb = lastCb(a); return api('tabs.reload', {tabId: typeof a[0] === 'number' ? a[0] : null}, cb); },
        sendMessage: (id, m, ...a) => { const cb = lastCb(a); return api('tabs.sendMessage', {tabId: id, message: m}, cb); },
        ...tabEvents,
      },
      scripting: {
        executeScript: (d, cb) => api('scripting.executeScript', {tabId: d.target && d.target.tabId, files: d.files || [], code: d.func ? `(${d.func})(...${JSON.stringify(d.args || [])})` : null}, cb),
        insertCSS: (d, cb) => api('scripting.insertCSS', {tabId: d.target && d.target.tabId, files: d.files || [], css: d.css || null}, cb),
        removeCSS: (d, cb) => { if (cb) cb(); return Promise.resolve(); },
      },
      alarms: (() => {
        const t = new Map();
        const clear = n => { const a = t.get(n); if (a) { clearTimeout(a.h); clearInterval(a.h); t.delete(n); return true; } return false; };
        return {
          create: (...a) => {
            const o = typeof a[0] === 'object' ? a[0] : a[1] || {}, name = typeof a[0] === 'string' ? a[0] : '';
            clear(name);
            const delay = o.when ? Math.max(0, o.when - Date.now()) : (o.delayInMinutes ?? o.periodInMinutes ?? 0) * 60000;
            const fire = () => onAlarm._fire({name, scheduledTime: Date.now(), periodInMinutes: o.periodInMinutes});
            const h = setTimeout(() => { fire(); if (o.periodInMinutes) t.set(name, {...t.get(name), h: setInterval(fire, o.periodInMinutes * 60000)}); }, delay);
            t.set(name, {name, h, scheduledTime: Date.now() + delay, periodInMinutes: o.periodInMinutes});
            return Promise.resolve();
          },
          get: (n, cb) => { const a = t.get(n || ''); const v = a && {name: a.name, scheduledTime: a.scheduledTime, periodInMinutes: a.periodInMinutes}; if (cb) cb(v); return Promise.resolve(v); },
          getAll: cb => { const v = [...t.values()].map(a => ({name: a.name, scheduledTime: a.scheduledTime, periodInMinutes: a.periodInMinutes})); if (cb) cb(v); return Promise.resolve(v); },
          clear: (n, cb) => { const v = clear(n || ''); if (cb) cb(v); return Promise.resolve(v); },
          clearAll: cb => { const v = [...t.keys()].map(clear).length > 0; if (cb) cb(v); return Promise.resolve(v); },
          onAlarm,
        };
      })(),
      permissions: {
        contains: (p, cb) => api('permissions.contains', {p}, cb),
        getAll: cb => api('permissions.getAll', {}, cb),
        request: (p, cb) => api('permissions.contains', {p}, cb),
        remove: (p, cb) => { if (cb) cb(false); return Promise.resolve(false); },
        onAdded: ev(), onRemoved: ev(),
      },
      windows: {
        WINDOW_ID_CURRENT: -2,
        getCurrent: (...a) => { const cb = lastCb(a); return api('windows.getCurrent', {}, cb); },
        getLastFocused: (...a) => { const cb = lastCb(a); return api('windows.getCurrent', {}, cb); },
      },
    });
  }

  // Incoming events from Xenon.
  const dispatch = e => {
    if (e.type === 'message') {
      let done = false, async = false;
      const respond = v => { if (done) return; done = true; call('runtime.reply', {to: e.reply_id, value: v === undefined ? null : v}); };
      const results = onMessage._fire(e.message, e.sender, respond);
      for (const r of results) {
        if (r === true) async = true;
        else if (r && typeof r.then === 'function') { async = true; r.then(respond, () => respond()); }
      }
      if (!done && !async) call('runtime.reply', {to: e.reply_id, none: true});
    } else if (e.type === 'storage') {
      onChanged._fire(e.changes, e.area);
      if (storage[e.area]) storage[e.area].onChanged._fire(e.changes);
    } else if (e.type === 'action.clicked') {
      onClicked._fire(e.tab);
    } else if (e.type === 'installed') {
      chrome.runtime.onInstalled._fire({reason: e.reason || 'install'});
    } else if (e.type === 'startup') {
      chrome.runtime.onStartup._fire();
    } else if (e.type && e.type.startsWith('tabs.') && chrome.tabs) {
      const k = e.type.slice(5);
      if (k === 'onUpdated') chrome.tabs.onUpdated._fire(e.tab.id, e.change, e.tab);
      else if (k === 'onActivated') chrome.tabs.onActivated._fire({tabId: e.tab.id, windowId: e.tab.windowId});
      else if (k === 'onRemoved') chrome.tabs.onRemoved._fire(e.tab.id, {windowId: e.tab.windowId, isWindowClosing: false});
      else if (k === 'onCreated') chrome.tabs.onCreated._fire(e.tab);
    }
  };
  return {chrome, dispatch};
}
