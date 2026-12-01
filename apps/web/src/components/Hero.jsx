import Scene from './Scene.jsx';

export default function Hero() {
  return (
    <section className="band hero">
      <div className="wrap">
        <div className="hero-head">
          <div>
            <div className="status">
              <i />
              For World of Warcraft: Forever addon developers
            </div>
            <h1>Let your addon talk to the outside world</h1>
          </div>
          <div>
            <p className="lede">
              <strong>WoW addons can't reach the internet.</strong> Uplink is a small desktop app that sends your
              addon's data to the web and brings data from the web back into the game. One app, shared by every addon
              that uses it.
            </p>
            <div className="actions">
              <a className="btn primary" href="#how">
                See how it works
              </a>
              <a className="btn ghost" href="#why">
                Why Uplink
              </a>
            </div>
          </div>
        </div>
        <Scene />
        <div className="captions labels">
          <div>
            <b>Your game</b>
          </div>
          <div>
            <b>Uplink</b>
          </div>
          <div>
            <b>The web</b>
          </div>
        </div>
      </div>
    </section>
  );
}
