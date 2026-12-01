# apps/

- `desktop/`: the Tauri 2 app. `src/` is the React + Vite UI (Gizmo list, add from file, enable with consent, sign-in, sync status). `src-tauri/` is the Rust shell (window, tray, updater, keychain, OAuth loopback). Identifier `com.harmlessharm.uplink`.
- `web/`: the website at uplink.harmless.tools: landing page with gnome/goblin engineering flavour, docs for Gizmo authors, account settings, later the Workshop. Later.
