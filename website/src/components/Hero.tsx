import { motion, useMotionValue, useSpring, useTransform } from 'framer-motion'
import { C, DOWNLOAD_URL, GITHUB_URL, INSTALLER_SIZE, MEASURED, VERSION, body, display } from '../site'

function Chip({ children, style, delay }: { children: React.ReactNode; style: React.CSSProperties; delay: number }) {
  return (
    <motion.div
      initial={{ opacity: 0, scale: 0.9 }} animate={{ opacity: 1, scale: 1, y: [0, -6, 0] }}
      transition={{ opacity: { delay, duration: 0.6 }, scale: { delay, duration: 0.6 }, y: { delay: delay + 0.6, duration: 5, repeat: Infinity, ease: 'easeInOut' } }}
      className="hidden md:flex"
      style={{ position: 'absolute', alignItems: 'center', gap: '8px', padding: '9px 13px', borderRadius: '12px', background: 'rgba(23,16,32,0.78)', border: '1px solid rgba(185,154,239,0.25)', backdropFilter: 'blur(14px)', WebkitBackdropFilter: 'blur(14px)', fontFamily: body, fontSize: '12.5px', color: '#fff', boxShadow: '0 14px 40px -14px rgba(0,0,0,0.8)', whiteSpace: 'nowrap', ...style }}
    >
      {children}
    </motion.div>
  )
}

const dot = (c: string) => <span style={{ width: '7px', height: '7px', borderRadius: '50%', background: c, boxShadow: `0 0 10px ${c}` }} />

