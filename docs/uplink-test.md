# UplinkTest: the test addon and dashboard

*Status 2026-12-04: rebuilt as a dashboard for Uplink (commands; a window comes later). Checked with two simulated players against the real app and relay (`addon/tests/simulate.py`). Not yet run in the game.*

`addon/UplinkTest` is an internal plugin (`uplink-test`, manifest in [examples/uplink-test](../examples/uplink-test/manifest.json)) that tests Uplink and nothing else. It uses only the hub's public API, so what it shows is what any plugin author gets. It never sends anything in game and never acts on a timer. The Phase 0 gossip test it used to hold lives on branch `claude/gossip-test`; in-game gossip belongs to Cooldown Bazaar (on AceComm), see the decision in the project notes.

A message's life, and where `/ult` shows it:

| Stage | Where it is | Command |
|---|---|---|
| queued | the hub's outbox in `UplinkDB`, until the next `/reload` or logout writes it to disk | `/ult outbox` |
| delivered or rejected | the app sent it; the next `Inbound.lua` acks it and the hub drops it from the outbox | `/ult sent` |
| on the server | the relay stores it and sends the plugin's last 200 messages back, with its own status | `/ult server` |
| received | other players' messages, at the `/reload` after the app fetched | `/ult inbox` |

## Commands

| Command | What it does |
|---|---|
| `/ult` | Status: hub and app versions, when the app last wrote `Inbound.lua` (warns after 30 min), waiting / confirmed / rejected counts, what the server holds, inbound age, the app's last error, the last round trip |
| `/ult send <text>` | Queue a note for every tester |
| `/ult trip` | Queue a round-trip probe. At every later load it reports where the probe is: queued, delivered, back from the server (with the time it took), rejected, or lost. `/ult trips` lists them all |
| `/ult outbox` | The last 10 messages waiting, with size and age |
| `/ult sent` | The app's last send (sent / accepted / rejected, or its error) and the last 10 messages it confirmed, with the server's reason for any rejection |
| `/ult server` | What the relay holds for `uplink-test` (count, senders, per kind, newest) and its last 10 messages, yours marked "me" |
| `/ult inbox` | Messages from other players, NEW since you last looked (stress messages are counted, not listed). New ones also print by themselves at login |
| `/ult check` | Tests the hub's API in game without the network: refusals (bad id, unregistered plugin, bad kind, over 16 KB, unsaveable value), a valid send, ids unique and ordered, `Status`, app seen. Queues two `check` messages |
| `/ult stress <count> [bytes]` | Queues many messages to test the caps (2,000 messages or 512 KB per plugin, oldest dropped) and the app's batching (200 per request) |
| `/ult log`, `/ult clear` | The last 20 lines again; empty the log and the trips |

`/uplink` (the hub's own command) shows the same per plugin for every registered plugin.

## How to test

On one PC (the [two-way pipe](two-way-pipe.md) step 1 setup):

1. `npm run addon:deploy`, `npm run dev:relay`, `npm run dev:uplink`.
2. In game: `/ult` (app "never seen" the first time), `/ult check`, `/ult send hello`, `/ult trip`.
3. `/reload`. The app prints `uplink-test: sent 4, accepted 4` and `wrote Inbound.lua`.
4. `/reload` again. The trip reports "came back from the server"; `/ult sent`, `/ult server` and `/ult` show the rest.

With two players, use the tester zip (`npm run package:test`) as before. The VPS relay must be redeployed from this branch for `/ult server` to show server counts; an older relay still works, it just sends no status.

Outside the game: `cargo build -p uplink-cli -p uplink-ingest` and `python addon/tests/simulate.py` (needs `pip install lupa`). It runs the real addons under Lua 5.1 with a small WoW mock, the real relay and `uplink sync`, for two players, and checks every command above plus rejections, caps, privacy and app errors.

## Later

- A window with the four stages as tabs, and send / trip buttons.
- A peers tab if gossip ever moves into Uplink as a shared library.
