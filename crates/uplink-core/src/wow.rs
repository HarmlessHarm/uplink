//! Where WoW Forever keeps things, and whether it is running.

use std::path::{Path, PathBuf};

pub const DEFAULT_WOW_PATH: &str = r"C:\Program Files (x86)\World of Warcraft\_forever_";

/// The flavor folder (holding `Interface` and `WTF`): the argument, else `UPLINK_WOW_PATH`, else
/// the default install path.
pub fn wow_path(arg: Option<&Path>) -> PathBuf {
    if let Some(p) = arg {
        return p.to_path_buf();
    }
    if let Ok(p) = std::env::var("UPLINK_WOW_PATH") {
        if !p.trim().is_empty() {
            return PathBuf::from(p);
        }
    }
    PathBuf::from(DEFAULT_WOW_PATH)
}

/// `WTF/Account/<account>/SavedVariables/<file>` for every account folder that has it.
pub fn saved_variables_files(wow: &Path, file: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(accounts) = std::fs::read_dir(wow.join("WTF").join("Account")) else {
        return out;
    };
    for entry in accounts.flatten() {
        let p = entry.path().join("SavedVariables").join(file);
        if p.is_file() {
            out.push(p);
        }
    }
    out.sort();
    out
}

/// Where the app writes the hub addon's inbound data.
pub fn inbound_path(wow: &Path) -> PathBuf {
    wow.join("Interface")
        .join("AddOns")
        .join("Uplink")
        .join("Inbound.lua")
}

/// Process names of the WoW client.
const CLIENT_EXES: &[&str] = &["wow.exe", "wowclassic.exe", "wow-64.exe", "wow"];

/// True when a WoW client from this flavor folder is running (its exe lives inside `wow`).
/// A client whose path can't be read counts as running, so nothing is written by mistake.
pub fn is_running(wow: &Path) -> bool {
    !client_pids(wow).is_empty()
}

/// Process ids of game clients started from inside `wow`, sorted. A changed list while the game
/// stays "running" means it was closed and started again between two checks.
pub fn client_pids(wow: &Path) -> Vec<u32> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    let mut sys = System::new();
    sys.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().with_exe(UpdateKind::Always),
    );
    let root = normalize(wow);
    let mut pids: Vec<u32> = sys
        .processes()
        .iter()
        .filter(|(_, p)| {
            let name = p.name().to_string_lossy().to_ascii_lowercase();
            if !CLIENT_EXES.contains(&name.as_str()) {
                return false;
            }
            match p.exe() {
                Some(exe) if !exe.as_os_str().is_empty() => normalize(exe).starts_with(&root),
                _ => true,
            }
        })
        .map(|(pid, _)| pid.as_u32())
        .collect();
    pids.sort_unstable();
    pids
}

fn normalize(p: &Path) -> String {
    let full = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let s = full
        .to_string_lossy()
        .replace('/', "\\")
        .to_ascii_lowercase();
    s.trim_start_matches(r"\\?\")
        .trim_end_matches('\\')
        .to_string()
        + "\\"
}
