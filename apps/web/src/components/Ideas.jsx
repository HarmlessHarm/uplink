import { IdeaIcon } from './Icons.jsx';
import { ideas } from '../content.js';

export default function Ideas() {
  return (
    <section className="band" id="ideas">
      <div className="wrap">
        <h2>What you could build</h2>
        <div className="unlock">
          {ideas.map((idea) => (
            <div className="plate" key={idea.title}>
              <IdeaIcon name={idea.icon} />
              <div>
                <div className="dir">
                  {idea.dir.map((d, i) => (
                    <span key={d.text} className={`k-${d.tone}`}>
                      {i > 0 && ' '}
                      {d.text}
                    </span>
                  ))}
                </div>
                <h3>{idea.title}</h3>
                <p>{idea.text}</p>
              </div>
            </div>
          ))}
        </div>
      </div>
    </section>
  );
}
