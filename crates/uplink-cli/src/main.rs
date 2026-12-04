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
use std::path::Path;
use std::sync::Arc;
use uplink_core::app::{self, Opts, Shared};
use uplink_core::sync::{load_manifest, now, Engine};
use uplink_core::wow;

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

fn log_arc() -> Arc<dyn Fn(&str) + Send + Sync> {
    Arc::new(log)
}

fn engine(o: &Opts) -> Result<Engine> {
    o.engine(log_arc())
}

fn run(o: &Opts) -> Result<()> {
    let mut e = engine(o)?;
    log("press Ctrl+C to stop (or use the Uplink desktop app, which has a tray icon)");
    app::run_engine(&mut e, &Shared::default(), &log, o.pull_every())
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
    let o = Opts::parse(args)?;
    let cmd = o.rest.first().map(String::as_str).unwrap_or("run");
    match cmd {
        "run" => run(&o),
        "sync" => app::sync_once(&mut engine(&o)?, &log).map(|_| ()),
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
