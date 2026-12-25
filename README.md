<p align="center">
  <img src="assets/icons/uplink-icon-dish-curved-brass.svg" width="128" alt="Uplink icon: a dish antenna sending a signal">
</p>

# Uplink

**Uplink lets World of Warcraft addons talk to the outside world.**

WoW addons can't reach the internet. Everything they know lives in SavedVariables files on your PC, read when you log in and written when you log out. Uplink is a small open-source desktop app plus a hub addon that carries that data out (to dashboards, backups, an addon author's own site) and back in (shared prices, guild plans edited on a website), at login and logout, with your consent per addon.

Built for **World of Warcraft: Forever**, Blizzard's official Classic+.

**Website: [uplink.harmless.tools](https://uplink.harmless.tools)** · **Community: [Discord](https://discord.gg/pNGTDyM8Q)**

> Status: **early prototype.** The hub addon, a first version of the app and a test server work together and have been tried in game by two players. There is no public download of the app yet. Sign-in, the hosted service and the plugin directory are still plans. See [docs/roadmap.md](docs/roadmap.md).

## How it works

```
WoW client                      Your PC                                     Hosted (optional)
----------                      -------                                     -----------------
AH addon <──Uplink API──> Uplink hub addon ──SavedVariables──> Uplink app ──HTTPS──> auth.uplink.harmless.tools
                              ^                                    │                  api.uplink.harmless.tools
                              └──────── Inbound.lua <──────────────┘
                                                                   └──HTTPS──> the addon author's own server
```

### Diagrams

Both diagrams are from the design phase. Click one to open it full size.

**Solution outline:** every part (the game, files on disk, the app, the hosted service, third parties) and how data moves out and back in.

[![Solution outline: all parts of Uplink and the two data directions](docs/diagrams/solution-outline.png)](docs/diagrams/solution-outline.svg)

**One play session:** what happens step by step from login to logout, including the optional outbox path.

[![Session timeline: one play session step by step](docs/diagrams/uplink-session-timeline.png)](docs/diagrams/uplink-session-timeline.svg)

- **Plugins** are the addons that plug into Uplink. Each plugin is described by a declarative JSON manifest: which data it sends, where to, what it receives, and what it may know about you. No plugin code runs inside the app.
- **The plugin directory** is the future place where players find plugins. Until then, you add a plugin from a manifest file.
- **Two pillars:** data outbound (game → app → server) and data inbound (server → app → game).
- **No automation in game.** The hub addon never buys, posts, cancels, mails or acts on a timer. Data only moves at login, `/reload` and logout.
- **Sign in** with Discord, Battle.net later. Addon authors verify users with standard JWTs against our JWKS, and every plugin sees a different user id.

## Parts

| Part | Where | Stack |
|---|---|---|
| Desktop app | `apps/desktop` | Rust + Tauri 2, React UI |
| Hub addon | `addon/Uplink` | Lua 5.1 (WoW) |
| Manifest + envelope schemas | `schema/` | JSON Schema 2020-12 |
| Hosted service | `server/` | Better Auth (Node) + ingest API (Rust, axum), Postgres on Neon |
| SDKs for addon authors | `sdk/` | Rust, TypeScript, Python |
| Website and the plugin directory | `apps/web` | later |

The full map is in [docs/structure.md](docs/structure.md).

## For developers

- [docs/development.md](docs/development.md): tools to install, how to run each part, CI.
- [CONTRIBUTING.md](CONTRIBUTING.md): branches, commits, reviews.
- [docs/architecture.md](docs/architecture.md): the design and the decisions behind it.
- [docs/roadmap.md](docs/roadmap.md): the phases, from in-game tests to developers on board.

## License

Licensed under either of [Apache License 2.0](LICENSE-APACHE) or [MIT](LICENSE-MIT), at your option. Contributions are accepted under the same terms (see [CONTRIBUTING.md](CONTRIBUTING.md)).

Uplink is a fan project. It is not made, endorsed or supported by Blizzard Entertainment. World of Warcraft and Battle.net are trademarks of Blizzard Entertainment, Inc.
