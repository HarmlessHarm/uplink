# Developing Uplink

Status: 2026-12-01. Tooling is decided; no code exists yet. Commands marked *(planned)* start working once that part is built.

## Tools to install

| Tool | Version | For | Install |
|---|---|---|---|
| Git | any recent | everything | Clone outside `Program Files`, for example `C:\Users\<you>\Documents\WoW Forever\uplink` |
| Rust | stable (pinned in `rust-toolchain.toml`), with rustfmt and clippy | crates, desktop shell, ingest server | `rustup`; on Windows `rustup default stable-msvc` |
| Visual Studio Build Tools, "Desktop development with C++" | 2022 | Tauri on Windows (MSVC linker) | Visual Studio Installer |
| WebView2 runtime | | Tauri on Windows | Already on Windows 10/11 |
| webkit2gtk-4.1 + build deps | | Tauri on Linux only | see the Tauri prerequisites page |
| Node.js | 22 LTS | desktop UI, website, Better Auth service, TypeScript SDK | nodejs.org or `fnm` |
| npm | comes with Node | JS workspaces and root scripts | same as Emporion, so no extra package manager |
| Tauri CLI | 2.x | dev/build of the desktop app | `@tauri-apps/cli` as a dev dependency, run through npm |
| Lua | 5.1 | addon tests (WoW runs Lua 5.1) | `pip install hererocks` then `hererocks .lua -l5.1 -rlatest` (works on Windows, macOS and Linux, no admin) |
| busted | latest | addon unit tests | `.lua/bin/luarocks install busted` |
| luacheck | latest | Lua lint, with the WoW globals in `.luacheckrc` | `.lua/bin/luarocks install luacheck` |
| StyLua | 2.x | Lua formatting (`stylua.toml`) | `cargo install stylua` or the pre-commit hook |
| Docker Desktop (or Docker Engine) | | local Postgres 17 for the hosted service | docker.com |
| sqlx-cli | 0.8 | ingest migrations | `cargo install sqlx-cli --no-default-features --features rustls,postgres` |
| Python + uv | 3.12+ | Python SDK, pre-commit, hererocks | `pip install uv` or the uv installer |
| pre-commit | 4.x | git hooks | `uv tool install pre-commit`, then `pre-commit install` |
| WoW Forever client | | in-game testing | `C:\Program Files (x86)\World of Warcraft\_forever_` |

Editor (optional, recommended in `.vscode/extensions.json`): rust-analyzer, Tauri, Lua Language Server (sumneko) with Ketho's WoW API definitions, EditorConfig, Even Better TOML.

Linux in a Claude cloud session or CI covers everything except the game and the Windows installer.

### Windows notes

- In PowerShell, quote hererocks' flags: `hererocks .lua "--lua=5.1" "--luarocks=latest"`. Unquoted, `-l5.1` is split into `-l5` and `.1`.
- If LuaRocks fails with "couldn't run install.bat", the variable `NoDefaultCurrentDirectoryInExePath` is set (Claude Code sets it). Clear it for that shell (`Remove-Item Env:NoDefaultCurrentDirectoryInExePath`) and run hererocks again.
- The tools are `.lua\bin\busted.bat` and `.lua\bin\luacheck.bat`; `.lua\bin\activate.ps1` puts them on `PATH`. pre-commit's luacheck hook needs `luarocks` on `PATH`, so run hooks from an activated shell.
- The StyLua hook builds StyLua with cargo the first time (the prebuilt `stylua-github` hook has no Windows download for v2.1.0).
- If `pre-commit` isn't on `PATH` after `pip install --user pre-commit`, run it as `python -m pre_commit`.

## First-time setup

```
git clone https://github.com/HarmlessHarm/uplink && cd uplink
pre-commit install
hererocks .lua -l5.1 -rlatest && .lua/bin/luarocks install busted && .lua/bin/luarocks install luacheck
npm install                                        # npm workspaces; only apps/web so far
cp .env.example .env && docker compose up -d db    # Postgres on localhost:5433
```

`.lua/`, `.env`, `.dev-data/` and `target/` are gitignored.

## Root commands *(planned)*

As in Emporion, everything starts from npm scripts in the root `package.json`, so Windows needs no extra task runner.

| Command | Does |
|---|---|
| `npm run dev` | Tauri dev mode: Vite hot reload + the desktop app, rebuilt on Rust changes |
| `npm run dev:ui` | the desktop UI in a browser, against `uplink-cli` with fixtures |
| `npm run dev:web` | the website on :5174 (works today; also `build:web`, `preview:web`) |
| `npm run dev:server` | Postgres (compose) + auth service + ingest API, all local |
| `npm test` | `cargo test` + addon tests + schema tests + JS tests |
| `npm run test:addon` | `busted addon/tests` |
| `npm run lint` | clippy, luacheck, stylua --check, eslint, prettier --check |
| `npm run schema:check` | validate `schema/examples/*` against `schema/*.json` |
| `npm run addon:link` | junction `addon/Uplink` into your WoW AddOns folder (Windows) |
| `npm run build` | production Tauri build (installers in `target/release/bundle`) |

