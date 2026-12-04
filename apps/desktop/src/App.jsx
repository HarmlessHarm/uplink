import { useEffect, useRef, useState } from 'react';
import { getLog, getStatus, quit, syncNow } from './api.js';

const POLL_MS = 1000;
const KEEP_LINES = 1000;

function clock(at) {
  if (!at) return 'not yet';
  return new Date(at * 1000).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' });
}

function ago(at, now) {
  if (!at) return '';
  const d = Math.max(0, now - at);
  if (d < 60) return 'just now';
  if (d < 3600) return `${Math.floor(d / 60)} min ago`;
  if (d < 86400) return `${Math.floor(d / 3600)} h ago`;
  return `${Math.floor(d / 86400)} days ago`;
}

function When({ at, now }) {
  return (
    <span title={at ? new Date(at * 1000).toLocaleString() : ''}>
      {clock(at)}
      {at ? <span className="muted"> · {ago(at, now)}</span> : null}
    </span>
  );
}

function headline(s) {
  if (!s) return ['starting', 'Starting…'];
  if (!s.running && s.error) return ['problem', "Can't start yet"];
  if (!s.running) return ['starting', 'Starting…'];
  if (s.error) return ['problem', 'Running, with a problem'];
  return ['ok', 'Running'];
}

export default function App() {
  const [status, setStatus] = useState(null);
  const [lines, setLines] = useState([]);
  const [syncing, setSyncing] = useState(false);
  const next = useRef(0);
  const logBox = useRef(null);
  const stick = useRef(true);
  const [now, setNow] = useState(() => Math.floor(Date.now() / 1000));

  useEffect(() => {
    let alive = true;
    const tick = async () => {
      try {
        const [s, fresh] = await Promise.all([getStatus(), getLog(next.current)]);
        if (!alive) return;
        setStatus(s);
        setNow(Math.floor(Date.now() / 1000));
        if (fresh.length) {
          next.current = fresh[fresh.length - 1].n + 1;
          setLines((old) => old.concat(fresh).slice(-KEEP_LINES));
        }
      } catch (e) {
        console.error(e);
      }
    };
    tick();
    const id = setInterval(tick, POLL_MS);
    return () => {
      alive = false;
      clearInterval(id);
    };
  }, []);

  useEffect(() => {
    const el = logBox.current;
    if (el && stick.current) el.scrollTop = el.scrollHeight;
  }, [lines]);

  const onScroll = () => {
    const el = logBox.current;
    stick.current = el.scrollHeight - el.scrollTop - el.clientHeight < 24;
  };

  const onSync = async () => {
    setSyncing(true);
    await syncNow();
    setTimeout(() => setSyncing(false), 1500);
  };

  const [tone, label] = headline(status);
  const s = status || {};

  return (
    <main>
      <header>
        <img src="/icon.svg" alt="" width="40" height="40" />
        <div className="title">
          <h1>Uplink</h1>
          <span className={`pill ${tone}`}>{label}</span>
        </div>
        <div className="actions">
          <button onClick={onSync} disabled={syncing || !s.running}>
            {syncing ? 'Syncing…' : 'Sync now'}
          </button>
          <button className="quiet" onClick={quit}>
            Quit
          </button>
        </div>
      </header>

      {s.error && (
        <p className="problem-box">
          <strong>Problem:</strong> {s.error}
        </p>
      )}

      <dl className="facts">
        <dt>WoW</dt>
        <dd>{s.wowRunning ? 'running' : 'not running'}</dd>
        <dt>Last sent</dt>
        <dd>
          <When at={s.lastSentAt} now={now} />
          {s.waiting > 0 && <span className="muted"> · {s.waiting} waiting for the next /reload</span>}
        </dd>
        <dt>Last fetched</dt>
        <dd>
          <When at={s.lastFetchedAt} now={now} />
          {s.pullEverySecs ? <span className="muted"> · also every {s.pullEverySecs < 120 ? `${s.pullEverySecs} s` : `${Math.round(s.pullEverySecs / 60)} min`}</span> : null}
        </dd>
        <dt>Ready for the game</dt>
        <dd>
          <When at={s.writtenAt} now={now} />
        </dd>
      </dl>

      <section>
        <h2>Plugins</h2>
        {(s.plugins || []).length === 0 ? (
          <p className="muted">No plugins installed. Put plugin files (.json) in {s.pluginsPath || 'the plugins folder'}.</p>
        ) : (
          <ul className="plugins">
            {s.plugins.map((p) => (
              <li key={p.id}>
                <div>
                  <strong>{p.name}</strong> <span className="muted">{p.version}</span>
                </div>
                <div className="muted small">
                  {p.sends && <>sent {p.sentAt ? ago(p.sentAt, now) : 'not yet'}</>}
                  {p.sends && p.receives && ' · '}
                  {p.receives && <>fetched {p.fetchedAt ? ago(p.fetchedAt, now) : 'not yet'}</>}
                </div>
                {(p.sendError || p.fetchError) && <div className="error small">{p.sendError || p.fetchError}</div>}
              </li>
            ))}
          </ul>
        )}
      </section>

      <section className="log">
        <h2>What happened</h2>
        <div className="logbox" ref={logBox} onScroll={onScroll}>
          {lines.map((l) => (
            <div key={l.n}>
              <span className="muted">{clock(l.at)}</span> {l.text}
            </div>
          ))}
        </div>
      </section>

      <footer className="muted small">
        Closing this window keeps Uplink running in the tray. Quit from the tray icon or the button above.
      </footer>
    </main>
  );
}
