//! A plugin whose data lives in its own SavedVariables (`savedVariables` source with `records`):
//! each record goes out once as an envelope, and delivered ids come back as acks in Inbound.lua.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::{Arc, Mutex};
use uplink_core::sync::Engine;
use uplink_protocol::{Manifest, PushRequest, PushResponse};

/// A one-route HTTP server that accepts every message and remembers what it got.
fn server() -> (String, Arc<Mutex<Vec<PushRequest>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!(
        "http://127.0.0.1:{}/v1/uplink/messages",
        listener.local_addr().unwrap().port()
    );
    let got: Arc<Mutex<Vec<PushRequest>>> = Arc::default();
    let seen = got.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut len = 0usize;
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                    break;
                }
                if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    len = v.trim().parse().unwrap_or(0);
                }
            }
            let mut body = vec![0; len];
            reader.read_exact(&mut body).unwrap();
            let req: PushRequest = serde_json::from_slice(&body).unwrap();
            let resp = PushResponse {
                accepted: req.messages.iter().map(|m| m.id.clone()).collect(),
                rejected: vec![],
            };
            seen.lock().unwrap().push(req);
            let out = serde_json::to_vec(&resp).unwrap();
            let mut s = stream;
            write!(s, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", out.len()).unwrap();
            s.write_all(&out).unwrap();
        }
    });
    (url, got)
}

fn write(path: &Path, body: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
}

const AH_ADDON: &str = r#"
AHAddonDB = {
["v"] = 2,
["scans"] = {
{ ["id"] = "s-1795549000-0a1b", ["src"] = "replicate", ["t0"] = 1795549000, ["t1"] = 1795549012,
  ["d"] = { "2589;10x20/1,11x5/1", }, }, -- [1]
{ ["id"] = "s-1795549100-0c2d", ["src"] = "browse", ["t0"] = 1795549100, ["t1"] = 1795549160,
  ["d"] = { "2589;9;300", }, }, -- [2]
{ ["src"] = "browse", ["d"] = { }, }, -- [3] no id
},
["legacy"] = { ["scans"] = { { ["id"] = "old" } } },
}
"#;

#[test]
fn records_are_sent_once_and_acked() {
    let (url, got) = server();
    let tmp = tempfile::tempdir().unwrap();
    let wow = tmp.path().join("_forever_");
    write(
        &wow.join("Interface/AddOns/Uplink/Uplink.toc"),
        "## Interface: 16001\n",
    );
    let sv = wow.join("WTF/Account/TEST/SavedVariables/AHAddon.lua");
    write(&sv, AH_ADDON);
    let manifest: Manifest = serde_json::from_value(serde_json::json!({
        "id": "ah-addon", "name": "AH Addon", "mode": "out", "version": "2.0.0",
        "sources": [{ "type": "savedVariables", "file": "AHAddon.lua", "key": "AHAddonDB",
                      "records": "$.scans[*]", "recordId": "id", "recordTs": "t1", "kind": "scan", "ack": true }],
        "push": { "url": url, "auth": "none", "batch": { "maxItems": 10, "maxBytes": 300 } },
        "permissions": { "network": ["127.0.0.1"] }
    }))
    .unwrap();
    assert!(uplink_protocol::manifest_problems(&manifest).is_empty());
    let mut e = Engine::new(
        wow.clone(),
        tmp.path().join("data"),
        vec![manifest],
        Box::new(|_| {}),
    )
    .unwrap();

    assert!(
        e.watched_files().contains(&sv),
        "the plugin's own file is watched"
    );
    let envs = e.read_all();
    assert_eq!(
        envs.len(),
        2,
        "records without an id are skipped; legacy is not selected"
    );
    assert_eq!((envs[0].kind.as_str(), envs[0].ts), ("scan", 1795549012));
    assert_eq!(envs[0].data["d"][0], "2589;10x20/1,11x5/1");
    assert_eq!(e.push(&envs), 2);
    assert_eq!(got.lock().unwrap().len(), 2, "maxBytes split the batch");

    e.write_inbound(true).unwrap();
    let inbound = std::fs::read_to_string(wow.join("Interface/AddOns/Uplink/Inbound.lua")).unwrap();
    assert!(
        inbound.contains(r#"["acks"] = {"s-1795549000-0a1b", "s-1795549100-0c2d"}"#),
        "{inbound}"
    );

    // Read again: nothing new is sent. The addon then drops the first scan; its ack goes away.
    let envs = e.read_all();
    assert_eq!(e.push(&envs), 0);
    assert_eq!(got.lock().unwrap().len(), 2);
    write(
        &sv,
        &AH_ADDON.replace(
            r#"{ ["id"] = "s-1795549000-0a1b""#,
            r#"{ ["x"] = "s-1795549000-0a1b""#,
        ),
    );
    e.read_all();
    assert_eq!(
        e.plugin_acks("ah-addon"),
        vec!["s-1795549100-0c2d".to_string()]
    );
}
