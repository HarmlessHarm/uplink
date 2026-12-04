# Phase 1: the two-way pipe

*Status 2026-12-02: first version built. Checked with two simulated players on one PC (the addons run in Lua 5.1 with a mocked game, the app and the relay are the real programs). Not yet run in the game.*

Goal (roadmap): the test addon sends something, the app delivers it to a server, and the answer shows up in game at the next login. First on one PC, then between two players on different PCs. **Done when two players on different PCs see each other's test messages in game, through Uplink only.**

## What exists

| Part | Where | What it does |
|---|---|---|
| Hub addon | `addon/Uplink` | `Uplink:Register`, `Send`, `GetInbound`, `OnInbound`; outbox in `UplinkDB`; prunes acked messages at load; `/uplink` shows its status |
| App (no window yet) | `crates/uplink-cli` (`uplink.exe`) | watches `Uplink.lua` in every account's SavedVariables; sends new outbox messages after each `/reload` or logout; fetches inbound data at start, right after each `/reload` or logout (after sending) and every 15 minutes (`--pull-every`; `npm run dev:uplink` uses 5 s); rewrites `Interface\AddOns\Uplink\Inbound.lua` whenever it changed, also while WoW runs |
| Core | `crates/uplink-core` | SavedVariables parser (from Emporion), Lua and JSON conversion, manifests, sync engine, "is WoW running" (only a client inside the chosen `_forever_` folder counts) |
| Wire types | `crates/uplink-protocol`, `schema/*-v1.json` | envelope, push answer, inbound answer, plugin manifest v1 |
| Test relay | `server/ingest` | stores messages per plugin, serves the last 200 back to everyone; files, no sign-in; Docker image for the VPS |
| Test plugin | `addon/UplinkTest` + `examples/uplink-test/manifest.json` | the dashboard: `/ult send <text>`, `/ult trip`, `/ult outbox`, `sent`, `server`, `inbox` ([uplink-test.md](uplink-test.md)). Until 2026-12-04 this was `/ult note` and the gossip test |

How a message travels: `/ult send hi` → `UplinkDB.outbox` → `/reload` writes SavedVariables → the app sends it to the relay, remembers it was delivered, fetches everyone's messages and writes `Inbound.lua` with them plus the ack → at the next `/reload` the hub drops the acked message from the outbox and UplinkTest prints the others' notes.

Things decided while building it:

- **Message ids** are ULID-like: 10 characters of time, 6 from a hash of the character, 7 random. The first simulated run gave two players the same id (Lua's unseeded `math.random`), and the relay then kept only one of the two notes; the character part rules that out.
- **No sign-in yet.** Manifests use `"auth": "none"`; the app refuses to send for a plugin that asks for `uplink-jwt` until sign-in exists (Phase 3).
- **`Inbound.lua` is written while the game runs.** The first design only wrote it with WoW closed; Forever re-reads addon files on `/reload`, so the rule was dropped for that one file (atomic write). Players get replies with a second `/reload` instead of a restart.
- **Inbound for the test plugin** is simply "the last 200 messages of this plugin from everyone". Your own messages come back too; UplinkTest counts them as "mine came back from the server", which proves the round trip on one PC.

## Step 1: one PC

1. `npm run addon:deploy` (both addons). Forever picks up new addons and `.toc` changes on `/reload`, so the game can stay open.
2. Terminal 1: `npm run dev:relay` (relay on `http://127.0.0.1:8787`).
3. Terminal 2: `npm run dev:uplink` (the app with the local manifest).
4. In WoW, check that Uplink and Uplink Test are enabled. `/ult send hello`, then `/reload`. The app prints `uplink-test: sent 1, accepted 1`.
5. Wait for the app's `wrote Inbound.lua` (a few seconds), then `/reload` again. `/ult sent` shows it delivered and `/ult server` shows it on the server (before 2026-12-04: "1 of mine came back from the server"), and `/uplink` shows the ack pruned the outbox.

## Step 2: two players

1. Start the relay on the VPS behind HTTPS ([server/ingest/README.md](../server/ingest/README.md)).
2. `npm run package:test` builds `.dev-data\dist\Uplink-test-0.1.0.zip` (the app, the plugin manifest for `https://api.uplink.harmless.tools`, both addons and a README). Both players install it and keep `uplink.exe` open while playing.
3. Each player: `/ult send ...`, then `/reload`.
4. After the other player has sent, `/reload`, wait for `wrote Inbound.lua`, and `/reload` once more (every `/reload` makes the app fetch; the next one shows the result). Each should see the other's note and gossip summary.

## Results

| Check | Result |
|---|---|
| Two simulated players, one PC (local relay) | works: each saw the other's note at "login", acks pruned the outbox, ETag gives 304 when nothing changed |
| Step 1 in game | works (2026-12-02): note sent at `/reload`, relay stored it, `Inbound.lua` written after a full quit, "1 of mine came back from the server" at login. First try failed because WoW was restarted within the app's 5 s game check; it now checks every second and warns on a too-quick restart |
| Step 2 in game, two PCs | works (2026-12-04, Harm and Numo, relay on the VPS behind https://api.uplink.harmless.tools): each player's note and Numo's `/ult run` summary reached the relay at `/reload` and showed in the other's `/ult inbox` after `/reload`, "wrote Inbound.lua", `/reload`. A `/ult note` typed before the other side had sent shows up only after their next `/reload` |
