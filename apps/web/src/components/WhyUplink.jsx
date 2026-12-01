import { reasons } from '../content.js';

export default function WhyUplink() {
  return (
    <section className="band steel" id="why">
      <div className="wrap">
        <h2>Why build on Uplink</h2>
        <div className="why">
          {reasons.map((r) => (
            <div className="plate" key={r.title}>
              <h3>{r.title}</h3>
              <p>{r.text}</p>
            </div>
          ))}
        </div>
      </div>
    </section>
  );
}
