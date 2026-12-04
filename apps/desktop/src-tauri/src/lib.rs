//! Uplink desktop: the same sync loop as `uplink run`, with a tray icon and a small window.
//!
//! The loop runs on its own thread (`uplink_core::app::run`). The tray menu shows whether it runs,
//! whether WoW runs, when it last sent and fetched, and the last error; it can open the window,
//! sync right away and quit. Closing the window hides it; Uplink keeps running in the tray.
//! What the loop logs goes to the window and to `uplink.log` in the data folder.
//!
//! Takes the same options as `uplink run` (`--wow`, `--plugins`, `--data`, `--pull-every`), plus
//! `--hidden` to start in the tray without showing the window.

use std::collections::VecDeque;
use std::io::Write;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use uplink_core::app::{self, Opts, Shared, Status};
use uplink_core::sync::now;

/// Lines kept for the window.
const LOG_LINES: usize = 1000;
/// `uplink.log` starts over when it is bigger than this at start.
const LOG_FILE_MAX: u64 = 1024 * 1024;
/// How often the loop retries when it can't start (no WoW install yet, say).
const RETRY: Duration = Duration::from_secs(10);
const TRAY_REFRESH: Duration = Duration::from_secs(2);

static TRAY_ICON: &[u8] = include_bytes!("../icons/tray.png");
static TRAY_ICON_ERROR: &[u8] = include_bytes!("../icons/tray-error.png");

/// The log: numbered lines in memory for the window, and a file for later.
struct LogBook {
    lines: VecDeque<(u64, String)>,
    next: u64,
    file: Option<std::fs::File>,
}

impl LogBook {
    fn open(data: &Path) -> LogBook {
        let path = data.join("uplink.log");
        let file = std::fs::create_dir_all(data).ok().and_then(|_| {
            let big = std::fs::metadata(&path)
                .map(|m| m.len() > LOG_FILE_MAX)
                .unwrap_or(false);
            std::fs::OpenOptions::new()
                .create(true)
                .append(!big)
                .write(true)
                .truncate(big)
                .open(&path)
                .ok()
        });
        LogBook {
            lines: VecDeque::new(),
            next: 0,
            file,
        }
    }

    fn push(&mut self, msg: &str) {
        let at = now();
        if let Some(f) = &mut self.file {
            let _ = writeln!(f, "{at} {msg}");
        }
        self.lines.push_back((self.next, format!("{at} {msg}")));
        self.next += 1;
        while self.lines.len() > LOG_LINES {
            self.lines.pop_front();
        }
    }
}

struct AppState {
    shared: Arc<Shared>,
    log: Arc<Mutex<LogBook>>,
    worker: Mutex<Option<std::thread::JoinHandle<()>>>,
}

#[derive(serde::Serialize)]
struct LogLine {
    n: u64,
    at: i64,
    text: String,
}

#[tauri::command]
fn status(state: tauri::State<AppState>) -> Status {
    state.shared.status()
}

/// Log lines numbered `since` and later (all kept lines when `since` is 0).
#[tauri::command]
fn log_since(state: tauri::State<AppState>, since: u64) -> Vec<LogLine> {
    let book = state.log.lock().unwrap();
    book.lines
        .iter()
        .filter(|(n, _)| *n >= since)
        .map(|(n, line)| {
            let (at, text) = line.split_once(' ').unwrap_or(("0", line));
            LogLine {
                n: *n,
                at: at.parse().unwrap_or(0),
                text: text.to_string(),
            }
        })
        .collect()
}

#[tauri::command]
fn sync_now(state: tauri::State<AppState>) {
    state.shared.sync_now();
}

#[tauri::command]
fn quit(app: AppHandle) {
    shutdown(&app);
}

fn show_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    let built = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("Uplink")
        .inner_size(560.0, 640.0)
        .min_inner_size(420.0, 360.0)
        .build();
    if let Err(e) = built {
        eprintln!("[uplink] could not open the window: {e}");
    }
}

