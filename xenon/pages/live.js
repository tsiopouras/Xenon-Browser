// What a page of Xenon's own window shows is pushed to it by the browser process. On a busy PC Chromium can take ten
// seconds to open that way for a new page: until the first push arrives, the page asks. See `call_page` in shell.rs.
(() => {
  let seq = 0;
  const post = o => fetch('/api/ui', {method: 'POST', body: JSON.stringify(o)}).then(r => r.json());
  const ask = async () => {
    if (window.xenon.live) return post({cmd: 'live'});
    try {
      const c = await post({cmd: 'pull', seq});
      if (c?.seq && !window.xenon.live) { seq = c.seq; window.xenon[c.fn](c.arg); }
    } catch {}
    setTimeout(ask, 250);
  };
  setTimeout(ask, 250);
})();
