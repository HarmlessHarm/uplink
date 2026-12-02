# Uplink: roadmap

*Agreed with Harm on 2026-12-02. Each phase has a goal, what's in it, and when it counts as done. The design behind it is in [architecture.md](architecture.md).*

## How we get there

- **The cooldown marketplace is the first plugin.** It's an addon for selling and booking profession cooldowns (transmutes, leatherworking and so on) between players on the same region, ruleset and faction. It lives in its own repository and uses Uplink like any outside addon would.
- **The shared backend grows out of the marketplace.** We don't design a general service up front. The marketplace is its first customer, and the backend is opened to other developers only once it has proven itself.
- **Spend money last.** Until outside developers are on board, everything runs on Harm's VPS, and Windows installers are unsigned.
- **Windows only** until the public release for developers.

## Phase 0: In-game tests

Answer the questions we are guessing at today, with a small **internal test addon** (`addon/UplinkTest`, never shipped to players). The same addon is used again in Phase 1.

- Do hidden addon messages on a custom chat channel work in WoW Forever? (If not: guild and whisper only, with less reach.)
- Does an `Inbound.lua` file that the app writes while the game is closed get loaded cleanly at the next login and `/reload`?
- Which profession cooldowns exist in Forever, and how long are they?

**Done when:** all three are answered and written down in this repository.

## Phase 1: Two-way pipe, then several players

The hub addon, the test addon and a first Windows app. Reading SavedVariables reuses what Emporion already does for game → app.

1. **One PC:** the test addon sends something, `/reload`, the app picks it up and sends it to a small local test server, and the answer shows up in game at the next `/reload`.
2. **Several players:** the test server moves to the VPS. Two players each send something and it shows up in the other player's game.

First version of the plugin manifest (`schema/manifest-v1.json`).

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

**Done when:** Harm (alchemy) and a leatherworker friend have made real deals through it, with the other cooldowns tested with mock deals.

## Phase 3: Accounts with Discord

- Sign in with **Discord** in the app (Better Auth, Discord built in), and tokens that the backend and plugin servers can check ([architecture.md, section 8](architecture.md#8-auth-design)).
- The marketplace switches from trusting files to real accounts.
- Battle.net login becomes an optional extra later.

**Done when:** testers sign in once in the app, and the marketplace knows who they are without trusting their files.

## Phase 4: Open to players

- Public beta of the Uplink app and the cooldown marketplace: Windows only, unsigned installers, still on the VPS.
- The app installs and updates the hub addon and the marketplace addon for players.

**Done when:** players outside our own circle use the marketplace through Uplink.

## Phase 5: Developers on board

- Open the shared backend to the first outside addon developers.
- Decide on pricing for the hosted backend. *(To confirm: running your own server stays free and open source; what's paid is the hosted backend so developers don't have to run one.)*
- Code signing for the installers, auto-updates, developer docs and small SDKs.

**Done when:** an addon developer who isn't us has a plugin working on Uplink.

## Later

- The plugin directory, where players find addons that work with Uplink.
- macOS.
- Battle.net login and verified characters.
