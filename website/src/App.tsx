import TopBar from './components/TopBar'
import Rail from './components/Rail'
import Hero from './components/Hero'
import Speed from './components/Speed'
import Layout from './components/Layout'
import Bento from './components/Bento'
import Quiet from './components/Quiet'
import Versus from './components/Versus'
import Get from './components/Get'
import Footer from './components/Footer'
import './index.css'

function App() {
  return (
    <div className="w-full min-h-screen" style={{ overflowX: 'clip' }}>
      <TopBar />
      <Rail />
      <main>
        <Hero />
        <Speed />
        <Layout />
        <Bento />
        <Quiet />
        <Versus />
        <Get />
      </main>
      <Footer />
    </div>
  )
}

export default App
