# Uplink: roadmap

*Agreed with Harm on 2026-12-02. Each phase has a goal, what's in it, and when it counts as done. The design behind it is in [architecture.md](architecture.md).*

## How we get there

- **The cooldown marketplace is the first plugin.** It's an addon for selling and booking profession cooldowns (transmutes, leatherworking and so on) between players on the same region, ruleset and faction. It lives in its own repository and uses Uplink like any outside addon would.
- **The shared backend grows out of the marketplace.** We don't design a general service up front. The marketplace is its first customer, and the backend is opened to other developers only once it has proven itself.
- **Spend money last.** Until outside developers are on board, everything runs on Harm's VPS, and Windows installers are unsigned.
- **Windows only** until the public release for developers.

## What each phase proves

The roadmap mixes two products: **Uplink** (hub addon, app, shared backend) and the **cooldown marketplace** (a plugin built on it). Each phase says which Uplink capability it proves, and what the marketplace gets out of it. A phase is only about Uplink when the marketplace column says "nothing yet".

| Phase | Proves for Uplink | Marketplace gets |
|---|---|---|
| 0. Gossip test | Nothing directly (it decides how far relaying in Phase 2 can reach) | Whether listings can spread in game beyond the guild; the list of cooldowns |
| 1. Two-way pipe | Outbound (game → app → server) and inbound (server → app → game, via `Inbound.lua`), first for one player, then between players. Manifest v1 | Nothing yet (uses the test addon) |
| 2. Closed test | A real plugin works on the shared backend: shared data for everyone plus per-player data, server-side logic, relaying for players without Uplink | Its first working version: offers, slots, bookings, COD delivery |
| 3. Accounts | Discord sign-in and tokens that plugin servers can check | Listings and bookings tied to real accounts |
| 4. Open to players | Installs and updates the hub addon and plugins for players; runs for strangers | A public beta with real players |
| 5. Developers on board | Outside developers can use the hosted backend; pricing, signing, SDKs | Nothing new (it is the reference plugin) |

## Phase 0: Gossip test

Test whether players' addons can pass listings to each other in game (gossip), with a small **internal test addon** (`addon/UplinkTest`, never shipped to players). The same addon is used again in Phase 1.

- Do hidden addon messages on a custom chat channel work in WoW Forever? Reports from early November 2026 say they are accepted but never delivered; one later note says it was fixed. If they don't work: the pattern other Forever addons use, where the hidden channel only shows who is online with the addon and messages go to them by addon whisper.
- Does that fallback work between two players (Harm and a friend): both see each other in the hidden channel's member list, and addon whispers arrive?
- Which profession cooldowns exist in Forever, and how long are they?

**Proves for Uplink:** nothing directly; it tells us how far relaying for players without Uplink (Phase 2) can reach. **For the marketplace:** whether listings can spread beyond the guild, and which cooldowns to support.

**Done when:** all three are answered and written down in this repository.

## Phase 1: Two-way pipe, then several players

The hub addon, the test addon and a first Windows app. Reading SavedVariables reuses what Emporion already does for game → app.

1. **One PC:** the test addon sends something, `/reload`, the app picks it up and sends it to a small local test server, and the answer shows up in game at the next `/reload` (the app writes `Inbound.lua` while the game is closed; this step checks the game picks it up cleanly).
2. **Several players:** the test server moves to the VPS. Two players each send something and it shows up in the other player's game.

First version of the plugin manifest (`schema/manifest-v1.json`).

**Proves for Uplink:** both pillars (outbound and inbound), the manifest, and data moving between players. **For the marketplace:** nothing yet; this phase uses the test addon only.

**Done when:** two players on different PCs see each other's test messages in game, through Uplink only.

## Phase 2: Shared backend (private) and the cooldown marketplace, closed test

- **Shared backend v0** on the VPS: stores what plugins send, serves shared and per-player data back. Only the marketplace uses it.
- **Marketplace addon** in its own repository:
  - all profession cooldowns from the start;
  - permissive: it doesn't check whether you really know a recipe;
  - standing offers, a slot calendar, booking, delivery by cash-on-delivery mail;
  - works without the Uplink app too (in-game messages only).
- **Relaying for players without Uplink:** listings spread in game by hidden addon messages. Any Uplink user whose addon saw a listing uploads it, and every Uplink user gets it at their next login. Two safeguards:
  - a relayed listing counts as "seen by others", not "confirmed by the seller": several witnesses make it more trusted, it expires quickly, and the seller's own upload always wins;
  - the addon has a setting "my listings may be shared beyond the game" (on by default, explained on first use), and relayers only upload listings that carry it.
- **No login yet:** the backend trusts the characters the app sees in SavedVariables.

**Proves for Uplink:** a real plugin on the shared backend: shared and per-player data, server-side logic (matching bookings to slots, expiring offers), and relaying data from players without Uplink. **For the marketplace:** its first working version with real deals.

**Done when:** Harm (alchemy) and a leatherworker friend have made real deals through it, with the other cooldowns tested with mock deals.

## Phase 3: Accounts with Discord

- Sign in with **Discord** in the app (Better Auth, Discord built in), and tokens that the backend and plugin servers can check ([architecture.md, section 8](architecture.md#8-auth-design)).
- The marketplace switches from trusting files to real accounts.
- Battle.net login becomes an optional extra later.

**Proves for Uplink:** sign-in and tokens that a plugin can rely on. **For the marketplace:** listings and bookings tied to real accounts.

**Done when:** testers sign in once in the app, and the marketplace knows who they are without trusting their files.

## Phase 4: Open to players

- Public beta of the Uplink app and the cooldown marketplace: Windows only, unsigned installers, still on the VPS.
- The app installs and updates the hub addon and the marketplace addon for players.

**Proves for Uplink:** installing the hub and plugin addons for players, and running for people we don't know. **For the marketplace:** a public beta.

**Done when:** players outside our own circle use the marketplace through Uplink.

## Phase 5: Developers on board

- Open the shared backend to the first outside addon developers.
- Decide on pricing for the hosted backend. *(To confirm: running your own server stays free and open source; what's paid is the hosted backend so developers don't have to run one.)*
- Code signing for the installers, auto-updates, developer docs and small SDKs.

**Proves for Uplink:** that it works for other developers, not only for our own plugin. **For the marketplace:** nothing new; it is the reference plugin developers can look at.

**Done when:** an addon developer who isn't us has a plugin working on Uplink.

## Later

- The plugin directory, where players find addons that work with Uplink.
- macOS.
- Battle.net login and verified characters.
