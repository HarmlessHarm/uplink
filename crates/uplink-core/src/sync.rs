//! The sync engine: read the hub's outbox, deliver it, fetch inbound data, write Inbound.lua.
//!
//! State lives in `<data dir>/state.json`: which message ids were delivered (so a message is sent
//! once even though it stays in SavedVariables until the game reads the ack), and the last inbound
//! data per plugin. Inbound.lua is rewritten whenever its content changes; the game reads it at
//! the next /reload or login.

use crate::convert::{json_to_lua, lua_to_json, write_string};
use crate::lua::parse_saved_variables;
use crate::wow;
use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use uplink_protocol::{
    manifest_problems, Auth, Envelope, Inbound, Manifest, PushRequest, PushResponse, Source,
};

/// Delivered ids are forgotten after this long.
const KEEP_DELIVERED_SECS: i64 = 30 * 24 * 3600;
/// Default batch size when the manifest doesn't set one.
const DEFAULT_BATCH: usize = 200;
/// Default cap on a pull response.
const DEFAULT_PULL_BYTES: usize = 256 * 1024;

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// The data folder: the argument, else `UPLINK_DATA_DIR`, else `%APPDATA%\com.harmlessharm.uplink`.
pub fn data_dir(arg: Option<&Path>) -> PathBuf {
    if let Some(p) = arg {
        return p.to_path_buf();
    }
    if let Ok(p) = std::env::var("UPLINK_DATA_DIR") {
        if !p.trim().is_empty() {
            return PathBuf::from(p);
        }
    }
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("com.harmlessharm.uplink")
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Delivered {
    pub plugin: String,
    pub at: i64,
    /// "accepted" or "rejected: <reason>"
    pub result: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginInbound {
    #[serde(default)]
    pub etag: Option<String>,
    pub fetched_at: i64,
    pub data: Json,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    #[serde(default)]
    pub delivered: BTreeMap<String, Delivered>,
    #[serde(default)]
    pub inbound: BTreeMap<String, PluginInbound>,
    /// Ids seen in the outbox at the last read; acks are written for the delivered ones.
    #[serde(default)]
    pub outbox_ids: BTreeSet<String>,
    /// Hash of the last Inbound.lua body written (without its timestamp).
    #[serde(default)]
    pub written_hash: Option<u64>,
    #[serde(default)]
    pub written_at: Option<i64>,
}

/// One line of what happened, for the CLI (and later the window) to show.
pub type Log = Box<dyn Fn(&str) + Send + Sync>;

pub struct Engine {
    pub wow: PathBuf,
    pub data: PathBuf,
    pub plugins: Vec<Manifest>,
    pub state: State,
    http: reqwest::blocking::Client,
    log: Log,
}

/// Loads every `*.json` manifest in `dir`. Invalid ones are reported and skipped.
pub fn load_manifests(dir: &Path, log: &dyn Fn(&str)) -> Vec<Manifest> {
    let mut out: Vec<Manifest> = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        log(&format!("no plugins folder at {}", dir.display()));
        return out;
    };
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("json"))
        })
        .collect();
    paths.sort();
    for p in paths {
        match load_manifest(&p) {
            Ok(m) => {
                if out.iter().any(|o| o.id == m.id) {
                    log(&format!(
                        "{}: plugin id {} is already loaded, skipped",
                        p.display(),
                        m.id
                    ));
                } else {
                    out.push(m);
                }
            }
            Err(e) => log(&format!("{}: {e:#}", p.display())),
        }
    }
    out
}

pub fn load_manifest(path: &Path) -> Result<Manifest> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let m: Manifest = serde_json::from_str(&text).context("not a valid manifest")?;
    let problems = manifest_problems(&m);
    if !problems.is_empty() {
        bail!("{}", problems.join("; "));
    }
    Ok(m)
}

