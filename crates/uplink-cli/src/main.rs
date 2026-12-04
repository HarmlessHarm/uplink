//! `uplink`: the Uplink app without a window (Phase 1).
//!
//!   uplink run       keep running: deliver the outbox after every /reload or logout, fetch inbound
//!                    data at start, after every /reload or logout and every --pull-every seconds, and rewrite
//!                    Inbound.lua when it changed (the game reads it at the next /reload or login)
//!   uplink sync      do all of that once and exit
//!   uplink status    what is installed, waiting and delivered
//!   uplink inbound   print the Inbound.lua the app would write
//!   uplink validate <manifest.json>...
//!
//! Options: --wow <flavor folder>   (default: UPLINK_WOW_PATH, else the standard _forever_ path)
//!          --plugins <folder>      manifests (default: "plugins" next to uplink.exe, else in the data folder)
//!          --data <folder>         state (default: UPLINK_DATA_DIR, else %APPDATA%\com.harmlessharm.uplink)
//!          --pull-every <seconds>  how often `run` fetches inbound data (default 900)

use anyhow::{bail, Result};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};
use uplink_core::sync::{data_dir, load_manifest, load_manifests, now, Engine};
use uplink_core::wow;

const TICK: Duration = Duration::from_secs(2);
const GAME_CHECK: Duration = Duration::from_secs(1);
const PULL_EVERY_DEFAULT: u64 = 15 * 60;

fn stamp() -> String {
    let secs = now();
    // Local time without a time zone crate: good enough for a console log.
    let offset = local_offset_secs();
    let t = secs + offset;
    let (h, m, s) = ((t / 3600) % 24, (t / 60) % 60, t % 60);
    format!("{h:02}:{m:02}:{s:02}")
}

#[cfg(windows)]
fn local_offset_secs() -> i64 {
    #[repr(C)]
    struct SystemTimeW([u16; 8]);
    #[repr(C)]
    struct Tzi {
        bias: i32,
        standard_name: [u16; 32],
        standard_date: SystemTimeW,
        standard_bias: i32,
        daylight_name: [u16; 32],
        daylight_date: SystemTimeW,
        daylight_bias: i32,
    }
    extern "system" {
        fn GetTimeZoneInformation(tzi: *mut Tzi) -> u32;
    }
    let mut tzi: Tzi = unsafe { std::mem::zeroed() };
    let r = unsafe { GetTimeZoneInformation(&mut tzi) };
    let bias = match r {
        2 => tzi.bias + tzi.daylight_bias,
        1 => tzi.bias + tzi.standard_bias,
        _ => tzi.bias,
    };
    -(bias as i64) * 60
}

#[cfg(not(windows))]
fn local_offset_secs() -> i64 {
    0
}

fn log(msg: &str) {
    println!("{} {msg}", stamp());
}

struct Opts {
    wow: Option<PathBuf>,
    plugins: Option<PathBuf>,
    data: Option<PathBuf>,
    pull_every: Option<u64>,
    rest: Vec<String>,
}

fn parse_args(args: &[String]) -> Result<Opts> {
    let mut o = Opts {
        wow: None,
        plugins: None,
        data: None,
        pull_every: None,
        rest: Vec::new(),
    };
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        let mut value = |name: &str| -> Result<PathBuf> {
            i += 1;
            args.get(i)
                .map(PathBuf::from)
                .ok_or_else(|| anyhow::anyhow!("{name} needs a value"))
        };
        match a.as_str() {
            "--wow" => o.wow = Some(value("--wow")?),
            "--plugins" => o.plugins = Some(value("--plugins")?),
            "--data" => o.data = Some(value("--data")?),
            "--pull-every" => {
                let v = value("--pull-every")?;
                let secs: u64 = v
                    .to_string_lossy()
                    .parse()
                    .map_err(|_| anyhow::anyhow!("--pull-every needs a number of seconds"))?;
                o.pull_every = Some(secs.max(1));
            }
            _ => o.rest.push(a.clone()),
        }
        i += 1;
    }
    Ok(o)
}

