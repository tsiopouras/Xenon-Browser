import { motion } from 'framer-motion'
import { C, body, display } from '../site'

// Section title: a short glowing "gas tube" line with a label, then a two-weight headline.
export default function Title({ tag, light, bold, sub, center }: { tag: string; light: string; bold: string; sub?: string; center?: boolean }) {
  return (
    <motion.div
      initial={{ opacity: 0, y: 26 }} whileInView={{ opacity: 1, y: 0 }} viewport={{ once: true, margin: '-80px' }} transition={{ duration: 0.75, ease: 'easeOut' }}
      style={{ display: 'flex', flexDirection: 'column', alignItems: center ? 'center' : 'flex-start', textAlign: center ? 'center' : 'left' }}
    >
      <div style={{ display: 'flex', alignItems: 'center', gap: '12px' }}>
        <motion.span initial={{ width: 0 }} whileInView={{ width: 34 }} viewport={{ once: true }} transition={{ duration: 0.9, delay: 0.2 }} style={{ height: '2px', borderRadius: '2px', background: 'linear-gradient(90deg, #7138B8, #D6C2FF)', boxShadow: '0 0 12px #B99AEF' }} />
        <span style={{ fontFamily: body, fontSize: '11px', fontWeight: 600, letterSpacing: '0.24em', textTransform: 'uppercase', color: C.violet }}>{tag}</span>
      </div>
      <h2 style={{ margin: '18px 0 0', fontFamily: display, color: '#fff', fontSize: 'clamp(2.2rem, 4.8vw, 3.8rem)', lineHeight: 1.06, letterSpacing: '-0.04em' }}>
        <span style={{ fontWeight: 300 }}>{light} </span>
        <span style={{ fontWeight: 700, background: 'linear-gradient(95deg, #FFFFFF 0%, #D6C2FF 45%, #9A6BE0 100%)', WebkitBackgroundClip: 'text', backgroundClip: 'text', color: 'transparent' }}>{bold}</span>
      </h2>
      {sub && <p style={{ margin: '18px 0 0', maxWidth: '540px', fontFamily: body, fontSize: '16px', lineHeight: 1.65, color: C.muted }}>{sub}</p>}
    </motion.div>
  )
}
