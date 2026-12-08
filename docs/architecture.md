# Uplink: architecture

*Draft v2, 2026-12-01 (two pillars, ingestion layers, app-managed addon installs, updater). Copied into the repo with the final names: Uplink, plugins, the plugin directory (= marketplace), hosting at `uplink.harmless.tools`. Open-source desktop companion app, a hub addon, and a small hosted service for addon builders. The game is World of Warcraft: Forever (Blizzard's official Classic+), so Blizzard's addon rules and API terms apply. The diagrams are in [diagrams/](diagrams/).*

## 1. Recommendations in one screen

| Topic | Recommendation |
|---|---|
| Login | **Discord first; Battle.net is a future addition** (decided 2026-12-02) that adds WoW-verified accounts. Both go through our own auth server, never directly from the desktop app. |
| Proving WoW Forever characters | **Yes, but unofficially.** `/profile/user/wow?namespace=profile-forever-{region}` with a user token (`wow.profile`) lists the account's Forever characters. Undocumented, no Blizzard statement, character endpoints are flaky. Treat it as a bonus that can break, not as the foundation. |
| Auth server | **Better Auth (self-run, small Node service) on Postgres, hosted on Neon.** Supabase is the fallback if we don't want to run a Node process. |
| Tokens for third parties | **Our auth server is an OAuth 2.1 / OIDC provider.** Plugins' backends verify short-lived JWTs against our JWKS (`iss`, `aud`, `exp`, `sub`). |
| Desktop app | Rust + Tauri, same stack as Emporion. OAuth public client with PKCE and a loopback redirect on `127.0.0.1:<random port>` (RFC 8252). Refresh token in the OS keychain. |
| Plugins | Declarative JSON manifests only, validated against a published JSON Schema. No plugin code runs in the app. |
| Two pillars | **Data outbound** (addon → author's server, e.g. dashboards) and **Data inbound** (external data → addon: cross-user sync, web app → WoW). A plugin declares `mode`: `out`, `in` or `both`. |
| Ingestion | **Standardise the transport, not the data.** The app delivers the addon's own data as JSON in an envelope; the author's code owns all logic. Optional outbox shaping in Lua and manifest selectors to send less. |
| Addon installs | **The app installs and updates the hub addon itself**, and a plugin's own addon when the plugin is enabled. CurseForge/WowUp are an optional second route. |
| App updates | **Tauri updater plugin + GitHub Releases.** CI publishes signed installers and `latest.json`; the app checks the signature. No server of our own. |
| Hosted service | One Rust (axum) ingest/relay API next to the auth server, sharing one Postgres. Optional for plugin authors: they can also point the manifest at their own server and just verify our tokens. |

## 2. Research findings

### 2.1 Battle.net OAuth and WoW Forever

**Login itself: yes.** Battle.net OAuth (authorization code flow) is open to any registered developer client. You get a stable numeric account id (`sub`/`id`) and the BattleTag from `https://{region}.battle.net/oauth/userinfo`. No email is released. next-auth and Ory both ship Battle.net providers; issuers are `https://{us|eu|kr|tw}.battle.net/oauth`.

**Constraints that shape the design:**
- Battle.net clients are **confidential** (client id + secret). Public clients with PKCE were requested on the forum in late 2024 and not offered then. So a desktop app cannot talk to Battle.net directly without shipping a secret. Our auth server holds the secret and brokers the login. (We could not read the official OAuth guide, it blocks automated fetches; re-check PKCE status there.)
- Old quirk: id_token `iss` didn't match discovery (2019, reportedly fixed). Use the userinfo endpoint as the source of truth instead of relying on the id_token.

**Forever characters: works today, unofficially.**
- Community probing since launch (2026-11-05) found `static-forever-{region}`, `dynamic-forever-{region}` and `profile-forever-{region}` namespaces. They are not in Blizzard's docs.
- `GET /profile/user/wow?namespace=profile-forever-eu` with a user token (`wow.profile` scope) returns the player's Forever characters (name, surname, class, race, faction, level). There is no realm field, which matches the realmless rulesets.
- Per-character endpoints are unreliable: characters appear only from level 10 and after a logout, media lags, and several EU reports (2026-11-06, 2026-11-20) show 404s for some accounts and 200s for others. The account-wide "Community Sites and Apps" privacy toggle helped some players, not all.
- No Blizzard staff reply or timeline in any Forever API thread.

**Verdict: yes for identity (BattleTag + account id), "works but unofficial" for the character list.** Design for it, flag it as best-effort, and never block a user because the character call failed.

### 2.2 Discord OAuth

- Mature, built in to both Better Auth and Supabase. Scopes `identify` (id, username, avatar) and optionally `email`. Brokered through our server with a client secret, so PKCE/public-client rules on Discord's side don't matter for us.
- Proves "this is Discord user X", **not** that they play WoW. Most addon communities live on Discord, so it's a good fallback and a natural identity for community features (guild bots, roles).
- Small bonus: Discord's `connections` scope lists accounts the user linked to Discord, which can include Battle.net (BattleTag only, no characters). Useful as a hint, not as proof.

**Verdict: offer it, label Discord-only users as "not WoW-verified" unless they also link Battle.net.** Account linking (one user, several identities) is supported by both auth options below.

### 2.3 Better Auth on Neon vs Supabase

| | Better Auth + Neon | Supabase (Auth + Postgres) |
|---|---|---|
| What it is | TypeScript auth library you run in your own small Node service; data in any Postgres | Hosted platform (GoTrue auth, Postgres, storage, edge functions) |
| Battle.net | `generic-oauth` plugin with explicit endpoints, PKCE on by default | Custom OAuth2 provider (`custom:battlenet`), `email_optional: true`. Free plan: max 3 custom providers |
| Discord | Built in | Built in |
| Acting as an IdP for third parties | `@better-auth/oauth-provider`: OAuth 2.1 + OIDC, PKCE (S256) required, public clients (`none` auth), loopback port may vary, dynamic client registration, stored consent, resource-bound JWT access tokens | OAuth 2.1 server (since Dec 2025): auth code + PKCE, OIDC discovery, dynamic registration. Granular scopes "coming soon" |
| JWKS | `jwt` plugin, EdDSA by default, rotation, path configurable (e.g. `/.well-known/jwks.json`) | `/auth/v1/.well-known/jwks.json`, RS256/ES256 once asymmetric keys are on |
| Free tier | Neon Free: 100 CU-hours/project/month, 1 GB storage per project, scales to zero, **no pausing for inactivity** | 50k MAU, 500 MB DB, **paused after 1 week of inactivity**, 2 projects |
| First paid step | Neon Launch: usage-based, no minimum (~$5–15/mo for light load), plus a small VM/container for the Node service (~$0–5) | Pro $25/mo per org |
| Self-hosting for an OSS project | Trivial: `docker compose` with Postgres + one Node container. Contributors run the same thing locally | Possible, but the self-host stack is large (many containers) |
| Lock-in | None: plain Postgres tables | Moderate: auth schema and APIs are Supabase's |
| Runtime count | Adds a Node service next to the Rust API | No extra runtime for auth |

**Recommendation: Better Auth + Postgres on Neon.** Reasons: the OAuth 2.1 provider plugin is more complete for our main need (third parties verifying users, per-plugin audiences and consent), no inactivity pausing at $0, and open-source contributors can run the whole backend with one compose file. The cost is one small Node service; it only does auth, and everything else is Rust.

Pick Supabase instead if running and patching a Node service is the thing you most want to avoid. The design below works with either: clients only see standard OIDC discovery, JWKS and JWTs.

Note: Neon now offers a managed Better Auth ("Neon Auth") on all plans. Check whether it supports the `oauth-provider` plugin before relying on it; if it does, it removes the Node service.

## 3. System overview

```
WoW client                    Player's PC                              Hosted (optional)
-----------                   -----------                              -----------------
Small addons <──API──> Hub addon ──SavedVariables──> Uplink app   ──HTTPS──> Auth server (Better Auth)
                         ^                              │                    Ingest API (Rust/axum)
                         └──── Inbound.lua <────────────┘                    Postgres (Neon)
                                                        └──HTTPS──> Plugin author's own server
                                                                   (verifies our JWT via JWKS)
```

Data only moves at game load and logout (SavedVariables are read at login/`/reload` and written at logout/`/reload`). No automation in game: the hub never buys, posts, cancels, sends mail or acts on a timer.

## 3.1 Two pillars

| | Pillar 1: Data outbound | Pillar 2: Data inbound |
|---|---|---|
| Direction | game → SavedVariables → app → server | server → app → Inbound.lua → game |
| What it enables | Dashboards, history, analytics, backups on the author's own server | Cross-user sync of game data (shared prices, guild bank, raid sign-ups), and web app → WoW (edit a plan on a website, see it in game) |
| Latency | Seconds after /reload or logout | Next login or /reload |
| Needs a login | Yes when the endpoint wants to know who sent it; `none` for anonymous public data | Yes for per-user data; no for public data |

A plugin's manifest declares `"mode": "out" | "in" | "both"`.

- `out` and `both` are the obvious cases.
- **Recommendation (Harm hasn't confirmed yet): also allow `in` only.** Examples: a raid-schedule addon whose schedule is edited on a website, a guild price list kept by an officer, a public data feed such as a crafting-cost table. These addons never send anything, which also makes them the easiest to trust.
- The consent screen shows the pillars separately ("sends: your AH scans" / "receives: shared prices"), so users can see exactly what leaves their PC.

## 4. Hub addon

- Name: `Uplink`. SavedVariables: `UplinkDB` (account-wide).
- Small addons depend on it optionally (`## OptionalDeps: Uplink`) and talk to it through a tiny API:
  - `Uplink:Register(pluginId, { schema = 1 })`
  - `Uplink:Send(pluginId, kind, payload)` → appends an envelope to the outbox.
  - `Uplink:GetInbound(pluginId)` → data the app delivered at last load.
  - `Uplink:OnInbound(pluginId, fn)` → `fn(data, entry, isNew)` called once at `PLAYER_LOGIN`; `isNew` is true when the data changed since the previous load (also `Uplink:IsInboundNew(pluginId)`).
  - For status displays (UplinkTest uses them): `Uplink:Status(id)` → `queued`, `delivered`, `rejected` (+ reason) or `unknown`; `Uplink:Outbox(pluginId)`, `Uplink:Results(pluginId)` (last 100 delivered or rejected), `Uplink:Pending`, `Uplink:Dropped`; `Uplink.AppStatus()` (app version, when it last wrote `Inbound.lua`, stale after 30 min); `Uplink:PluginStatus(pluginId)` (the app's last send and fetch for this plugin, and its last error).
  - `Uplink.API` (1) changes only when one of these breaks; plugins check it before registering.
- Plugins that don't use the hub at all still work: the manifest can point at their own SavedVariables key instead (read-only path, no acks).
- **Outbox envelope:**
  ```lua
  { id = "01JF...ULID", plugin = "ah-addon", v = 1, ts = 1764590000, kind = "scan", char = "Player-6944-0ABC1234", data = { ... } }
  ```
  `id` is a ULID generated in Lua (time + random), unique per message and used as the idempotency key server-side.
- **Inbound.lua:** the app writes `Interface/AddOns/Uplink/Inbound.lua` (listed in the .toc), which sets `UplinkInbound = { v = 1, generatedAt = ..., app = { version = "..." }, acks = {...}, rejected = { [id] = "reason" }, plugins = { ["ah-addon"] = { fetchedAt = ..., changedAt = ..., etag = "...", data = {...}, status = { sentAt, sent, accepted, rejected, fetchedAt, sendError, fetchError, errorAt } } } }`. `rejected` lists the acked ids the server (or the app, for a kind the manifest doesn't list) refused. It is only read at load, so delivery latency is "next login or /reload", by design.
- **Identity in envelopes:** the hub records the character GUID and name; the app removes both before sending unless the manifest asks for `characters` in `permissions.identity`.
- **Acks and pruning:** on load, the hub drops outbox entries whose ids are in `UplinkInbound.acks`. Hard caps per plugin (default 2,000 messages or 512 KB serialized, oldest dropped first, with a counter so the app can report loss).
- Size discipline: SavedVariables are parsed on every login, so the hub keeps them small; bulky payloads (full AH scans) should stay in the plugin's own SavedVariables and be read by the app via the manifest.

## 5. Plugin manifest (schema draft)

Published as `https://uplink.harmless.tools/schema/manifest-v1.json` (JSON Schema 2020-12). Example:

```json
{
  "$schema": "https://uplink.harmless.tools/schema/manifest-v1.json",
  "id": "ah-addon",
  "name": "AH Addon",
  "mode": "both",
  "version": "1.2.0",
  "author": { "name": "Example Dev", "url": "https://github.com/example/ah-addon" },
  "addon": { "folder": "AHAddon", "minVersion": "1.2.0",
             "install": { "url": "https://github.com/example/ah-addon/releases/latest/download/AHAddon.zip", "sha256": "…" } },
  "sources": [
    { "type": "outbox", "kinds": ["scan"] },
    { "type": "savedVariables", "file": "AHAddon.lua", "key": "AHAddonDB",
      "select": ["$.scans[*]", "$.settings.region"], "since": "$.scans[*].ts" }
  ],
  "push": {
    "url": "https://api.ah-addon.example/v1/ingest",
    "method": "POST",
    "batch": { "maxItems": 500, "maxBytes": 1048576 },
    "auth": "uplink-jwt"
  },
  "pull": {
    "url": "https://api.ah-addon.example/v1/prices",
    "interval": "on-launch",
    "maxBytes": 262144,
    "inbound": { "key": "prices", "schema": "https://api.ah-addon.example/schema/prices-v1.json" }
  },
  "permissions": {
    "identity": ["profile", "characters"],
    "network": ["api.ah-addon.example"]
  }
}
```

Rules:
- `mode`: `out`, `in` or `both` (see 3.1). `out` needs `sources` + `push`; `in` needs `pull`.
- `id`: lowercase slug, globally unique (enforced by the future marketplace; local installs warn on clashes).
- `network` must list every host used in `push.url`/`pull.url`; the app refuses anything else. HTTPS only (except `127.0.0.1` for local dev).
- `identity`: what the plugin's backend may learn. `profile` = pairwise user id + display name; `characters` = verified character list. Shown on the consent screen when enabling the plugin.
- `pull.interval`: `on-launch` or `on-game-exit` (just before the next login, so Inbound.lua is fresh). The app also fetches right after each `/reload` or logout (once SavedVariables are written and the outbox is delivered), so the following `/reload` shows replies. No polling in game, and otherwise the app fetches at most every 15 minutes per plugin (`--pull-every` lowers that for local testing).
- `auth`: `uplink-jwt` (default), `none` (public data only).
- Manifests are signed later for the marketplace; for now they're installed from a file and the app shows the full permission list.

## 5.1 Ingestion: how authors handle their own data

Every addon stores its data differently, so the platform standardises **how data travels**, not **what it looks like**. Three layers, each optional on top of the one before:

1. **Passthrough (default, zero Lua work).** The app reads the addon's SavedVariables key, converts the Lua table to JSON, wraps it in an envelope (`plugin`, `schema`, `char`, `ts`, `id`, `data`) and posts it. Conversion rules are fixed and documented: sparse or mixed tables become objects with string keys, `1..n` tables become arrays, numbers stay numbers, no functions or userdata exist in SavedVariables anyway. The endpoint owns all parsing, dedupe and storage.
2. **Outbox shaping (in Lua).** The addon calls `Uplink:Send(pluginId, kind, payload)` with exactly the records it wants to ship. Best for event-like data (one message per scan, per trade, per sign-up) and the only path with per-message acks.
3. **Manifest selectors (no code).** `select` (JSONPath) picks parts of a big SavedVariables table, and `since` lets the app send only records newer than the last acked timestamp. This keeps uploads small without the author writing an outbox.
4. **Records from the plugin's own SavedVariables (built, 2026-12-08).** `records` (`$.scans[*]`) and `recordId` turn each entry of a list into one envelope: `id` = the record's id field, `data` = the record, `kind` and `ts` (`recordTs`) from the manifest. Each record is sent once. With `ack: true` the app writes the delivered ids to `UplinkInbound.plugins[<id>].acks`, so the addon can drop them at the next load. The addon needs no Uplink code at all and works the same without Uplink: the recommended pattern for addons with bulky data (full AH scans). Example: [schema/examples/valid/ah-addon-records.json](../schema/examples/valid/ah-addon-records.json).

On the receiving side:

- **Own server:** the author writes the pipeline in whatever language they like and verifies our JWT. We publish small SDKs (Rust, TypeScript, Python) with envelope types, JWT verification and dedupe on `id`.
- **Hosted service:** validates each envelope against the JSON Schema the author registers for that `kind` (rejects with a reason that shows up in the app), stores it as-is (`jsonb`), and delivers it by **pull** (paged API with a cursor) or **webhook** (HMAC-signed, retried). No transformations run on our side; those stay in the author's code. A later option is a per-plugin SQL view or export to the author's own Postgres.
- **Inbound** mirrors this: the author publishes JSON (per user or shared) to the hosted service or serves it from their own API; the app converts it to a Lua table in `Inbound.lua` with the same fixed rules, capped by `pull.maxBytes`.

## 6. Sync flow and acks

1. App watches `WTF/Account/*/SavedVariables/` (same watcher as Emporion).
2. On change: parse `UplinkDB` and any manifest-declared keys; new envelopes go into a local SQLite queue (`outbox(id PK, plugin, payload, status, attempts, next_try_at)`). Idempotent on `id`.
3. Push worker sends batches per plugin. The server answers with `{ "accepted": [ids], "rejected": [{ "id", "reason" }] }`. Accepted and permanently rejected ids are marked done.
4. Whenever acks or pull data change, the app rewrites `Inbound.lua` with acks for done ids plus fresh pull data, also while the game runs.
5. Hub prunes acked entries on load. Unacked entries are re-read but deduped by `id`, so double delivery is harmless.
6. The game re-reads addon files on `/reload` (checked in Forever, 2026-12-02), so `Inbound.lua` may be rewritten while WoW runs. The app writes a temp file and renames it, so a `/reload` never reads half a file; if the rename fails because the game holds the file, it retries a second later. Installing or updating addons still waits until the game is closed.

## 7. HTTP robustness (app side)

- `reqwest` + `rustls`, one client per host, connect timeout 10 s, request timeout 30 s.
- `reqwest-middleware` + `reqwest-retry`: exponential backoff with full jitter, base 1 s, max 5 min, retry on connect errors, 408, 429, 5xx; honor `Retry-After`. Persistent attempts live in the SQLite queue (`next_try_at`) so retries survive restarts.
- `Idempotency-Key` header = batch hash of message ids; servers dedupe on message ids anyway.
- Pulls use `If-None-Match` (ETag); 304 keeps the cached inbound data.
- gzip request bodies over 8 KB; enforce `maxBytes` on responses.
- Circuit breaker per host: after 5 consecutive failures, pause that plugin for 15 minutes and show it in the UI.
- Tokens: access token in memory only; refresh token in the OS keychain (`keyring` crate: Windows Credential Manager, macOS Keychain, Secret Service). 401 → one refresh → retry once → else ask the user to sign in.

## 8. Auth design

### 8.1 Desktop sign-in

1. App opens the system browser at our `/oauth2/authorize` with PKCE (S256), `state`, and `redirect_uri=http://127.0.0.1:{random}/callback`. The app is a registered **public client** (no secret), loopback port may vary (RFC 8252).
2. User picks **Sign in with Discord** (later also **Sign in with Battle.net**) on our hosted page. Our server runs the upstream OAuth flow with its client secret.
3. Battle.net path (future addition): server stores the Battle.net account id + BattleTag, then (if allowed) calls `/profile/user/wow` for each region in `profile-forever-{region}` and stores the character list with `verified_at`. Upstream tokens stay on the server, encrypted, and are used only to refresh the character list on demand.
4. Callback returns the code to the loopback listener; the app exchanges it for an access token + refresh token.
5. Users can link both providers to one account from a settings page.

### 8.2 Identity levels

| Level | How | Meaning for providers |
|---|---|---|
| `discord` | Discord only | A real Discord user; no WoW proof |
| `bnet` | Battle.net linked | A real Blizzard account (BattleTag) |
| `bnet_chars` | Battle.net + Forever character list fetched | Characters owned by that account (best-effort, may be stale) |

Optional extra signal for users without Battle.net: the app can report which character GUIDs it saw in SavedVariables. Mark that as `self_reported`, since the user controls their own files.

### 8.3 Tokens for third-party providers

- When the app pushes to a plugin, it requests an access token with `resource=https://api.ah-addon.example` (RFC 8707). The auth server only issues it if the user consented to that plugin's `identity` permissions.
- Access token = JWT, EdDSA, 15-minute lifetime:
  ```json
  {
    "iss": "https://auth.uplink.harmless.tools",
    "aud": "https://api.ah-addon.example",
    "sub": "pw_7Q2...",
    "exp": 1764590900, "iat": 1764590000,
    "azp": "uplink-desktop",
    "plugin": "ah-addon",
    "lvl": "bnet_chars",
    "chars": [{ "name": "Name-Surname", "region": "eu", "ruleset": "rp", "faction": "alliance", "verified_at": 1764500000 }]
  }
  ```
- `sub` is **pairwise per plugin** (HMAC of user id + plugin id), so two plugin authors can't join their user lists without the user's say. BattleTag is only included if the user ticks "share my BattleTag".
- Providers verify with any standard JWT library: fetch `https://auth.uplink.harmless.tools/.well-known/openid-configuration` → `jwks_uri`, cache keys, check `iss`, `aud`, `exp`. We publish a 20-line example in Rust, Node and Python.
- Web-based plugin sites can also use "Sign in with Uplink" (standard OIDC) to recognize the same user on their own website, with the same pairwise `sub`.

## 9. Hosted service

- **Auth server**: Better Auth with `generic-oauth` (Battle.net), built-in Discord, `jwt` and `oauth-provider` plugins. One Node container.
- **Ingest API** (Rust, axum, shares Emporion's crates style): for plugin authors who don't want to run a server.
  - `POST /v1/plugins/{id}/messages` (JWT with `aud` = ingest) → stores envelopes in Postgres (`messages(id PK, plugin, sub, kind, ts, data jsonb, received_at)`), dedupe on `id`.
  - `GET /v1/plugins/{id}/inbound` with ETag → per-user or shared data the plugin author published.
  - Plugin authors read their data with a plugin API key, or receive webhooks signed with HMAC (`X-Uplink-Signature`) and retried with backoff.
  - Per-user and per-plugin rate limits; payload caps from the manifest.
- **Postgres** on Neon: one database, schemas `auth` (Better Auth tables) and `ingest`.
- **Hosting**: Neon for the database; the two containers on any small host (Fly.io, Railway, a €5 Hetzner VM). Everything runs locally with `docker compose up` for contributors.
- **Privacy**: store the minimum (pairwise ids, BattleTag only if shared), retention limits per plugin, a delete-my-account endpoint that also notifies plugins via webhook.

## 9.1 Addon installs and app updates

- **The app manages addons.** It installs and updates the Uplink hub addon into `Interface/AddOns/Uplink` on first run and on each app update, and installs a plugin's own addon from `addon.install` (zip URL + sha256) when the plugin is enabled. It only writes while WoW is not running, keeps the previous version for rollback, and never touches addons it didn't install. CurseForge/WowUp stay an optional second route; if the addon is already there with a newer version, the app leaves it alone.
- **App updates** use the Tauri updater plugin: a GitHub Actions workflow builds installers for Windows and macOS, signs them with the updater key (plus OS code signing), and publishes them with a `latest.json` to GitHub Releases. The app polls `latest.json` at start, verifies the signature against the public key compiled into the app, and installs on restart. No update server of our own. (Code-signing certificates for Windows and an Apple Developer ID cost money; unsigned builds work but trigger OS warnings.)

## 10. Open questions

0. Confirm whether `in`-only plugins are allowed (recommended, see 3.1).
1. (Later, Battle.net is no longer in the first phases.) Confirm in a live test: Battle.net userinfo claims, whether `profile-forever-eu` returns characters for Harm's account, and whether the privacy toggle is needed.
2. Neon Auth (managed Better Auth): does it support the `oauth-provider` plugin? If so, drop the Node container.
3. ~~Names and domains~~ Decided: Uplink, hosted at `uplink.harmless.tools` with `auth.` and `api.` subdomains. Own domain maybe later.
4. Blizzard API terms: confirm that storing a character list for identity purposes is allowed and how long cached profile data may be kept.

## Sources

- [Forum: WoW Forever API, what works so far (2026-11-05)](https://us.forums.blizzard.com/en/blizzard/t/wow-forever-api-what-works-so-far-plus-a-ts-client/60334)
- [Forum: Forever API namespace?](https://us.forums.blizzard.com/en/blizzard/t/world-of-warcraft-forever-api-namespace/59774)
- [Forum: EU character endpoints return 404 (2026-11-06)](https://us.forums.blizzard.com/en/blizzard/t/wow-forever-eu-all-character-profile-endpoints-return-404/60355)
- [Forum: character profile 404 (2026-11-20)](https://us.forums.blizzard.com/en/blizzard/t/wow-forever-api-character-profile-returns-http-404/60709)
- [GitHub issue: Forever character endpoints](https://github.com/BradGroux/wow-forever-mission-control/issues/84)
- [Forum: PKCE for public clients](https://us.forums.blizzard.com/en/blizzard/t/hardening-oauth-20-flows-for-public-clients-with-pkce/52377/1)
- [Battle.net developer OAuth guide](https://community.developer.battle.net/documentation/guides/using-oauth) (not machine-readable; check by hand)
- [next-auth Battle.net provider](https://cdn.jsdelivr.net/npm/next-auth@4.24.13/src/providers/battlenet.ts), [Ory: Sign in with Battle.net](https://www.ory.com/docs/integrates-with/social-sign-in/battle-net)
- [Discord: account linking and PKCE](https://docs.discord.com/developers/discord-social-sdk/development-guides/account-linking-on-mobile.md)
- [Better Auth: JWT plugin](https://better-auth.com/docs/plugins/jwt), [OAuth 2.1 provider](https://better-auth.com/docs/plugins/oauth-provider), [Generic OAuth](https://better-auth.com/docs/plugins/generic-oauth)
- [Supabase: custom OAuth/OIDC providers](https://supabase.com/docs/guides/auth/custom-oauth-providers), [OAuth 2.1 server](https://supabase.com/blog/oauth2-provider), [JWTs and JWKS](https://supabase.com/docs/guides/auth/jwts), [pricing](https://supabase.com/pricing)
- [Neon pricing](https://neon.com/pricing)
