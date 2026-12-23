// Cloudflare Pages allows 25 MB per file, so the installer is stored in pieces; this joins them into
// one normal download. Used by scripts/publish-downloads.sh.
// shortcut: no Range support, a broken download starts over; add it if people on slow lines complain
import files from '../files.json'

export async function onRequest({ request, env, params, waitUntil, next }) {
  const f = Object.hasOwn(files, params.file) && files[params.file]
  if (!f) return next()
  const { readable, writable } = new FixedLengthStream(f.size)
  const headers = {
    'Content-Type': params.file.endsWith('.apk') ? 'application/vnd.android.package-archive' : 'application/octet-stream',
    'Content-Disposition': `attachment; filename="${params.file}"`,
    'Content-Length': String(f.size),
    'Cache-Control': 'no-cache',
    'X-Content-Type-Options': 'nosniff',
  }
  if (request.method === 'HEAD') return new Response(null, { headers })
  waitUntil((async () => {
    try {
      for (let i = 0; i < f.parts; i++) {
        // The version in the address: never mix pieces of two releases.
        const part = await env.ASSETS.fetch(new URL(`/${f.dir}/${params.file}.${String(i).padStart(2, '0')}`, request.url))
        if (!part.ok) throw new Error(`piece ${i}: ${part.status}`)
        await part.body.pipeTo(writable, { preventClose: true, preventAbort: true })
      }
      await writable.close()
    } catch (e) {
      // Ends the download as failed rather than handing over half an installer.
      await writable.abort(e).catch(() => {})
    }
  })())
  return new Response(readable, { headers })
}
