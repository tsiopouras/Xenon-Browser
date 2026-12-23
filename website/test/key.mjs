// node website/test/key.mjs : tries functions/api/key.js on a local database, with a stand-in for Gumroad.
// With a port as argument it stays and serves it, for trying it from Xenon.
import assert from 'node:assert'
import { DatabaseSync } from 'node:sqlite'
import { execFileSync } from 'node:child_process'
import { createServer } from 'node:http'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { GIFTS, onRequestPost } from '../functions/api/key.js'

const db = new DatabaseSync(':memory:'), here = import.meta.dirname
db.exec(fs.readFileSync(path.join(here, '../functions/schema.sql'), 'utf8'))
const DB = { prepare: q => ({ bind: (...v) => { const a = Object.fromEntries(v.map((x, i) => ['?' + (i + 1), x])); return { run: async () => db.prepare(q).run(a), first: async () => db.prepare(q).get(a) ?? null } } }) }
const pair = await crypto.subtle.generateKey('Ed25519', true, ['sign', 'verify'])
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'keys-')), py = (...a) => execFileSync('python3', [path.join(here, '../../scripts/supporter-keys.py'), path.join(tmp, 'k'), ...a]).toString().trim()
const env = { DB, SIGN_KEY: process.env.SIGN_KEY || JSON.stringify(await crypto.subtle.exportKey('jwk', pair.privateKey)), GIFT_KEY: process.env.GIFT_KEY || py(), GUMROAD_PRODUCT: 'abc' }
const G = c => Array(4).fill(c.repeat(8)).join('-'), shop = { [G('A')]: {}, [G('B')]: {}, [G('C')]: { refunded: true }, [G('D')]: { chargebacked: true }, [G('F')]: {} }
let down = false
globalThis.fetch = async (u, o) => { assert.equal(u, 'https://api.gumroad.com/v2/licenses/verify'); if (down) return new Response('', { status: 503 }); const p = shop[o.body.get('license_key')]; assert.equal(o.body.get('product_id'), 'abc'); return Response.json(p ? { success: true, uses: 0, purchase: p } : { success: false }, { status: p ? 200 : 404 }) }
const ask = async (o, e = env) => (await onRequestPost({ request: new Request('http://x/', { method: 'POST', body: JSON.stringify(o) }), env: e })).json()

if (process.argv[2]) createServer((q, r) => { let b = ''; q.on('data', d => { b += d }).on('end', async () => { r.setHeader('content-type', 'application/json'); r.end(JSON.stringify(await ask(JSON.parse(b || '{}')))) }) }).listen(+process.argv[2], '127.0.0.1')
else {
  const one = '1'.repeat(32), two = '2'.repeat(32), use = (key, device, e) => ask({ do: 'use', key, device }, e), num = r => parseInt(r.pass?.slice(0, 8), 16)
  const a = await use(G('A').toLowerCase() + '\n', one); assert.equal(num(a), GIFTS + 1)
  const raw = Buffer.from(a.pass, 'hex'); assert(await crypto.subtle.verify('Ed25519', pair.publicKey, raw.subarray(4), Buffer.concat([Buffer.from('xenon pass '), raw.subarray(0, 4), Buffer.from(one, 'hex')])))
  assert.equal(num(await use(G('A'), one)), GIFTS + 1, 'again on the same PC, as after a new installation')
  assert.match((await use(G('A'), two)).error, /another PC/); await ask({ do: 'free', key: G('A'), device: two }); assert.match((await use(G('A'), two)).error, /another PC/, 'only the PC that has it can free it')
  await ask({ do: 'free', key: G('A'), device: one }); assert.equal(num(await use(G('A'), two)), GIFTS + 1, 'moved')
  const race = await Promise.all([use(G('F'), one), use(G('F'), two)]); assert.equal(race.filter(r => r.pass).length, 1, 'at the same moment')
  assert.equal(num(await use(G('B'), one)), GIFTS + 3)
  for (const k of [G('C'), G('D'), G('E'), '', 'XENON-', 'XENON-AAAA', "' OR 1=1 --"]) assert.match((await use(k, one)).error, /not valid/)
  const [g1, , g3] = py('1', '3').split('\n'); assert.equal(num(await use(g3, one)), 3); assert.equal(num(await use(g1, one)), 1); assert.match((await use(g1, two)).error, /another PC/)
  assert.match((await use(py('21', '21'), one)).error, /not valid/, 'no gift'); assert.match((await use(G('B'), one, { ...env, GUMROAD_PRODUCT: '' })).error, /not valid/)
  assert.match((await use(G('A'), 'x')).error, /not valid/); down = true; assert.match((await use(G('B'), one)).error, /does not answer/)
  assert.equal(db.prepare('SELECT COUNT(*) n FROM supporters').get().n, 5, 'refused keys leave nothing'); console.log('all ok')
}
if (!process.argv[2]) fs.rmSync(tmp, { recursive: true })
