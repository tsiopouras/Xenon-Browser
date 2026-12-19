import { motion } from 'framer-motion'
import Heading from './Heading'
import { C, MEASURED, body, display } from '../site'

const pct = (a: number, b: number) => Math.round((1 - a / b) * 100)

function Bars({ label, xenon, chrome }: { label: string; xenon: number; chrome: number }) {
  const row = (name: string, v: number, color: string, delay: number) => (
    <div style={{ display: 'grid', gridTemplateColumns: '64px 1fr 64px', alignItems: 'center', gap: '14px' }}>
      <span style={{ fontFamily: body, fontSize: '12px', color: name === 'Xenon' ? '#fff' : C.faint }}>{name}</span>
      <div style={{ height: '10px', borderRadius: '99px', background: 'rgba(185,154,239,0.08)', overflow: 'hidden' }}>
        <motion.div initial={{ width: 0 }} whileInView={{ width: `${(v / chrome) * 100}%` }} viewport={{ once: true }} transition={{ duration: 1.3, delay, ease: [0.22, 1, 0.36, 1] }} style={{ height: '100%', borderRadius: '99px', background: color }} />
      </div>
      <span style={{ fontFamily: body, fontSize: '12.5px', fontVariantNumeric: 'tabular-nums', color: name === 'Xenon' ? '#fff' : C.faint, textAlign: 'right' }}>{v} MB</span>
    </div>
  )
  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: '12px', marginTop: '26px' }}>
      <span style={{ fontFamily: body, fontSize: '10.5px', letterSpacing: '0.2em', textTransform: 'uppercase', color: C.faint }}>{label}</span>
      {row('Xenon', xenon, 'linear-gradient(90deg, #7138B8, #B99AEF)', 0.2)}
      {row('Chrome', chrome, 'rgba(222,214,240,0.28)', 0.35)}
    </div>
  )
}

const card: React.CSSProperties = { position: 'relative', borderRadius: '22px', padding: '34px 32px', background: 'linear-gradient(170deg, rgba(23,16,32,0.92), rgba(15,11,22,0.92))', border: `1px solid ${C.line}`, overflow: 'hidden' }

function Big({ value, unit, caption }: { value: string; unit?: string; caption: string }) {
  return (
    <>
      <div style={{ fontFamily: display, fontWeight: 800, fontSize: 'clamp(3rem, 6vw, 4.6rem)', lineHeight: 1, letterSpacing: '-0.05em', color: '#fff' }}>
        {value}<span style={{ fontWeight: 300, fontSize: '0.45em', letterSpacing: '-0.02em', color: C.violet, marginLeft: '6px' }}>{unit}</span>
      </div>
      <p style={{ margin: '12px 0 0', fontFamily: body, fontSize: '14.5px', lineHeight: 1.6, color: C.muted }}>{caption}</p>
    </>
  )
}

export default function Performance() {
  const small = [
    { value: '0', unit: 'calls', caption: 'Background requests to Google while idle. Chromium normally makes several.' },
    { value: '<1', unit: '% CPU', caption: 'Idle on one core, measured over 60 seconds. Same ballpark as Chrome.' },
    { value: '2', unit: 'µs', caption: 'Time Shields needs to check a request against 100k+ filter rules, in Rust.' },
  ]
  return (
    <section id="performance" style={{ position: 'relative', padding: '120px 24px' }}>
      <div aria-hidden style={{ position: 'absolute', right: 0, top: '10%', width: '700px', height: '700px', background: 'radial-gradient(circle, rgba(113,56,184,0.14) 0%, transparent 62%)', pointerEvents: 'none' }} />
      <Heading eyebrow="Performance" light="Less weight." bold="More web." sub="Same Chromium engine as Chrome, so pages render the same. What changes is everything around it." />
      <div style={{ maxWidth: '1120px', margin: '70px auto 0', display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(320px, 1fr))', gap: '18px' }}>
        {[
          { v: pct(MEASURED.idle.xenon, MEASURED.idle.chrome), cap: 'less memory with one tab open', bars: <Bars label="One tab, idle" xenon={MEASURED.idle.xenon} chrome={MEASURED.idle.chrome} /> },
          { v: pct(MEASURED.fiveTabs.xenon, MEASURED.fiveTabs.chrome), cap: 'less memory with five tabs open', bars: <Bars label="Five tabs" xenon={MEASURED.fiveTabs.xenon} chrome={MEASURED.fiveTabs.chrome} /> },
        ].map((c, i) => (
          <motion.div key={i} initial={{ opacity: 0, y: 30 }} whileInView={{ opacity: 1, y: 0 }} viewport={{ once: true, margin: '-60px' }} transition={{ duration: 0.7, delay: i * 0.12 }} style={card}>
            <div aria-hidden style={{ position: 'absolute', top: '-40%', right: '-20%', width: '360px', height: '360px', background: 'radial-gradient(circle, rgba(113,56,184,0.22), transparent 65%)' }} />
            <Big value={`${c.v}`} unit="%" caption={c.cap} />
            {c.bars}
          </motion.div>
        ))}
      </div>
      <div style={{ maxWidth: '1120px', margin: '18px auto 0', display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(260px, 1fr))', gap: '18px' }}>
        {small.map((s, i) => (
          <motion.div key={s.unit} initial={{ opacity: 0, y: 30 }} whileInView={{ opacity: 1, y: 0 }} viewport={{ once: true, margin: '-60px' }} transition={{ duration: 0.7, delay: 0.1 + i * 0.1 }} style={card}>
            <Big value={s.value} unit={s.unit} caption={s.caption} />
          </motion.div>
        ))}
      </div>
      <p style={{ maxWidth: '760px', margin: '34px auto 0', textAlign: 'center', fontFamily: body, fontSize: '12px', lineHeight: 1.7, color: C.faint }}>
        Measured by us on one test machine against Chrome for Testing 158 (same Chromium version): total memory (PSS) of all processes, {MEASURED.processes.xenon} processes for Xenon vs {MEASURED.processes.chrome} for Chrome at idle. Your numbers will differ with hardware and sites. Method in docs/PERFORMANCE.md.
      </p>
    </section>
  )
}
