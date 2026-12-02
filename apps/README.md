# apps/

- `desktop/`: the Tauri 2 app. `src/` is the React + Vite UI (plugin list, add from file, enable with consent, sign-in, sync status). `src-tauri/` is the Rust shell (window, tray, updater, keychain, OAuth loopback). Identifier `com.harmlessharm.uplink`.
- `web/`: the website at uplink.harmless.tools. Built so far: the landing page for addon developers (React + Vite, see `web/README.md`). Later: docs for addon authors, account settings, the plugin directory.
