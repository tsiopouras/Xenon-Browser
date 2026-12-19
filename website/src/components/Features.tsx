import { motion } from 'framer-motion'
import Heading from './Heading'
import { C, body, display } from '../site'

// Simple 24px line icons, stroke = currentColor.
const I = {
  shield: 'M12 3l7 3v5c0 4.5-3 8.3-7 10-4-1.7-7-5.5-7-10V6l7-3z M9 12l2 2 4-4',
  onion: 'M12 21c-4 0-6.5-2.7-6.5-6.2C5.5 10.5 9 8.4 12 5c3 3.4 6.5 5.5 6.5 9.8 0 3.5-2.5 6.2-6.5 6.2z M12 21c-2 0-3.2-2.7-3.2-6.2 0-3 1.4-5 3.2-7 1.8 2 3.2 4 3.2 7 0 3.5-1.2 6.2-3.2 6.2z M12 5V3',
  lock: 'M6.5 10.5h11a1.5 1.5 0 011.5 1.5v7a1.5 1.5 0 01-1.5 1.5h-11A1.5 1.5 0 015 19v-7a1.5 1.5 0 011.5-1.5z M8.5 10.5V8a3.5 3.5 0 017 0v2.5 M12 14.5v2',
  moon: 'M19.5 14.5A7.5 7.5 0 019.5 4.5a7.5 7.5 0 1010 10z',
  layout: 'M4.5 5h15a1 1 0 011 1v12a1 1 0 01-1 1h-15a1 1 0 01-1-1V6a1 1 0 011-1z M9 5v14 M5.5 8.5h2 M5.5 11h2 M5.5 13.5h2',
  link: 'M10 14a4 4 0 005.7 0l3-3a4 4 0 00-5.7-5.7l-1 1 M14 10a4 4 0 00-5.7 0l-3 3a4 4 0 005.7 5.7l1-1 M4 4l16 16',
  eye: 'M3 12s3.5-6 9-6 9 6 9 6-3.5 6-9 6-9-6-9-6z M12 14.5a2.5 2.5 0 100-5 2.5 2.5 0 000 5z M4 20L20 4',
  globe: 'M12 21a9 9 0 100-18 9 9 0 000 18z M3 12h18 M12 3c2.5 2.6 3.7 5.6 3.7 9s-1.2 6.4-3.7 9c-2.5-2.6-3.7-5.6-3.7-9S9.5 5.6 12 3z',
  leaf: 'M5 19c0-8 5-13 14-14-1 9-6 14-14 14z M5 19l7-7',
  zero: 'M12 20c3.3 0 5-3.6 5-8s-1.7-8-5-8-5 3.6-5 8 1.7 8 5 8z M8.5 16.5l7-9',
  download: 'M12 4v11 M7.5 10.5L12 15l4.5-4.5 M5 19.5h14',
  keys: 'M4 7h16 M4 12h16 M4 17h10',
}

export const FEATURES = [
  { icon: I.shield, title: 'Shields', text: "Brave's Rust ad & tracker engine with EasyList, EasyPrivacy, malware and phishing lists built in. Per-site toggle, real counters." },
  { icon: I.onion, title: 'Tor windows', text: 'One click opens a window routed through Arti, the Tor Project’s own Rust client. If Tor drops, pages fail. They never leak direct.' },
  { icon: I.lock, title: 'Password vault', text: 'Argon2id + XChaCha20-Poly1305, behind a master password you choose. Autofill, generator, reuse check, encrypted backups.' },
  { icon: I.moon, title: 'Dark pages', text: 'One switch darkens every site, even ones with no dark mode, and the whole interface follows.' },
  { icon: I.layout, title: 'Tabs top or side', text: 'Pick a classic tab strip or a vertical sidebar on first launch. Change it any time.' },
  { icon: I.link, title: 'Clean links', text: 'utm_, fbclid, gclid and other click-tracking parameters are stripped before the page even loads.' },
  { icon: I.zero, title: 'Zero telemetry', text: 'No usage stats, no crash uploads, no account. Idle Xenon makes no background calls to Google.' },
  { icon: I.eye, title: 'Private windows', text: 'In-memory profile: no history, no cookies, nothing left on disk when the window closes.' },
  { icon: I.globe, title: 'WireGuard VPN', text: 'Import your provider’s WireGuard config and connect from the toolbar. Real tunnel, real state from Windows.' },
  { icon: I.leaf, title: 'Sleeping tabs', text: 'Background tabs unload after inactivity, and restored sessions load lazily, so memory stays low all day.' },
  { icon: I.download, title: 'Downloads your way', text: 'Pause, resume, retry, and optionally pick where every single file is saved.' },
  { icon: I.keys, title: 'Your shortcuts', text: 'Every Chrome shortcut you know, each one remappable or switchable off in Settings.' },
]

export default function Features() {
  return (
    <section id="features" style={{ position: 'relative', padding: '120px 24px' }}>
      <Heading eyebrow="Built in" light="Everything you'd add." bold="Already there." sub="No extensions to hunt for. The privacy tools people install on top of Chrome are part of Xenon, written in Rust, and off the network unless you use them." />
      <div style={{ maxWidth: '1120px', margin: '70px auto 0', display: 'grid', gridTemplateColumns: 'repeat(auto-fill, minmax(255px, 1fr))', gap: '14px' }}>
        {FEATURES.map((f, i) => (
          <motion.div
            key={f.title}
            initial={{ opacity: 0, y: 24 }} whileInView={{ opacity: 1, y: 0 }} viewport={{ once: true, margin: '-40px' }} transition={{ duration: 0.6, delay: (i % 4) * 0.08, ease: 'easeOut' }}
            whileHover={{ y: -4, borderColor: 'rgba(185,154,239,0.38)' }}
            style={{ borderRadius: '18px', padding: '26px 24px 28px', background: 'rgba(23,16,32,0.62)', border: `1px solid ${C.line}` }}
          >
            <div style={{ width: '40px', height: '40px', borderRadius: '12px', display: 'grid', placeItems: 'center', background: 'linear-gradient(150deg, rgba(113,56,184,0.42), rgba(113,56,184,0.12))', border: '1px solid rgba(185,154,239,0.22)', color: C.violet }}>
              <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round"><path d={f.icon} /></svg>
            </div>
            <h3 style={{ margin: '20px 0 0', fontFamily: display, fontWeight: 700, fontSize: '17px', letterSpacing: '-0.01em', color: '#fff' }}>{f.title}</h3>
            <p style={{ margin: '8px 0 0', fontFamily: body, fontSize: '14px', lineHeight: 1.6, color: C.muted }}>{f.text}</p>
          </motion.div>
        ))}
      </div>
    </section>
  )
}
