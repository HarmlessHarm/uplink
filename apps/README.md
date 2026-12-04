# apps/

- `desktop/`: the Tauri 2 app. `src/` is the React + Vite UI: today the status, plugins and log; later add from file, enable with consent, sign-in. `src-tauri/` is the Rust shell: the sync loop on a thread, the tray icon and the window; later updater, keychain, OAuth loopback. Identifier `com.harmlessharm.uplink`. Icons in `src-tauri/icons` (`icon.svg` and `tray-error.svg` are the sources; the rest is generated with `npx tauri icon`).
- `web/`: the website at uplink.harmless.tools. Built so far: the landing page for addon developers (React + Vite, see `web/README.md`). Later: docs for addon authors, account settings, the plugin directory.