Dev and production never share data: dev runs use `UPLINK_DATA_DIR=.dev-data/`, the installed app uses `%APPDATA%\com.harmlessharm.uplink\`.

## Working on each part

### Hub addon (`addon/Uplink`)

- Tests run outside the game with busted on Lua 5.1 and a small WoW API mock in `addon/tests/mock/` (`GetServerTime`, `UnitGUID`, `C_Timer` absent on purpose, events). Emporion used Python + lupa; busted is the standard for Lua projects and lets plugin authors copy the setup.
- `/reload` re-runs Lua files; changes to the `.toc` or a new file need a full client restart.
- SavedVariables are written only on `/reload`, logout or a clean exit. Never edit them while the game runs.
- `## Interface:` must match the client (`/dump select(4, GetBuildInfo())`), currently `16001`.
- Link the repo into the game once (`scripts/addon-link.ps1`, planned; same junction approach as Emporion's `docs/development.md`).

### Schemas (`schema/`)

- JSON Schema 2020-12. Every change gets example files in `schema/examples/valid/` and `schema/examples/invalid/`.
- Published versions are immutable. A breaking change is a new file (`manifest-v2.json`), never an edit.
- Rust (`uplink-protocol`) and TypeScript types are tested against the examples so the three can't drift.

### Desktop app (`apps/desktop`)

- Same Tauri 2 model as Emporion: Rust side in `src-tauri`, UI in the system WebView, capabilities listed in `src-tauri/capabilities/*.json`.
- The UI is deliberately small: plugin list, add from file, enable/disable with a consent screen, sign-in, sync status and errors.
- Secrets: refresh token in the OS keychain (`keyring` crate), never in files or logs.
- Updater: Tauri updater plugin with a public key compiled in; releases come from GitHub Releases (`latest.json`).

### Hosted service (`server/`)

- `docker compose up -d db` gives Postgres 17 on `localhost:5433` (5433 so it doesn't collide with a local Postgres). Production uses Neon.
- `server/auth`: Better Auth with `generic-oauth` (Battle.net), Discord, `jwt` (EdDSA, JWKS at `/.well-known/jwks.json`) and `oauth-provider`. Needs Battle.net and Discord client ids/secrets in `.env`; create dev clients with redirect `http://localhost:3000/api/auth/callback/<provider>`.
- `server/ingest`: axum, sqlx with compile-time checked queries, migrations in `server/ingest/migrations/` (numbered, the only schema definition, like Emporion).
- One database, two schemas: `auth` (Better Auth's tables) and `ingest`.
- Hosting: `auth.uplink.harmless.tools` and `api.uplink.harmless.tools`; the website at `uplink.harmless.tools`.

### SDKs (`sdk/`)

Each SDK does three things only: envelope types, JWT verification against our JWKS (`iss`, `aud`, `exp`), and dedupe on message `id`. Each has a 20-line example in its README.

## Git hooks (pre-commit)

`.pre-commit-config.yaml` runs on staged files: whitespace and line endings, JSON/YAML/TOML syntax, large files, merge markers, secret scan (gitleaks), StyLua, luacheck, rustfmt. Slow checks (clippy, tests) run in CI only. Run everything by hand with `pre-commit run --all-files`.

## CI (GitHub Actions) *(planned)*

| Workflow | When | Does |
|---|---|---|
| `ci.yml` | every push and PR | pre-commit; `cargo fmt --check`, `clippy -D warnings`, `cargo test` on Ubuntu and Windows; busted + luacheck on Lua 5.1; schema examples; UI/website lint, typecheck, build; auth service typecheck + tests against a Postgres service container |
| `release.yml` | tag `app-v*` | `tauri-apps/tauri-action`: Windows and macOS installers, updater signature, `latest.json`, GitHub Release |
| `addon-release.yml` | tag `addon-v*` | zip `addon/Uplink`, attach to a GitHub Release (the app installs from it) |
| `deploy.yml` | later | build and deploy the auth and ingest containers |

Secrets the release needs: `TAURI_SIGNING_PRIVATE_KEY` and its password; later Windows code signing and an Apple Developer ID (both cost money; unsigned builds work with OS warnings).

## Working with Claude on this repo

Cloud sessions run on Linux without the game. They can run the Rust tests, addon tests, schema checks, the UIs and the server with Docker. Anything that needs the game, the Windows build or real SavedVariables runs on Harm's PC, through the approved folders or a Remote Control session.
