# Phase 0: the gossip test

*2026-12-04: the gossip test code was removed from UplinkTest, which now only tests Uplink ([uplink-test.md](uplink-test.md)). It is kept on branch `claude/gossip-test`. In-game gossip is Cooldown Bazaar's job (on AceComm); the party/raid route and the cooldown scan are tested there.*

*Status 2026-12-02: first solo run done (one player, client 1.60.1 build 71139). Still to do: the run with a second player, which is what proves delivery between players, and the cooldown scan.*

Roadmap Phase 0 asks three questions before anything is built on in-game messages:

1. Do hidden addon messages on a custom chat channel work in WoW Forever?
2. If not, does the fallback work: a hidden channel used only to see who is online with the addon (its member list), with the data going by addon whisper? And which other routes (guild, group, say, yell) carry addon messages?
3. Which profession cooldowns exist in Forever, and how long are they?

The answers decide how far relaying for players without Uplink (Phase 2) can reach, and which cooldowns the marketplace supports.

## What we knew before testing

- **Custom channels.** Early November 2026 reports said addon messages on a custom channel are accepted by the client but never delivered; a later forum note said it "appears fixed". Another published Forever profession addon probed this on 2026-10-20: joining a hidden channel and sending to it works, but it is throttled hard (about 8 at once; one every half second was still too fast), and on 2026-11-09 players got "That operation is not permitted in this channel." when it sent. It now sends one message every 3 s at most and backs off after a refusal.
- **Names.** Forever characters have a first and a last name, and first names are not unique. Whispers need the full name ("Ana Smith"), and an addon message's sender reads that way too. A whisper to the first name alone found nobody (same addon, 2026-10-07). Cooldown Bazaar's `Comm.lua` assumes `Name-Realm` and must be checked against this.
- **AceComm** works on Forever, but it is only a wrapper over the same `SendAddonMessage` calls, so it changes nothing here.
- **General and Trade** refuse addon messages on Classic clients; the test checks this once.

## The test addon

`addon/UplinkTest` (internal, never shipped). Install with `npm run addon:deploy` (copies it into `_forever_\Interface\AddOns\UplinkTest`; `/reload` picks it up, Forever loads new addons without a restart). Commands:

| Command | What it does |
|---|---|
| `/ult run` | The whole test, about a minute (see below) |
| `/ult ping Full Name` | One addon whisper ping to a player |
| `/ult roster` | Who is in the hidden channel now |
| `/ult cd` | Profession cooldowns (open the profession window once first) |
| `/ult report` | The last run's summary again |
| `/ult join`, `/ult leave`, `/ult auto on/off` | The hidden channel by hand; whether to join it at login (on by default) |
| `/ult clear` | Empty the saved log |

How it works: every ping has a random id. A client that hears another player's ping answers with a **pong** by addon whisper to the sender, exactly as the game named them. So a pong proves the route *and* the whisper back. The other player only needs the addon loaded; it answers by itself. Messages go out one every 1.2 s, only after a command or in answer to a ping, and nothing is posted to chat players can read.

`/ult run` does, in order:

1. Joins the hidden channel `UplinkTestNet` (also done 15 s after login) and keeps it out of the chat windows.
2. Sends 3 addon messages on it and counts how many come back to the sender.
3. Reads the member list two ways: the Channels pane data (`GetChannelRosterInfo`) and `ListChannelByName`.
4. Whispers itself (full name, and first name only) and every other member.
5. Pings guild, party or raid, say and yell.
6. Sends one ping to General and one to Trade (expected: refused).
7. Waits for pongs and prints a summary.

Everything printed is also saved in `UplinkTestDB` (`WTF\Account\<account>\SavedVariables\UplinkTest.lua`), written at `/reload` and logout. Never commit that file: it holds character names.

## How to run it (Harm and a leatherworker friend)

1. Both: install the addon and `/reload`. Same faction, same realm.
2. Both: stand next to each other (for say and yell), invite each other to a group, and be in the same guild if you can.
3. Friend: just stay online. Optionally `/ult cd` after opening Leatherworking once.
4. Harm: `/ult run`, wait for the summary. Then the friend runs `/ult run` too, so both directions are covered.
5. Both: open the profession window once, then `/ult cd`.
6. Both: `/reload`. Harm's log can be read straight from his SavedVariables; the friend sends a screenshot of the summary or their `UplinkTest.lua`.
7. Optional: repeat away from each other (different zones, no group) to see that the channel and whispers don't depend on being close.

## Results

### Routes

| Route | Send result | Delivered | Notes |
|---|---|---|---|
| Addon messages on the hidden channel | sent, 3 of 3 | came back to the sender 3 of 3; the other player heard it and answered (2026-12-04, two players) | no refusal notice. The early-November "accepted but not delivered" bug did not show |
| Member list, Channels pane | `GetChannelRosterInfo` does not exist | | the pane entry is found, but its member count is empty |
| Member list, `ListChannelByName` | works | lists the members, the channel owner marked `*`, names as "First Last" | answer kept out of chat by the addon |
| Addon whisper, full name | sent | came back (whisper to self); the other player got it and answered (2026-12-04) | sender reads as "First Last" |
| Addon whisper, first name only | sent | no (whisper to self, 2026-12-04) | whispers need the full "First Last" name |
| Guild | sent | came back to the sender; the other player answered (2026-12-04) | |
| Party / raid | | | not in a group yet |
| Say | refused: chat type not allowed (code 4) | | addon messages can't use SAY on Forever |
| Yell | refused: chat type not allowed (code 4) | | addon messages can't use YELL on Forever |
| General | the client says sent | no; in the two-player run nobody answered either | server notice `NOT_ALLOWED_IN_CHANNEL` |
| Trade | the client says sent | no | server notice `NOT_ALLOWED_IN_CHANNEL`; in the 2026-12-04 run the second player's client refused it as "invalid channel" (probably not in a city) |

Other things the first run showed:

- `UnitName("player")` returns the first name and the **last name** as its two values (on Classic its second value is the realm). `GetUnitName("player", true)` gives "First Last". `GetRealmName()` returned nothing.
- The profession API is the current one (`C_TradeSkillUI`): `GetTradeSkillCooldown` doesn't exist and `TRADE_SKILL_UPDATE` isn't an event. The cooldown scan was rewritten for it after the first run.
- Registering an event the client doesn't know raises an error and stops the addon from loading. Register events with `pcall`, and last.

### Profession cooldowns

Starting list: the Classic values Cooldown Bazaar uses (`cooldown-bazaar/docs/cooldowns.md`). The test fills in what Forever really has; the scan also records any other recipe with a cooldown.

| Profession | Cooldown | Classic length | Forever length | Spell id | Seen by |
|---|---|---|---|---|---|
| Alchemy | Transmute: Arcanite | 48 h | | 17187 | |
| Alchemy | Elemental transmutes | 24 h | | | |
| Alchemy | Transmute: Mithril to Truesilver | 48 h | | | |
| Alchemy | Transmute: Iron to Gold | 48 h | | | |
| Tailoring | Mooncloth | 92 h | | 18560 | |
| Leatherworking | Refined Deeprock Salt (Salt Shaker, item 15846) | 72 h | | | |
| Leatherworking | Cured Rugged Hide | 72 h | | 19047 | |

A cooldown's full length can only be read while it is running (`GetSpellCooldown` gives start and length), so the best moment for `/ult cd` is right after crafting one.

## Conclusions

*To be written after the test: which transport Cooldown Bazaar uses, and what that means for relaying in Phase 2.*
