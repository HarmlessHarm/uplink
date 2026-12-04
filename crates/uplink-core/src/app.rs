//! The app's run loop, shared by the console `uplink run` and the desktop app (tray + window).
//!
//! The loop delivers the outbox after every /reload or logout (when the hub's SavedVariables
//! change and settle), fetches inbound data at start, right after each delivery and every
//! `pull_every`, and rewrites Inbound.lua when its content changed. It keeps a [`Status`] that a
//! UI can read at any time, and stops when asked.

use crate::sync::{data_dir, load_manifests, now, Engine, Log, PluginStatus};
use crate::wow;
use anyhow::{anyhow, bail, Result};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

const TICK: Duration = Duration::from_millis(500);
const SETTLE: Duration = Duration::from_secs(2);
const GAME_CHECK: Duration = Duration::from_secs(1);
pub const PULL_EVERY_DEFAULT: u64 = 15 * 60;

/// Command-line options shared by the console app and the desktop app.
#[derive(Debug, Default, Clone)]
pub struct Opts {
    pub wow: Option<PathBuf>,
    pub plugins: Option<PathBuf>,
    pub data: Option<PathBuf>,
    pub pull_every: Option<u64>,
    /// Arguments that are not options (the CLI's command and its arguments).
    pub rest: Vec<String>,
}

impl Opts {
    pub fn parse(args: &[String]) -> Result<Opts> {
        let mut o = Opts::default();
        let mut i = 0;
        while i < args.len() {
            let a = &args[i];
            let mut value = |name: &str| -> Result<String> {
                i += 1;
                args.get(i)
                    .cloned()
                    .ok_or_else(|| anyhow!("{name} needs a value"))
            };
            match a.as_str() {
                "--wow" => o.wow = Some(value("--wow")?.into()),
                "--plugins" => o.plugins = Some(value("--plugins")?.into()),
                "--data" => o.data = Some(value("--data")?.into()),
                "--pull-every" => {
                    let secs: u64 = value("--pull-every")?
                        .parse()
                        .map_err(|_| anyhow!("--pull-every needs a number of seconds"))?;
                    o.pull_every = Some(secs.max(1));
                }
                _ => o.rest.push(a.clone()),
            }
            i += 1;
        }
        Ok(o)
    }

    pub fn pull_every(&self) -> Duration {
        Duration::from_secs(self.pull_every.unwrap_or(PULL_EVERY_DEFAULT))
    }

    pub fn data_dir(&self) -> PathBuf {
        data_dir(self.data.as_deref())
    }

    /// The manifests folder: the argument, else `plugins` next to the executable when it exists,
    /// else `plugins` in the data folder.
    pub fn plugins_dir(&self) -> PathBuf {
        plugins_dir(self.plugins.as_deref(), &self.data_dir())
    }

    /// Loads the manifests and opens the engine, logging what it found.
    pub fn engine(&self, log: Arc<dyn Fn(&str) + Send + Sync>) -> Result<Engine> {
        let wow = wow::wow_path(self.wow.as_deref());
        let data = self.data_dir();
        let plugins_dir = self.plugins_dir();
        log(&format!("WoW: {}", wow.display()));
        log(&format!("plugins: {}", plugins_dir.display()));
        log(&format!("data: {}", data.display()));
        if !wow.join("Interface").is_dir() {
            bail!(
                "no WoW install at {} (pass --wow or set UPLINK_WOW_PATH)",
                wow.display()
            );
        }
        let plugins = load_manifests(&plugins_dir, &*log);
        for m in &plugins {
            let mut what = Vec::new();
            if let Some(p) = &m.push {
                what.push(format!("sends to {}", p.url));
            }
            if let Some(p) = &m.pull {
                what.push(format!("receives from {}", p.url));
            }
            log(&format!(
                "plugin {} {}: {}",
                m.id,
                m.version,
                what.join(", ")
            ));
        }
        if plugins.is_empty() {
            log("no plugins installed: nothing will be sent or fetched");
        }
        if !wow::inbound_path(&wow)
            .with_file_name("Uplink.toc")
            .is_file()
        {
            log("warning: the Uplink addon is not in Interface\\AddOns\\Uplink yet");
        }
        let sink = log.clone();
        let boxed: Log = Box::new(move |m: &str| sink(m));
        Engine::new(wow, data, plugins, boxed)
    }
}

pub fn plugins_dir(arg: Option<&Path>, data: &Path) -> PathBuf {
    if let Some(p) = arg {
        return p.to_path_buf();
    }
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|p| p.join("plugins")))
    {
        if dir.is_dir() {
            return dir;
        }
    }
    data.join("plugins")
}

/// One plugin as the UI shows it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginSummary {
    pub id: String,
    pub name: String,
    pub version: String,
    pub sends: bool,
    pub receives: bool,
    #[serde(flatten)]
    pub status: PluginStatus,
}

