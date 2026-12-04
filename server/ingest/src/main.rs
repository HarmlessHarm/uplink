//! uplink-ingest, Phase 1 version: a small relay for testing the two-way pipe.
//!
//! - `POST /v1/plugins/{id}/messages` stores envelopes (deduped on id) and answers which were
//!   accepted or rejected.
//! - `GET /v1/plugins/{id}/inbound` returns the plugin's recent messages from everyone as
//!   `{ etag, data: { messages: [...] } }`, with ETag / If-None-Match.
//! - `GET /v1/plugins/{id}/status` returns what the relay holds for the plugin (counts, per kind,
//!   newest message), without the messages. The same block is in the inbound answer as
//!   `data.server`, so a test addon can show it in game.
//! - `GET /health`.
//!
//! Storage is one JSON-lines file per plugin in the data folder. There is no sign-in yet: anyone
//! who can reach it can post. Run it on 127.0.0.1, or behind HTTPS with a plugin allowlist.
//! Postgres, accounts and per-user data come in later phases (docs/architecture.md, section 9).
//!
//! Settings (environment): UPLINK_INGEST_BIND (default 127.0.0.1:8787),
//! UPLINK_INGEST_DATA (default ./ingest-data), UPLINK_INGEST_PLUGINS (comma-separated allowlist;
//! empty allows any plugin id).

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::Mutex;
use uplink_protocol::{is_slug, Envelope, PushResponse, Rejected};

const MAX_BATCH: usize = 500;
const MAX_MESSAGE_BYTES: usize = 16 * 1024;
const MAX_KEPT: usize = 2000;
const INBOUND_COUNT: usize = 200;
const INBOUND_MAX_AGE: i64 = 7 * 24 * 3600;
/// Messages dated this far in the future are refused (clock skew allowance).
const FUTURE_SKEW: i64 = 3600;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Stored {
    received_at: i64,
    #[serde(flatten)]
    envelope: Envelope,
}

#[derive(Default)]
struct PluginStore {
    messages: Vec<Stored>,
    ids: HashSet<String>,
}

