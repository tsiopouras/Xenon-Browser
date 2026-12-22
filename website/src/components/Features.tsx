import { C, body, display } from '../site'
import Reveal from './Reveal'

const FEATURES = [
  ['Shields', 'Ads and trackers, blocked with uBlock lists.'],
  ['Extensions', 'Add Chrome’s, or write your own.'],
  ['Tor windows', 'Onion sites, one shortcut away.'],
  ['Your layout', 'Tabs on top, left, right, or as icons.'],
  ['Split view', 'Two tabs side by side.'],
  ['Password vault', 'Encrypted, and only on your PC.'],
  ['Anti-fingerprinting', 'Makes your device harder to track.'],
  ['No account', 'No telemetry, no sign-up, ever.'],
]

export default function Features() {
  return (
    <section style={{ padding: '160px 24px 0' }}>
      <Reveal>
        <h2 style={{ textAlign: 'center', fontFamily: display, fontWeight: 300, fontSize: 'clamp(1.8rem, 3.6vw, 2.6rem)', letterSpacing: '-0.04em', color: '#fff' }}>
          Everything you need. <span style={{ fontWeight: 700 }}>Nothing else.</span>
        </h2>
      </Reveal>
      <div style={{ maxWidth: '880px', margin: '64px auto 0', display: 'grid', columnGap: '64px' }} className="md:grid-cols-2">
        {FEATURES.map(([t, d], i) => (
          <Reveal key={t} delay={(i % 2) * 0.06}>
            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'baseline', gap: '20px', padding: '20px 0', borderBottom: `1px solid ${C.line}` }}>
              <span style={{ fontFamily: display, fontWeight: 600, fontSize: '15px', color: '#fff', whiteSpace: 'nowrap' }}>{t}</span>
              <span style={{ fontFamily: body, fontSize: '13.5px', color: C.muted, textAlign: 'right' }}>{d}</span>
            </div>
          </Reveal>
        ))}
      </div>
    </section>
  )
}
