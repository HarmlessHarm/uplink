import Dish from './Dish.jsx';

export default function Footer() {
  return (
    <footer className="band site-footer">
      <div className="wrap">
        <div>
          <a className="brand" href="#top">
            <Dish />
            Uplink
          </a>
          <p className="disclaimer">
            Uplink is a fan project. It is not made, endorsed or supported by Blizzard Entertainment. World of Warcraft
            and Battle.net are trademarks of Blizzard Entertainment, Inc.
          </p>
        </div>
        <p>uplink.harmless.tools</p>
      </div>
    </footer>
  );
}
