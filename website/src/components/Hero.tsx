import { motion } from 'framer-motion'
import { C, DOWNLOAD_URL, INSTALLER_SIZE, PORTABLE_URL, VERSION, body, display } from '../site'

const up = (delay: number) => ({ initial: { opacity: 0, y: 14 }, animate: { opacity: 1, y: 0 }, transition: { duration: 0.8, delay, ease: [0.22, 1, 0.36, 1] as const } })

export default function Hero() {
  return (
    <section id="top" style={{ position: 'relative', padding: '170px 24px 0', textAlign: 'center' }}>
      <div aria-hidden style={{ position: 'absolute', left: '50%', top: '-10%', transform: 'translateX(-50%)', width: '900px', maxWidth: '120vw', height: '700px', background: 'radial-gradient(ellipse at 50% 40%, rgba(113,56,184,0.22), transparent 62%)', pointerEvents: 'none' }} />
      <div style={{ position: 'relative' }}>
        <motion.p {...up(0.05)} style={{ fontFamily: body, fontSize: '12px', letterSpacing: '0.18em', textTransform: 'uppercase', color: C.faint }}>
          Version {VERSION} · Windows
        </motion.p>
        <motion.h1 {...up(0.15)} style={{ margin: '22px 0 0', fontFamily: display, color: '#fff', fontSize: 'clamp(2.8rem, 7vw, 5.4rem)', lineHeight: 1, letterSpacing: '-0.05em' }}>
          <span style={{ fontWeight: 300 }}>The web,</span><br />
          <span style={{ fontWeight: 700 }}>without the weight.</span>
        </motion.h1>
        <motion.p {...up(0.25)} style={{ margin: '24px auto 0', maxWidth: '440px', fontFamily: body, fontSize: '16px', lineHeight: 1.65, color: C.muted }}>
          A Chromium browser with a Rust core. Half the memory of Chrome, nothing sent home.
        </motion.p>
        <motion.div {...up(0.35)} style={{ marginTop: '36px', display: 'flex', flexDirection: 'column', alignItems: 'center', gap: '14px' }}>
          <a href={DOWNLOAD_URL} className="btn" style={{ padding: '14px 26px', borderRadius: '999px', background: '#fff', color: C.bg, textDecoration: 'none', fontFamily: body, fontWeight: 600, fontSize: '14px' }}>
            Download for Windows
          </a>
          <span style={{ fontFamily: body, fontSize: '12px', color: C.faint }}>
            {INSTALLER_SIZE} · or the <a href={PORTABLE_URL} className="toplink" style={{ color: C.muted }}>portable zip</a>
          </span>
        </motion.div>
        <motion.div initial={{ opacity: 0, y: 30 }} animate={{ opacity: 1, y: 0 }} transition={{ duration: 1.1, delay: 0.45, ease: [0.22, 1, 0.36, 1] }}
          style={{ maxWidth: '1000px', margin: '80px auto 0', borderRadius: '14px', border: `1px solid ${C.line}`, overflow: 'hidden', boxShadow: '0 40px 100px -40px rgba(113,56,184,0.55)' }}>
          <img src="/shots/start-side.webp" alt="Xenon with tabs in the side bar" width={1280} height={820} style={{ display: 'block', width: '100%', height: 'auto' }} />
        </motion.div>
      </div>
    </section>
  )
}
