import { C, GITHUB_URL, body, display } from '../site'

const h: React.CSSProperties = { fontFamily: display, fontWeight: 700, fontSize: '18px', color: '#fff', margin: 0 }
const p: React.CSSProperties = { fontFamily: body, fontSize: '14px', lineHeight: 1.75, color: C.muted, margin: '12px 0 0' }

export default function Legal() {
  return (
    <footer style={{ borderTop: `1px solid ${C.line}`, padding: '80px 24px 50px', background: 'linear-gradient(to bottom, transparent, rgba(23,16,32,0.5))' }}>
      <div style={{ maxWidth: '1120px', margin: '0 auto', display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(300px, 1fr))', gap: '50px' }}>
        <div id="privacy" style={{ scrollMarginTop: '100px' }}>
          <h3 style={h}>Privacy Policy</h3>
          <p style={p}>Xenon collects nothing. There is no telemetry, no crash reporting, no account and no analytics, in the browser or on this website. Your history, bookmarks, passwords and settings stay on your PC. Xenon only connects to the sites you visit, the search engine you choose, and, if you turn them on, Shields list updates, Tor and your own VPN.</p>
        </div>
        <div id="terms" style={{ scrollMarginTop: '100px' }}>
          <h3 style={h}>Terms of Service</h3>
          <p style={p}>Xenon is free, open software under the MIT licence, provided as is, without warranty. Chromium and the other bundled components keep their own licences, included with every download. Tor windows give network anonymity, not Tor Browser’s full protection: for high-risk situations, use Tor Browser.</p>
        </div>
      </div>
      <div style={{ maxWidth: '1120px', margin: '60px auto 0', display: 'flex', flexWrap: 'wrap', gap: '16px', alignItems: 'center', justifyContent: 'space-between', fontFamily: body, fontSize: '12px', color: C.faint }}>
        <span style={{ display: 'flex', alignItems: 'center', gap: '10px' }}>
          <img src="/logo.svg" alt="" width={18} height={18} style={{ borderRadius: '5px' }} />
          <span style={{ fontFamily: display, fontWeight: 600, letterSpacing: '0.28em', color: 'rgba(255,255,255,0.8)' }}>XENON</span>
        </span>
        <span>Made by Tramis, Gvnx and Claude · <a href={GITHUB_URL} style={{ color: C.violet, textDecoration: 'none' }}>Source on GitHub</a></span>
      </div>
    </footer>
  )
}
