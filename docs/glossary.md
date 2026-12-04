# Glossary

| Word | Meaning |
|---|---|
| **Uplink** | The whole project: the desktop app, the hub addon and the hosted service. Also the addon folder, Lua global and `/uplink` command. |
| **Hub addon** | The `Uplink` WoW addon. Other addons call it to send data and receive inbound data. |
| **Plugin** | An addon that plugs into Uplink, described by a manifest. Earlier drafts called these "Gizmos"; that name is dropped. |
| **Manifest** | The JSON file that describes a plugin: its addon, what it sends and receives, where to, and what it may know about the user. Validated against `schema/manifest-v1.json`. |
| **Plugin directory** | The future place where players find and install plugins. Earlier drafts called it "the Workshop"; that name is dropped. |
| **Outbound / inbound** | The two pillars. Outbound: game → app → server. Inbound: server → app → game. A manifest's `mode` is `out`, `in` or `both`. |
| **Outbox** | The list of envelopes the hub addon keeps in `UplinkDB` until the app acknowledges them. |
| **Envelope** | One message: `id` (ULID), `plugin`, `v`, `ts`, `kind`, `char`, `data`. |
| **Ack** | The app tells the hub, via `Inbound.lua`, which envelope ids were delivered, so the hub can drop them. |
| **Inbound.lua** | A Lua file the app writes into the hub addon's folder whenever new data arrives. The game reads it at the next `/reload` or login. |
| **Passthrough** | Sending an addon's own SavedVariables as JSON, without any Lua changes. |
| **Pairwise sub** | A user id that is different for every plugin, so plugin authors can't join their user lists. |
| **Identity level** | `discord`, `bnet` or `bnet_chars`: how much we know about who the user is in WoW. |
