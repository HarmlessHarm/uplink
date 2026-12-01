# addon/

- `Uplink/`: the hub addon, exactly as it goes into `Interface/AddOns/Uplink`. Planned files: `Uplink.toc`, `Uplink.lua` (Register, Send, GetInbound, OnInbound; outbox with ULIDs, ack pruning and size caps) and an empty `Inbound.lua` stub that the app overwrites.
- `tests/`: busted specs on Lua 5.1 with a small WoW API mock (`tests/mock/`). Run with `busted addon/tests`.

Nothing else goes in `Uplink/`, so a release zip is that folder. See [docs/architecture.md](../docs/architecture.md) section 4.
