import { useRef } from 'react'
import { motion, useScroll, useTransform } from 'framer-motion'
import Heading from './Heading'
import Frame from './Frame'

export default function Showcase() {
  const ref = useRef<HTMLDivElement>(null)
  const { scrollYProgress } = useScroll({ target: ref, offset: ['start end', 'end start'] })
  const scale = useTransform(scrollYProgress, [0, 0.45], [0.86, 1])
  const rotateX = useTransform(scrollYProgress, [0, 0.45], [14, 0])
  const y = useTransform(scrollYProgress, [0, 1], [60, -60])

  return (
    <section id="browser" style={{ position: 'relative', padding: '140px 24px 120px', overflow: 'hidden' }}>
      <div aria-hidden style={{ position: 'absolute', left: '50%', top: '38%', transform: 'translate(-50%,-50%)', width: '1100px', height: '700px', background: 'radial-gradient(ellipse, rgba(113,56,184,0.2) 0%, transparent 65%)', pointerEvents: 'none' }} />
      <Heading eyebrow="The browser" light="Not a skin." bold="Its own interface." sub="Xenon draws its own window, tabs and menus. No Chrome toolbar, no Google account prompts, no clutter: one slim bar, your tabs, and the page." />
      <div ref={ref} style={{ maxWidth: '1120px', margin: '70px auto 0', perspective: '1400px' }}>
        <motion.div style={{ scale, rotateX, y, transformOrigin: 'center top' }}>
          <Frame src="/shots/start-top.webp" alt="Xenon with tabs on top and the start page open" />
        </motion.div>
      </div>
    </section>
  )
}