fn plugins_dir(arg: Option<&Path>, data: &Path) -> PathBuf {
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

fn engine(o: &Opts) -> Result<Engine> {
    let wow = wow::wow_path(o.wow.as_deref());
    let data = data_dir(o.data.as_deref());
    let plugins_dir = plugins_dir(o.plugins.as_deref(), &data);
    log(&format!("WoW: {}", wow.display()));
    log(&format!("plugins: {}", plugins_dir.display()));
    log(&format!("data: {}", data.display()));
    if !wow.join("Interface").is_dir() {
        bail!(
            "no WoW install at {} (pass --wow or set UPLINK_WOW_PATH)",
            wow.display()
        );
    }
    let plugins = load_manifests(&plugins_dir, &log);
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
    Engine::new(wow, data, plugins, Box::new(log))
}

fn sync_once(e: &mut Engine) -> Result<()> {
    let envelopes = e.read_outbox();
    e.push(&envelopes);
    e.pull();
    write(e);
    e.save()
}

/// Rewrites Inbound.lua if its content changed. The game reads it at the next /reload or login.
/// The write goes to a temp file that is then renamed, so a /reload never reads half a file; if
/// the game holds the file at that moment, the next check tries again.
fn write(e: &mut Engine) {
    if let Err(err) = e.write_inbound(false) {
        log(&format!(
            "could not write Inbound.lua (will retry): {err:#}"
        ));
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

fn run(e: &mut Engine, pull_every: Duration) -> Result<()> {
    log(&format!(
        "running; fetching replies after every /reload and every {}s; press Ctrl+C to stop",
        pull_every.as_secs()
    ));
    sync_once(e)?;
    let mut done = snapshot(e);
    let mut prev = done.clone();
    let mut running = wow::is_running(&e.wow);
    log(if running {
        "WoW is running"
    } else {
        "WoW is not running"
    });
    let mut last_check = Instant::now();
    let mut last_pull = Instant::now();
    loop {
        std::thread::sleep(TICK);
        // SavedVariables changed and settled (same twice in a row): deliver the outbox, then fetch
        // replies right away so the next /reload shows them.
        let snap = snapshot(e);
        if snap == prev && snap != done {
            log("SavedVariables changed");
            let envelopes = e.read_outbox();
            if e.push(&envelopes) == 0 {
                log("nothing new to send");
            }
            e.pull();
            last_pull = Instant::now();
            write(e);
            done = snapshot(e);
            e.save()?;
        }
        prev = snap;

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
            write(e);
            e.save()?;
        }
    }
}

fn status(e: &mut Engine) -> Result<()> {
    let envelopes = e.read_outbox();
    let waiting = envelopes
        .iter()
        .filter(|m| !e.state.delivered.contains_key(&m.id))
        .count();
    log(&format!(
        "outbox: {} message(s) in SavedVariables, {waiting} not delivered yet, {} delivered and waiting for the game to read the ack",
        envelopes.len(),
        e.acks().len()
    ));
    for (id, i) in &e.state.inbound {
        log(&format!(
            "inbound {id}: fetched {}s ago",
            now() - i.fetched_at
        ));
    }
    match e.state.written_at {
        Some(at) => log(&format!("Inbound.lua last written {}s ago", now() - at)),
        None => log("Inbound.lua not written yet"),
    }
    log(&format!("WoW running: {}", wow::is_running(&e.wow)));
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Err(e) = real_main(&args) {
        eprintln!("error: {e:#}");
        if args.is_empty() {
            // Started by double-click: keep the window open so the error can be read.
            eprintln!("press Enter to close");
            let _ = std::io::stdin().read_line(&mut String::new());
        }
        std::process::exit(1);
    }
}

fn real_main(args: &[String]) -> Result<()> {
    let o = parse_args(args)?;
    let cmd = o.rest.first().map(String::as_str).unwrap_or("run");
    match cmd {
        "run" => run(
            &mut engine(&o)?,
            Duration::from_secs(o.pull_every.unwrap_or(PULL_EVERY_DEFAULT)),
        ),
        "sync" => sync_once(&mut engine(&o)?),
        "status" => status(&mut engine(&o)?),
        "inbound" => {
            let mut e = engine(&o)?;
            e.read_outbox();
            print!("{}", e.render_inbound(now()));
            Ok(())
        }
        "validate" => {
            let mut bad = 0;
            for f in &o.rest[1..] {
                match load_manifest(Path::new(f)) {
                    Ok(m) => println!("{f}: ok ({} {})", m.id, m.version),
                    Err(e) => {
                        bad += 1;
                        println!("{f}: {e:#}");
                    }
                }
            }
            if bad > 0 {
                bail!("{bad} invalid manifest(s)");
            }
            Ok(())
        }
        "help" | "-h" | "--help" => {
            println!("{}", include_str!("help.txt"));
            Ok(())
        }
        other => bail!("unknown command {other}; try `uplink help`"),
    }
}
