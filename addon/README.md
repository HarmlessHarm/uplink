# addon/

- `Uplink/`: the hub addon, exactly as it goes into `Interface/AddOns/Uplink`: `Uplink.toc`, `Uplink.lua` (Register, Send, GetInbound, OnInbound and a status API; outbox with ULID-like ids, ack pruning and size caps; `/uplink` status) an empty `Inbound.lua` stub that the app overwrites, `Icon.tga` (64×64, drawn from `assets/icons/`) and `CHANGELOG.md`.
- `UplinkTest/`: an internal test addon and dashboard for Uplink, never shipped to players: send messages and see them queued, delivered, on the server and received. `/ult` in game, see [docs/uplink-test.md](../docs/uplink-test.md). (Phase 0's gossip test is on branch `claude/gossip-test`.)
- `tests/`: `simulate.py` runs both addons under Lua 5.1 (lupa) with a small WoW API mock, against the real app and test relay, for two simulated players. `pip install lupa`, `cargo build -p uplink-cli -p uplink-ingest`, then `npm run test:sim`. (busted specs are still planned.)

Nothing else goes in `Uplink/`: a release zip is that folder plus the two license files. `npm run addon:zip` builds it in `.dev-data/dist`. See [docs/architecture.md](../docs/architecture.md) section 4.
