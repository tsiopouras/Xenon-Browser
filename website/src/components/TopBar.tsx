import { useState } from 'react'
import { motion, useMotionValueEvent, useScroll } from 'framer-motion'
import { C, DOWNLOAD_URL, body, display } from '../site'

const LINKS = [['Speed', 'speed'], ['Layout', 'layout'], ['Features', 'features'], ['Privacy', 'quiet'], ['Download', 'download']]

export default function TopBar() {
  const { scrollY } = useScroll()
  const [solid, setSolid] = useState(false)
  useMotionValueEvent(scrollY, 'change', (y) => setSolid(y > 30))
  return (
    <motion.header
      initial={{ y: -20, opacity: 0 }} animate={{ y: 0, opacity: 1 }} transition={{ duration: 0.6 }}
      style={{ position: 'fixed', top: 0, left: 0, right: 0, zIndex: 50, transition: 'background .3s, border-color .3s, backdrop-filter .3s', background: solid ? 'rgba(9,7,15,0.72)' : 'transparent', backdropFilter: solid ? 'blur(18px) saturate(1.3)' : 'none', WebkitBackdropFilter: solid ? 'blur(18px) saturate(1.3)' : 'none', borderBottom: `1px solid ${solid ? C.line : 'transparent'}` }}
    >
      <div style={{ maxWidth: '1240px', margin: '0 auto', height: '64px', padding: '0 24px', display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
        <a href="#top" style={{ display: 'flex', alignItems: 'center', gap: '10px', textDecoration: 'none' }}>
          <img src="/logo.svg" alt="" width={26} height={26} style={{ borderRadius: '7px' }} />
          <span style={{ fontFamily: display, fontWeight: 600, fontSize: '15px', letterSpacing: '0.2em', color: '#fff' }}>XENON</span>
        </a>
        <nav className="hidden md:flex" style={{ gap: '30px' }}>
          {LINKS.map(([label, id]) => (
            <a key={id} href={`#${id}`} className="toplink" style={{ fontFamily: body, fontSize: '13.5px', color: 'rgba(236,230,248,0.7)', textDecoration: 'none' }}>{label}</a>
          ))}
        </nav>
        <motion.a href={DOWNLOAD_URL} whileHover={{ scale: 1.04 }} whileTap={{ scale: 0.97 }}
          style={{ fontFamily: body, fontSize: '13px', fontWeight: 600, color: '#fff', textDecoration: 'none', padding: '9px 16px', borderRadius: '10px', background: 'linear-gradient(120deg, #7138B8, #9A6BE0)', boxShadow: '0 6px 24px -8px rgba(113,56,184,0.9)' }}>
          Download
        </motion.a>
      </div>
    </motion.header>
  )
}
