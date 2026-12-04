# crates/

Rust crates in one Cargo workspace. Built so far (Phase 1): `uplink-protocol`, `uplink-core` (without SQLite: state is a JSON file for now, and the push/pull worker lives here instead of in `uplink-sync`) and `uplink-cli`.

| Crate | Does | Depends on |
|---|---|---|
| `uplink-protocol` | envelope, ack, manifest types (serde), no I/O | nothing heavy |
| `uplink-core` | manifest validation, SavedVariables parser, Lua to JSON rules, Inbound.lua writer, SQLite outbox queue, watcher, addon installer | protocol |
| `uplink-sync` | push/pull worker: reqwest + rustls, retries with jitter, ETags, circuit breaker, token refresh | protocol, core |
| `uplink-cli` | `uplink validate`, `sync --once`, `inbound`: headless, for dev, CI and plugin authors | core, sync |

The desktop shell (`apps/desktop/src-tauri`), the ingest server (`server/ingest`) and the Rust SDK (`sdk/rust`) are workspace members too.
