import { useEffect, useState } from 'react'
import { C, body } from '../site'

// Right-edge progress rail: one tick per section, the current one glows like a lit tube.
const SECTIONS = [['top', 'Intro'], ['speed', 'Speed'], ['layout', 'Layout'], ['features', 'Features'], ['quiet', 'Privacy'], ['versus', 'Versus'], ['download', 'Download']]

export default function Rail() {
  const [active, setActive] = useState('top')
  useEffect(() => {
    const io = new IntersectionObserver((entries) => entries.forEach((e) => e.isIntersecting && setActive(e.target.id)), { rootMargin: '-45% 0px -50% 0px' })
    SECTIONS.forEach(([id]) => { const el = document.getElementById(id); if (el) io.observe(el) })
    return () => io.disconnect()
  }, [])
  return (
    <nav aria-label="Sections" className="hidden lg:flex" style={{ position: 'fixed', right: '22px', top: '50%', transform: 'translateY(-50%)', zIndex: 40, flexDirection: 'column', gap: '14px', alignItems: 'flex-end' }}>
      {SECTIONS.map(([id, label]) => {
        const on = id === active
        return (
          <a key={id} href={`#${id}`} aria-label={label} aria-current={on ? 'true' : undefined} className="railtick" style={{ display: 'flex', alignItems: 'center', gap: '10px', textDecoration: 'none' }}>
            <span className="raillabel" style={{ fontFamily: body, fontSize: '11px', letterSpacing: '0.12em', textTransform: 'uppercase', color: on ? C.violet : 'rgba(222,214,240,0.5)' }}>{label}</span>
            <span style={{ display: 'block', height: '2px', borderRadius: '2px', width: on ? '30px' : '14px', background: on ? 'linear-gradient(90deg, #7138B8, #E2D4FF)' : 'rgba(222,214,240,0.25)', boxShadow: on ? '0 0 10px #B99AEF' : 'none', transition: 'all .35s ease' }} />
          </a>
        )
      })}
    </nav>
  )
}
