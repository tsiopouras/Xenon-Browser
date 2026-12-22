import TopBar from './components/TopBar'
import Hero from './components/Hero'
import Numbers from './components/Numbers'
import Features from './components/Features'
import Get from './components/Get'
import Footer from './components/Footer'
import './index.css'

function App() {
  return (
    <div className="w-full min-h-screen" style={{ overflowX: 'clip' }}>
      <TopBar />
      <main>
        <Hero />
        <Numbers />
        <Features />
        <Get />
      </main>
      <Footer />
    </div>
  )
}

export default App
