import { links, roadmap } from '../content.js';

export default function Roadmap() {
  return (
    <section className="band" id="feedback">
      <div className="wrap">
        <h2>Where it's at</h2>
        <div className="road">
          {roadmap.map((step) => (
            <div key={step.title} className={step.state === 'done' || step.state === 'now' ? step.state : undefined}>
              <small>{step.label}</small>
              <b>{step.title}</b>
              <p>{step.text}</p>
            </div>
          ))}
        </div>
        <div className="plate closing">
          <div>
            <h3>Make addons for Forever? We'd love your take</h3>
            <p>
              Would Uplink help your addon, and what would stop you from using it? Tell us before it's built. A
              one-line reaction helps.
            </p>
          </div>
          <div className="actions">
            <a className="btn primary" href={links.discord} target="_blank" rel="noopener noreferrer">
              Join the Discord
            </a>
            <a className="btn ghost" href={links.github} target="_blank" rel="noopener noreferrer">
              Follow on GitHub
            </a>
          </div>
        </div>
      </div>
    </section>
  );
}