/// What the run loop is doing, for a tray menu or a window. Times are epoch seconds.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub started_at: i64,
    /// False until the engine started (or while it can't, see `error`).
    pub running: bool,
    pub wow_path: String,
    pub plugins_path: String,
    pub data_path: String,
    pub wow_running: bool,
    pub pull_every_secs: u64,
    pub plugins: Vec<PluginSummary>,
    /// Outbox messages in SavedVariables not delivered yet.
    pub waiting: usize,
    pub last_sent_at: Option<i64>,
    pub last_fetched_at: Option<i64>,
    pub written_at: Option<i64>,
    /// Why the loop can't run (no WoW install, unreadable folder...), or the newest plugin error.
    pub error: Option<String>,
    pub error_at: Option<i64>,
}

/// Handle shared between the run loop and whoever shows it.
#[derive(Default)]
pub struct Shared {
    status: Mutex<Status>,
    stop: AtomicBool,
    sync_now: AtomicBool,
}

impl Shared {
    pub fn new() -> Arc<Shared> {
        Arc::new(Shared::default())
    }
    pub fn status(&self) -> Status {
        self.status.lock().unwrap().clone()
    }
    /// Ask the loop to stop; it finishes the step it is in and saves its state.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }
    pub fn stopping(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }
    /// Ask the loop to deliver and fetch right away.
    pub fn sync_now(&self) {
        self.sync_now.store(true, Ordering::SeqCst);
    }
    fn take_sync_now(&self) -> bool {
        self.sync_now.swap(false, Ordering::SeqCst)
    }
    fn update(&self, f: impl FnOnce(&mut Status)) {
        f(&mut self.status.lock().unwrap());
    }
}

type Snapshot = Vec<(PathBuf, Option<(SystemTime, u64)>)>;

fn snapshot(e: &Engine) -> Snapshot {
    e.hub_files()
        .into_iter()
        .map(|p| {
            let st = std::fs::metadata(&p)
                .ok()
                .and_then(|m| Some((m.modified().ok()?, m.len())));
            (p, st)
        })
        .collect()
}

fn summarize(e: &Engine, s: &mut Status) {
    s.plugins = e
        .plugins
        .iter()
        .map(|m| PluginSummary {
            id: m.id.clone(),
            name: m.name.clone(),
            version: m.version.clone(),
            sends: m.mode.sends(),
            receives: m.mode.receives(),
            status: e.state.status.get(&m.id).cloned().unwrap_or_default(),
        })
        .collect();
    let st = || e.state.status.values();
    s.last_sent_at = st().filter_map(|p| p.sent_at).max();
    s.last_fetched_at = st().filter_map(|p| p.fetched_at).max();
    s.written_at = e.state.written_at;
    let newest_error = e
        .plugins
        .iter()
        .filter_map(|m| {
            let p = e.state.status.get(&m.id)?;
            let msg = p.send_error.as_ref().or(p.fetch_error.as_ref())?;
            Some((p.error_at.unwrap_or(0), format!("{}: {msg}", m.id)))
        })
        .max_by_key(|(at, _)| *at);
    match newest_error {
        Some((at, msg)) => {
            s.error = Some(msg);
            s.error_at = Some(at);
        }
        None => {
            s.error = None;
            s.error_at = None;
        }
    }
}

/// Delivers the outbox, fetches inbound data, rewrites Inbound.lua and saves, once.
pub fn sync_once(e: &mut Engine, log: &dyn Fn(&str)) -> Result<usize> {
    let envelopes = e.read_outbox();
    let sent = e.push(&envelopes);
    e.pull();
    write(e, log);
    e.save()?;
    Ok(sent)
}

/// Rewrites Inbound.lua if its content changed. The game reads it at the next /reload or login.
/// The write goes to a temp file that is then renamed, so a /reload never reads half a file; if
/// the game holds the file at that moment, the next check tries again.
fn write(e: &mut Engine, log: &dyn Fn(&str)) {
    if let Err(err) = e.write_inbound(false) {
        log(&format!(
            "could not write Inbound.lua (will retry): {err:#}"
        ));
    }
}

fn waiting(e: &Engine) -> usize {
    e.state
        .outbox_ids
        .iter()
        .filter(|id| !e.state.delivered.contains_key(*id))
        .count()
}

