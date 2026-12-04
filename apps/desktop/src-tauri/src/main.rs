// No console window on Windows in release builds; the tray icon and the window replace it.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    uplink_desktop_lib::run()
}
