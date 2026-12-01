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
