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
    /// When the data last differed from the fetch before (the hub's "is this new?").
    #[serde(default)]
    pub changed_at: i64,
    pub data: Json,
}

/// What the app last did for a plugin, written into Inbound.lua so the game can show it.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginStatus {
    /// Last time messages were sent, and what came of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sent_at: Option<i64>,
    #[serde(default)]
    pub sent: usize,
    #[serde(default)]
    pub accepted: usize,
    #[serde(default)]
    pub rejected: usize,
    /// Last successful fetch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fetched_at: Option<i64>,
    /// The last error, cleared by the next success of the same kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub send_error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fetch_error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_at: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    #[serde(default)]
    pub delivered: BTreeMap<String, Delivered>,
    #[serde(default)]
    pub inbound: BTreeMap<String, PluginInbound>,
    #[serde(default)]
    pub status: BTreeMap<String, PluginStatus>,
    /// Ids seen in the outbox at the last read; acks are written for the delivered ones.
    #[serde(default)]
    pub outbox_ids: BTreeSet<String>,
    /// Per plugin: record ids seen in its own SavedVariables at the last read (`records`
    /// sources). Delivered ones are acked to the plugin when its source has `ack`.
    #[serde(default)]
    pub record_ids: BTreeMap<String, BTreeSet<String>>,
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

    /// Every file the app reads: the hub's SavedVariables plus each plugin's own file for
    /// `savedVariables` sources with `records`.
    pub fn watched_files(&self) -> Vec<PathBuf> {
        let mut out = self.hub_files();
        for (_, file, _) in self.record_sources() {
            out.extend(wow::saved_variables_files(&self.wow, &file));
        }
        out.sort();
        out.dedup();
        out
    }

    /// (plugin, file, source) for every sending plugin's `savedVariables` source with records.
    fn record_sources(&self) -> Vec<(String, String, Source)> {
        let mut out = Vec::new();
        for m in self.plugins.iter().filter(|m| m.mode.sends()) {
            for src in &m.sources {
                if let Source::SavedVariables {
                    file,
                    records: Some(_),
                    ..
                } = src
                {
                    out.push((m.id.clone(), file.clone(), src.clone()));
                }
            }
        }
        out
    }

    /// Records from plugins' own SavedVariables, one envelope each. Also remembers which ids
    /// are there, per plugin.
    pub fn read_records(&mut self) -> Vec<Envelope> {
        let mut out = Vec::new();
        let mut seen: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for (plugin, file, src) in self.record_sources() {
            let Source::SavedVariables {
                key,
                records: Some(records),
                record_id: Some(id_field),
                record_ts,
                kind,
                ..
            } = src
            else {
                continue;
            };
            let Some(path) = Source::record_path(&records) else {
                continue;
            };
            seen.entry(plugin.clone()).or_default();
            for path_file in wow::saved_variables_files(&self.wow, &file) {
                let globals = match std::fs::read(&path_file)
                    .map_err(anyhow::Error::from)
                    .and_then(|b| parse_saved_variables(&b).map_err(|e| anyhow!("{e}")))
                {
                    Ok(g) => g,
                    Err(e) => {
                        self.say(&format!("{}: {e:#}", path_file.display()));
                        continue;
                    }
                };
                let mut node = globals.get(&key);
                for part in &path {
                    node = node.and_then(|n| n.get(part));
                }
                let Some(list) = node.and_then(|n| n.as_table()) else {
                    continue;
                };
                let mut bad = 0;
                for rec in list.as_list() {
                    let data = lua_to_json(rec);
                    let id = match data.get(&id_field) {
                        Some(Json::String(s)) => s.clone(),
                        Some(Json::Number(n)) => n.to_string(),
                        _ => String::new(),
                    };
                    if id.is_empty()
                        || id.len() > 64
                        || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                    {
                        bad += 1;
                        continue;
                    }
                    let ts = record_ts
                        .as_deref()
                        .and_then(|f| data.get(f))
                        .and_then(Json::as_f64)
                        .map(|t| t as i64)
                        .unwrap_or_else(now);
                    seen.entry(plugin.clone()).or_default().insert(id.clone());
                    out.push(Envelope {
                        id,
                        plugin: plugin.clone(),
                        v: 1,
                        schema: 1,
                        ts,
                        kind: kind.clone().unwrap_or_else(|| "record".into()),
                        char: None,
                        name: None,
                        data,
                    });
                }
                if bad > 0 {
                    self.say(&format!(
                        "{plugin}: {bad} record(s) in {} have no usable {id_field}, skipped",
                        path_file.display()
                    ));
                }
            }
        }
        self.state.record_ids = seen;
        out
    }

    /// Everything waiting to be sent: the hub's outbox plus plugins' own records.
    pub fn read_all(&mut self) -> Vec<Envelope> {
        let mut out = self.read_outbox();
        out.extend(self.read_records());
        out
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
                // Refused here, so the hub drops them and shows why instead of keeping them forever.
                Some(m) if !m.mode.sends() => {
                    self.refuse_locally(env, "this plugin's manifest does not send data")
                }
                Some(m) if !kind_allowed(m, &env.kind) => self.refuse_locally(
                    env,
                    &format!("kind {} is not in the manifest's sources", env.kind),
                ),
                Some(m) => by_plugin
                    .entry(env.plugin.clone())
                    .or_default()
                    .push(shared_fields(m, env)),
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
            let max_bytes = push.batch.as_ref().and_then(|b| b.max_bytes);
            for chunk in batches(&list, size, max_bytes) {
                let chunk = chunk.as_slice();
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
                        let st = self.state.status.entry(plugin.clone()).or_default();
                        st.sent_at = Some(at);
                        st.sent = chunk.len();
                        st.accepted = resp.accepted.len();
                        st.rejected = resp.rejected.len();
                        st.send_error = None;
                        self.say(&format!(
                            "{plugin}: sent {}, accepted {}, rejected {}",
                            chunk.len(),
                            resp.accepted.len(),
                            resp.rejected.len()
                        ));
                    }
                    Err(e) => {
                        self.say(&format!("{plugin}: sending failed, will retry: {e:#}"));
                        let st = self.state.status.entry(plugin.clone()).or_default();
                        st.send_error = Some(short_error(&e));
                        st.error_at = Some(now());
                        break;
                    }
                }
            }
        }
        let cutoff = now() - KEEP_DELIVERED_SECS;
        let outbox = &self.state.outbox_ids;
        let records = &self.state.record_ids;
        self.state.delivered.retain(|id, d| {
            d.at >= cutoff
                || outbox.contains(id)
                || records.get(&d.plugin).is_some_and(|r| r.contains(id))
        });
        accepted
    }

    fn refuse_locally(&mut self, env: &Envelope, reason: &str) {
        if self.state.delivered.contains_key(&env.id) {
            return;
        }
        self.say(&format!(
            "{}: message {} not sent: {reason}",
            env.plugin, env.id
        ));
        self.state.delivered.insert(
            env.id.clone(),
            Delivered {
                plugin: env.plugin.clone(),
                at: now(),
                result: format!("rejected: {reason}"),
            },
        );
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
                    self.fetched_ok(&m.id);
                    self.say(&format!("{}: inbound unchanged", m.id));
                }
                Ok(Some(inbound)) => {
                    let differs = self
                        .state
                        .inbound
                        .get(&m.id)
                        .map(|i| i.data != inbound.data)
                        .unwrap_or(true);
                    let t = now();
                    let changed_at = match self.state.inbound.get(&m.id) {
                        Some(i) if !differs => i.changed_at,
                        _ => t,
                    };
                    if differs {
                        changed += 1;
                    }
                    self.state.inbound.insert(
                        m.id.clone(),
                        PluginInbound {
                            etag: inbound.etag,
                            fetched_at: t,
                            changed_at,
                            data: inbound.data,
                        },
                    );
                    self.fetched_ok(&m.id);
                    self.say(&format!(
                        "{}: inbound {}",
                        m.id,
                        if differs { "updated" } else { "unchanged" }
                    ));
                }
                Err(e) => {
                    self.say(&format!("{}: fetching inbound failed: {e:#}", m.id));
                    let st = self.state.status.entry(m.id.clone()).or_default();
                    st.fetch_error = Some(short_error(&e));
                    st.error_at = Some(now());
                }
            }
        }
        changed
    }

    fn fetched_ok(&mut self, plugin: &str) {
        let st = self.state.status.entry(plugin.to_string()).or_default();
        st.fetched_at = Some(now());
        st.fetch_error = None;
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

    /// Record ids to ack to a plugin (its own SavedVariables): delivered ids still in its file,
    /// for plugins whose `records` source has `ack`.
    pub fn plugin_acks(&self, plugin: &str) -> Vec<String> {
        let wants = self.manifest(plugin).is_some_and(|m| {
            m.sources.iter().any(|s| {
                matches!(
                    s,
                    Source::SavedVariables {
                        ack: true,
                        records: Some(_),
                        ..
                    }
                )
            })
        });
        if !wants {
            return Vec::new();
        }
        self.state
            .record_ids
            .get(plugin)
            .map(|ids| {
                ids.iter()
                    .filter(|id| self.state.delivered.contains_key(*id))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Acked ids the server refused, with its reason (a subset of `acks`).
    pub fn rejected(&self) -> Vec<(String, String)> {
        self.state
            .outbox_ids
            .iter()
            .filter_map(|id| {
                let d = self.state.delivered.get(id)?;
                let reason = d.result.strip_prefix("rejected: ")?;
                Some((id.clone(), reason.to_string()))
            })
            .collect()
    }

    /// The Inbound.lua body (everything but the timestamp line).
    ///
    /// `acks`: delivered ids (accepted or rejected) the hub can drop from its outbox.
    /// `rejected`: the subset the server refused, id -> reason.
    /// `app`: the app's version. `plugins[id]`: `fetchedAt`, `changedAt`, `etag`, `data` (for
    /// receiving plugins) and `status` (what the app last did for it).
    pub fn render_inbound_body(&self) -> String {
        let mut s = String::new();
        s.push_str("\t[\"app\"] = {[\"version\"] = ");
        write_string(&mut s, env!("CARGO_PKG_VERSION"));
        s.push_str("},\n\t[\"acks\"] = {");
        for (i, id) in self.acks().iter().enumerate() {
            if i > 0 {
                s.push_str(", ");
            }
            write_string(&mut s, id);
        }
        s.push_str("},\n\t[\"rejected\"] = {");
        for (i, (id, reason)) in self.rejected().iter().enumerate() {
            if i > 0 {
                s.push_str(", ");
            }
            s.push('[');
            write_string(&mut s, id);
            s.push_str("] = ");
            write_string(&mut s, reason);
        }
        s.push_str("},\n\t[\"plugins\"] = {\n");
        let ids: BTreeSet<&String> = self
            .state
            .inbound
            .keys()
            .chain(self.state.status.keys())
            .chain(self.state.record_ids.keys())
            .filter(|id| self.manifest(id).is_some())
            .collect();
        for id in ids {
            s.push_str("\t\t[");
            write_string(&mut s, id);
            s.push_str("] = {");
            let mut fields: Vec<String> = Vec::new();
            if let Some(inbound) = self.state.inbound.get(id) {
                fields.push(format!("[\"fetchedAt\"] = {}", inbound.fetched_at));
                fields.push(format!("[\"changedAt\"] = {}", inbound.changed_at));
                if let Some(etag) = &inbound.etag {
                    let mut e = String::new();
                    write_string(&mut e, etag);
                    fields.push(format!("[\"etag\"] = {e}"));
                }
                fields.push(format!("[\"data\"] = {}", json_to_lua(&inbound.data)));
            }
            if let Some(st) = self.state.status.get(id) {
                let json = serde_json::to_value(st).unwrap_or(Json::Null);
                fields.push(format!("[\"status\"] = {}", json_to_lua(&json)));
            }
            let acks = self.plugin_acks(id);
            if !acks.is_empty() {
                fields.push(format!("[\"acks\"] = {}", json_to_lua(&Json::from(acks))));
            }
            s.push_str(&fields.join(", "));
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

/// The envelope as it leaves the PC: the character GUID and name only go to plugins whose
/// manifest asks for `characters` in `permissions.identity` (privacy by default).
fn shared_fields(m: &Manifest, env: &Envelope) -> Envelope {
    let mut out = env.clone();
    if !m.permissions.identity.iter().any(|i| i == "characters") {
        out.char = None;
        out.name = None;
    }
    out
}

/// One line, short enough for the game's chat frame.
fn short_error(e: &anyhow::Error) -> String {
    let text = format!("{e:#}");
    let mut line = text.lines().next().unwrap_or("").to_string();
    if line.len() > 160 {
        let mut cut = 157;
        while !line.is_char_boundary(cut) {
            cut -= 1;
        }
        line.truncate(cut);
        line.push_str("...");
    }
    line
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
    let records = m.sources.iter().any(|s| match s {
        Source::SavedVariables {
            records: Some(_),
            kind: k,
            ..
        } => k.as_deref().unwrap_or("record") == kind,
        _ => false,
    });
    // No sources listed: the whole outbox. Otherwise a source must allow the kind.
    m.sources.is_empty()
        || records
        || outbox
            .iter()
            .any(|k| k.is_empty() || k.iter().any(|x| x == kind))
}

/// Splits into batches of at most `max_items` envelopes and, when set, about `max_bytes` of
/// JSON. An envelope bigger than `max_bytes` on its own still goes, alone.
fn batches(list: &[Envelope], max_items: usize, max_bytes: Option<usize>) -> Vec<Vec<Envelope>> {
    let mut out: Vec<Vec<Envelope>> = Vec::new();
    let mut cur: Vec<Envelope> = Vec::new();
    let mut bytes = 0usize;
    for env in list {
        let size = serde_json::to_vec(env).map(|v| v.len()).unwrap_or(0);
        let over_bytes = max_bytes.is_some_and(|m| !cur.is_empty() && bytes + size > m);
        if cur.len() >= max_items || over_bytes {
            out.push(std::mem::take(&mut cur));
            bytes = 0;
        }
        bytes += size;
        cur.push(env.clone());
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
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
