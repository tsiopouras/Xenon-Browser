import { motion } from 'framer-motion'
import Heading from './Heading'
import { C, MEASURED, body, display } from '../site'

const Y = true, N = false
// Honest rows only: where Chrome is ahead (extensions, sync), it says so.
const ROWS: [string, string | boolean, string | boolean][] = [
  ['Engine', 'Chromium 158 + Rust core', 'Chromium'],
  ['Memory, one tab idle', `${MEASURED.idle.xenon} MB`, `${MEASURED.idle.chrome} MB`],
  ['Ad & tracker blocking', Y, N],
  ['Tor windows', Y, N],
  ['Tracking parameters removed from links', Y, N],
  ['Password vault with master password', Y, N],
  ['WireGuard VPN control', Y, N],
  ['Dark mode for every site', 'One switch', 'Hidden flag'],
  ['Background calls to Google when idle', 'None', 'Several'],
  ['Account, sync, telemetry', 'None', 'Google account'],
  ['Chrome Web Store extensions', N, Y],
]

function Cell({ v, strong }: { v: string | boolean; strong?: boolean }) {
  if (v === true) return <svg width="18" height="18" viewBox="0 0 24 24" fill="none" aria-label="Yes"><circle cx="12" cy="12" r="9" fill={strong ? 'rgba(113,56,184,0.35)' : 'rgba(222,214,240,0.1)'} /><path d="M8 12.3l2.6 2.6L16 9.5" stroke={strong ? '#B99AEF' : 'rgba(222,214,240,0.7)'} strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" /></svg>
  if (v === false) return <span aria-label="No" style={{ color: 'rgba(222,214,240,0.3)' }}>—</span>
  return <span style={{ color: strong ? '#fff' : C.muted }}>{v}</span>
}

export default function Compare() {
  return (
    <section id="compare" style={{ position: 'relative', padding: '120px 24px' }}>
      <Heading eyebrow="Side by side" light="Same engine." bold="Different promises." />
      <motion.div
        initial={{ opacity: 0, y: 30 }} whileInView={{ opacity: 1, y: 0 }} viewport={{ once: true, margin: '-60px' }} transition={{ duration: 0.8 }}
        style={{ maxWidth: '860px', margin: '60px auto 0', borderRadius: '22px', border: `1px solid ${C.line}`, background: 'rgba(23,16,32,0.6)', overflow: 'hidden' }}
      >
        <div style={{ display: 'grid', gridTemplateColumns: '1.5fr 1fr 1fr', padding: '20px 28px', borderBottom: `1px solid ${C.line}`, fontFamily: display, fontWeight: 700, fontSize: '14px' }}>
          <span />
          <span style={{ color: C.violet, display: 'flex', alignItems: 'center', gap: '8px' }}><img src="/logo.svg" alt="" width={18} height={18} style={{ borderRadius: '5px' }} />Xenon</span>
          <span style={{ color: C.muted }}>Google Chrome</span>
        </div>
        {ROWS.map(([label, x, c], i) => (
          <motion.div
            key={label}
            initial={{ opacity: 0, x: -10 }} whileInView={{ opacity: 1, x: 0 }} viewport={{ once: true }} transition={{ duration: 0.4, delay: i * 0.04 }}
            style={{ display: 'grid', gridTemplateColumns: '1.5fr 1fr 1fr', alignItems: 'center', padding: '15px 28px', borderBottom: i < ROWS.length - 1 ? '1px solid rgba(185,154,239,0.07)' : 'none', fontFamily: body, fontSize: '14px', background: i % 2 ? 'rgba(9,7,15,0.25)' : 'transparent' }}
          >
            <span style={{ color: 'rgba(236,230,248,0.86)', paddingRight: '12px' }}>{label}</span>
            <span><Cell v={x} strong /></span>
            <span><Cell v={c} /></span>
          </motion.div>
        ))}
      </motion.div>
    </section>
  )
}
