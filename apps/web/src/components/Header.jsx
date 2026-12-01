import Dish from './Dish.jsx';
import { nav } from '../content.js';

export default function Header() {
  return (
    <header className="top">
      <div className="nav">
        <a className="brand" href="#top" aria-label="Uplink home">
          <Dish />
          Uplink
        </a>
        <nav aria-label="Sections">
          {nav.map((item) => (
            <a key={item.href} href={item.href}>
              {item.label}
            </a>
          ))}
        </nav>
        <a className="btn primary" href="#feedback">
          Give feedback
        </a>
      </div>
    </header>
  );
}