impl Engine {
    pub fn new(wow: PathBuf, data: PathBuf, plugins: Vec<Manifest>, log: Log) -> Result<Engine> {
        std::fs::create_dir_all(&data).with_context(|| format!("creating {}", data.display()))?;
        let state = match std::fs::read_to_string(data.join("state.json")) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_else(|e| {
                log(&format!("state.json unreadable ({e}), starting fresh"));
                State::default()
            }),
            Err(_) => State::default(),
        };
        let http = reqwest::blocking::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(30))
            .user_agent(concat!("uplink/", env!("CARGO_PKG_VERSION")))
            .build()?;
        Ok(Engine {
            wow,
            data,
            plugins,
            state,
            http,
            log,
        })
    }

    fn say(&self, msg: &str) {
        (self.log)(msg);
    }

    pub fn save(&self) -> Result<()> {
        let path = self.data.join("state.json");
        let tmp = self.data.join("state.json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(&self.state)?)?;
        std::fs::rename(&tmp, &path)?;
        Ok(())
    }

    /// The hub's SavedVariables files (one per account).
    pub fn hub_files(&self) -> Vec<PathBuf> {
        wow::saved_variables_files(&self.wow, "Uplink.lua")
    }

    /// Every envelope in every account's outbox. Also remembers which ids are there.
    pub fn read_outbox(&mut self) -> Vec<Envelope> {
        let mut out = Vec::new();
        for file in self.hub_files() {
            let bytes = match std::fs::read(&file) {
                Ok(b) => b,
                Err(e) => {
                    self.say(&format!("{}: {e}", file.display()));
                    continue;
                }
            };
            let globals = match parse_saved_variables(&bytes) {
                Ok(g) => g,
                Err(e) => {
                    self.say(&format!("{}: {e}", file.display()));
                    continue;
                }
            };
            let Some(outbox) = globals
                .get("UplinkDB")
                .and_then(|db| db.get("outbox"))
                .and_then(|o| o.as_table())
            else {
                continue;
            };
            for (_, list) in outbox.js_entries() {
                let Some(list) = list.as_table() else {
                    continue;
                };
                for item in list.as_list() {
                    match serde_json::from_value::<Envelope>(lua_to_json(item)) {
                        Ok(env) => out.push(env),
                        Err(e) => self.say(&format!("skipped a malformed outbox entry: {e}")),
                    }
                }
            }
        }
        self.state.outbox_ids = out.iter().map(|e| e.id.clone()).collect();
        out
    }

    fn manifest(&self, plugin: &str) -> Option<&Manifest> {
        self.plugins.iter().find(|m| m.id == plugin)
    }

    /// Sends every outbox message not delivered yet. Returns how many were accepted.
    pub fn push(&mut self, envelopes: &[Envelope]) -> usize {
        let mut by_plugin: BTreeMap<String, Vec<Envelope>> = BTreeMap::new();
        let mut unknown: BTreeSet<String> = BTreeSet::new();
        for env in envelopes {
            if self.state.delivered.contains_key(&env.id) {
                continue;
            }
            match self.manifest(&env.plugin) {
                None => {
                    unknown.insert(env.plugin.clone());
                }
                Some(m) if !m.mode.sends() => {}
                Some(m) if !kind_allowed(m, &env.kind) => {}
                Some(_) => by_plugin
                    .entry(env.plugin.clone())
                    .or_default()
                    .push(env.clone()),
            }
        }
        for p in unknown {
            self.say(&format!(
                "{p}: messages waiting, but no manifest for this plugin is installed"
            ));
        }
        let mut accepted = 0;
        for (plugin, list) in by_plugin {
            let m = self.manifest(&plugin).cloned().expect("filtered above");
            let push = m.push.clone().expect("validated: sending mode has push");
            if push.auth != Auth::None {
                self.say(&format!(
                    "{plugin}: needs Uplink sign-in, which isn't built yet; not sent"
                ));
                continue;
            }
            let size = push
                .batch
                .as_ref()
                .and_then(|b| b.max_items)
                .unwrap_or(DEFAULT_BATCH)
                .max(1);
            for chunk in list.chunks(size) {
                match self.post(&push.url, chunk) {
                    Ok(resp) => {
                        let at = now();
                        for id in &resp.accepted {
                            self.state.delivered.insert(
                                id.clone(),
                                Delivered {
                                    plugin: plugin.clone(),
                                    at,
                                    result: "accepted".into(),
                                },
                            );
                        }
                        for r in &resp.rejected {
                            self.say(&format!(
                                "{plugin}: message {} rejected: {}",
                                r.id, r.reason
                            ));
                            self.state.delivered.insert(
                                r.id.clone(),
                                Delivered {
                                    plugin: plugin.clone(),
                                    at,
                                    result: format!("rejected: {}", r.reason),
                                },
                            );
                        }
                        accepted += resp.accepted.len();
                        self.say(&format!(
                            "{plugin}: sent {}, accepted {}, rejected {}",
                            chunk.len(),
                            resp.accepted.len(),
                            resp.rejected.len()
                        ));
                    }
                    Err(e) => {
                        self.say(&format!("{plugin}: sending failed, will retry: {e:#}"));
                        break;
                    }
                }
            }
        }
        let cutoff = now() - KEEP_DELIVERED_SECS;
        let outbox = &self.state.outbox_ids;
        self.state
            .delivered
            .retain(|id, d| d.at >= cutoff || outbox.contains(id));
        accepted
    }

    fn post(&self, url: &str, messages: &[Envelope]) -> Result<PushResponse> {
        let body = PushRequest {
            messages: messages.to_vec(),
        };
        let ids: Vec<&str> = messages.iter().map(|m| m.id.as_str()).collect();
        let resp = self
            .http
            .post(url)
            .header("Idempotency-Key", format!("{:x}", hash(&ids.join(","))))
            .json(&body)
            .send()?;
        let status = resp.status();
        if !status.is_success() {
            bail!("{url} answered {status}");
        }
        Ok(resp.json::<PushResponse>()?)
    }

    /// Fetches inbound data for every receiving plugin. Returns how many changed.
    pub fn pull(&mut self) -> usize {
        let mut changed = 0;
        let plugins: Vec<Manifest> = self
            .plugins
            .iter()
            .filter(|m| m.mode.receives())
            .cloned()
            .collect();
        for m in plugins {
            let pull = m.pull.clone().expect("validated: receiving mode has pull");
            let max = pull.max_bytes.unwrap_or(DEFAULT_PULL_BYTES);
            let etag = self.state.inbound.get(&m.id).and_then(|i| i.etag.clone());
            match self.get(&pull.url, etag.as_deref(), max) {
                Ok(None) => {
                    if let Some(i) = self.state.inbound.get_mut(&m.id) {
                        i.fetched_at = now();
                    }
                    self.say(&format!("{}: inbound unchanged", m.id));
                }
                Ok(Some(inbound)) => {
                    let differs = self
                        .state
                        .inbound
                        .get(&m.id)
                        .map(|i| i.data != inbound.data)
                        .unwrap_or(true);
                    if differs {
                        changed += 1;
                    }
                    self.state.inbound.insert(
                        m.id.clone(),
                        PluginInbound {
                            etag: inbound.etag,
                            fetched_at: now(),
                            data: inbound.data,
                        },
                    );
                    self.say(&format!(
                        "{}: inbound {}",
                        m.id,
                        if differs { "updated" } else { "unchanged" }
                    ));
                }
                Err(e) => self.say(&format!("{}: fetching inbound failed: {e:#}", m.id)),
            }
        }
        changed
    }

    fn get(&self, url: &str, etag: Option<&str>, max: usize) -> Result<Option<Inbound>> {
        let mut req = self.http.get(url);
        if let Some(e) = etag {
            req = req.header("If-None-Match", e);
        }
        let resp = req.send()?;
        let status = resp.status();
        if status == reqwest::StatusCode::NOT_MODIFIED {
            return Ok(None);
        }
        if !status.is_success() {
            bail!("{url} answered {status}");
        }
        let header_etag = resp
            .headers()
            .get(reqwest::header::ETAG)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        let bytes = resp.bytes()?;
        if bytes.len() > max {
            bail!(
                "answer is {} bytes, over the manifest's limit of {max}",
                bytes.len()
            );
        }
        let body: Json = serde_json::from_slice(&bytes).context("answer is not JSON")?;
        // Either { etag, data } (inbound v1) or any JSON, which is then the data itself.
        let mut inbound = match body {
            Json::Object(ref o) if o.contains_key("data") => {
                serde_json::from_value::<Inbound>(body)?
            }
            other => Inbound {
                etag: None,
                data: other,
            },
        };
        if inbound.etag.is_none() {
            inbound.etag = header_etag;
        }
        Ok(Some(inbound))
    }

    /// Acks to tell the hub: delivered ids that are still in an outbox.
    pub fn acks(&self) -> Vec<String> {
        self.state
            .outbox_ids
            .iter()
            .filter(|id| self.state.delivered.contains_key(*id))
            .cloned()
            .collect()
    }

    /// The Inbound.lua body (everything but the timestamp line).
    pub fn render_inbound_body(&self) -> String {
        let mut s = String::new();
        s.push_str("\t[\"acks\"] = {");
        for (i, id) in self.acks().iter().enumerate() {
            if i > 0 {
                s.push_str(", ");
            }
            write_string(&mut s, id);
        }
        s.push_str("},\n\t[\"plugins\"] = {\n");
        for (id, inbound) in &self.state.inbound {
            s.push_str("\t\t[");
            write_string(&mut s, id);
            s.push_str("] = {[\"fetchedAt\"] = ");
            s.push_str(&inbound.fetched_at.to_string());
            if let Some(etag) = &inbound.etag {
                s.push_str(", [\"etag\"] = ");
                write_string(&mut s, etag);
            }
            s.push_str(", [\"data\"] = ");
            s.push_str(&json_to_lua(&inbound.data));
            s.push_str("},\n");
        }
        s.push_str("\t},\n");
        s
    }

    pub fn render_inbound(&self, at: i64) -> String {
        format!(
            "-- Written by the Uplink app. Do not edit: it is replaced whenever new data arrives.\n\
             UplinkInbound = {{\n\t[\"v\"] = 1,\n\t[\"generatedAt\"] = {at},\n{}}}\n",
            self.render_inbound_body()
        )
    }

    /// Writes Inbound.lua when the content changed (or `force`), via a temp file and a rename.
    /// Returns Ok(true) when written.
    pub fn write_inbound(&mut self, force: bool) -> Result<bool> {
        let body = self.render_inbound_body();
        let h = hash(&body);
        let path = wow::inbound_path(&self.wow);
        // Skip only if we wrote this content and the file still holds it (a redeploy of the addon
        // can put the empty stub back).
        let on_disk = std::fs::read_to_string(&path)
            .map(|f| f.ends_with(&format!("{body}}}\n")))
            .unwrap_or(false);
        if !force && self.state.written_hash == Some(h) && on_disk {
            return Ok(false);
        }
        let dir = path.parent().ok_or_else(|| anyhow!("bad inbound path"))?;
        if !dir.join("Uplink.toc").is_file() {
            bail!("the Uplink hub addon is not installed at {}", dir.display());
        }
        let at = now();
        let tmp = dir.join("Inbound.lua.tmp");
        std::fs::write(&tmp, self.render_inbound(at))?;
        std::fs::rename(&tmp, &path).with_context(|| format!("writing {}", path.display()))?;
        self.state.written_hash = Some(h);
        self.state.written_at = Some(at);
        self.say(&format!(
            "wrote Inbound.lua: {} acks, {} plugin(s) with inbound data",
            self.acks().len(),
            self.state.inbound.len()
        ));
        Ok(true)
    }
}

fn kind_allowed(m: &Manifest, kind: &str) -> bool {
    let outbox: Vec<&Vec<String>> = m
        .sources
        .iter()
        .filter_map(|s| match s {
            Source::Outbox { kinds } => Some(kinds),
            _ => None,
        })
        .collect();
    // No sources listed: the whole outbox. Otherwise an outbox source must allow the kind.
    m.sources.is_empty()
        || outbox
            .iter()
            .any(|k| k.is_empty() || k.iter().any(|x| x == kind))
}

/// FNV-1a, for change detection and idempotency keys (not security).
pub fn hash(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}
