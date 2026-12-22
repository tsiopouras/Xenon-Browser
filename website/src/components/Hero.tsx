import { C, DOWNLOAD_URL, INSTALLER_SIZE, PORTABLE_URL, VERSION, body, display } from '../site'

export default function Hero() {
  return (
    <section id="top" style={{ position: 'relative', padding: '170px 24px 0', textAlign: 'center' }}>
      <div aria-hidden style={{ position: 'absolute', left: '50%', top: '-10%', transform: 'translateX(-50%)', width: '900px', maxWidth: '120vw', height: '700px', background: 'radial-gradient(ellipse at 50% 40%, rgba(113,56,184,0.22), transparent 62%)', pointerEvents: 'none' }} />
      <div style={{ position: 'relative' }}>
        <p className="rise" style={{ animationDelay: '0.05s', fontFamily: body, fontSize: '12px', letterSpacing: '0.18em', textTransform: 'uppercase', color: C.faint }}>
          Version {VERSION} · Windows and Linux
        </p>
        <h1 className="rise" style={{ animationDelay: '0.15s', margin: '22px 0 0', fontFamily: display, color: '#fff', fontSize: 'clamp(2.8rem, 7vw, 5.4rem)', lineHeight: 1, letterSpacing: '-0.05em' }}>
          <span style={{ fontWeight: 300 }}>The web,</span><br />
          <span style={{ fontWeight: 700 }}>without the weight.</span>
        </h1>
        <p className="rise" style={{ animationDelay: '0.25s', margin: '24px auto 0', maxWidth: '440px', fontFamily: body, fontSize: '16px', lineHeight: 1.65, color: C.muted }}>
          A Chromium browser with a Rust core. Lighter than Chrome, nothing sent home.
        </p>
        <div className="rise" style={{ animationDelay: '0.35s', marginTop: '36px', display: 'flex', flexDirection: 'column', alignItems: 'center', gap: '14px' }}>
          <a href={DOWNLOAD_URL} className="btn" style={{ padding: '14px 26px', borderRadius: '999px', background: '#fff', color: C.bg, textDecoration: 'none', fontFamily: body, fontWeight: 600, fontSize: '14px' }}>
            Download for Windows
          </a>
          <span style={{ fontFamily: body, fontSize: '12px', color: C.faint }}>
            {INSTALLER_SIZE} · or the <a href={PORTABLE_URL} className="toplink" style={{ color: C.muted }}>portable zip</a>
          </span>
        </div>
        <div className="rise" style={{ animationDelay: '0.45s', maxWidth: '1000px', margin: '80px auto 0', borderRadius: '14px', border: `1px solid ${C.line}`, overflow: 'hidden', boxShadow: '0 40px 100px -40px rgba(113,56,184,0.55)' }}>
          <img src="/shots/start-side.avif" alt="Xenon with tabs in the side bar" width={1600} height={1025} style={{ display: 'block', width: '100%', height: 'auto' }} />
        </div>
      </div>
    </section>
  )
}
