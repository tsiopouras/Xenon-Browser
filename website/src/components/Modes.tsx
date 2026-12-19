import { motion } from 'framer-motion'
import Frame from './Frame'
import { C, body, display } from '../site'

const MODES = [
  { img: '/shots/start-side.webp', eyebrow: 'Your layout', title: 'Tabs where you want them.', text: 'Xenon asks on first launch: a classic strip on top, or a vertical sidebar that fits dozens of tabs with readable titles. Switch in Settings whenever you like.', alt: 'Xenon with vertical tabs on the side' },
  { img: '/shots/private.webp', eyebrow: 'Private & Tor', title: 'Leave nothing behind.', text: 'Private windows keep everything in memory and forget it on close. Tor windows go further and route every request through the Tor network, started only when you ask.', alt: 'A Xenon private window' },
  { img: '/shots/passwords.webp', eyebrow: 'Passwords', title: 'A vault, not a list.', text: 'Your logins are encrypted with a master password only you know, locked automatically, and never sent anywhere. Import from a CSV, back up to an encrypted file.', alt: 'The Xenon password vault' },
  { img: '/shots/settings.webp', eyebrow: 'Settings', title: 'Settings you can read.', text: 'One calm page with plain words instead of hundreds of flags: theme, accent colour, dark pages, Shields, search engine, shortcuts, privacy, all in one place.', alt: 'Xenon settings' },
]

export default function Modes() {
  return (
    <section id="modes" style={{ position: 'relative', padding: '60px 24px 120px' }}>
      <div style={{ maxWidth: '1160px', margin: '0 auto', display: 'flex', flexDirection: 'column', gap: '120px' }}>
        {MODES.map((m, i) => (
          <div key={m.title} className={`flex flex-col items-center gap-12 ${i % 2 ? 'lg:flex-row-reverse' : 'lg:flex-row'}`}>
            <motion.div
              className="w-full lg:w-[58%]"
              initial={{ opacity: 0, x: i % 2 ? 60 : -60, rotate: i % 2 ? 1.5 : -1.5 }} whileInView={{ opacity: 1, x: 0, rotate: 0 }} viewport={{ once: true, margin: '-100px' }} transition={{ duration: 0.9, ease: [0.22, 1, 0.36, 1] }}
            >
              <Frame src={m.img} alt={m.alt} />
            </motion.div>
            <motion.div
              className="w-full lg:w-[42%]"
              initial={{ opacity: 0, y: 30 }} whileInView={{ opacity: 1, y: 0 }} viewport={{ once: true, margin: '-100px' }} transition={{ duration: 0.8, delay: 0.15 }}
            >
              <span style={{ fontFamily: body, fontSize: '10.5px', fontWeight: 600, letterSpacing: '0.34em', textTransform: 'uppercase', color: C.violet }}>{m.eyebrow}</span>
              <h3 style={{ margin: '16px 0 0', fontFamily: display, fontWeight: 800, fontSize: 'clamp(2rem, 3.6vw, 2.8rem)', lineHeight: 1.08, letterSpacing: '-0.04em', color: '#fff' }}>{m.title}</h3>
              <p style={{ margin: '18px 0 0', fontFamily: body, fontSize: '16px', lineHeight: 1.7, color: C.muted, maxWidth: '440px' }}>{m.text}</p>
            </motion.div>
          </div>
        ))}
      </div>
    </section>
  )
}
