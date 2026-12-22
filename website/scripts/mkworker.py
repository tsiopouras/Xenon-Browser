# Bundle a static dist/ into one Pages _worker.js (files embedded as base64).
import os, sys, json, base64, mimetypes
dist, out = sys.argv[1], sys.argv[2]
types = {'.js': 'text/javascript; charset=utf-8', '.css': 'text/css; charset=utf-8', '.html': 'text/html; charset=utf-8', '.svg': 'image/svg+xml', '.webp': 'image/webp', '.avif': 'image/avif'}
def body(p, ext):
    raw = open(p, 'rb').read()
    return raw.decode() if ext in types and ext not in ('.webp', '.avif') else [base64.b64encode(raw).decode()]
files = {}
for root, _, fs in os.walk(dist):
    for f in fs:
        p = os.path.join(root, f); rel = '/' + os.path.relpath(p, dist)
        ext = os.path.splitext(f)[1]
        files[rel] = [types.get(ext) or mimetypes.guess_type(f)[0] or 'application/octet-stream', body(p, ext)]
assert '/index.html' in files
js = """const F = %s;
const cache = new Map();
const bytes = (p) => { let b = cache.get(p); if (!b) { const d = F[p][1]; b = Array.isArray(d) ? Uint8Array.from(atob(d[0]), c => c.charCodeAt(0)) : new TextEncoder().encode(d); cache.set(p, b); } return b; };
const SEC = { 'X-Content-Type-Options': 'nosniff', 'Referrer-Policy': 'strict-origin-when-cross-origin', 'X-Frame-Options': 'DENY' };
export default {
  async fetch(req) {
    const url = new URL(req.url);
    if (req.method !== 'GET' && req.method !== 'HEAD') return new Response('Method not allowed', { status: 405 });
    let p = url.pathname === '/' ? '/index.html' : url.pathname;
    if (!F[p]) p = F[p + '.html'] ? p + '.html' : null;
    if (!p) return new Response('Not found', { status: 404, headers: { 'Content-Type': 'text/plain', ...SEC } });
    const cc = p.startsWith('/assets/') ? 'public, max-age=31536000, immutable' : p.endsWith('.html') ? 'public, max-age=0, must-revalidate' : 'public, max-age=86400';
    return new Response(req.method === 'HEAD' ? null : bytes(p), { headers: { 'Content-Type': F[p][0], 'Cache-Control': cc, ...SEC } });
  },
};
""" % json.dumps(files, ensure_ascii=False)
open(out, 'w').write(js)
print(len(files), 'files,', len(js), 'bytes')
