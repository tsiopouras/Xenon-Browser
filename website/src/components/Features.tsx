import { C, body, display } from '../site'
import Reveal from './Reveal'

const FEATURES = [
  ['Shields', 'Ads, trackers and cookie pop-ups, gone.'],
  ['Maximum privacy', 'One switch. Sites never know you were there before.'],
  ['Encrypted lookups', 'Your provider can’t read which sites you look up.'],
  ['Page restoration', 'Your place and your text come back.'],
  ['PC and phone', 'Same bookmarks and tabs. No account, no server.'],
  ['Listen', 'Any article, read aloud by your PC.'],
  ['Highlights', 'Mark it once. It stays marked.'],
  ['Focus mode', 'Distracting sites wait their turn.'],
  ['Private translation', 'Whole pages, translated on your PC.'],
  ['Workspaces', 'A set of tabs for each part of your day.'],
  ['Screenshots', 'The whole page, not just the screen.'],
  ['Read offline', 'Keep a page. No internet needed.'],
  ['Sign-in codes', 'Two-step codes, filled in for you.'],
  ['Leak check', 'Know when a password of yours got out.'],
  ['Email aliases', 'A different address for every site.'],
  ['Music', 'Free songs in the side panel.'],
  ['Themes', 'Your colours, your picture.'],
  ['Tor', 'Onion sites, on your PC and your phone.'],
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
