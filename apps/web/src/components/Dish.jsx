// The v10 brand icon (assets/icons/uplink-icon-dish-curved-brass-v10.svg),
// defined once as an SVG symbol and stamped wherever it's needed.

const FIT = 'translate(128 128) scale(1.18) translate(-137.8 -104.3)';

export function DishSymbol() {
  return (
    <svg width="0" height="0" style={{ position: 'absolute' }} aria-hidden="true">
      <defs>
        <g id="dish">
          <polygon points="82.6,133.4 102.6,133.4 122.6,191.7 62.6,191.7" fill="#A9651D" />
          <polygon points="82.6,133.4 92.6,133.4 92.6,191.7 62.6,191.7" fill="#F4B942" />
          <path d="M175.7,161.7 A82.8,82.8 0 0 1 68.3,54.3 Z" fill="#A9651D" />
          <path d="M175.7,161.7 A118.8,118.8 0 0 1 68.3,54.3 Z" fill="#F4B942" />
          <line x1="128.4" y1="101.6" x2="148.9" y2="81.1" stroke="#A9651D" strokeWidth="10" strokeLinecap="round" />
          <circle cx="153.1" cy="76.9" r="11" fill="#A9651D" />
          <path d="M142.1,76.9 A11,11 0 0 1 164.1,76.9 Z" fill="#F4B942" />
          <path d="M153.1,46.9 A30,30 0 0 1 183.1,76.9" fill="none" stroke="#F4B942" strokeWidth="13" strokeLinecap="round" />
          <path d="M153.1,22.9 A54,54 0 0 1 207.1,76.9" fill="none" stroke="#F4B942" strokeWidth="13" strokeLinecap="round" />
        </g>
      </defs>
    </svg>
  );
}

export default function Dish({ className }) {
  return (
    <svg className={className} viewBox="0 0 256 256" aria-hidden="true">
      <g transform={FIT}>
        <use href="#dish" />
      </g>
    </svg>
  );
}
