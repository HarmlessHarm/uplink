import { DishSymbol } from './components/Dish.jsx';
import Header from './components/Header.jsx';
import Hero from './components/Hero.jsx';
import HowItWorks from './components/HowItWorks.jsx';
import Ideas from './components/Ideas.jsx';
import WhyUplink from './components/WhyUplink.jsx';
import Roadmap from './components/Roadmap.jsx';
import Footer from './components/Footer.jsx';

export default function App() {
  return (
    <>
      <DishSymbol />
      <Header />
      <main id="top">
        <Hero />
        <HowItWorks />
        <Ideas />
        <WhyUplink />
        <Roadmap />
      </main>
      <Footer />
    </>
  );
}
