import { motion, useScroll, useTransform } from 'framer-motion'
import { DOWNLOAD_URL, GITHUB_URL, VERSION, display } from '../site'

const label: React.CSSProperties = {
  fontSize: '10.5px', fontWeight: 500, letterSpacing: '0.16em', textTransform: 'uppercase',
  color: 'rgba(222,214,240,0.6)', fontFamily: "'Inter', sans-serif", textDecoration: 'none',
}

function Social({ path, href, name }: { path: string; href: string; name: string }) {
  return (
    <a href={href} aria-label={name} target="_blank" rel="noreferrer" style={{ display: 'flex' }}>
      <svg width="15" height="15" viewBox="0 0 24 24" fill="rgba(222,214,240,0.72)" xmlns="http://www.w3.org/2000/svg">
        <path d={path} />
      </svg>
    </a>
  )
}

export default function Hero() {
  const { scrollY } = useScroll()
  const contentY = useTransform(scrollY, [0, 700], [0, 140])
  const contentOpacity = useTransform(scrollY, [0, 520], [1, 0])
  const bgScale = useTransform(scrollY, [0, 900], [1.08, 1.22])

  return (
    <section id="top" style={{ position: 'relative', width: '100%', height: '100vh', minHeight: '640px', overflow: 'hidden', background: '#09070F' }}>
      {/* Cinematic layer: a real Xenon screenshot, blurred, drifting slowly under purple light */}
      <motion.div style={{ position: 'absolute', inset: '-6%', scale: bgScale }}>
        <motion.div
          animate={{ x: ['-2%', '2%', '-2%'], y: ['-1.5%', '1%', '-1.5%'] }}
          transition={{ duration: 28, repeat: Infinity, ease: 'easeInOut' }}
          style={{ position: 'absolute', inset: 0, backgroundImage: 'url(/hero-backdrop.webp)', backgroundSize: 'cover', backgroundPosition: 'center', filter: 'blur(14px) saturate(1.2)', opacity: 0.55 }}
        />
      </motion.div>
      <motion.div
        aria-hidden
        animate={{ opacity: [0.55, 0.85, 0.55], scale: [1, 1.08, 1] }}
        transition={{ duration: 12, repeat: Infinity, ease: 'easeInOut' }}
        style={{ position: 'absolute', left: '8%', top: '18%', width: '46vw', height: '46vw', borderRadius: '50%', background: 'radial-gradient(circle, rgba(113,56,184,0.42) 0%, transparent 62%)', filter: 'blur(30px)' }}
      />
      <motion.div
        aria-hidden
        animate={{ opacity: [0.45, 0.75, 0.45], scale: [1.06, 1, 1.06] }}
        transition={{ duration: 15, repeat: Infinity, ease: 'easeInOut' }}
        style={{ position: 'absolute', right: '4%', top: '28%', width: '40vw', height: '40vw', borderRadius: '50%', background: 'radial-gradient(circle, rgba(185,154,239,0.22) 0%, transparent 60%)', filter: 'blur(36px)' }}
      />

      {/* Overlays */}
      <div style={{ position: 'absolute', inset: 0, background: 'rgba(9,7,15,0.36)' }} />
      <div style={{ position: 'absolute', inset: 0, background: 'linear-gradient(to bottom, rgba(9,7,15,0.42) 0%, transparent 24%, transparent 58%, rgba(9,7,15,0.92) 100%)' }} />
      <div style={{ position: 'absolute', inset: 0, background: 'linear-gradient(to right, rgba(9,7,15,0.35) 0%, transparent 20%, transparent 80%, rgba(9,7,15,0.35) 100%)' }} />
      <div style={{ position: 'absolute', top: '-14%', left: '50%', transform: 'translateX(-50%)', width: '1000px', height: '720px', background: 'radial-gradient(ellipse at 50% 30%, rgba(113,56,184,0.16) 0%, transparent 68%)', pointerEvents: 'none' }} />

      {/* Centered lockup */}
      <motion.div style={{ y: contentY, opacity: contentOpacity, position: 'relative', zIndex: 10, height: '100%', display: 'flex', flexDirection: 'column', alignItems: 'center', justifyContent: 'center', textAlign: 'center', padding: '0 24px' }}>
        {/* Brand */}
        <motion.div
          initial={{ opacity: 0, y: 12 }} animate={{ opacity: 1, y: 0 }} transition={{ duration: 0.7, delay: 0.1, ease: 'easeOut' }}
          style={{ display: 'flex', flexDirection: 'column', alignItems: 'center', gap: '10px', marginBottom: '26px' }}
        >
          <div style={{ display: 'flex', alignItems: 'center', gap: '11px' }}>
            <img src="/logo.svg" alt="" width={22} height={22} style={{ borderRadius: '6px', boxShadow: '0 0 22px rgba(113,56,184,0.55)' }} />
            <span style={{ fontSize: '15px', fontWeight: 600, letterSpacing: '0.28em', textTransform: 'uppercase', color: '#fff', fontFamily: display, paddingLeft: '0.28em' }}>Xenon</span>
          </div>
          <span style={{ fontSize: '10px', fontWeight: 500, letterSpacing: '0.34em', textTransform: 'uppercase', color: 'rgba(222,214,240,0.65)', fontFamily: "'Inter', sans-serif", paddingLeft: '0.34em' }}>Built in Rust</span>
        </motion.div>

        {/* Headline */}
        <motion.h1
          initial={{ opacity: 0, y: 24 }} animate={{ opacity: 1, y: 0 }} transition={{ duration: 0.85, delay: 0.24, ease: 'easeOut' }}
          style={{ margin: 0, fontFamily: display, color: '#fff', textShadow: '0 2px 40px rgba(0,0,0,0.35)' }}
        >
          <span style={{ display: 'block', fontWeight: 300, fontSize: 'clamp(3.3rem, 9vw, 7rem)', lineHeight: 1, letterSpacing: '-0.035em' }}>Browsing,</span>
          <span style={{ display: 'block', fontWeight: 800, fontSize: 'clamp(3.3rem, 9vw, 7rem)', lineHeight: 1.02, letterSpacing: '-0.045em', background: 'linear-gradient(100deg, #FFFFFF 8%, #D9C8FA 40%, #B99AEF 64%, #7138B8 96%)', WebkitBackgroundClip: 'text', backgroundClip: 'text', color: 'transparent', paddingBottom: '0.06em' }}>lightened.</span>
        </motion.h1>

        {/* Subtext */}
        <motion.p
          initial={{ opacity: 0, y: 18 }} animate={{ opacity: 1, y: 0 }} transition={{ duration: 0.8, delay: 0.42, ease: 'easeOut' }}
          style={{ margin: '24px 0 0', maxWidth: '540px', fontFamily: "'Inter', sans-serif", fontWeight: 400, fontSize: '17.5px', lineHeight: 1.6, color: 'rgba(236,230,248,0.86)', textShadow: '0 1px 20px rgba(0,0,0,0.45)' }}
        >
          Everything you need in a browser. Nothing you don't. Real Chromium inside, a Rust core around it, and about half the memory of Chrome.
        </motion.p>

        {/* Oval button — true ellipse via border-radius: 50% */}
        <motion.a
          href={DOWNLOAD_URL}
          initial={{ opacity: 0, y: 18 }} animate={{ opacity: 1, y: 0 }} transition={{ duration: 0.8, delay: 0.58, ease: 'easeOut' }}
          whileHover={{ backgroundColor: 'rgba(113,56,184,0.28)', borderColor: 'rgba(185,154,239,0.95)' }}
          whileTap={{ scale: 0.97 }}
          style={{ marginTop: '38px', padding: '20px 58px', borderRadius: '50%', border: '1px solid rgba(185,154,239,0.62)', color: '#fff', textDecoration: 'none', fontSize: '12px', fontWeight: 600, letterSpacing: '0.22em', textTransform: 'uppercase', fontFamily: "'Inter', sans-serif", backgroundColor: 'rgba(113,56,184,0)', boxShadow: '0 0 40px rgba(113,56,184,0.18)' }}
        >
          Download Xenon
        </motion.a>
        <motion.span
          initial={{ opacity: 0 }} animate={{ opacity: 1 }} transition={{ duration: 0.8, delay: 0.75 }}
          style={{ marginTop: '18px', fontSize: '10px', letterSpacing: '0.22em', textTransform: 'uppercase', color: 'rgba(222,214,240,0.45)', fontFamily: "'Inter', sans-serif" }}
        >
          v{VERSION} · Free · Windows 10 &amp; 11 · 64-bit
        </motion.span>
      </motion.div>

      {/* Footer bar */}
      <motion.div
        initial={{ opacity: 0 }} animate={{ opacity: 1 }} transition={{ duration: 0.8, delay: 0.8, ease: 'easeOut' }}
        style={{ position: 'absolute', bottom: 0, left: 0, right: 0, zIndex: 10, display: 'flex', alignItems: 'center', justifyContent: 'space-between', padding: '0 clamp(18px, 4vw, 40px) 26px', gap: '16px' }}
      >
        {/* Left */}
        <div style={{ display: 'flex', alignItems: 'center', gap: '20px' }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: '14px' }}>
            <Social name="GitHub" href={GITHUB_URL} path="M12 2.5a9.5 9.5 0 00-3 18.5c.47.09.65-.2.65-.46v-1.6c-2.64.57-3.2-1.27-3.2-1.27-.43-1.1-1.06-1.4-1.06-1.4-.86-.59.07-.58.07-.58.95.07 1.45.98 1.45.98.85 1.45 2.22 1.03 2.77.79.08-.62.33-1.03.6-1.27-2.11-.24-4.33-1.06-4.33-4.7 0-1.04.37-1.89.98-2.55-.1-.24-.42-1.21.09-2.52 0 0 .8-.26 2.61.97a9 9 0 014.76 0c1.81-1.23 2.61-.97 2.61-.97.51 1.31.19 2.28.09 2.52.61.66.98 1.51.98 2.55 0 3.65-2.23 4.46-4.35 4.69.34.3.65.88.65 1.78v2.64c0 .26.18.56.66.46A9.5 9.5 0 0012 2.5z" />
          </div>
          <a href="#privacy" style={label}>Privacy Policy</a>
        </div>

        {/* Center */}
        <div className="hidden sm:flex" style={{ position: 'absolute', left: '50%', transform: 'translateX(-50%)', ...label, gap: '5px' }}>
          <span style={{ color: 'rgba(255,255,255,0.9)', fontWeight: 600 }}>Scroll</span>
          <span>To Explore</span>
        </div>

        {/* Right */}
        <div style={{ display: 'flex', alignItems: 'center', gap: '18px' }}>
          <a href="#terms" style={label}>Terms of Service</a>
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg" style={{ opacity: 0.7 }}>
            <path d="M5 15V9M10 19V5M15 16V8M20 13v-2" stroke="#B99AEF" strokeWidth="1.6" strokeLinecap="round" />
          </svg>
        </div>
      </motion.div>
    </section>
  )
}
