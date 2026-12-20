import { useEffect, useState } from 'react'
import { motion } from 'framer-motion'
import Title from './Title'
import { C, body, display } from '../site'

const tile: React.CSSProperties = { position: 'relative', overflow: 'hidden', borderRadius: '20px', padding: '24px', background: 'linear-gradient(165deg, rgba(28,19,40,0.9), rgba(13,10,19,0.92))', border: `1px solid ${C.line}`, display: 'flex', flexDirection: 'column' }

function Tile({ className, title, text, children, i }: { className?: string; title: string; text: string; children?: React.ReactNode; i: number }) {
  return (
    <motion.div className={className} style={tile}
      initial={{ opacity: 0, y: 24 }} whileInView={{ opacity: 1, y: 0 }} viewport={{ once: true, margin: '-40px' }} transition={{ duration: 0.6, delay: (i % 4) * 0.07 }}
      whileHover={{ borderColor: 'rgba(185,154,239,0.4)' }}>
      {children && <div style={{ flex: 1, minHeight: '90px', display: 'flex', alignItems: 'center', justifyContent: 'center', marginBottom: '18px' }}>{children}</div>}
      <h3 style={{ margin: 0, fontFamily: display, fontWeight: 600, fontSize: '17px', letterSpacing: '-0.01em', color: '#fff' }}>{title}</h3>
      <p style={{ margin: '7px 0 0', fontFamily: body, fontSize: '13.5px', lineHeight: 1.6, color: C.muted }}>{text}</p>
    </motion.div>
  )
}

// Example hosts that EasyList / EasyPrivacy block, scrolling past as they are stopped.
const BLOCKED = ['doubleclick.net', 'googletagmanager.com', 'connect.facebook.net', 'ads.yahoo.com', 'scorecardresearch.com', 'adservice.google.com', 'hotjar.com', 'criteo.com']

function ShieldsFeed() {
  const [n, setN] = useState(0)
  useEffect(() => { const t = setInterval(() => setN((x) => x + 1), 1100); return () => clearInterval(t) }, [])
  const rows = [0, 1, 2, 3, 4].map((k) => BLOCKED[(n + k) % BLOCKED.length])
  return (
    <div style={{ width: '100%', fontFamily: "ui-monospace, 'Cascadia Code', Consolas, monospace", fontSize: '12.5px' }}>
      {rows.map((h, k) => (
        <motion.div key={`${n}-${k}`} initial={k === 4 ? { opacity: 0, y: 10 } : false} animate={{ opacity: 1 - k * 0.17, y: 0 }}
          style={{ display: 'flex', justifyContent: 'space-between', padding: '9px 12px', marginBottom: '6px', borderRadius: '10px', background: 'rgba(9,7,15,0.6)', border: '1px solid rgba(185,154,239,0.08)' }}>
          <span style={{ color: 'rgba(236,230,248,0.85)' }}>{h}</span><span style={{ color: '#FF8FA3' }}>blocked</span>
        </motion.div>
      ))}
    </div>
  )
}

function CleanLink() {
  return (
    <div style={{ fontFamily: "ui-monospace, 'Cascadia Code', Consolas, monospace", fontSize: '13px', padding: '14px 16px', borderRadius: '12px', background: 'rgba(9,7,15,0.6)', border: '1px solid rgba(185,154,239,0.1)', color: '#fff', whiteSpace: 'nowrap', overflow: 'hidden', maxWidth: '100%' }}>
      shop.example/item?id=5
      <motion.span initial={{ opacity: 1, width: 'auto' }} whileInView={{ opacity: [1, 1, 0], width: ['auto', 'auto', 0] }} viewport={{ once: false, margin: '-60px' }} transition={{ duration: 2.4, times: [0, 0.55, 1], repeat: Infinity, repeatDelay: 1.6 }}
        style={{ display: 'inline-block', verticalAlign: 'bottom', overflow: 'hidden', color: '#FF8FA3', textDecoration: 'line-through' }}>&amp;utm_source=ad&amp;fbclid=IwAR2x…</motion.span>
    </div>
  )
}

function Onion() {
  return (
    <div style={{ position: 'relative', width: '110px', height: '110px' }}>
      {[0, 1, 2].map((k) => (
        <motion.div key={k} animate={{ rotate: k % 2 ? -360 : 360 }} transition={{ duration: 14 + k * 6, repeat: Infinity, ease: 'linear' }}
          style={{ position: 'absolute', inset: `${k * 17}px`, borderRadius: '50%', border: '1.5px dashed rgba(185,154,239,0.55)', borderTopColor: '#E2D4FF' }} />
      ))}
      <div style={{ position: 'absolute', inset: '46px', borderRadius: '50%', background: '#B99AEF', boxShadow: '0 0 18px #B99AEF' }} />
    </div>
  )
}

