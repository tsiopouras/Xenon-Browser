import { C, MEASURED, body, display } from '../site'
import Reveal from './Reveal'

const STATS = [
  [`${MEASURED.idle.xenon} MB`, `one tab, idle. Chrome: about ${MEASURED.idle.chrome} MB`],
  [`${MEASURED.processes.xenon}`, `processes. Chrome: ${MEASURED.processes.chrome}`],
  ['0', 'telemetry, crash reports or sign-ups'],
]

export default function Numbers() {
  return (
    <section style={{ padding: '140px 24px 0' }}>
      <Reveal>
        <div style={{ maxWidth: '880px', margin: '0 auto', display: 'grid', gap: '40px', textAlign: 'center' }} className="md:grid-cols-3">
          {STATS.map(([v, l]) => (
            <div key={l}>
              <div style={{ fontFamily: display, fontWeight: 600, fontSize: '40px', letterSpacing: '-0.04em', color: '#fff' }}>{v}</div>
              <div style={{ marginTop: '8px', fontFamily: body, fontSize: '13px', color: C.faint }}>{l}</div>
            </div>
          ))}
        </div>
        <p style={{ marginTop: '36px', textAlign: 'center', fontFamily: body, fontSize: '11.5px', color: C.faint }}>
          Measured on Linux against Chrome with the same Chromium version, on the same machine.
        </p>
      </Reveal>
    </section>
  )
}
