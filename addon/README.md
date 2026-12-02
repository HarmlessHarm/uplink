# addon/

- `Uplink/`: the hub addon, exactly as it goes into `Interface/AddOns/Uplink`: `Uplink.toc`, `Uplink.lua` (Register, Send, GetInbound, OnInbound; outbox with ULID-like ids, ack pruning and size caps; `/uplink` status) and an empty `Inbound.lua` stub that the app overwrites.
- `UplinkTest/`: an internal test addon, never shipped to players. Phase 0 (the gossip test, [docs/gossip-test.md](../docs/gossip-test.md)) and later the Phase 1 round-trip test. `/ult` in game.
- `tests/`: busted specs on Lua 5.1 with a small WoW API mock (`tests/mock/`). Run with `busted addon/tests`.

Nothing else goes in `Uplink/`, so a release zip is that folder. See [docs/architecture.md](../docs/architecture.md) section 4.
