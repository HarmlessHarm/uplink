-- luacheck config for the Uplink hub addon and its tests. WoW runs Lua 5.1.
std = "lua51"
max_line_length = 120
codes = true
exclude_files = { ".lua/", "node_modules/", "target/" }

-- Globals the hub addon defines
globals = {
	"Uplink",
	"UplinkDB",
	"UplinkInbound",
	"SLASH_UPLINK1",
	"SlashCmdList",
}

-- WoW API the hub addon may read. Keep this list short and explicit.
read_globals = {
	"CreateFrame",
	"GetServerTime",
	"GetBuildInfo",
	"UnitGUID",
	"UnitName",
	"GetAddOnMetadata",
	"C_AddOns",
	"date",
	"time",
	"strsplit",
	"format",
	"tinsert",
	"wipe",
	"print",
}

files["addon/tests/"] = {
	std = "+busted",
	globals = { "_G" },
}

-- The internal test addon: wider WoW API (channels, tradeskills), never shipped.
files["addon/UplinkTest/"] = {
	globals = { "UplinkTestDB", "SLASH_UPLINKTEST1", "SLASH_UPLINKTEST2", "SlashCmdList" },
	read_globals = {
		"Uplink",
		"UnitGUID",
		"C_ChatInfo",
		"C_Container",
		"C_Spell",
		"C_TradeSkillUI",
		"C_Timer",
		"ChatFrameUtil",
		"ChatFrame_AddMessageEventFilter",
		"ChatFrame_RemoveChannel",
		"CreateFrame",
		"DEFAULT_CHAT_FRAME",
		"GetBuildInfo",
		"GetChannelDisplayInfo",
		"GetChannelList",
		"GetChannelName",
		"GetChannelRosterInfo",
		"GetGuildInfo",
		"GetItemCooldown",
		"GetItemCount",
		"GetNumDisplayChannels",
		"GetNumPartyMembers",
		"GetNumTradeSkills",
		"GetRealmName",
		"GetServerTime",
		"GetSpellBaseCooldown",
		"GetSpellCooldown",
		"GetSpellInfo",
		"GetTime",
		"GetTradeSkillCooldown",
		"GetTradeSkillInfo",
		"GetTradeSkillLine",
		"GetTradeSkillRecipeLink",
		"GetUnitName",
		"InCombatLockdown",
		"IsInGroup",
		"IsInGuild",
		"IsInRaid",
		"JoinChannelByName",
		"JoinTemporaryChannel",
		"LeaveChannelByName",
		"ListChannelByName",
		"NUM_CHAT_WINDOWS",
		"RegisterAddonMessagePrefix",
		"SendAddonMessage",
		"SetSelectedDisplayChannel",
		"UnitFactionGroup",
		"UnitFullName",
		"UnitName",
		"date",
		"time",
	},
}

-- The hub addon: a few more read globals than the list above.
files["addon/Uplink/"] = {
	read_globals = { "DEFAULT_CHAT_FRAME", "GetTime", "GetUnitName", "debugprofilestop" },
}
