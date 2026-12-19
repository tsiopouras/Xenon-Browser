import { motion } from 'framer-motion'
import Heading from './Heading'
import { C, DOWNLOAD_URL, INSTALLER_SIZE, PORTABLE_SIZE, PORTABLE_URL, RELEASES_URL, VERSION, body, display } from '../site'

export default function Download() {
  return (
    <section id="download" style={{ position: 'relative', padding: '140px 24px 120px', overflow: 'hidden' }}>
      <motion.div aria-hidden animate={{ scale: [1, 1.1, 1], opacity: [0.6, 0.9, 0.6] }} transition={{ duration: 10, repeat: Infinity, ease: 'easeInOut' }}
        style={{ position: 'absolute', left: '50%', top: '55%', transform: 'translate(-50%,-50%)', width: '900px', height: '900px', borderRadius: '50%', background: 'radial-gradient(circle, rgba(113,56,184,0.28) 0%, transparent 60%)', pointerEvents: 'none' }} />
      <Heading eyebrow="Download" light="Take it" bold="home." sub="Free. No account, no sign-up, no email. Just the browser." />
      <motion.div
        initial={{ opacity: 0, y: 40, scale: 0.97 }} whileInView={{ opacity: 1, y: 0, scale: 1 }} viewport={{ once: true, margin: '-60px' }} transition={{ duration: 0.8, ease: [0.22, 1, 0.36, 1] }}
        style={{ position: 'relative', maxWidth: '620px', margin: '60px auto 0', borderRadius: '26px', padding: '40px', background: 'linear-gradient(170deg, rgba(30,20,44,0.92), rgba(15,11,22,0.94))', border: '1px solid rgba(185,154,239,0.24)', boxShadow: '0 50px 120px -40px rgba(113,56,184,0.6)', textAlign: 'center' }}
      >
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'center', gap: '12px' }}>
          <svg width="22" height="22" viewBox="0 0 24 24" fill="#fff" aria-hidden><path d="M3 5.5l7.4-1v7H3zM11.4 4.4L21 3v8.5h-9.6zM3 12.5h7.4v7L3 18.5zM11.4 12.5H21V21l-9.6-1.4z" /></svg>
          <span style={{ fontFamily: display, fontWeight: 700, fontSize: '20px', color: '#fff' }}>Xenon for Windows</span>
        </div>
        <p style={{ margin: '10px 0 0', fontFamily: body, fontSize: '13px', color: C.faint }}>Version {VERSION} · Windows 10 &amp; 11 · 64-bit</p>

        <motion.a href={DOWNLOAD_URL} whileHover={{ scale: 1.02, boxShadow: '0 18px 50px -12px rgba(113,56,184,0.9)' }} whileTap={{ scale: 0.98 }}
          style={{ display: 'flex', alignItems: 'center', justifyContent: 'center', gap: '10px', marginTop: '30px', padding: '18px 24px', borderRadius: '14px', background: 'linear-gradient(120deg, #7138B8, #8F5CE0)', color: '#fff', textDecoration: 'none', fontFamily: body, fontWeight: 600, fontSize: '15px', boxShadow: '0 12px 40px -14px rgba(113,56,184,0.8)' }}>
          <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round"><path d="M12 4v11M7.5 10.5L12 15l4.5-4.5M5 19.5h14" /></svg>
          Download installer <span style={{ opacity: 0.7, fontWeight: 400 }}>· {INSTALLER_SIZE}</span>
        </motion.a>
        <motion.a href={PORTABLE_URL} whileHover={{ backgroundColor: 'rgba(185,154,239,0.1)' }}
          style={{ display: 'block', marginTop: '12px', padding: '15px 24px', borderRadius: '14px', border: `1px solid ${C.line}`, color: 'rgba(236,230,248,0.9)', textDecoration: 'none', fontFamily: body, fontWeight: 500, fontSize: '14px', backgroundColor: 'rgba(185,154,239,0)' }}>
          Portable ZIP, no install <span style={{ color: C.faint }}>· {PORTABLE_SIZE}</span>
        </motion.a>

        <div style={{ display: 'grid', gridTemplateColumns: 'repeat(3, 1fr)', gap: '10px', marginTop: '30px', fontFamily: body, fontSize: '12px', color: C.muted }}>
          {['No admin needed', 'Data kept on update', 'Clean uninstall'].map((t) => (
            <div key={t} style={{ padding: '12px 8px', borderRadius: '12px', background: 'rgba(9,7,15,0.45)', border: '1px solid rgba(185,154,239,0.08)' }}>{t}</div>
          ))}
        </div>
        <p style={{ margin: '24px 0 0', fontFamily: body, fontSize: '12px', lineHeight: 1.7, color: C.faint }}>
          New builds are not code-signed yet, so Windows SmartScreen may warn on first run: choose <em>More info › Run anyway</em>. Checksums and all files on the <a href={RELEASES_URL} style={{ color: C.violet }}>release page</a>.
        </p>
      </motion.div>
    </section>
  )
}
