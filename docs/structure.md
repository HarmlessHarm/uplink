# Repository structure

Status: 2026-12-01. Only the docs, the icons and the tooling config exist. Every other folder holds a README that says what will go there.

One monorepo, like Emporion: Rust crates share one Cargo workspace, JavaScript packages share one npm workspace, the addon and the schemas sit beside them. Each part can still be versioned and released on its own.

```
uplink/
├── CLAUDE.md                  goal, rules and pointers; read first
├── README.md                  what Uplink is, for players and developers
├── CONTRIBUTING.md            branches, commits, reviews, licensing of contributions
├── LICENSE-MIT, LICENSE-APACHE
├── Cargo.toml                 Rust workspace                                  (planned)
├── package.json               npm workspace + root dev scripts                (planned)
├── compose.yaml               local Postgres (later also auth + ingest containers)
├── .env.example               variables the hosted service reads locally
├── rust-toolchain.toml, rustfmt.toml, stylua.toml, .luacheckrc, .editorconfig
├── .pre-commit-config.yaml
│
├── docs/
│   ├── architecture.md        the design (draft v2) with the decisions
│   ├── roadmap.md             the phases and when each is done
│   ├── structure.md           this file
│   ├── development.md         tooling, loops, CI
│   ├── glossary.md            Uplink words: plugin, plugin directory, pillars, envelope
│   └── diagrams/              session timeline and solution outline (latest exports)
│
├── assets/
│   └── icons/                 app icon, brass and arcane (v10); app icon sizes are generated from these
│
├── addon/
│   ├── Uplink/                the hub addon, exactly as it goes into Interface/AddOns
│   │   ├── Uplink.toc
│   │   ├── Uplink.lua         Register / Send / GetInbound / OnInbound, outbox, ack pruning, status API
│   │   └── Inbound.lua        written by the app; the repo ships an empty stub
│   └── tests/                 busted specs with a mocked WoW API
│
├── schema/                    the public contract, published at uplink.harmless.tools/schema/
│   ├── manifest-v1.json       plugin manifest
│   ├── envelope-v1.json       outbox / push message envelope
│   ├── inbound-v1.json        what a pull endpoint may return
│   └── examples/              valid and invalid manifests, used as tests
│
├── crates/                    Rust, one Cargo workspace
│   ├── uplink-protocol/       envelope, ack, manifest types (serde); shared by app, server and the Rust SDK
│   ├── uplink-core/           manifest validation, SavedVariables parser, Lua↔JSON rules, Inbound.lua writer,
│   │                          SQLite outbox queue, SavedVariables watcher, addon installer
│   ├── uplink-sync/           push/pull worker: reqwest + rustls, retries, ETags, circuit breaker, token refresh
│   └── uplink-cli/            `uplink validate | sync --once | inbound`: headless, for dev, CI and plugin authors
│
├── apps/
│   ├── desktop/               Tauri 2 app
│   │   ├── src/               React + Vite UI: plugin list, enable/disable, consent, sign-in, status
│   │   └── src-tauri/         Rust shell: window, tray, updater, keychain, OAuth loopback; uses core + sync
│   └── web/                   uplink.harmless.tools: landing page, docs, account settings, later the plugin directory
│
├── server/                    the hosted service (optional for plugin authors)
│   ├── auth/                  Better Auth (TypeScript, Node): Battle.net + Discord, OAuth 2.1/OIDC provider, JWKS
│   └── ingest/                Rust (axum) ingest/relay API, sqlx migrations; member of the Cargo workspace
│
├── sdk/                       for addon authors' own servers: envelope types, JWT verification, dedupe on id
│   ├── rust/                  crate `uplink-sdk`
│   ├── typescript/            npm `@uplink/sdk` (name to be checked)
│   └── python/                `uplink-sdk` (uv)
│
├── examples/
│   └── ah-addon/              a minimal plugin: a tiny AH addon, its manifest, and a receiving server
│
├── scripts/                   addon-link.ps1, release helpers, icon export
└── .github/workflows/         ci.yml, release.yml                            (planned, see development.md)
```

## Why this shape

- **`addon/Uplink` holds only what WoW loads**, so you can link it straight into `Interface/AddOns` and a release zip is just that folder (same rule as Emporion).
- **`schema/` is top level** because it is the contract between three parties that ship separately: the app, the hosted service and plugin authors. Rust types in `uplink-protocol` are checked against these files in tests, not the other way round.
- **`uplink-protocol` is tiny and has no I/O**, so the server and the Rust SDK can depend on it without pulling in SQLite, Tauri or reqwest.
- **`uplink-cli` exists for the same reason as `emporion-cli`**: everything except the window works headless, in a Claude cloud session (Linux, no WoW) and in CI.
- **`server/auth` is the only Node service.** Everything else on the server is Rust, sharing crates with the app. If Neon Auth turns out to support the OAuth provider plugin, `server/auth` shrinks to config.
- **`apps/web` is separate from the desktop UI.** The desktop UI is small and local; the website is public, has the plugin directory and account pages, and is served from `uplink.harmless.tools`.

## Names that must not change later

| Name | Where | Why |
|---|---|---|
| `com.harmlessharm.uplink` | Tauri identifier | Decides the config and data folders; changing it orphans users' data |
| `Uplink` | addon folder, Lua global, `/uplink` | plugins declare `## OptionalDeps: Uplink` |
| `UplinkDB` | SavedVariables | The app reads it by name |
| `manifest-v1`, `envelope-v1` | schema URLs | Published contract; new versions get new files |
| `https://auth.uplink.harmless.tools` | JWT `iss` | plugin servers pin it; moving domains needs a migration plan |

## Versions

Independent per part: the addon has its TOC version, the app its Cargo/Tauri version, the server its own tags, each SDK its own package version. What must stay compatible: the schema versions (`manifest-v1`, `envelope-v1`), the `UplinkDB` format version and the server API (`/v1`).
