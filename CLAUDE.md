# Uplink

Uplink lets World of Warcraft: Forever addons talk to the outside world. A hub addon (`Uplink`) collects what addons want to send into SavedVariables; a Rust + Tauri desktop app reads it, pushes it to the addon author's server or our hosted service, pulls data back and writes it to `Inbound.lua`, which the game reads at the next `/reload` or login. Addons that plug in are called **plugins** and are described by declarative JSON manifests; the future marketplace is the **plugin directory**. We dropped the names "Gizmos" and "the Workshop" (2026-12-01): don't bring them back in code, docs or copy. Open source; the game is Blizzard's official Classic+, not a private server.

**Read [docs/architecture.md](docs/architecture.md) before changing structure, schemas, protocol or auth**, [docs/structure.md](docs/structure.md) for the repo map and [docs/development.md](docs/development.md) for tooling.

## Current state

- Design and scaffolding (2026-12-01). Docs, icons, tooling config. Folders have READMEs that describe what goes in them.
- Phase 1 first version (2026-12-02): hub addon `addon/Uplink`, the app without a window (`crates/uplink-cli`, `uplink.exe`), `uplink-core`, `uplink-protocol`, a test relay (`server/ingest`, files, no sign-in) and manifest v1 schemas. Plan and results in [docs/two-way-pipe.md](docs/two-way-pipe.md). No sign-in, no Postgres yet.
- Desktop app (2026-12-04): `apps/desktop`, Tauri 2. The same run loop as `uplink run` (`uplink_core::app`), with a tray icon (status, Open Uplink, Sync now, Quit) and a small React window (status, plugins, log). Closing the window keeps it in the tray. Takes the same options as `uplink run`, plus `--hidden`. The exe is `uplink-desktop.exe`, shipped as `Uplink.exe` (it can't sit next to the console `uplink.exe` on Windows). Log also in `uplink.log` in the data folder.
- `addon/UplinkTest`: internal test addon and dashboard for Uplink (`/ult`), see [docs/uplink-test.md](docs/uplink-test.md). Phase 0's gossip test (results in [docs/gossip-test.md](docs/gossip-test.md)) is on branch `claude/gossip-test`; in-game gossip belongs to the plugin (Cooldown Bazaar, on AceComm), not the hub (decided 2026-12-04).
- `apps/web`: the landing page for addon developers (React + Vite, static). Copy lives in `apps/web/src/content.js`. It is aimed at addon developers only for now.
- Sister project: Emporion (github.com/HarmlessHarm/emporion), same Rust/Tauri/npm conventions. Mirror it unless there is a reason not to.

## Rules

- **No automation that breaks Blizzard's rules.** The hub addon never buys, posts, cancels, sends mail, or acts on a timer. Data moves only at login, `/reload` and logout. Do not propose otherwise.
- **No plugin code runs in the app.** Manifests are data, validated against `schema/manifest-v1.json`. A manifest can only reach hosts in its `permissions.network`, HTTPS only (except `127.0.0.1` for local dev).
- **The app never installs or changes addons while WoW is running**, and never touches addons it didn't install. The one exception is `Inbound.lua`, which it may rewrite at any time (temp file + rename, so a `/reload` never reads half a file); the game reads it at the next `/reload` or login. Decided 2026-12-02, after Forever proved to re-read addon files on `/reload`.
- **Published schemas are immutable.** Breaking change = new versioned file. Server API changes keep `/v1` backward compatible. Server schema changes go through numbered migrations.
- **Privacy by default:** pairwise `sub` per plugin, BattleTag only when the user opts in, store the minimum. Tokens: access token in memory, refresh token in the OS keychain, never in logs.
- **Examples use the generic "AH addon"** (`ah-addon`, `api.ah-addon.example`), not real third-party addons.
- **Avoid Blizzard-coined words** in names and copy (Mekgineer, Gadgetzan, Arclight, Gnomeregan). Gnome/goblin engineering flavour is welcome otherwise.
- **Never commit** real SavedVariables, account folder names, character names, BattleTags or secrets. `.env` is gitignored; `.env.example` holds names only.
- **Images and diagrams in the repo keep one stable name** (no `-vN`); git holds their history. Numbered `-vN` drafts for comparing versions live in the project files, not here.

## Commands

```
npm install            # npm workspaces (apps/web, apps/desktop)
npm run dev:web        # landing page on :5174
npm run build:web      # static build in apps/web/dist
pre-commit run --all-files
npm run addon:deploy   # Windows: copy addon/Uplink and addon/UplinkTest into the WoW Forever AddOns folder
npm test               # cargo test + luacheck on the addons
npm run test:sim       # two simulated players: real addons (Lua 5.1 via lupa), app and relay
npm run dev:relay      # test relay on 127.0.0.1:8787
npm run dev            # the desktop app (tray + window) in Tauri dev mode, examples/uplink-test, fetching every 5 s
npm run build          # the desktop app without an installer: target/release/uplink-desktop(.exe)
npm run dev:ui         # the desktop window in a browser with sample data (layout work only)
npm run dev:uplink     # the console app (uplink.exe run) with examples/uplink-test as its plugins folder, fetching every 5 s
npm run package:test   # tester zip in .dev-data/dist (app, manifest for the VPS relay, both addons)
```

The other planned root commands are in [docs/development.md](docs/development.md#root-commands-planned).