function DarkFlip() {
  const [dark, setDark] = useState(false)
  useEffect(() => { const t = setInterval(() => setDark((d) => !d), 2200); return () => clearInterval(t) }, [])
  return (
    <motion.div animate={{ backgroundColor: dark ? '#14111C' : '#F3F1F7' }} transition={{ duration: 0.6 }} style={{ width: '120px', height: '80px', borderRadius: '10px', padding: '10px', border: `1px solid ${C.line}` }}>
      {[70, 90, 55].map((w, k) => <motion.div key={k} animate={{ backgroundColor: dark ? 'rgba(236,230,248,0.35)' : 'rgba(20,17,28,0.35)' }} style={{ height: '7px', width: `${w}%`, borderRadius: '4px', marginBottom: '8px' }} />)}
    </motion.div>
  )
}

const icon = (d: string) => <svg width="34" height="34" viewBox="0 0 24 24" fill="none" stroke="#B99AEF" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" aria-hidden><path d={d} /></svg>

export default function Bento() {
  return (
    <section id="features" style={{ position: 'relative', padding: '110px 24px' }}>
      <div style={{ maxWidth: '1180px', margin: '0 auto' }}>
        <Title tag="Built in, not bolted on" light="The add-ons you'd install." bold="Already inside." sub="No extension hunting. The privacy tools people add to Chrome are part of Xenon, in Rust, and quiet until you use them." />
        <div style={{ display: 'grid', gap: '14px', marginTop: '56px' }} className="grid-cols-1 md:grid-cols-2 lg:grid-cols-4">
          <Tile i={0} className="md:col-span-2 lg:row-span-2" title="Shields" text="Brave's Rust filter engine with EasyList, EasyPrivacy, malware and phishing lists bundled. Per-site switch and real counters. About 2 µs per request."><ShieldsFeed /></Tile>
          <Tile i={1} className="md:col-span-2" title="Clean links" text="Click-tracking parameters like utm_, fbclid and gclid are stripped before the request leaves, even with Shields off."><CleanLink /></Tile>
          <Tile i={2} title="Tor windows" text="One click opens a window routed through Arti, the Tor Project's Rust client. No direct fallback, ever."><Onion /></Tile>
          <Tile i={3} title="Dark pages" text="One switch darkens every site, even ones with no dark mode. The interface follows."><DarkFlip /></Tile>
          <Tile i={4} title="Password vault" text="Argon2id + XChaCha20-Poly1305 behind a master password. Autofill, generator, reuse check.">{icon('M6.5 10.5h11a1.5 1.5 0 011.5 1.5v7a1.5 1.5 0 01-1.5 1.5h-11A1.5 1.5 0 015 19v-7a1.5 1.5 0 011.5-1.5z M8.5 10.5V8a3.5 3.5 0 017 0v2.5 M12 14.5v2')}</Tile>
          <Tile i={5} title="Private windows" text="An in-memory profile. Close the window and nothing is left on disk.">{icon('M3 12s3.5-6 9-6 9 6 9 6-3.5 6-9 6-9-6-9-6z M12 14.5a2.5 2.5 0 100-5 2.5 2.5 0 000 5z M4 20L20 4')}</Tile>
          <Tile i={6} title="WireGuard VPN" text="Import your provider's config and connect from Xenon. A real tunnel, with the state Windows reports.">{icon('M12 21a9 9 0 100-18 9 9 0 000 18z M3 12h18 M12 3c2.5 2.6 3.7 5.6 3.7 9s-1.2 6.4-3.7 9c-2.5-2.6-3.7-5.6-3.7-9S9.5 5.6 12 3z')}</Tile>
          <Tile i={7} title="Sleeping tabs" text="Background tabs unload after a while and restored sessions load lazily.">{icon('M19.5 14.5A7.5 7.5 0 019.5 4.5a7.5 7.5 0 1010 10z')}</Tile>
          <Tile i={8} title="Your shortcuts" text="Every Chrome shortcut you know, each one remappable.">{icon('M4 7h16 M4 12h16 M4 17h10')}</Tile>
          <Tile i={9} title="Downloads, your way" text="Pause, resume, retry, and choose where each file goes.">{icon('M12 4v11 M7.5 10.5L12 15l4.5-4.5 M5 19.5h14')}</Tile>
          <Tile i={10} className="md:col-span-2" title="Zero telemetry" text="No usage stats, no crash uploads, no account, no sync server. Your data stays on your PC.">
            <div style={{ fontFamily: display, fontWeight: 800, fontSize: '64px', letterSpacing: '-0.05em', background: 'linear-gradient(100deg, #fff, #B99AEF)', WebkitBackgroundClip: 'text', backgroundClip: 'text', color: 'transparent' }}>0 bytes</div>
          </Tile>
        </div>
      </div>
    </section>
  )
}
