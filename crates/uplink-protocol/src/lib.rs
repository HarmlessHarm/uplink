//! Uplink wire types, shared by the app, the ingest server and the Rust SDK. No I/O.
//!
//! The JSON Schemas in `schema/` are the contract; these types follow them.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One message from a plugin, as the hub addon writes it to its outbox (envelope v1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Envelope {
    /// ULID-like id, unique per message; the idempotency key.
    pub id: String,
    pub plugin: String,
    /// Envelope version (1).
    pub v: u32,
    /// The plugin's own data version.
    #[serde(default = "one")]
    pub schema: u32,
    /// Server time (epoch seconds) when the addon queued it.
    pub ts: i64,
    pub kind: String,
    /// Character GUID, when the game gave one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub char: Option<String>,
    /// Character name as other players see it ("First Last" on Forever).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default)]
    pub data: Value,
}

fn one() -> u32 {
    1
}

/// Body of `POST /v1/plugins/{id}/messages`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PushRequest {
    pub messages: Vec<Envelope>,
}

/// Answer to a push: every id is either accepted or rejected with a reason.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PushResponse {
    #[serde(default)]
    pub accepted: Vec<String>,
    #[serde(default)]
    pub rejected: Vec<Rejected>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Rejected {
    pub id: String,
    pub reason: String,
}

/// Body of `GET /v1/plugins/{id}/inbound` (inbound v1): any JSON the plugin's addon understands.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Inbound {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub etag: Option<String>,
    pub data: Value,
}

/// A plugin manifest (manifest v1, `schema/manifest-v1.json`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub mode: Mode,
    pub version: String,
    #[serde(default)]
    pub author: Option<Author>,
    #[serde(default)]
    pub addon: Option<AddonInfo>,
    #[serde(default)]
    pub sources: Vec<Source>,
    #[serde(default)]
    pub push: Option<Push>,
    #[serde(default)]
    pub pull: Option<Pull>,
    pub permissions: Permissions,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Out,
    In,
    Both,
}

