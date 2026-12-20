import { useEffect, useState } from 'react'
import { AnimatePresence, motion } from 'framer-motion'
import Title from './Title'
import { C, body } from '../site'

const MODES = [
  { id: 'top', label: 'Tabs on top', img: '/shots/start-top.webp', alt: 'Xenon with tabs on top' },
  { id: 'side', label: 'Tabs on the side', img: '/shots/bookmarks-side.webp', alt: 'Xenon with tabs in a side bar' },
]

export default function Layout() {
  const [i, setI] = useState(0)
  const [auto, setAuto] = useState(true)
  useEffect(() => {
    if (!auto) return
    const t = setInterval(() => setI((x) => (x + 1) % MODES.length), 3800)
    return () => clearInterval(t)
  }, [auto])
  return (
    <section id="layout" style={{ position: 'relative', padding: '110px 24px' }}>
      <div style={{ maxWidth: '1100px', margin: '0 auto', display: 'flex', flexDirection: 'column', alignItems: 'center' }}>
        <Title center tag="Your layout" light="Top or side." bold="You pick, on day one." sub="Xenon asks on first launch. A compact strip on top, or a side bar that fits dozens of tabs with readable titles. Switch any time." />
        <div role="tablist" aria-label="Tab layout" style={{ position: 'relative', display: 'flex', marginTop: '34px', padding: '4px', borderRadius: '14px', background: 'rgba(23,16,32,0.8)', border: `1px solid ${C.line}` }}>
          {MODES.map((m, k) => (
            <button key={m.id} role="tab" aria-selected={i === k} onClick={() => { setAuto(false); setI(k) }}
              style={{ position: 'relative', zIndex: 1, border: 0, background: 'none', cursor: 'pointer', padding: '10px 20px', fontFamily: body, fontSize: '13.5px', fontWeight: 600, color: i === k ? '#fff' : C.faint, transition: 'color .2s' }}>
              {i === k && <motion.span layoutId="layout-pill" transition={{ type: 'spring', stiffness: 400, damping: 34 }} style={{ position: 'absolute', inset: 0, zIndex: -1, borderRadius: '10px', background: 'linear-gradient(120deg, #7138B8, #9A6BE0)', boxShadow: '0 6px 20px -6px rgba(113,56,184,0.9)' }} />}
              {m.label}
            </button>
          ))}
        </div>
        <div style={{ position: 'relative', width: '100%', marginTop: '40px', aspectRatio: '1280 / 820', borderRadius: '18px', padding: '1px', background: 'linear-gradient(160deg, rgba(185,154,239,0.45), rgba(113,56,184,0.1) 50%, rgba(185,154,239,0.05))', boxShadow: '0 50px 120px -40px rgba(113,56,184,0.55)' }}>
          <div style={{ position: 'relative', width: '100%', height: '100%', borderRadius: '17px', overflow: 'hidden', background: C.surface }}>
            <AnimatePresence initial={false}>
              <motion.img key={MODES[i].id} src={MODES[i].img} alt={MODES[i].alt} width={1280} height={820} loading="lazy"
                initial={{ opacity: 0, scale: 1.03, filter: 'blur(6px)' }} animate={{ opacity: 1, scale: 1, filter: 'blur(0px)' }} exit={{ opacity: 0 }} transition={{ duration: 0.7 }}
                style={{ position: 'absolute', inset: 0, width: '100%', height: '100%', objectFit: 'cover' }} />
            </AnimatePresence>
          </div>
        </div>
      </div>
    </section>
  )
}
