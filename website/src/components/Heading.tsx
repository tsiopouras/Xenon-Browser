import { motion } from 'framer-motion'
import { C, body, display } from '../site'

// Section title in the hero's voice: small spaced eyebrow, light line, heavy gradient line.
export default function Heading({ eyebrow, light, bold, sub, align = 'center' }: { eyebrow: string; light: string; bold: string; sub?: string; align?: 'center' | 'left' }) {
  return (
    <motion.div
      initial={{ opacity: 0, y: 28 }} whileInView={{ opacity: 1, y: 0 }} viewport={{ once: true, margin: '-80px' }} transition={{ duration: 0.8, ease: 'easeOut' }}
      style={{ textAlign: align, display: 'flex', flexDirection: 'column', alignItems: align === 'center' ? 'center' : 'flex-start' }}
    >
      <span style={{ fontFamily: body, fontSize: '10.5px', fontWeight: 600, letterSpacing: '0.34em', textTransform: 'uppercase', color: C.violet, paddingLeft: align === 'center' ? '0.34em' : 0 }}>{eyebrow}</span>
      <h2 style={{ margin: '18px 0 0', fontFamily: display, color: '#fff' }}>
        <span style={{ display: 'block', fontWeight: 300, fontSize: 'clamp(2.4rem, 5.4vw, 4.2rem)', lineHeight: 1.04, letterSpacing: '-0.035em' }}>{light}</span>
        <span style={{ display: 'block', fontWeight: 800, fontSize: 'clamp(2.4rem, 5.4vw, 4.2rem)', lineHeight: 1.06, letterSpacing: '-0.045em', background: 'linear-gradient(100deg, #FFFFFF 10%, #B99AEF 60%, #7138B8 100%)', WebkitBackgroundClip: 'text', backgroundClip: 'text', color: 'transparent', paddingBottom: '0.05em' }}>{bold}</span>
      </h2>
      {sub && <p style={{ margin: '20px 0 0', maxWidth: '560px', fontFamily: body, fontSize: '16.5px', lineHeight: 1.65, color: C.muted }}>{sub}</p>}
    </motion.div>
  )
}
