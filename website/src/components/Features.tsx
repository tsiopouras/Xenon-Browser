import { C, body, display } from '../site'
import Reveal from './Reveal'

const FEATURES = [
  ['Shields', 'Ads, trackers and cookie pop-ups, gone.'],
  ['Private translation', 'Whole pages, translated on your PC.'],
  ['Workspaces', 'A set of tabs for each part of your day.'],
  ['Two accounts', 'Signed in twice, side by side.'],
  ['Side panel', 'Your chat or music, always at hand.'],
  ['Restyle any site', 'New colours, new font, less clutter.'],
  ['Extensions', 'Add Chrome’s, or write your own.'],
  ['Tor windows', 'Onion sites, one shortcut away.'],
  ['Password vault', 'Encrypted, and only on your PC.'],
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
        {FEATURES.map(([t, d]) => (
          <Reveal key={t}>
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
