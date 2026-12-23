import { C, GITHUB_URL, body } from '../site'

const small: React.CSSProperties = { fontFamily: body, fontSize: '12px', lineHeight: 1.7, color: C.faint }

export default function Footer() {
  return (
    <footer style={{ borderTop: `1px solid ${C.line}`, padding: '36px 24px 44px' }}>
      <div style={{ maxWidth: '1080px', margin: '0 auto', display: 'flex', flexWrap: 'wrap', justifyContent: 'space-between', gap: '14px', ...small }}>
        <span>Xenon · made by Gvnx and Claude</span>
        <span style={{ display: 'flex', gap: '22px' }}>
          <a href="#privacy" className="toplink" style={{ color: C.faint, textDecoration: 'none' }}>Privacy</a>
          <a href="#terms" className="toplink" style={{ color: C.faint, textDecoration: 'none' }}>Terms</a>
          <a href={GITHUB_URL} className="toplink" style={{ color: C.faint, textDecoration: 'none' }}>GitHub</a>
        </span>
      </div>
      <div style={{ maxWidth: '1080px', margin: '28px auto 0', display: 'grid', gap: '18px' }} className="md:grid-cols-2">
        <p id="privacy" style={small}><b style={{ color: C.muted, fontWeight: 500 }}>Privacy.</b> Xenon collects nothing: no telemetry, no crash reports, no account. Your data stays on your device. It looks for updates once a day unless you switch that off. This site has no analytics and no cookies; fonts come from Google Fonts.</p>
        <p id="terms" style={small}><b style={{ color: C.muted, fontWeight: 500 }}>Terms.</b> Free software under the MIT licence, provided as is, without warranty. Chromium and other bundled parts keep their own licences. Tor windows give network anonymity, not Tor Browser’s full protection.</p>
      </div>
    </footer>
  )
}
