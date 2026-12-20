import { C, GITHUB_URL, body, display } from '../site'

const h: React.CSSProperties = { margin: 0, fontFamily: display, fontWeight: 600, fontSize: '15px', color: '#fff' }
const p: React.CSSProperties = { margin: '10px 0 0', fontFamily: body, fontSize: '13px', lineHeight: 1.75, color: C.muted }

export default function Footer() {
  return (
    <footer style={{ borderTop: `1px solid ${C.line}`, padding: '64px 24px 40px' }}>
      <div style={{ maxWidth: '1180px', margin: '0 auto', display: 'grid', gap: '40px' }} className="md:grid-cols-[1fr_1.4fr_1.4fr]">
        <div>
          <div style={{ display: 'flex', alignItems: 'center', gap: '10px' }}>
            <img src="/logo.svg" alt="" width={24} height={24} style={{ borderRadius: '7px' }} />
            <span style={{ fontFamily: display, fontWeight: 600, letterSpacing: '0.2em', color: '#fff' }}>XENON</span>
          </div>
          <p style={p}>The web, without the weight.<br />Made by Tramis, Gvnx and Claude.</p>
          <a href={GITHUB_URL} style={{ display: 'inline-block', marginTop: '10px', fontFamily: body, fontSize: '13px', color: C.violet, textDecoration: 'none' }}>Source on GitHub →</a>
        </div>
        <div id="privacy" style={{ scrollMarginTop: '90px' }}>
          <h3 style={h}>Privacy Policy</h3>
          <p style={p}>Xenon collects nothing: no telemetry, no crash reports, no account. History, bookmarks, passwords and settings stay on your PC. This website has no analytics and no cookies; its fonts are loaded from Google Fonts.</p>
        </div>
        <div id="terms" style={{ scrollMarginTop: '90px' }}>
          <h3 style={h}>Terms of Service</h3>
          <p style={p}>Xenon is free software under the MIT licence, provided as is, without warranty. Chromium and the other bundled parts keep their own licences, included in every download. Tor windows give network anonymity, not Tor Browser's full protection.</p>
        </div>
      </div>
    </footer>
  )
}
