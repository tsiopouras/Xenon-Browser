import { motion } from 'framer-motion'
import { C, DOWNLOAD_URL, INSTALLER_SIZE, PORTABLE_SIZE, PORTABLE_URL, RELEASES_URL, VERSION, body, display } from '../site'

export default function Get() {
  return (
    <section id="download" style={{ position: 'relative', padding: '120px 24px 130px', overflow: 'hidden' }}>
      <div aria-hidden className="tube" style={{ position: 'absolute', left: 0, right: 0, top: '50%', height: '2px', opacity: 0.6 }} />
      <div aria-hidden style={{ position: 'absolute', left: '50%', top: '50%', transform: 'translate(-50%,-50%)', fontFamily: display, fontWeight: 800, fontSize: 'clamp(7rem, 26vw, 22rem)', letterSpacing: '-0.06em', lineHeight: 1, color: 'transparent', WebkitTextStroke: '1px rgba(185,154,239,0.16)', whiteSpace: 'nowrap', userSelect: 'none' }}>XENON</div>
      <motion.div initial={{ opacity: 0, y: 30 }} whileInView={{ opacity: 1, y: 0 }} viewport={{ once: true, margin: '-60px' }} transition={{ duration: 0.8 }}
        style={{ position: 'relative', maxWidth: '980px', margin: '0 auto', borderRadius: '28px', padding: 'clamp(28px, 5vw, 56px)', background: 'linear-gradient(135deg, rgba(113,56,184,0.35), rgba(23,16,32,0.92) 45%, rgba(23,16,32,0.92))', border: '1px solid rgba(185,154,239,0.28)', boxShadow: '0 60px 140px -50px rgba(113,56,184,0.8)', backdropFilter: 'blur(6px)', WebkitBackdropFilter: 'blur(6px)' }}>
        <div style={{ display: 'grid', gap: '36px', alignItems: 'center' }} className="md:grid-cols-[1.2fr_1fr]">
          <div>
            <h2 style={{ margin: 0, fontFamily: display, color: '#fff', fontSize: 'clamp(2.4rem, 5vw, 4rem)', lineHeight: 1.02, letterSpacing: '-0.045em' }}>
              <span style={{ fontWeight: 300 }}>Ready when </span><span style={{ fontWeight: 800 }}>you are.</span>
            </h2>
            <p style={{ margin: '16px 0 0', fontFamily: body, fontSize: '15.5px', lineHeight: 1.65, color: C.muted, maxWidth: '420px' }}>Free and open source. No account, no email, no sign-up. Version {VERSION} for Windows 10 and 11, 64-bit.</p>
            <div style={{ display: 'flex', flexWrap: 'wrap', gap: '8px', marginTop: '22px' }}>
              {['Installs without admin rights', 'Keeps your data on update', 'Clean uninstall'].map((t) => (
                <span key={t} style={{ padding: '7px 12px', borderRadius: '999px', background: 'rgba(9,7,15,0.5)', border: `1px solid ${C.line}`, fontFamily: body, fontSize: '12px', color: 'rgba(236,230,248,0.8)' }}>{t}</span>
              ))}
            </div>
          </div>
          <div style={{ display: 'flex', flexDirection: 'column', gap: '12px' }}>
            <motion.a href={DOWNLOAD_URL} whileHover={{ y: -2, boxShadow: '0 22px 50px -14px rgba(113,56,184,1)' }} whileTap={{ scale: 0.98 }}
              style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: '12px', padding: '18px 22px', borderRadius: '16px', background: 'linear-gradient(120deg, #7138B8, #9A6BE0)', color: '#fff', textDecoration: 'none', fontFamily: body, boxShadow: '0 14px 40px -14px rgba(113,56,184,0.9)' }}>
              <span><b style={{ display: 'block', fontSize: '15px' }}>Download installer</b><span style={{ fontSize: '12px', opacity: 0.75 }}>Xenon-Setup.exe · {INSTALLER_SIZE}</span></span>
              <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="#fff" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden><path d="M12 4v11M7.5 10.5L12 15l4.5-4.5M5 19.5h14" /></svg>
            </motion.a>
            <motion.a href={PORTABLE_URL} whileHover={{ backgroundColor: 'rgba(185,154,239,0.12)' }}
              style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', padding: '16px 22px', borderRadius: '16px', border: `1px solid ${C.line}`, color: '#fff', textDecoration: 'none', fontFamily: body, backgroundColor: 'rgba(185,154,239,0.04)' }}>
              <span><b style={{ display: 'block', fontSize: '14px', fontWeight: 600 }}>Portable ZIP</b><span style={{ fontSize: '12px', color: C.faint }}>No install · {PORTABLE_SIZE}</span></span>
              <span style={{ color: C.violet, fontSize: '18px' }}>↓</span>
            </motion.a>
            <p style={{ margin: '6px 0 0', fontFamily: body, fontSize: '11.5px', lineHeight: 1.6, color: C.faint }}>
              Not code-signed yet, so SmartScreen may warn on first run: More info › Run anyway. Checksums on the <a href={RELEASES_URL} style={{ color: C.violet }}>release page</a>.
            </p>
          </div>
        </div>
      </motion.div>
    </section>
  )
}
