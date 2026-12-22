// A short fade-up as the block scrolls into view (CSS only, see index.css).
export default function Reveal({ children }: { children: React.ReactNode }) {
  return <div className="reveal">{children}</div>
}
