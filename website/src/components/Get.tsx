import { ANDROID_SIZE, ANDROID_URL, ANDROID_VERSION, C, DOWNLOAD_URL, INSTALLER_SIZE, LINUX_SIZE, LINUX_URL, PORTABLE_SIZE, PORTABLE_URL, CHECKSUMS_URL, VERSION, body, display } from '../site'
import Reveal from './Reveal'

export default function Get() {
  return (
    <section id="download" style={{ padding: '180px 24px 160px', textAlign: 'center' }}>
      <Reveal>
        <h2 style={{ fontFamily: display, color: '#fff', fontSize: 'clamp(2.2rem, 5vw, 3.6rem)', lineHeight: 1.05, letterSpacing: '-0.045em' }}>
          <span style={{ fontWeight: 300 }}>Lighter starts </span><span style={{ fontWeight: 700 }}>now.</span>
        </h2>
        <p style={{ margin: '16px auto 0', fontFamily: body, fontSize: '15px', color: C.muted }}>Free and open source. Windows 10 and 11, Linux, and Android 8 or newer, 64-bit.</p>
        <div style={{ marginTop: '34px', display: 'flex', justifyContent: 'center', flexWrap: 'wrap', gap: '12px' }}>
          <a href={DOWNLOAD_URL} className="btn" style={{ padding: '14px 26px', borderRadius: '999px', background: '#fff', color: C.bg, textDecoration: 'none', fontFamily: body, fontWeight: 600, fontSize: '14px' }}>
            Windows · {INSTALLER_SIZE}
          </a>
          <a href={PORTABLE_URL} className="btn ghost" style={{ padding: '14px 26px', borderRadius: '999px', border: `1px solid ${C.line}`, color: '#fff', textDecoration: 'none', fontFamily: body, fontWeight: 500, fontSize: '14px' }}>
            Portable zip · {PORTABLE_SIZE}
          </a>
          <a href={LINUX_URL} className="btn ghost" style={{ padding: '14px 26px', borderRadius: '999px', border: `1px solid ${C.line}`, color: '#fff', textDecoration: 'none', fontFamily: body, fontWeight: 500, fontSize: '14px' }}>
            Linux .deb · {LINUX_SIZE}
          </a>
          <a href={ANDROID_URL} className="btn ghost" style={{ padding: '14px 26px', borderRadius: '999px', border: `1px solid ${C.line}`, color: '#fff', textDecoration: 'none', fontFamily: body, fontWeight: 500, fontSize: '14px' }}>
            Android .apk · {ANDROID_SIZE}
          </a>
        </div>
        <p style={{ margin: '22px auto 0', maxWidth: '420px', fontFamily: body, fontSize: '11.5px', lineHeight: 1.6, color: C.faint }}>
          Version {VERSION}. Not code-signed yet: if SmartScreen warns, choose More info › Run anyway. <a href={CHECKSUMS_URL} className="toplink" style={{ color: C.muted }}>Checksums</a>.
          <br />Android is an early version ({ANDROID_VERSION}) with ad blocking, private tabs, Tor, sync with your PC, Maximum privacy, reader mode and Listen. Your phone asks once whether it may install apps from your browser.
        </p>
      </Reveal>
    </section>
  )
}
