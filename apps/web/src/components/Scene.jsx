// The hero illustration: the game on the left, the Uplink dish in the
// middle, the web on the right. Brass data goes out, teal data comes back.

function gearPath(cx, cy, r, teeth) {
  const n = teeth * 2;
  let d = '';
  for (let i = 0; i < n; i++) {
    const a0 = (i / n) * 2 * Math.PI;
    const a1 = ((i + 1) / n) * 2 * Math.PI;
    const R = i % 2 ? r : r * 1.16;
    const p = (a) => `${(cx + R * Math.cos(a)).toFixed(1)} ${(cy + R * Math.sin(a)).toFixed(1)}`;
    d += `${i ? 'L' : 'M'}${p(a0)}L${p(a1)}`;
  }
  return d + 'Z';
}

const GEARS = [
  [470, 330, 70, 14],
  [760, 110, 48, 10],
  [820, 360, 30, 8],
];

const gears = GEARS.map(([cx, cy, r, t]) => (
  <g key={`${cx}-${cy}`}>
    <path d={gearPath(cx, cy, r, t)} />
    <circle cx={cx} cy={cy} r={r * 0.35} fill="#12233B" />
  </g>
));

export default function Scene() {
  return (
    <div
      className="scene"
      role="img"
      aria-label="The game on the left sends data through the Uplink dish to a website on the right, and data from the website flows back into the game."
    >
      <svg viewBox="0 0 1200 430" preserveAspectRatio="xMidYMid meet" aria-hidden="true">
        <defs>
          <pattern id="grid" width="40" height="40" patternUnits="userSpaceOnUse"><path d="M40 0H0V40" fill="none" stroke="#1B3152" strokeWidth="1"/></pattern>
          <linearGradient id="win" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stopColor="#1A3050"/><stop offset="1" stopColor="#132640"/></linearGradient>
          <linearGradient id="metal" x1="0" y1="0" x2="1" y2="0"><stop offset="0" stopColor="#F4B942"/><stop offset=".5" stopColor="#F4B942"/><stop offset=".5" stopColor="#A9651D"/><stop offset="1" stopColor="#A9651D"/></linearGradient>
        </defs>
        <rect width="1200" height="430" fill="url(#grid)"/>
        <g fill="#172C4A">{gears}</g>
        <g fill="#2D4C78"><circle cx="22" cy="22" r="6"/><circle cx="1178" cy="22" r="6"/><circle cx="22" cy="408" r="6"/><circle cx="1178" cy="408" r="6"/></g>
        {/* data paths */}
        <path id="pOut" d="M330 190 C 450 120, 500 150, 600 175 S 760 120, 880 160" fill="none" stroke="#F4B942" strokeWidth="4" strokeDasharray="2 12" strokeLinecap="round"/>
        <path id="pIn" d="M880 280 C 760 330, 700 300, 600 300 S 450 330, 330 280" fill="none" stroke="#5FD3C4" strokeWidth="4" strokeDasharray="2 12" strokeLinecap="round"/>
        {/* game window */}
        <g transform="translate(70 92)">
          <rect width="260" height="250" rx="14" fill="url(#win)" stroke="#2D4C78" strokeWidth="2"/>
          <rect x="0" y="0" width="260" height="38" rx="14" fill="#203A60"/>
          <rect x="0" y="24" width="260" height="14" fill="#203A60"/>
          <circle cx="22" cy="19" r="8" fill="#F4B942"/><rect x="40" y="13" width="96" height="12" rx="6" fill="#3B5A86"/>
          <g fill="#2A4670"><rect x="20" y="58" width="44" height="44" rx="8"/><rect x="74" y="58" width="44" height="44" rx="8"/><rect x="128" y="58" width="44" height="44" rx="8"/><rect x="182" y="58" width="44" height="44" rx="8"/></g>
          <rect x="74" y="58" width="44" height="44" rx="8" fill="none" stroke="#F4B942" strokeWidth="2.5"/>
          <g fill="#3B5A86"><rect x="20" y="124" width="160" height="10" rx="5"/><rect x="20" y="146" width="120" height="10" rx="5"/><rect x="20" y="168" width="190" height="10" rx="5"/></g>
          <rect x="20" y="198" width="220" height="32" rx="8" fill="#0F2036" stroke="#5FD3C4" strokeWidth="2"/>
          <rect x="32" y="210" width="110" height="8" rx="4" fill="#5FD3C4"/>
        </g>
        {/* plinth + dish */}
        <g transform="translate(600 0)">
          <polygon points="-120,392 120,392 96,348 -96,348" fill="#A9651D"/>
          <polygon points="-120,392 0,392 0,348 -96,348" fill="#F4B942"/>
          <rect x="-140" y="392" width="280" height="22" rx="6" fill="#7A4614"/>
          <g fill="#FFE3A1"><circle cx="-78" cy="370" r="5"/><circle cx="-26" cy="370" r="5"/><circle cx="26" cy="370" r="5"/><circle cx="78" cy="370" r="5"/></g>
          <g transform="translate(-148 34) scale(1.6)"><use href="#dish"/></g>
        </g>
        {/* web window */}
        <g transform="translate(880 92)">
          <rect width="260" height="250" rx="14" fill="#EFE6D3" stroke="#2D4C78" strokeWidth="2"/>
          <rect width="260" height="34" rx="14" fill="#D9CDB3"/><rect y="20" width="260" height="14" fill="#D9CDB3"/>
          <g fill="#A9651D"><circle cx="20" cy="17" r="5"/><circle cx="36" cy="17" r="5"/><circle cx="52" cy="17" r="5"/></g>
          <rect x="72" y="10" width="160" height="14" rx="7" fill="#EFE6D3"/>
          <rect x="20" y="54" width="110" height="12" rx="6" fill="#14263F"/>
          <path d="M20 178 L60 160 L95 168 L130 130 L165 140 L200 100 L240 108" fill="none" stroke="#A9651D" strokeWidth="5" strokeLinejoin="round" strokeLinecap="round"/>
          <path d="M20 178 L60 160 L95 168 L130 130 L165 140 L200 100 L240 108 L240 196 L20 196Z" fill="#F4B942" opacity=".35"/>
          <rect x="20" y="210" width="100" height="24" rx="6" fill="#1F6F8B"/><rect x="132" y="210" width="80" height="24" rx="6" fill="#D9CDB3"/>
        </g>
        {/* tokens */}
        <g fill="#F4B942"><rect className="tok" width="16" height="16" rx="4" x="-8" y="-8" style={{ offsetPath: "path('M330 190 C 450 120, 500 150, 600 175 S 760 120, 880 160')" }}/><rect className="tok d2" width="16" height="16" rx="4" x="-8" y="-8" style={{ offsetPath: "path('M330 190 C 450 120, 500 150, 600 175 S 760 120, 880 160')" }}/><rect className="tok d3" width="16" height="16" rx="4" x="-8" y="-8" style={{ offsetPath: "path('M330 190 C 450 120, 500 150, 600 175 S 760 120, 880 160')" }}/></g>
        <g fill="#5FD3C4"><circle className="tok" r="8" style={{ offsetPath: "path('M880 280 C 760 330, 700 300, 600 300 S 450 330, 330 280')" }}/><circle className="tok d2" r="8" style={{ offsetPath: "path('M880 280 C 760 330, 700 300, 600 300 S 450 330, 330 280')" }}/></g>
      </svg>
    </div>
  );
}
