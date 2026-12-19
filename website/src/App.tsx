import Navbar from './components/Navbar'
import Hero from './components/Hero'
import Showcase from './components/Showcase'
import Performance from './components/Performance'
import Features from './components/Features'
import Compare from './components/Compare'
import Modes from './components/Modes'
import Download from './components/Download'
import Legal from './components/Legal'
import './index.css'

function App() {
  return (
    <div className="w-full min-h-screen">
      <Navbar />
      <Hero />
      <Showcase />
      <Performance />
      <Features />
      <Compare />
      <Modes />
      <Download />
      <Legal />
    </div>
  )
}

export default App