/// Stops the loop (waits a moment for it to save), then exits.
fn shutdown(app: &AppHandle) {
    let state = app.state::<AppState>();
    state.shared.stop();
    if let Some(t) = state.worker.lock().unwrap().take() {
        let until = Instant::now() + Duration::from_secs(3);
        while !t.is_finished() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    app.exit(0);
}

/// "just now", "4 min ago", "2 h ago", "3 days ago".
fn ago(at: Option<i64>, now: i64) -> String {
    let Some(at) = at else {
        return "not yet".into();
    };
    let d = (now - at).max(0);
    match d {
        0..=59 => "just now".into(),
        60..=3599 => format!("{} min ago", d / 60),
        3600..=86_399 => format!("{} h ago", d / 3600),
        _ => format!("{} days ago", d / 86_400),
    }
}

fn shorten(s: &str, max: usize) -> String {
    let s = s.replace('\n', " ");
    if s.chars().count() <= max {
        return s;
    }
    let mut out: String = s.chars().take(max - 1).collect();
    out.push('…');
    out
}

/// The tray's status lines: running, WoW, sent, fetched, error.
fn tray_lines(s: &Status, now: i64) -> [String; 5] {
    let running = if s.running {
        "Uplink is running".to_string()
    } else if s.error.is_some() {
        "Uplink can't start yet".to_string()
    } else {
        "Uplink is starting".to_string()
    };
    let wow = if s.wow_running {
        "WoW is running"
    } else {
        "WoW is not running"
    };
    let sent = match s.waiting {
        0 => format!("Sent: {}", ago(s.last_sent_at, now)),
        n => format!("Sent: {} ({n} waiting)", ago(s.last_sent_at, now)),
    };
    let fetched = format!("Fetched: {}", ago(s.last_fetched_at, now));
    let error = match &s.error {
        Some(e) => format!("Problem: {}", shorten(e, 60)),
        None => "No problems".to_string(),
    };
    [running, wow.to_string(), sent, fetched, error]
}

fn tooltip(s: &Status, now: i64) -> String {
    let [running, _, sent, fetched, _] = tray_lines(s, now);
    match &s.error {
        Some(_) => format!("{running}\n{sent}\nSomething needs attention"),
        None => format!("{running}\n{sent}\n{fetched}"),
    }
}

fn setup_tray(app: &tauri::App) -> tauri::Result<()> {
    let info: Vec<MenuItem<tauri::Wry>> = (0..5)
        .map(|i| MenuItem::with_id(app, format!("info{i}"), "…", false, None::<&str>))
        .collect::<tauri::Result<_>>()?;
    let open = MenuItem::with_id(app, "open", "Open Uplink", true, None::<&str>)?;
    let sync = MenuItem::with_id(app, "sync", "Sync now", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Uplink", true, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(
        app,
        &[
            &info[0], &info[1], &info[2], &info[3], &info[4], &sep1, &open, &sync, &sep2, &quit,
        ],
    )?;
    let normal = Image::from_bytes(TRAY_ICON)?;
    let problem = Image::from_bytes(TRAY_ICON_ERROR)?;
    let tray = TrayIconBuilder::with_id("uplink")
        .icon(normal.clone())
        .tooltip("Uplink")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show_window(app),
            "sync" => app.state::<AppState>().shared.sync_now(),
            "quit" => shutdown(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_window(tray.app_handle());
            }
        })
        .build(app)?;

    // Keep the menu text, tooltip and icon current.
    let shared = app.state::<AppState>().shared.clone();
    std::thread::spawn(move || {
        let mut had_error = None;
        loop {
            if shared.stopping() {
                return;
            }
            let s = shared.status();
            let t = now();
            for (item, text) in info.iter().zip(tray_lines(&s, t)) {
                let _ = item.set_text(text);
            }
            let _ = tray.set_tooltip(Some(tooltip(&s, t)));
            let has_error = s.error.is_some();
            if had_error != Some(has_error) {
                let _ = tray.set_icon(Some(if has_error {
                    problem.clone()
                } else {
                    normal.clone()
                }));
                had_error = Some(has_error);
            }
            std::thread::sleep(TRAY_REFRESH);
        }
    });
    Ok(())
}

