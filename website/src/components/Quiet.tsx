import { motion } from 'framer-motion'
import Title from './Title'
import { C, body } from '../site'

// Measured with Chromium's own network log: 45 s idle on the start page, fresh profile (docs/PRIVACY.md).
const BEFORE: [string, string][] = [
  ['update.googleapis.com', 'component updater'],
  ['dl.google.com', 'component downloads'],
  ['edgedl.me.gvt1.com', 'component downloads'],
  ['www.google.com', 'search preconnect'],
  ['clients2.google.com', 'network time'],
  ['redirector.gvt1.com', 'spellcheck dictionary'],
]

const mono = "ui-monospace, 'Cascadia Code', Consolas, monospace"

function Panel({ title, sub, children, lit }: { title: string; sub: string; children: React.ReactNode; lit?: boolean }) {
  return (
    <div style={{ borderRadius: '18px', overflow: 'hidden', border: `1px solid ${lit ? 'rgba(185,154,239,0.35)' : C.line}`, background: 'rgba(10,8,15,0.85)', boxShadow: lit ? '0 30px 80px -30px rgba(113,56,184,0.6)' : 'none' }}>
      <div style={{ display: 'flex', alignItems: 'center', gap: '8px', padding: '12px 16px', borderBottom: `1px solid ${C.line}`, background: 'rgba(23,16,32,0.7)' }}>
        {['#FF5F57', '#FEBC2E', '#28C840'].map((c) => <span key={c} style={{ width: '9px', height: '9px', borderRadius: '50%', background: c, opacity: 0.7 }} />)}
        <span style={{ marginLeft: '8px', fontFamily: body, fontSize: '12.5px', fontWeight: 600, color: '#fff' }}>{title}</span>
        <span style={{ marginLeft: 'auto', fontFamily: body, fontSize: '11.5px', color: C.faint }}>{sub}</span>
      </div>
      <div style={{ padding: '16px', minHeight: '250px', fontFamily: mono, fontSize: '12.5px' }}>{children}</div>
    </div>
  )
}

export default function Quiet() {
  return (
    <section id="quiet" style={{ position: 'relative', padding: '110px 24px' }}>
      <div style={{ maxWidth: '1100px', margin: '0 auto' }}>
        <Title tag="Privacy, measured" light="Left alone," bold="it stays quiet." sub="We left a fresh profile idle for 45 seconds and logged every connection Chromium tried. The engine's defaults phone Google. Xenon turns that off." />
        <div style={{ display: 'grid', gap: '16px', marginTop: '50px' }} className="md:grid-cols-2">
          <Panel title="Chromium defaults" sub="Xenon 1.0, idle 45 s">
            {BEFORE.map(([h, why], k) => (
              <motion.div key={h} initial={{ opacity: 0, x: -10 }} whileInView={{ opacity: 1, x: 0 }} viewport={{ once: true }} transition={{ delay: 0.15 + k * 0.18 }}
                style={{ display: 'flex', gap: '10px', padding: '6px 0', color: 'rgba(236,230,248,0.85)' }}>
                <span style={{ color: '#FEBC2E' }}>→</span><span>{h}</span><span style={{ marginLeft: 'auto', color: C.faint, fontFamily: body, fontSize: '12px' }}>{why}</span>
              </motion.div>
            ))}
          </Panel>
          <Panel lit title="Xenon 1.1" sub="idle 45 s">
            <div style={{ color: '#7CF0B2' }}>✓ no background requests to Google</div>
            <div style={{ marginTop: '10px', color: C.faint, fontFamily: body, fontSize: '12px', lineHeight: 1.6 }}>Only the spellcheck dictionary was fetched on our Linux test build. On Windows, Chromium uses the Windows spellchecker instead.</div>
            <motion.span animate={{ opacity: [1, 0, 1] }} transition={{ duration: 1.1, repeat: Infinity }} style={{ display: 'inline-block', marginTop: '18px', width: '8px', height: '15px', background: '#B99AEF' }} />
          </Panel>
        </div>
        <p style={{ marginTop: '20px', fontFamily: body, fontSize: '12px', lineHeight: 1.7, color: C.faint, maxWidth: '760px' }}>
          Still contacted when you use them: the sites you open, your search engine, and the Shields list servers every few days. Not done yet: fingerprinting protection. Widevine video (Netflix, Spotify) needs Chromium's Google components, which you can switch on in Settings.
        </p>
      </div>
    </section>
  )
}