struct App {
    dir: PathBuf,
    allow: Vec<String>,
    plugins: Mutex<HashMap<String, PluginStore>>,
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn file_of(dir: &std::path::Path, plugin: &str) -> PathBuf {
    dir.join(format!("{plugin}.jsonl"))
}

fn load(dir: &std::path::Path) -> HashMap<String, PluginStore> {
    let mut out = HashMap::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    for e in entries.flatten() {
        let p = e.path();
        let Some(plugin) = p.file_stem().and_then(|s| s.to_str()).map(str::to_string) else {
            continue;
        };
        if p.extension().and_then(|x| x.to_str()) != Some("jsonl") || !is_slug(&plugin) {
            continue;
        }
        let mut store = PluginStore::default();
        for line in std::fs::read_to_string(&p).unwrap_or_default().lines() {
            if let Ok(m) = serde_json::from_str::<Stored>(line) {
                if store.ids.insert(m.envelope.id.clone()) {
                    store.messages.push(m);
                }
            }
        }
        out.insert(plugin, store);
    }
    out
}

fn allowed(app: &App, plugin: &str) -> bool {
    is_slug(plugin) && (app.allow.is_empty() || app.allow.iter().any(|a| a == plugin))
}

fn check(env: &Envelope, plugin: &str, now: i64) -> Result<(), String> {
    if env.id.is_empty()
        || env.id.len() > 64
        || !env
            .id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    {
        return Err("bad id".into());
    }
    if env.plugin != plugin {
        return Err(format!("plugin is {} but was sent to {plugin}", env.plugin));
    }
    if env.v != 1 {
        return Err(format!("envelope version {} not supported", env.v));
    }
    if env.kind.is_empty() || env.kind.len() > 32 {
        return Err("bad kind".into());
    }
    if env.ts > now + FUTURE_SKEW {
        return Err("timestamp in the future".into());
    }
    let size = serde_json::to_vec(&env.data)
        .map(|v| v.len())
        .unwrap_or(usize::MAX);
    if size > MAX_MESSAGE_BYTES {
        return Err(format!("data is {size} bytes, over {MAX_MESSAGE_BYTES}"));
    }
    Ok(())
}

async fn push(State(app): State<Arc<App>>, Path(plugin): Path<String>, body: Bytes) -> Response {
    if !allowed(&app, &plugin) {
        return (StatusCode::NOT_FOUND, "unknown plugin").into_response();
    }
    #[derive(Deserialize)]
    struct Body {
        messages: Vec<Value>,
    }
    let Ok(body) = serde_json::from_slice::<Body>(&body) else {
        return (StatusCode::BAD_REQUEST, "expected { \"messages\": [...] }").into_response();
    };
    if body.messages.len() > MAX_BATCH {
        return (
            StatusCode::PAYLOAD_TOO_LARGE,
            "too many messages in one batch",
        )
            .into_response();
    }
    let t = now();
    let mut resp = PushResponse::default();
    let mut fresh = Vec::new();
    let mut plugins = app.plugins.lock().await;
    let store = plugins.entry(plugin.clone()).or_default();
    for raw in body.messages {
        let id = raw
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let env = match serde_json::from_value::<Envelope>(raw) {
            Ok(e) => e,
            Err(e) => {
                resp.rejected.push(Rejected {
                    id,
                    reason: format!("not an envelope: {e}"),
                });
                continue;
            }
        };
        if let Err(reason) = check(&env, &plugin, t) {
            resp.rejected.push(Rejected { id: env.id, reason });
            continue;
        }
        resp.accepted.push(env.id.clone());
        if store.ids.insert(env.id.clone()) {
            let m = Stored {
                received_at: t,
                envelope: env,
            };
            fresh.push(m.clone());
            store.messages.push(m);
        }
    }
    if !fresh.is_empty() {
        let path = file_of(&app.dir, &plugin);
        let trim = store.messages.len() > MAX_KEPT;
        if trim {
            let drop = store.messages.len() - MAX_KEPT;
            for m in store.messages.drain(..drop) {
                store.ids.remove(&m.envelope.id);
            }
        }
        let result = (|| -> std::io::Result<()> {
            if trim {
                let mut text = String::new();
                for m in &store.messages {
                    text.push_str(&serde_json::to_string(m).unwrap_or_default());
                    text.push('\n');
                }
                let tmp = path.with_extension("jsonl.tmp");
                std::fs::write(&tmp, text)?;
                std::fs::rename(&tmp, &path)
            } else {
                let mut f = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&path)?;
                for m in &fresh {
                    writeln!(f, "{}", serde_json::to_string(m).unwrap_or_default())?;
                }
                Ok(())
            }
        })();
        if let Err(e) = result {
            eprintln!("writing {}: {e}", path.display());
            return (StatusCode::INTERNAL_SERVER_ERROR, "storage error").into_response();
        }
        println!("{plugin}: stored {} new message(s)", fresh.len());
    }
    Json(resp).into_response()
}

/// What the relay holds for a plugin. Kept free of the current time, so the inbound ETag stays
/// valid while nothing changes.
fn server_status(store: Option<&PluginStore>, served: usize) -> Value {
    let Some(store) = store else {
        return serde_json::json!({ "stored": 0, "served": 0, "kinds": {}, "senders": 0 });
    };
    let mut kinds: std::collections::BTreeMap<String, usize> = Default::default();
    let mut senders: HashSet<&str> = HashSet::new();
    for m in &store.messages {
        *kinds.entry(m.envelope.kind.clone()).or_default() += 1;
        if let Some(c) = m.envelope.char.as_deref() {
            senders.insert(c);
        }
    }
    let mut out = serde_json::json!({
        "stored": store.messages.len(),
        "served": served,
        "maxKept": MAX_KEPT,
        "maxServed": INBOUND_COUNT,
        "maxAgeDays": INBOUND_MAX_AGE / 86400,
        "kinds": kinds,
        "senders": senders.len(),
    });
    if let (Some(first), Some(last)) = (store.messages.first(), store.messages.last()) {
        out["oldestAt"] = first.received_at.into();
        out["newestAt"] = last.received_at.into();
        out["newestId"] = last.envelope.id.clone().into();
    }
    out
}

