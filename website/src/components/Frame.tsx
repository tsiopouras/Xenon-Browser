import { C } from '../site'

// A real Xenon screenshot in a quiet window frame.
export default function Frame({ src, alt, glow = true }: { src: string; alt: string; glow?: boolean }) {
  return (
    <div style={{ position: 'relative', borderRadius: '16px', padding: '1px', background: 'linear-gradient(160deg, rgba(185,154,239,0.42), rgba(113,56,184,0.12) 40%, rgba(185,154,239,0.06))', boxShadow: glow ? '0 40px 120px -30px rgba(113,56,184,0.55), 0 20px 60px -20px rgba(0,0,0,0.8)' : '0 20px 60px -20px rgba(0,0,0,0.8)' }}>
      <img src={src} alt={alt} width={1280} height={820} loading="lazy" decoding="async" style={{ display: 'block', width: '100%', height: 'auto', borderRadius: '15px', background: C.surface }} />
    </div>
  )
}
