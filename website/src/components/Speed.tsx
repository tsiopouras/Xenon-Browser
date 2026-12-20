import { motion } from 'framer-motion'
import Title from './Title'
import { C, MEASURED, body, display } from '../site'

const MAX = MEASURED.fiveTabs.chrome

// A glass tube filled with glowing gas up to the measured memory.
function Tube({ mb, label, lit, delay }: { mb: number; label: string; lit?: boolean; delay: number }) {
  const pct = (mb / MAX) * 100
  return (
    <div style={{ display: 'flex', flexDirection: 'column', alignItems: 'center', gap: '12px' }}>
      <span style={{ fontFamily: display, fontWeight: 700, fontSize: '18px', color: lit ? '#fff' : C.faint }}>{mb}<span style={{ fontWeight: 300, fontSize: '12px', marginLeft: '3px' }}>MB</span></span>
      <div style={{ position: 'relative', width: '54px', height: '260px', borderRadius: '27px', background: 'rgba(185,154,239,0.05)', border: `1px solid ${lit ? 'rgba(185,154,239,0.35)' : C.line}`, overflow: 'hidden', boxShadow: 'inset 0 0 20px rgba(0,0,0,0.5)' }}>
        <motion.div
          initial={{ height: 0 }} whileInView={{ height: `${pct}%` }} viewport={{ once: true }} transition={{ duration: 1.6, delay, ease: [0.22, 1, 0.36, 1] }}
          style={{ position: 'absolute', left: 0, right: 0, bottom: 0, borderRadius: '0 0 27px 27px', background: lit ? 'linear-gradient(to top, #5A2A99, #9A6BE0 70%, #E2D4FF)' : 'linear-gradient(to top, rgba(222,214,240,0.15), rgba(222,214,240,0.32))', boxShadow: lit ? '0 0 30px rgba(185,154,239,0.6)' : 'none' }}
        >
          {lit && <motion.div animate={{ opacity: [0.3, 0.8, 0.3] }} transition={{ duration: 2.4, repeat: Infinity }} style={{ position: 'absolute', inset: 0, background: 'linear-gradient(to top, transparent, rgba(255,255,255,0.35) 92%, transparent)' }} />}
        </motion.div>
        <div style={{ position: 'absolute', top: '10px', bottom: '10px', left: '11px', width: '5px', borderRadius: '3px', background: 'linear-gradient(to bottom, rgba(255,255,255,0.22), transparent)' }} />
      </div>
      <span style={{ fontFamily: body, fontSize: '12px', color: lit ? C.violet : C.faint }}>{label}</span>
    </div>
  )
}

export default function Speed() {
  const less = (a: number, b: number) => Math.round((1 - a / b) * 100)
  return (
    <section id="speed" style={{ position: 'relative', padding: '130px 24px 110px' }}>
      <div style={{ maxWidth: '1180px', margin: '0 auto', display: 'grid', gap: '60px', alignItems: 'center' }} className="lg:grid-cols-[1fr_1fr]">
        <div>
          <Title tag="Measured, not promised" light="Half the memory." bold="All of the web." sub="Same Chromium version, same machine, same pages. Xenon renders exactly what Chrome renders. It just carries less around it." />
          <div style={{ display: 'grid', gridTemplateColumns: 'repeat(3, minmax(0,1fr))', gap: '12px', marginTop: '36px', maxWidth: '520px' }}>
            {[[`${less(MEASURED.idle.xenon, MEASURED.idle.chrome)}%`, 'less memory, one tab'], [`${MEASURED.processes.xenon} vs ${MEASURED.processes.chrome}`, 'processes at idle'], ['<1%', 'idle CPU, like Chrome']].map(([v, l], i) => (
              <motion.div key={l} initial={{ opacity: 0, y: 16 }} whileInView={{ opacity: 1, y: 0 }} viewport={{ once: true }} transition={{ delay: 0.2 + i * 0.1 }}
                style={{ padding: '16px', borderRadius: '14px', background: 'rgba(23,16,32,0.7)', border: `1px solid ${C.line}` }}>
                <div style={{ fontFamily: display, fontWeight: 700, fontSize: '22px', color: '#fff', letterSpacing: '-0.02em' }}>{v}</div>
                <div style={{ marginTop: '4px', fontFamily: body, fontSize: '12px', color: C.faint }}>{l}</div>
              </motion.div>
            ))}
          </div>
        </div>
        <motion.div initial={{ opacity: 0, scale: 0.96 }} whileInView={{ opacity: 1, scale: 1 }} viewport={{ once: true, margin: '-60px' }} transition={{ duration: 0.8 }}
          style={{ position: 'relative', borderRadius: '24px', padding: '34px 28px 26px', background: 'linear-gradient(160deg, rgba(30,20,44,0.85), rgba(12,9,18,0.9))', border: `1px solid ${C.line}` }}>
          <div aria-hidden style={{ position: 'absolute', inset: 0, borderRadius: '24px', background: 'radial-gradient(ellipse at 30% 100%, rgba(113,56,184,0.25), transparent 60%)' }} />
          <div style={{ position: 'relative', display: 'flex', justifyContent: 'space-around', alignItems: 'flex-end' }}>
            <div style={{ display: 'flex', gap: '18px' }}><Tube mb={MEASURED.idle.xenon} label="Xenon" lit delay={0.2} /><Tube mb={MEASURED.idle.chrome} label="Chrome" delay={0.35} /></div>
            <div style={{ width: '1px', alignSelf: 'stretch', background: C.line }} />
            <div style={{ display: 'flex', gap: '18px' }}><Tube mb={MEASURED.fiveTabs.xenon} label="Xenon" lit delay={0.5} /><Tube mb={MEASURED.fiveTabs.chrome} label="Chrome" delay={0.65} /></div>
          </div>
          <div style={{ position: 'relative', display: 'flex', justifyContent: 'space-around', marginTop: '18px', fontFamily: body, fontSize: '11px', letterSpacing: '0.18em', textTransform: 'uppercase', color: C.faint }}><span>One tab</span><span>Five tabs</span></div>
          <p style={{ position: 'relative', margin: '22px 0 0', fontFamily: body, fontSize: '11.5px', lineHeight: 1.6, color: C.faint }}>
            Total memory (PSS) of all processes, measured by us against Chrome for Testing 158 on one Linux test machine. Your numbers will vary. Method in docs/PERFORMANCE.md.
          </p>
        </motion.div>
      </div>
    </section>
  )
}