/// Runs until `shared.stop()` is called. If the engine can't start (no WoW install yet, say),
/// the error goes into the status and it tries again every `retry`.
pub fn run(opts: &Opts, shared: &Shared, log: Arc<dyn Fn(&str) + Send + Sync>, retry: Duration) {
    let pull_every = opts.pull_every();
    shared.update(|s| {
        s.started_at = now();
        s.pull_every_secs = pull_every.as_secs();
        s.wow_path = wow::wow_path(opts.wow.as_deref()).display().to_string();
        s.plugins_path = opts.plugins_dir().display().to_string();
        s.data_path = opts.data_dir().display().to_string();
    });
    // While it can't start, it says why once (and again only when the reason changes).
    let quiet: Arc<dyn Fn(&str) + Send + Sync> = Arc::new(|_: &str| {});
    let mut last_err: Option<String> = None;
    loop {
        if shared.stopping() {
            return;
        }
        let setup_log = if last_err.is_some() {
            quiet.clone()
        } else {
            log.clone()
        };
        match opts.engine(setup_log) {
            Ok(mut e) => {
                if last_err.take().is_some() {
                    log(&format!("WoW found at {}", e.wow.display()));
                }
                shared.update(|s| {
                    s.running = true;
                    s.error = None;
                    s.error_at = None;
                });
                if let Err(err) = run_engine(&mut e, shared, &*log, pull_every) {
                    log(&format!("stopped: {err:#}"));
                    shared.update(|s| {
                        s.running = false;
                        s.error = Some(format!("{err:#}"));
                        s.error_at = Some(now());
                    });
                } else {
                    return;
                }
            }
            Err(err) => {
                let msg = format!("{err:#}");
                if last_err.as_deref() != Some(&msg) {
                    log(&format!("{msg}; trying again every {}s", retry.as_secs()));
                }
                last_err = Some(msg);
                shared.update(|s| {
                    s.running = false;
                    s.error = Some(format!("{err:#}"));
                    s.error_at = Some(now());
                });
            }
        }
        let until = Instant::now() + retry;
        while Instant::now() < until {
            if shared.stopping() || shared.take_sync_now() {
                break;
            }
            std::thread::sleep(TICK);
        }
    }
}

/// The loop proper, for an engine that started. Returns Ok when asked to stop.
pub fn run_engine(
    e: &mut Engine,
    shared: &Shared,
    log: &dyn Fn(&str),
    pull_every: Duration,
) -> Result<()> {
    log(&format!(
        "running; fetching replies after every /reload and every {}s",
        pull_every.as_secs()
    ));
    sync_once(e, log)?;
    let mut done = snapshot(e);
    let mut prev = done.clone();
    let mut prev_at = Instant::now();
    let mut running = wow::is_running(&e.wow);
    log(if running {
        "WoW is running"
    } else {
        "WoW is not running"
    });
    let publish = |e: &Engine, running: bool| {
        shared.update(|s| {
            s.wow_running = running;
            s.waiting = waiting(e);
            summarize(e, s);
        })
    };
    publish(e, running);
    let mut last_check = Instant::now();
    let mut last_pull = Instant::now();
    loop {
        if shared.stopping() {
            e.save()?;
            log("stopped");
            return Ok(());
        }
        std::thread::sleep(TICK);

        // SavedVariables changed and settled (unchanged for SETTLE): deliver the outbox, then
        // fetch replies right away so the next /reload shows them.
        let snap = snapshot(e);
        if snap != prev {
            prev = snap;
            prev_at = Instant::now();
        } else if snap != done && prev_at.elapsed() >= SETTLE {
            log("SavedVariables changed");
            if sync_once(e, log)? == 0 {
                log("nothing new to send");
            }
            last_pull = Instant::now();
            done = snapshot(e);
            publish(e, running);
        }

        if shared.take_sync_now() {
            log("sync requested");
            sync_once(e, log)?;
            last_pull = Instant::now();
            done = snapshot(e);
            publish(e, running);
        }

        if last_check.elapsed() >= GAME_CHECK {
            last_check = Instant::now();
            let now_running = wow::is_running(&e.wow);
            if running != now_running {
                log(if now_running {
                    "WoW started"
                } else {
                    "WoW closed"
                });
            }
            running = now_running;
            if last_pull.elapsed() >= pull_every {
                e.pull();
                last_pull = Instant::now();
            }
            write(e, log);
            e.save()?;
            publish(e, running);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &str) -> Vec<String> {
        s.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn parses_options_and_rest() {
        let o = Opts::parse(&args("run --pull-every 5 --plugins p --wow w")).unwrap();
        assert_eq!(o.rest, vec!["run"]);
        assert_eq!(o.pull_every(), Duration::from_secs(5));
        assert_eq!(o.plugins.unwrap(), PathBuf::from("p"));
        assert_eq!(o.wow.unwrap(), PathBuf::from("w"));
    }

    #[test]
    fn pull_every_defaults_and_floors() {
        assert_eq!(
            Opts::parse(&[]).unwrap().pull_every(),
            Duration::from_secs(PULL_EVERY_DEFAULT)
        );
        assert_eq!(
            Opts::parse(&args("--pull-every 0")).unwrap().pull_every(),
            Duration::from_secs(1)
        );
        assert!(Opts::parse(&args("--pull-every soon")).is_err());
        assert!(Opts::parse(&args("--wow")).is_err());
    }

    #[test]
    fn missing_wow_install_is_reported_and_stop_ends_the_loop() {
        let dir = tempfile::tempdir().unwrap();
        let opts = Opts {
            wow: Some(dir.path().join("nowhere")),
            data: Some(dir.path().join("data")),
            plugins: Some(dir.path().join("plugins")),
            ..Default::default()
        };
        let shared = Shared::new();
        let s2 = shared.clone();
        let t = std::thread::spawn(move || {
            run(&opts, &s2, Arc::new(|_: &str| {}), Duration::from_secs(60))
        });
        let start = Instant::now();
        while shared.status().error.is_none() && start.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(20));
        }
        let st = shared.status();
        assert!(!st.running);
        assert!(st.error.unwrap().contains("no WoW install"));
        shared.stop();
        t.join().unwrap();
    }
}
