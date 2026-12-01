// Small two-tone icons for the flow diagram and the idea cards.
import Dish from './Dish.jsx';

const flowIcons = {
  game: (
    <svg className="ic" viewBox="0 0 48 48" aria-hidden="true">
      <rect x="5" y="8" width="38" height="30" rx="6" fill="#14263F" stroke="#F4B942" strokeWidth="3" />
      <g fill="#2D4C78">
        <rect x="11" y="14" width="8" height="8" rx="2" />
        <rect x="21" y="14" width="8" height="8" rx="2" />
        <rect x="31" y="14" width="6" height="8" rx="2" />
      </g>
      <rect x="11" y="27" width="22" height="4" rx="2" fill="#5FD3C4" />
    </svg>
  ),
  file: (
    <svg className="ic" viewBox="0 0 48 48" aria-hidden="true">
      <path d="M12 5h17l9 9v29H12z" fill="#14263F" stroke="#F4B942" strokeWidth="3" strokeLinejoin="round" />
      <path d="M28 5v10h10" fill="none" stroke="#F4B942" strokeWidth="3" strokeLinejoin="round" />
      <path d="M18 25h14M18 32h10" stroke="#B5BFCE" strokeWidth="3" strokeLinecap="round" />
    </svg>
  ),
  dish: <Dish className="ic" />,
  web: (
    <svg className="ic" viewBox="0 0 48 48" aria-hidden="true">
      <rect x="4" y="8" width="40" height="32" rx="6" fill="#EFE6D3" />
      <rect x="4" y="8" width="40" height="8" rx="4" fill="#D9CDB3" />
      <path
        d="M10 33l8-8 6 4 12-12"
        fill="none"
        stroke="#A9651D"
        strokeWidth="3.5"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  ),
};

const ideaIcons = {
  players: (
    <svg viewBox="0 0 64 64" aria-hidden="true">
      <circle cx="16" cy="20" r="9" fill="#F4B942" />
      <circle cx="48" cy="20" r="9" fill="#5FD3C4" />
      <circle cx="32" cy="46" r="9" fill="#A9651D" />
      <path d="M22 26l6 12M42 26l-6 12M25 20h14" stroke="#B5BFCE" strokeWidth="3" strokeLinecap="round" />
    </svg>
  ),
  chart: (
    <svg viewBox="0 0 64 64" aria-hidden="true">
      <rect x="6" y="10" width="52" height="40" rx="6" fill="#14263F" stroke="#F4B942" strokeWidth="3" />
      <path
        d="M14 40l10-10 8 6 16-16"
        fill="none"
        stroke="#F4B942"
        strokeWidth="4"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      <rect x="22" y="52" width="20" height="5" rx="2" fill="#A9651D" />
    </svg>
  ),
  roster: (
    <svg viewBox="0 0 64 64" aria-hidden="true">
      <rect x="8" y="8" width="48" height="48" rx="6" fill="#14263F" stroke="#5FD3C4" strokeWidth="3" />
      <g fill="#5FD3C4">
        <rect x="16" y="18" width="10" height="10" rx="2" />
        <rect x="16" y="36" width="10" height="10" rx="2" />
      </g>
      <path d="M32 23h16M32 41h12" stroke="#B5BFCE" strokeWidth="4" strokeLinecap="round" />
    </svg>
  ),
  both: (
    <svg viewBox="0 0 64 64" aria-hidden="true">
      <path d="M12 24a20 20 0 0 1 36-8" fill="none" stroke="#F4B942" strokeWidth="4" strokeLinecap="round" />
      <path d="M52 40a20 20 0 0 1-36 8" fill="none" stroke="#5FD3C4" strokeWidth="4" strokeLinecap="round" />
      <path d="M48 6v11H37" fill="none" stroke="#F4B942" strokeWidth="4" strokeLinecap="round" strokeLinejoin="round" />
      <path d="M16 58V47h11" fill="none" stroke="#5FD3C4" strokeWidth="4" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  ),
};

export const FlowIcon = ({ name }) => flowIcons[name];
export const IdeaIcon = ({ name }) => ideaIcons[name];
