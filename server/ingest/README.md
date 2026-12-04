# server/ingest

**Phase 1 version: a small test relay.** It stores the messages plugins send and serves them back to every player as inbound data. Storage is one JSON-lines file per plugin, and there is no sign-in yet. Postgres, accounts and per-user data come in later phases ([architecture](../../docs/architecture.md), section 9).

| Route | Does |
|---|---|
| `POST /v1/plugins/{id}/messages` | Body `{ "messages": [envelope, ...] }`. Answers `{ "accepted": [ids], "rejected": [{ "id", "reason" }] }`. Duplicate ids are accepted and stored once. |
| `GET /v1/plugins/{id}/inbound` | `{ "etag", "data": { "messages": [...], "server": {...} } }`: the plugin's last 200 messages from the past 7 days, from everyone, plus the status below. Supports `If-None-Match` (304). |
| `GET /v1/plugins/{id}/status` | What the relay holds for the plugin: `stored`, `served`, `senders`, `kinds` (count per kind), `oldestAt`, `newestAt`, `newestId`, and its limits. UplinkTest shows it as `/ult server`. |
| `GET /health` | `ok` |

Limits: 500 messages per request, 16 KB of data per message, 2,000 messages kept per plugin.

Settings (environment variables):

| Variable | Default |
|---|---|
| `UPLINK_INGEST_BIND` | `127.0.0.1:8787` (the Docker image uses `0.0.0.0:8787`) |
| `UPLINK_INGEST_DATA` | `./ingest-data` (the image uses `/data`) |
| `UPLINK_INGEST_PLUGINS` | empty = any plugin id (the image allows only `uplink-test`) |

## Run it locally

```
cargo run -p uplink-ingest
```

The manifest in `examples/uplink-test/manifest.json` points at `http://127.0.0.1:8787`.

## Run it on the VPS

Anyone who can reach it can post, so keep the plugin allowlist and put it behind HTTPS. The app refuses plain HTTP to anything but 127.0.0.1.

1. DNS: point `api.uplink.harmless.tools` at the VPS.
2. On the VPS, from a clone of this repo:
   ```
   docker compose up -d --build ingest
   ```
   This listens on `127.0.0.1:8787` only.
3. HTTPS with Caddy (it gets the certificate itself). Add this to the Caddyfile and reload:
   ```
   api.uplink.harmless.tools {
       reverse_proxy 127.0.0.1:8787
   }
   ```
4. Check from your PC: `https://api.uplink.harmless.tools/health` should say `ok`.

The release zip's `plugins/uplink-test.json` points at `https://api.uplink.harmless.tools`. For another host, change both URLs and `permissions.network` in that file.