export default function Hero() {
  // The browser window leans gently toward the pointer.
  const mx = useMotionValue(0), my = useMotionValue(0)
  const rx = useSpring(useTransform(my, [-0.5, 0.5], [7, -3]), { stiffness: 120, damping: 18 })
  const ry = useSpring(useTransform(mx, [-0.5, 0.5], [-14, -4]), { stiffness: 120, damping: 18 })
  return (
    <section id="top" onMouseMove={(e) => { const r = e.currentTarget.getBoundingClientRect(); mx.set((e.clientX - r.left) / r.width - 0.5); my.set((e.clientY - r.top) / r.height - 0.5) }}
      style={{ position: 'relative', minHeight: '100vh', overflow: 'hidden', display: 'flex', alignItems: 'center', padding: '110px 24px 80px' }}>
      {/* Plasma glow and the lit gas tube */}
      <motion.div aria-hidden animate={{ opacity: [0.5, 0.85, 0.5] }} transition={{ duration: 9, repeat: Infinity }} style={{ position: 'absolute', right: '-8%', top: '8%', width: '62vw', height: '62vw', borderRadius: '50%', background: 'radial-gradient(circle, rgba(113,56,184,0.38) 0%, rgba(113,56,184,0.08) 45%, transparent 68%)', filter: 'blur(20px)' }} />
      <div aria-hidden style={{ position: 'absolute', left: '-10%', bottom: '-30%', width: '50vw', height: '50vw', borderRadius: '50%', background: 'radial-gradient(circle, rgba(185,154,239,0.12), transparent 65%)' }} />
      <div aria-hidden className="tube hidden lg:block" style={{ position: 'absolute', left: 0, right: 0, bottom: '9%', height: '2px' }} />
      <div aria-hidden style={{ position: 'absolute', inset: 0, backgroundImage: 'radial-gradient(rgba(185,154,239,0.10) 1px, transparent 1px)', backgroundSize: '28px 28px', maskImage: 'radial-gradient(ellipse at 70% 40%, #000 10%, transparent 65%)', WebkitMaskImage: 'radial-gradient(ellipse at 70% 40%, #000 10%, transparent 65%)' }} />

      <div style={{ position: 'relative', zIndex: 2, maxWidth: '1240px', width: '100%', margin: '0 auto', display: 'grid', gap: '56px', alignItems: 'center' }} className="lg:grid-cols-[1fr_1.15fr]">
        <div>
          <motion.div initial={{ opacity: 0, y: 10 }} animate={{ opacity: 1, y: 0 }} transition={{ duration: 0.6, delay: 0.1 }}
            style={{ display: 'inline-flex', alignItems: 'center', gap: '9px', padding: '6px 12px 6px 8px', borderRadius: '999px', border: '1px solid rgba(185,154,239,0.25)', background: 'rgba(113,56,184,0.12)', fontFamily: body, fontSize: '12px', color: 'rgba(236,230,248,0.85)' }}>
            {dot('#B99AEF')} v{VERSION} · built in Rust · for Windows
          </motion.div>
          <motion.h1 initial={{ opacity: 0, y: 22 }} animate={{ opacity: 1, y: 0 }} transition={{ duration: 0.8, delay: 0.2 }}
            style={{ margin: '26px 0 0', fontFamily: display, color: '#fff', fontSize: 'clamp(3rem, 6.6vw, 5.6rem)', lineHeight: 0.98, letterSpacing: '-0.05em' }}>
            <span style={{ display: 'block', fontWeight: 300 }}>The web,</span>
            <span style={{ display: 'block', fontWeight: 800, background: 'linear-gradient(100deg, #FFFFFF 0%, #E2D4FF 35%, #B99AEF 62%, #7138B8 100%)', WebkitBackgroundClip: 'text', backgroundClip: 'text', color: 'transparent', paddingBottom: '0.08em' }}>without the weight.</span>
          </motion.h1>
          <motion.p initial={{ opacity: 0, y: 16 }} animate={{ opacity: 1, y: 0 }} transition={{ duration: 0.8, delay: 0.35 }}
            style={{ margin: '22px 0 0', maxWidth: '470px', fontFamily: body, fontSize: '17px', lineHeight: 1.65, color: C.muted }}>
            Xenon runs the same Chromium engine as Chrome inside a Rust core of its own: its own interface, a built-in ad blocker, Tor windows and a password vault, at about half the memory.
          </motion.p>
          <motion.div initial={{ opacity: 0, y: 16 }} animate={{ opacity: 1, y: 0 }} transition={{ duration: 0.8, delay: 0.5 }} style={{ display: 'flex', flexWrap: 'wrap', gap: '12px', marginTop: '34px' }}>
            <motion.a href={DOWNLOAD_URL} whileHover={{ y: -2, boxShadow: '0 20px 50px -14px rgba(113,56,184,1)' }} whileTap={{ scale: 0.98 }}
              style={{ display: 'inline-flex', alignItems: 'center', gap: '10px', padding: '15px 22px', borderRadius: '14px', background: 'linear-gradient(120deg, #7138B8, #9A6BE0)', color: '#fff', textDecoration: 'none', fontFamily: body, fontWeight: 600, fontSize: '15px', boxShadow: '0 14px 40px -14px rgba(113,56,184,0.9)' }}>
              <svg width="16" height="16" viewBox="0 0 24 24" fill="#fff" aria-hidden><path d="M3 5.5l7.4-1v7H3zM11.4 4.4L21 3v8.5h-9.6zM3 12.5h7.4v7L3 18.5zM11.4 12.5H21V21l-9.6-1.4z" /></svg>
              Download for Windows <span style={{ opacity: 0.65, fontWeight: 400 }}>{INSTALLER_SIZE}</span>
            </motion.a>
            <motion.a href={GITHUB_URL} whileHover={{ backgroundColor: 'rgba(185,154,239,0.1)' }}
              style={{ display: 'inline-flex', alignItems: 'center', padding: '15px 20px', borderRadius: '14px', border: `1px solid ${C.line}`, color: 'rgba(236,230,248,0.9)', textDecoration: 'none', fontFamily: body, fontWeight: 500, fontSize: '15px', backgroundColor: 'rgba(185,154,239,0)' }}>
              View the source
            </motion.a>
          </motion.div>
          <motion.dl initial={{ opacity: 0 }} animate={{ opacity: 1 }} transition={{ duration: 0.8, delay: 0.7 }} style={{ display: 'flex', flexWrap: 'wrap', gap: '18px 30px', marginTop: '44px', fontFamily: body }}>
            {[[`${MEASURED.idle.xenon} MB`, 'one tab, idle'], ['0', 'idle calls to Google'], ['2 µs', 'per Shields check']].map(([v, l]) => (
              <div key={l}><dt style={{ fontFamily: display, fontWeight: 700, fontSize: '22px', color: '#fff', letterSpacing: '-0.02em', whiteSpace: 'nowrap' }}>{v}</dt><dd style={{ margin: '4px 0 0', fontSize: '12px', color: C.faint }}>{l}</dd></div>
            ))}
          </motion.dl>
        </div>

        <div style={{ position: 'relative', perspective: '1600px' }}>
          <motion.div initial={{ opacity: 0, y: 40, rotateY: -20 }} animate={{ opacity: 1, y: 0 }} transition={{ duration: 1.1, delay: 0.3, ease: [0.22, 1, 0.36, 1] }}
            style={{ rotateX: rx, rotateY: ry, transformStyle: 'preserve-3d', borderRadius: '16px', padding: '1px', background: 'linear-gradient(150deg, rgba(226,212,255,0.55), rgba(113,56,184,0.25) 45%, rgba(185,154,239,0.08))', boxShadow: '0 50px 120px -30px rgba(113,56,184,0.7), 0 30px 60px -30px rgba(0,0,0,0.9)' }}>
            <img src="/shots/start-side.webp" alt="Xenon with tabs in the side bar" width={1280} height={820} style={{ display: 'block', width: '100%', height: 'auto', borderRadius: '15px' }} />
          </motion.div>
          <Chip delay={1.0} style={{ left: '-26px', top: '18%' }}>{dot('#7CF0B2')} Shields on</Chip>
          <Chip delay={1.2} style={{ right: '-14px', top: '-18px' }}><b style={{ fontFamily: display }}>{MEASURED.idle.xenon} MB</b><span style={{ color: C.faint }}>vs {MEASURED.idle.chrome} MB in Chrome</span></Chip>
          <Chip delay={1.4} style={{ right: '8%', bottom: '-20px' }}>{dot('#B99AEF')} Tabs on the side, or on top</Chip>
        </div>
      </div>
    </section>
  )
}
