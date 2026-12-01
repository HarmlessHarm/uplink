import { FlowIcon } from './Icons.jsx';
import { flow } from '../content.js';

const BRASS = '#F4B942';
const TEAL = '#5FD3C4';

// Dashed arrows between two stations: brass going out, teal coming back.
// Horizontal on wide screens, vertical when the diagram stacks.
function Arrow({ color, vertical, className }) {
  return vertical ? (
    <svg className={className} viewBox="0 0 14 64" preserveAspectRatio="none">
      <path d="M7 2V50" stroke={color} strokeWidth="3" strokeDasharray="6 5" />
      <path d="M1 48l6 10 6-10z" fill={color} />
    </svg>
  ) : (
    <svg className={className} viewBox="0 0 72 14" preserveAspectRatio="none">
      <path d="M2 7H60" stroke={color} strokeWidth="3" strokeDasharray="6 5" />
      <path d="M58 1l10 6-10 6z" fill={color} />
    </svg>
  );
}

function Connector() {
  return (
    <div className="cn" aria-hidden="true">
      <Arrow className="out h" color={BRASS} />
      <Arrow className="in h" color={TEAL} />
      <Arrow className="out v" color={BRASS} vertical />
      <Arrow className="in v" color={TEAL} vertical />
    </div>
  );
}

export default function HowItWorks() {
  return (
    <section className="band steel" id="how">
      <div className="wrap">
        <h2>How it works</h2>
        <p className="intro">
          Addons already save their data to the player's PC. Uplink picks it up from there, so nothing about your
          addon or the game has to change.
        </p>
        <div
          className="flow"
          role="img"
          aria-label="Data flows from your addon, to the saved files on the PC, to the Uplink app, to your website, and back the same way."
        >
          {flow.map((st, i) => (
            <FlowStep key={st.title} step={st} last={i === flow.length - 1} />
          ))}
        </div>
        <div className="explain">
          <div className="lane out">
            <b className="k-out">Going out</b>
            <p>
              When a player logs out, WoW saves your addon's data. Uplink sends it to your website, so players can see
              it there or share it with others.
            </p>
          </div>
          <div className="lane in">
            <b className="k-in">Coming back in</b>
            <p>
              Your website can send something back, like fresh prices or a raid plan. Uplink saves it where your addon
              can read it, and it's there at the next login.
            </p>
          </div>
        </div>
      </div>
    </section>
  );
}

function FlowStep({ step, last }) {
  return (
    <>
      <div className={step.hub ? 'st hub' : 'st'}>
        <FlowIcon name={step.icon} />
        <b>{step.title}</b>
        <span>{step.text}</span>
      </div>
      {!last && <Connector />}
    </>
  );
}