async fn status(State(app): State<Arc<App>>, Path(plugin): Path<String>) -> Response {
    if !allowed(&app, &plugin) {
        return (StatusCode::NOT_FOUND, "unknown plugin").into_response();
    }
    let plugins = app.plugins.lock().await;
    let store = plugins.get(&plugin);
    let cutoff = now() - INBOUND_MAX_AGE;
    let served = store
        .map(|s| {
            s.messages
                .iter()
                .filter(|m| m.received_at >= cutoff)
                .count()
        })
        .unwrap_or(0)
        .min(INBOUND_COUNT);
    Json(server_status(store, served)).into_response()
}

async fn inbound(
    State(app): State<Arc<App>>,
    Path(plugin): Path<String>,
    headers: HeaderMap,
) -> Response {
    if !allowed(&app, &plugin) {
        return (StatusCode::NOT_FOUND, "unknown plugin").into_response();
    }
    let plugins = app.plugins.lock().await;
    let cutoff = now() - INBOUND_MAX_AGE;
    let recent: Vec<&Stored> = plugins
        .get(&plugin)
        .map(|s| {
            let fresh: Vec<&Stored> = s
                .messages
                .iter()
                .filter(|m| m.received_at >= cutoff)
                .collect();
            let skip = fresh.len().saturating_sub(INBOUND_COUNT);
            fresh.into_iter().skip(skip).collect()
        })
        .unwrap_or_default();
    let store = plugins.get(&plugin);
    let total = store.map(|s| s.messages.len()).unwrap_or(0);
    let etag = format!(
        "\"{}-{}-{}\"",
        total,
        recent.len(),
        recent
            .last()
            .map(|m| m.envelope.id.as_str())
            .unwrap_or("none")
    );
    if headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        == Some(etag.as_str())
    {
        return (StatusCode::NOT_MODIFIED, [(header::ETAG, etag)]).into_response();
    }
    let server = server_status(store, recent.len());
    let body =
        serde_json::json!({ "etag": etag, "data": { "messages": recent, "server": server } });
    ([(header::ETAG, etag)], Json(body)).into_response()
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let bind = std::env::var("UPLINK_INGEST_BIND").unwrap_or_else(|_| "127.0.0.1:8787".into());
    let dir =
        PathBuf::from(std::env::var("UPLINK_INGEST_DATA").unwrap_or_else(|_| "ingest-data".into()));
    let allow: Vec<String> = std::env::var("UPLINK_INGEST_PLUGINS")
        .unwrap_or_default()
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    std::fs::create_dir_all(&dir)?;
    let plugins = load(&dir);
    let count: usize = plugins.values().map(|p| p.messages.len()).sum();
    let app = Arc::new(App {
        dir: dir.clone(),
        allow: allow.clone(),
        plugins: Mutex::new(plugins),
    });
    let router = Router::new()
        .route("/health", get(|| async { "ok" }))
        .route("/v1/plugins/{id}/messages", post(push))
        .route("/v1/plugins/{id}/inbound", get(inbound))
        .route("/v1/plugins/{id}/status", get(status))
        .layer(DefaultBodyLimit::max(4 * 1024 * 1024))
        .with_state(app);
    let listener = tokio::net::TcpListener::bind(&bind).await?;
    println!(
        "uplink-ingest on http://{bind}, data in {}, {count} message(s) loaded, plugins: {}",
        dir.display(),
        if allow.is_empty() {
            "any".to_string()
        } else {
            allow.join(", ")
        }
    );
    axum::serve(listener, router)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}