pub fn run() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opts = match Opts::parse(&args) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("error: {e:#}");
            std::process::exit(2);
        }
    };
    let hidden = opts.rest.iter().any(|a| a == "--hidden");

    let shared = Shared::new();
    let book = Arc::new(Mutex::new(LogBook::open(&opts.data_dir())));
    let sink = book.clone();
    let log: Arc<dyn Fn(&str) + Send + Sync> = Arc::new(move |m: &str| {
        // Visible in `npm run dev` and when started from a terminal in debug builds.
        eprintln!("[uplink] {m}");
        sink.lock().unwrap().push(m);
    });

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            // A second start (double-click while it runs) just shows the window: two copies would
            // both write Inbound.lua.
            show_window(app);
        }))
        .invoke_handler(tauri::generate_handler![status, log_since, sync_now, quit])
        .setup(move |app| {
            let worker = {
                let shared = shared.clone();
                let log = log.clone();
                std::thread::Builder::new()
                    .name("uplink-sync".into())
                    .spawn(move || app::run(&opts, &shared, log, RETRY))?
            };
            app.manage(AppState {
                shared,
                log: book,
                worker: Mutex::new(Some(worker)),
            });
            setup_tray(app)?;
            if !hidden {
                show_window(app.handle());
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building the Uplink app");

    app.run(|app, event| match event {
        // Closing the window hides it; Uplink keeps running in the tray.
        RunEvent::WindowEvent {
            label,
            event: WindowEvent::CloseRequested { api, .. },
            ..
        } if label == "main" => {
            api.prevent_close();
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.hide();
            }
        }
        // No window open is not a reason to exit: the tray icon stays.
        RunEvent::ExitRequested {
            code: None, api, ..
        } => api.prevent_exit(),
        _ => {}
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ago_reads_naturally() {
        assert_eq!(ago(None, 100), "not yet");
        assert_eq!(ago(Some(100), 130), "just now");
        assert_eq!(ago(Some(0), 4 * 60 + 5), "4 min ago");
        assert_eq!(ago(Some(0), 2 * 3600), "2 h ago");
        assert_eq!(ago(Some(0), 3 * 86_400), "3 days ago");
        assert_eq!(ago(Some(200), 100), "just now");
    }

    #[test]
    fn tray_lines_show_waiting_and_problems() {
        let s = Status {
            running: true,
            waiting: 2,
            last_sent_at: Some(0),
            error: Some("uplink-test: relay said 500".into()),
            ..Default::default()
        };
        let lines = tray_lines(&s, 120);
        assert_eq!(lines[0], "Uplink is running");
        assert_eq!(lines[2], "Sent: 2 min ago (2 waiting)");
        assert_eq!(lines[3], "Fetched: not yet");
        assert_eq!(lines[4], "Problem: uplink-test: relay said 500");
    }

    #[test]
    fn long_errors_are_cut() {
        let s = shorten(&"x".repeat(100), 10);
        assert_eq!(s.chars().count(), 10);
        assert!(s.ends_with('…'));
    }

    #[test]
    fn log_book_keeps_numbered_lines() {
        let dir = std::env::temp_dir().join(format!("uplink-logbook-{}", std::process::id()));
        let mut b = LogBook::open(&dir);
        for i in 0..(LOG_LINES + 5) {
            b.push(&format!("line {i}"));
        }
        assert_eq!(b.lines.len(), LOG_LINES);
        assert_eq!(b.lines.front().unwrap().0, 5);
        drop(b);
        assert!(std::fs::read_to_string(dir.join("uplink.log"))
            .unwrap()
            .contains("line 0"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
