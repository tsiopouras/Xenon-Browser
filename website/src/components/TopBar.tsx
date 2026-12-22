import { C, DOWNLOAD_URL, GITHUB_URL, body, display } from '../site'

const link: React.CSSProperties = { fontFamily: body, fontSize: '13px', color: C.muted, textDecoration: 'none' }

export default function TopBar() {
  return (
    <header style={{ position: 'absolute', top: 0, left: 0, right: 0, zIndex: 10 }}>
      <div style={{ maxWidth: '1080px', margin: '0 auto', height: '72px', padding: '0 24px', display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
        <a href="#top" style={{ display: 'flex', alignItems: 'center', gap: '10px', textDecoration: 'none' }}>
          <img src="/logo.svg" alt="" width={22} height={22} style={{ borderRadius: '6px' }} />
          <span style={{ fontFamily: display, fontWeight: 600, fontSize: '13px', letterSpacing: '0.24em', color: '#fff' }}>XENON</span>
        </a>
        <nav style={{ display: 'flex', gap: '26px' }}>
          <a href={GITHUB_URL} className="toplink" style={link}>GitHub</a>
          <a href={DOWNLOAD_URL} className="toplink" style={{ ...link, color: '#fff' }}>Download</a>
        </nav>
      </div>
    </header>
  )
}