impl Mode {
    pub fn sends(self) -> bool {
        matches!(self, Mode::Out | Mode::Both)
    }
    pub fn receives(self) -> bool {
        matches!(self, Mode::In | Mode::Both)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Author {
    pub name: String,
    #[serde(default)]
    pub url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddonInfo {
    pub folder: String,
    #[serde(default)]
    pub min_version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Source {
    /// Envelopes from the hub addon's outbox, optionally only some kinds.
    Outbox {
        #[serde(default)]
        kinds: Vec<String>,
    },
    /// The plugin's own SavedVariables file. With `records` and `recordId`, each record in that
    /// list becomes one envelope (id = the record's id field, data = the record), sent once, and
    /// with `ack` the delivered ids are written to `UplinkInbound.plugins[<id>].acks` so the
    /// addon can drop them. Without `records` this source is not delivered yet.
    #[serde(rename_all = "camelCase")]
    SavedVariables {
        file: String,
        key: String,
        /// Path to the list inside `key`, e.g. `$.scans[*]` (dots and a final `[*]` only).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        records: Option<String>,
        /// Field in each record that holds its unique id.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        record_id: Option<String>,
        /// Field in each record with its time (epoch seconds), used as the envelope's `ts`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        record_ts: Option<String>,
        /// The envelope `kind` for these records (default `record`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        kind: Option<String>,
        /// Write delivered record ids back for the addon (Inbound.lua).
        #[serde(default)]
        ack: bool,
    },
}

impl Source {
    /// The path segments of `records` (`$.scans[*]` -> `["scans"]`), or None when it is not a
    /// supported path.
    pub fn record_path(records: &str) -> Option<Vec<String>> {
        let p = records.trim();
        let p = p
            .strip_prefix("$.")
            .or_else(|| p.strip_prefix('$'))
            .unwrap_or(p);
        let p = p.strip_suffix("[*]")?;
        let parts: Vec<String> = p.split('.').map(str::to_string).collect();
        if parts
            .iter()
            .any(|s| s.is_empty() || s.contains(['[', ']', '*']))
        {
            return None;
        }
        Some(parts)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Push {
    pub url: String,
    #[serde(default = "post")]
    pub method: String,
    #[serde(default)]
    pub batch: Option<Batch>,
    #[serde(default)]
    pub auth: Auth,
}

fn post() -> String {
    "POST".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Batch {
    #[serde(default)]
    pub max_items: Option<usize>,
    #[serde(default)]
    pub max_bytes: Option<usize>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Auth {
    #[default]
    UplinkJwt,
    None,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pull {
    pub url: String,
    #[serde(default)]
    pub interval: Interval,
    #[serde(default)]
    pub max_bytes: Option<usize>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Interval {
    #[default]
    OnLaunch,
    OnGameExit,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Permissions {
    #[serde(default)]
    pub identity: Vec<String>,
    #[serde(default)]
    pub network: Vec<String>,
}

/// What is wrong with a manifest, beyond what serde already rejects. Empty means valid.
pub fn manifest_problems(m: &Manifest) -> Vec<String> {
    let mut out = Vec::new();
    if !is_slug(&m.id) {
        out.push(format!(
            "id \"{}\" must be a lowercase slug (a-z, 0-9, -)",
            m.id
        ));
    }
    if m.mode.sends() && m.push.is_none() {
        out.push("mode sends data but there is no push".into());
    }
    if m.mode.receives() && m.pull.is_none() {
        out.push("mode receives data but there is no pull".into());
    }
    for src in &m.sources {
        if let Source::SavedVariables {
            records,
            record_id,
            kind,
            ..
        } = src
        {
            if let Some(r) = records {
                if Source::record_path(r).is_none() {
                    out.push(format!(
                        "sources: records \"{r}\" must look like $.list[*] or $.a.b[*]"
                    ));
                }
                if record_id.as_deref().is_none_or(str::is_empty) {
                    out.push("sources: records needs recordId".into());
                }
            }
            if let Some(k) = kind {
                if k.is_empty()
                    || k.len() > 32
                    || !k
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
                {
                    out.push(format!(
                        "sources: kind \"{k}\" must be 1-32 letters, digits, _ or -"
                    ));
                }
            }
        }
    }
    let urls = m
        .push
        .iter()
        .map(|p| ("push.url", p.url.as_str()))
        .chain(m.pull.iter().map(|p| ("pull.url", p.url.as_str())));
    for (field, url) in urls {
        match host_of(url) {
            Err(e) => out.push(format!("{field}: {e}")),
            Ok(host) => {
                if !m.permissions.network.iter().any(|h| h == &host) {
                    out.push(format!(
                        "{field}: host {host} is not listed in permissions.network"
                    ));
                }
            }
        }
    }
    out
}

pub fn is_slug(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.bytes()
            .next()
            .is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// The host of an allowed URL: HTTPS anywhere, plain HTTP only on 127.0.0.1 or localhost.
pub fn host_of(url: &str) -> Result<String, String> {
    let (scheme, rest) = url
        .split_once("://")
        .ok_or_else(|| format!("\"{url}\" is not a URL"))?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.contains('@') {
        return Err("URLs with user info are not allowed".into());
    }
    let host = match authority.rsplit_once(':') {
        Some((h, port)) if port.bytes().all(|b| b.is_ascii_digit()) => h,
        _ => authority,
    }
    .to_ascii_lowercase();
    if host.is_empty() {
        return Err(format!("\"{url}\" has no host"));
    }
    match scheme {
        "https" => Ok(host),
        "http" if host == "127.0.0.1" || host == "localhost" => Ok(host),
        "http" => Err(format!("{url}: plain http is only allowed on 127.0.0.1")),
        other => Err(format!("{url}: scheme {other} is not allowed")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts() {
        assert_eq!(host_of("https://api.example/v1/x").unwrap(), "api.example");
        assert_eq!(host_of("http://127.0.0.1:8787/v1").unwrap(), "127.0.0.1");
        assert!(host_of("http://api.example/v1").is_err());
        assert!(host_of("ftp://api.example").is_err());
        assert!(host_of("https://user@api.example").is_err());
    }

    #[test]
    fn record_paths() {
        assert_eq!(
            Source::record_path("$.scans[*]"),
            Some(vec!["scans".to_string()])
        );
        assert_eq!(
            Source::record_path("a.b[*]"),
            Some(vec!["a".into(), "b".into()])
        );
        assert_eq!(Source::record_path("$.scans"), None);
        assert_eq!(Source::record_path("$.a[*].b[*]"), None);
    }

    #[test]
    fn manifest_checks_records() {
        let m: Manifest = serde_json::from_value(serde_json::json!({
            "id": "ah-addon", "name": "AH", "mode": "out", "version": "1.0.0",
            "sources": [{ "type": "savedVariables", "file": "AHAddon.lua", "key": "AHAddonDB", "records": "$.scans[*]" }],
            "push": { "url": "https://api.ah-addon.example/v1/in", "auth": "none" },
            "permissions": { "network": ["api.ah-addon.example"] }
        }))
        .unwrap();
        assert_eq!(
            manifest_problems(&m),
            vec!["sources: records needs recordId".to_string()]
        );
    }

    #[test]
    fn manifest_checks_network() {
        let m: Manifest = serde_json::from_value(serde_json::json!({
            "id": "ah-addon", "name": "AH", "mode": "both", "version": "1.0.0",
            "push": { "url": "https://api.ah-addon.example/v1/in", "auth": "none" },
            "pull": { "url": "https://other.example/v1/out" },
            "permissions": { "network": ["api.ah-addon.example"] }
        }))
        .unwrap();
        let p = manifest_problems(&m);
        assert_eq!(p.len(), 1, "{p:?}");
        assert!(p[0].contains("other.example"));
    }
}
