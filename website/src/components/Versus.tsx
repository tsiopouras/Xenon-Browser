import { motion } from 'framer-motion'
import { C, MEASURED, body, display } from '../site'

// Honest rows: where Chrome is ahead, it says so.
const ROWS: [string, string, string, boolean?][] = [
  ['Engine', 'Chromium 158 in a Rust core', 'Chromium'],
  ['Memory, one tab', `${MEASURED.idle.xenon} MB`, `${MEASURED.idle.chrome} MB`],
  ['Ad and tracker blocking', 'Built in', 'Extension needed'],
  ['Tor windows', 'One click', 'Not available'],
  ['Tracking parameters in links', 'Removed', 'Kept'],
  ['Password vault', 'Master password, local only', 'Google account sync'],
  ['Dark mode for every site', 'One switch', 'Hidden flag'],
  ['Account and telemetry', 'None', 'Google account, usage stats'],
  ['Chrome Web Store extensions', 'Not yet', 'Yes', true],
]

export default function Versus() {
  return (
    <section id="versus" style={{ position: 'relative', padding: '110px 24px' }}>
      <div style={{ maxWidth: '1140px', margin: '0 auto', display: 'grid', gap: '50px' }} className="lg:grid-cols-[0.8fr_1.2fr]">
        <div className="lg:sticky" style={{ top: '120px', alignSelf: 'start' }}>
          <motion.div initial={{ opacity: 0, y: 20 }} whileInView={{ opacity: 1, y: 0 }} viewport={{ once: true }}>
            <div style={{ fontFamily: body, fontSize: '11px', fontWeight: 600, letterSpacing: '0.24em', textTransform: 'uppercase', color: C.violet }}>Xenon vs Chrome</div>
            <h2 style={{ margin: '18px 0 0', fontFamily: display, color: '#fff', fontSize: 'clamp(2.2rem, 4.4vw, 3.6rem)', lineHeight: 1.04, letterSpacing: '-0.045em' }}>
              <span style={{ fontWeight: 300, display: 'block' }}>Same engine.</span>
              <span style={{ fontWeight: 700, display: 'block', color: C.violet }}>Different deal.</span>
            </h2>
            <p style={{ margin: '18px 0 0', fontFamily: body, fontSize: '15.5px', lineHeight: 1.65, color: C.muted, maxWidth: '380px' }}>Pages look and work the same, because the engine is the same. What you get around it is not.</p>
          </motion.div>
        </div>
        <div style={{ display: 'flex', flexDirection: 'column', gap: '10px' }}>
          <div className="hidden md:grid" style={{ gridTemplateColumns: '1.1fr 1fr 1fr', gap: '12px', padding: '0 20px 4px', fontFamily: body, fontSize: '11px', letterSpacing: '0.16em', textTransform: 'uppercase', color: C.faint }}>
            <span /><span style={{ color: C.violet }}>Xenon</span><span>Google Chrome</span>
          </div>
          {ROWS.map(([what, x, c, chromeWins], k) => (
            <motion.div key={what} initial={{ opacity: 0, x: 30 }} whileInView={{ opacity: 1, x: 0 }} viewport={{ once: true, margin: '-40px' }} transition={{ duration: 0.5, delay: k * 0.03 }}
              className="grid grid-cols-2 md:grid-cols-[1.1fr_1fr_1fr]" style={{ gap: '8px 12px', alignItems: 'center', padding: '16px 20px', borderRadius: '14px', background: 'rgba(23,16,32,0.6)', border: `1px solid ${C.line}`, fontFamily: body, fontSize: '13.5px' }}>
              <span className="col-span-2 md:col-span-1" style={{ color: 'rgba(236,230,248,0.9)' }}>{what}</span>
              <span style={{ color: chromeWins ? C.faint : '#fff', fontWeight: chromeWins ? 400 : 600, display: 'flex', alignItems: 'center', gap: '8px' }}>
                {!chromeWins && <span style={{ width: '6px', height: '6px', borderRadius: '50%', background: '#B99AEF', boxShadow: '0 0 8px #B99AEF', flex: 'none' }} />}{x}
              </span>
              <span style={{ color: chromeWins ? '#fff' : C.faint }}><span className="md:hidden" style={{ color: C.faint }}>Chrome: </span>{c}</span>
            </motion.div>
          ))}
        </div>
      </div>
    </section>
  )
}
