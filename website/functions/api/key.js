// One supporter key, one PC. Xenon asks once, when a key is entered (xenon/src/supporter.rs), and once more when it is removed.
//   {do: "use", key, device}  -> {pass}: the supporter's number, signed for this PC alone; Xenon checks it offline from then on
//   {do: "free", key, device} -> {ok}: the key can be used on another PC
// Kept (D1, "DB"): a fingerprint of the key, its number, a fingerprint of the PC, the time. Never the key or who bought it.
// Set in Cloudflare: SIGN_KEY (secret, Ed25519 as JWK), GUMROAD_PRODUCT (the product's id; until then only gift keys work).

// Public half of scripts/supporter-keys.py: keys the maker gives away, with the numbers 1 to GIFTS. Buyers get the ones after.
const GIFT_KEY = '67da67c9ef988dc68b310551a62923270ceeb97a90420f3547ba52342b3db480'
export const GIFTS = 20

const bytes = hex => Uint8Array.from(hex.match(/../g) ?? [], x => parseInt(x, 16))
const hex = b => [...new Uint8Array(b)].map(x => x.toString(16).padStart(2, '0')).join('')
const text = s => new TextEncoder().encode(s)
const join = (...parts) => Uint8Array.from(parts.flatMap(p => [...p]))
const number4 = n => [n >>> 24, n >>> 16 & 255, n >>> 8 & 255, n & 255]

function base32(s) {
  const out = []
  let bits = 0, n = 0
  for (const c of s) {
    const v = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ234567'.indexOf(c)
    if (v < 0) return null
    bits = (bits << 5 | v) & 4095
    if ((n += 5) >= 8) out.push(bits >> (n -= 8) & 255)
  }
  return Uint8Array.from(out)
}

async function gift(key, publicKey) {
  const b = base32(key.slice(6))
  if (b?.length !== 68) return 0
  const k = await crypto.subtle.importKey('raw', bytes(publicKey), 'Ed25519', false, ['verify'])
  const n = new DataView(b.buffer).getUint32(0)
  return await crypto.subtle.verify('Ed25519', k, b.slice(4), join(text('xenon supporter '), b.slice(0, 4))) && n >= 1 && n <= GIFTS ? n : 0
}

/** Bought, and not given back. Null: Gumroad did not answer. */
async function bought(key, product) {
  if (!product || !/^[0-9A-F]{8}(-[0-9A-F]{8}){3}$/.test(key)) return false
  const r = await fetch('https://api.gumroad.com/v2/licenses/verify', { method: 'POST', body: new URLSearchParams({ product_id: product, license_key: key, increment_uses_count: 'false' }) })
  if (r.status >= 500 || r.status === 429) return null
  const j = await r.json().catch(() => null)
  if (!j) return null
  const p = j.purchase
  return j.success === true && !!p && !p.refunded && !p.disputed && !p.chargebacked
}

export async function onRequestPost({ request, env }) {
  const say = o => Response.json(o, { headers: { 'Cache-Control': 'no-store' } })
  const q = await request.json().catch(() => null)
  const key = String(q?.key ?? '').replace(/\s/g, '').toUpperCase(), device = q?.device
  if (key.length > 200 || typeof device !== 'string' || !/^[0-9a-f]{32}$/.test(device)) return say({ error: 'This key is not valid.' })
  const id = hex(await crypto.subtle.digest('SHA-256', text(key)))
  if (q.do === 'free') {
    await env.DB.prepare('UPDATE supporters SET device = NULL WHERE id = ?1 AND device = ?2').bind(id, device).run()
    return say({ ok: true })
  }
  const given = key.startsWith('XENON-') ? await gift(key, env.GIFT_KEY || GIFT_KEY) : 0
  const ok = given || await bought(key, env.GUMROAD_PRODUCT)
  if (ok === null) return say({ error: 'The shop does not answer right now. Try again in a few minutes.' })
  if (!ok) return say({ error: 'This key is not valid. Copy all of it.' })
  await env.DB.prepare('INSERT INTO supporters (id, number) VALUES (?1, COALESCE(?2, (SELECT MAX(?3, COALESCE(MAX(number), 0)) + 1 FROM supporters))) ON CONFLICT (id) DO NOTHING').bind(id, given || null, GIFTS).run()
  // One statement, so that two PCs at the same moment cannot both get it.
  const row = await env.DB.prepare('UPDATE supporters SET device = ?2, at = ?3 WHERE id = ?1 AND (device IS NULL OR device = ?2) RETURNING number').bind(id, device, Math.floor(Date.now() / 1000)).first()
  if (!row) return say({ error: 'This key is already used on another PC. Remove it there first, in Settings, Supporter pack.' })
  const sign = await crypto.subtle.importKey('jwk', JSON.parse(env.SIGN_KEY), 'Ed25519', false, ['sign'])
  const n = number4(row.number)
  return say({ pass: hex(n) + hex(await crypto.subtle.sign('Ed25519', sign, join(text('xenon pass '), n, bytes(device)))) })
}
