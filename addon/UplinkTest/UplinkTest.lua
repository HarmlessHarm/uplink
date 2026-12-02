-- UplinkTest: internal test addon for the Uplink roadmap. Never shipped to players.
--
-- Phase 0, the gossip test (docs/gossip-test.md): which in-game routes can carry hidden addon
-- messages between two players on WoW Forever, and which profession cooldowns exist.
--   * a hidden custom channel: addon messages sent on it ("CHANNEL");
--   * the same channel used only for presence: its member list, read two ways;
--   * addon whispers to the players found there (and to yourself);
--   * guild, party/raid, say and yell; General and Trade (expected to be refused).
-- Every ping carries a random id. A client that hears someone else's ping answers with a pong by
-- addon whisper to the sender, exactly as the game named them, so one pong proves both the route
-- and the whisper back. Everything is printed with an "UplinkTest" tag and kept in UplinkTestDB,
-- which the game writes to disk at /reload and logout.
--
-- Messages only go out when the player types a command, or in answer to another client's ping,
-- paced at one every SEND_GAP seconds. Nothing is ever posted to chat that players can read.

local ADDON = ...

local PREFIX = "UplinkTest" -- max 16 characters
local CHANNEL = "UplinkTestNet" -- the hidden channel
local SEND_GAP = 1.2 -- seconds between queued messages, under the ~1/s budget per prefix
local JOIN_DELAY = 15 -- seconds after login, so the game's own channels take /1, /2 first
local MAX_LOG = 3000
local MAX_PEERS = 10 -- players whispered in one run
local TAG = "|cff33ff99UplinkTest|r "

-- Enum.SendAddonMessageResult on current clients; older clients return a boolean or nothing.
local RESULT = {
	[0] = "sent",
	[1] = "invalid prefix",
	[2] = "invalid message",
	[3] = "addon message throttle",
	[4] = "chat type not allowed",
	[5] = "not in group",
	[6] = "target required",
	[7] = "invalid channel",
	[8] = "channel throttle",
	[9] = "general error",
	[10] = "not in guild",
	[11] = "addon message lockdown",
	[12] = "target offline",
}

local db -- UplinkTestDB, set at ADDON_LOADED
local session = {
	sent = {}, -- nonce -> { route, target, at }
	results = {}, -- route -> { sends = { "target: result" }, echoes, pongs = { [name] = seconds } }
	roster = {}, -- name -> how it was found
	listingUntil = 0,
	watchUntil = 0, -- system lines ("No player named ...") are logged until then
	running = false,
}

--------------------------------------------------------------------------------
-- Helpers
--------------------------------------------------------------------------------

-- A plain copy of a string the client handed over, or nil. Some values raise when touched.
local function Plain(value)
	local ok, copy = pcall(function()
		if type(value) ~= "string" or value == "" then
			return nil
		end
		return value .. ""
	end)
	return ok and copy or nil
end

-- "Ana Smith-Realm" -> "ana smith"
local function Key(name)
	name = Plain(name)
	if not name then
		return nil
	end
	name = name:gsub("%-.*$", ""):gsub("^%s+", ""):gsub("%s+$", "")
	return name:lower()
end

local function Call(fn, ...)
	if type(fn) ~= "function" then
		return false, "missing"
	end
	return pcall(fn, ...)
end

local function Now()
	return GetTime and GetTime() or 0
end

local function ServerTime()
	return (GetServerTime and GetServerTime()) or time()
end

local function After(seconds, fn)
	C_Timer.After(seconds, fn)
end

-- Chat would read "|" as an escape; the log keeps the raw text.
local function Safe(text)
	return (tostring(text):gsub("|", "||"))
end

local function Write(text, quiet)
	if db then
		db.log[#db.log + 1] = date("%Y-%m-%d %H:%M:%S") .. " " .. text
		while #db.log > MAX_LOG do
			table.remove(db.log, 1)
		end
	end
	if not quiet then
		DEFAULT_CHAT_FRAME:AddMessage(TAG .. Safe(text))
	end
end

local function Log(fmt, ...)
	Write(select("#", ...) > 0 and fmt:format(...) or fmt)
end

local function LogQuiet(fmt, ...)
	Write(select("#", ...) > 0 and fmt:format(...) or fmt, true)
end

local function NewNonce()
	return ("%x%03x"):format(ServerTime() % 65536, math.random(0, 4095))
end

local function Route(route)
	local r = session.results[route]
	if not r then
		r = { sends = {}, echoes = 0, pongs = {} }
		session.results[route] = r
	end
	return r
end

--------------------------------------------------------------------------------
-- Sending
--------------------------------------------------------------------------------

local function RawSend(text, chatType, target)
	local fn = (C_ChatInfo and C_ChatInfo.SendAddonMessage) or SendAddonMessage
	local ok, res = Call(fn, PREFIX, text, chatType, target)
	if not ok then
		return "error: " .. tostring(res), false
	end
	if res == nil or res == true then
		return "sent", true
	end
	if res == false then
		return "refused (false)", false
	end
	if type(res) == "number" then
		if res == 0 then
			return "sent", true
		end
		return "refused: " .. (RESULT[res] or ("code " .. res)), false
	end
	return tostring(res), true
end

local queue, pumping = {}, false

local function Pump()
	local item = table.remove(queue, 1)
	if not item then
		pumping = false
		return
	end
	local desc, ok = RawSend(item.text, item.chatType, item.target)
	session.watchUntil = Now() + 5
	if item.onResult then
		item.onResult(desc, ok)
	end
	After(SEND_GAP, Pump)
end

local function Enqueue(text, chatType, target, onResult)
	queue[#queue + 1] = { text = text, chatType = chatType, target = target, onResult = onResult }
	if not pumping then
		pumping = true
		After(0.05, Pump)
	end
end

-- route: our label ("channel", "whisper", "guild", ...); chatType and target as the API takes them.
local function Ping(route, chatType, target, label)
	local nonce = NewNonce()
	session.sent[nonce] = { route = route, target = label or target, at = Now() }
	Enqueue(("PING:%s:%s:%d"):format(route, nonce, ServerTime()), chatType, target, function(desc)
		local r = Route(route)
		r.sends[#r.sends + 1] = (label or target or chatType) .. ": " .. desc
		Log("send %s to %s: %s", route, label or target or chatType, desc)
	end)
end

--------------------------------------------------------------------------------
-- The hidden channel
--------------------------------------------------------------------------------

local function ChannelNumber(name)
	local ok, id = Call(GetChannelName, name)
	id = ok and tonumber(id) or 0
	return id
end

-- GetChannelList() returns id, name, disabled for each channel; finds one whose name starts with base.
local function FindGameChannel(base)
	local ok, list = pcall(function()
		return { GetChannelList() }
	end)
	if not ok then
		return nil
	end
	for i = 1, #list, 3 do
		local name = Plain(list[i + 1])
		if name and name:lower():find("^" .. base:lower()) then
			return tonumber(list[i]), name
		end
	end
end

local function ChannelListText()
	local ok, list = pcall(function()
		return { GetChannelList() }
	end)
	if not ok then
		return "unknown"
	end
	local parts = {}
	for i = 1, #list, 3 do
		parts[#parts + 1] = tostring(list[i]) .. "=" .. tostring(Plain(list[i + 1]))
	end
	return #parts > 0 and table.concat(parts, ", ") or "none"
end

local function HideChannel()
	for i = 1, (NUM_CHAT_WINDOWS or 10) do
		local frame = _G["ChatFrame" .. i]
		if frame then
			if ChatFrame_RemoveChannel then
				pcall(ChatFrame_RemoveChannel, frame, CHANNEL)
			elseif ChatFrameUtil and ChatFrameUtil.RemoveChannel then
				pcall(ChatFrameUtil.RemoveChannel, frame, CHANNEL)
			end
		end
	end
end

local function JoinChannel(why)
	if ChannelNumber(CHANNEL) > 0 then
		HideChannel()
		return true
	end
	local fn = JoinTemporaryChannel or JoinChannelByName
	local ok, a, b = Call(fn, CHANNEL)
	LogQuiet("join %s (%s): %s, returned %s, %s", CHANNEL, why, ok and "ran" or "raised", tostring(a), tostring(b))
	After(1, HideChannel)
	After(5, HideChannel)
	return false
end

local function IsOurChannel(name)
	name = Plain(name)
	return name and name:lower():find(CHANNEL:lower(), 1, true) ~= nil
end

--------------------------------------------------------------------------------
-- Who is in the channel (two ways, compared)
--------------------------------------------------------------------------------

local function AddRosterName(name, how)
	name = Plain(name)
	if not name then
		return
	end
	name = name:gsub("^[%*@]+", "")
	if session.roster[name] then
		if not session.roster[name]:find(how, 1, true) then
			session.roster[name] = session.roster[name] .. "+" .. how
		end
	else
		session.roster[name] = how
	end
end

-- Way 1: the Channels pane's data (GetChannelDisplayInfo + GetChannelRosterInfo).
local function RosterFromDisplay()
	local okN, count = Call(GetNumDisplayChannels)
	if not okN or type(count) ~= "number" then
		return "GetNumDisplayChannels missing"
	end
	for i = 1, count do
		local ok, name, header, _, number, members = Call(GetChannelDisplayInfo, i)
		if ok and not header and IsOurChannel(name) then
			Call(SetSelectedDisplayChannel, i)
			local names = {}
			for j = 1, 200 do
				local okR, who = Call(GetChannelRosterInfo, i, j)
				who = okR and Plain(who)
				if not who then
					break
				end
				names[#names + 1] = who
				AddRosterName(who, "pane")
			end
			return ("pane #%d (channel %s, count %s): %d name(s): %s"):format(
				i,
				tostring(number),
				tostring(members),
				#names,
				#names > 0 and table.concat(names, ", ") or "none"
			)
		end
	end
	return "channel not in the Channels pane list (" .. count .. " entries)"
end

-- Way 2: ListChannelByName, answered by CHAT_MSG_CHANNEL_LIST (kept out of chat while we ask).
local function AskChannelList()
	session.listingUntil = Now() + 4
	local ok, err = Call(ListChannelByName, CHANNEL)
	if not ok then
		LogQuiet("ListChannelByName: %s", tostring(err))
	end
end

local function OnChannelList(text, channelString, channelName)
	if not (IsOurChannel(channelName) or IsOurChannel(channelString)) then
		return
	end
	text = Plain(text) or ""
	local names = {}
	for who in text:gmatch("[^,]+") do
		who = who:gsub("^%s+", ""):gsub("%s+$", "")
		if who ~= "" then
			names[#names + 1] = who
			AddRosterName(who, "list")
		end
	end
	Log("member list (ListChannelByName): %d name(s): %s", #names, #names > 0 and table.concat(names, ", ") or "none")
end

local function MyNames()
	local names = {}
	local function Add(label, ok, a, b)
		if ok then
			names[#names + 1] = label .. "=" .. tostring(Plain(a)) .. (b and ("/" .. tostring(Plain(b))) or "")
		else
			names[#names + 1] = label .. "=missing"
		end
	end
	Add("UnitName", Call(UnitName, "player"))
	Add("UnitFullName", Call(UnitFullName, "player"))
	Add("GetUnitName", Call(GetUnitName, "player", true))
	return table.concat(names, ", ")
end

local function IsMe(name)
	local k = Key(name)
	if not k then
		return false
	end
	local ok, first = Call(UnitName, "player")
	first = ok and Key(first)
	if not first then
		return false
	end
	if k == first or (session.wireName and k == Key(session.wireName)) then
		return true
	end
	local okF, full = Call(GetUnitName, "player", true)
	full = okF and Key(full)
	return full ~= nil and k == full
end

--------------------------------------------------------------------------------
-- Receiving
--------------------------------------------------------------------------------

local function OnAddonMessage(prefix, text, chatType, sender, target, _, localID, channelName)
	if Plain(prefix) ~= PREFIX then
		return
	end
	text, chatType, sender = Plain(text) or "", Plain(chatType) or "?", Plain(sender) or "?"
	local kind, route, nonce = text:match("^(%u+):([%w%-]+):(%w+)")
	local via = chatType .. ((channelName and Plain(channelName)) and (" " .. Plain(channelName)) or "")
	if kind == "PING" then
		local mine = session.sent[nonce]
		if mine then
			Route(route).echoes = Route(route).echoes + 1
			-- How other clients see my name (on Forever: first and last name).
			session.wireName = session.wireName or sender
			Log('came back to me: my %s ping (via %s, sender read as "%s")', route, via, sender)
			return
		end
		db.heard[route] = db.heard[route] or {}
		db.heard[route][sender] = (db.heard[route][sender] or 0) + 1
		Log(
			'heard a %s ping from "%s" (via %s, target %s, number %s)',
			route,
			sender,
			via,
			tostring(Plain(target)),
			tostring(localID)
		)
		-- Answer to the sender exactly as the game named them.
		Enqueue(("PONG:%s:%s:%d"):format(route, nonce, ServerTime()), "WHISPER", sender, function(desc)
			Log('pong to "%s" for their %s ping: %s', sender, route, desc)
		end)
	elseif kind == "PONG" then
		local mine = session.sent[nonce]
		if not mine then
			Log('pong from "%s" for a %s ping I don\'t know (an earlier session?)', sender, route)
			return
		end
		local seconds = Now() - mine.at
		Route(route).pongs[sender] = seconds
		Log(
			'PONG from "%s": my %s ping to %s arrived and the whisper back works (%.1f s)',
			sender,
			route,
			mine.target,
			seconds
		)
	else
		Log('unknown message from "%s" via %s: %s', sender, via, text)
	end
end

--------------------------------------------------------------------------------
-- The run
--------------------------------------------------------------------------------

local function Environment()
	local okB, version, build = Call(GetBuildInfo)
	local okR, realm = Call(GetRealmName)
	local okF, faction = Call(UnitFactionGroup, "player")
	local okG, guild = Call(GetGuildInfo, "player")
	Log(
		"client %s (%s), realm %s, faction %s, guild %s",
		tostring(okB and version),
		tostring(okB and build),
		tostring(okR and Plain(realm)),
		tostring(okF and faction),
		tostring(okG and Plain(guild) or "none")
	)
	Log("my name: %s", MyNames())
	local api = {}
	for _, name in ipairs({
		"JoinTemporaryChannel",
		"JoinChannelByName",
		"LeaveChannelByName",
		"GetChannelName",
		"GetChannelList",
		"ListChannelByName",
		"GetNumDisplayChannels",
		"GetChannelDisplayInfo",
		"GetChannelRosterInfo",
		"SetSelectedDisplayChannel",
		"GetTradeSkillCooldown",
		"GetSpellBaseCooldown",
	}) do
		api[#api + 1] = name .. (type(_G[name]) == "function" and "" or " MISSING")
	end
	LogQuiet("API: %s", table.concat(api, ", "))
	LogQuiet(
		"C_ChatInfo.SendAddonMessage %s",
		tostring(C_ChatInfo ~= nil and type(C_ChatInfo.SendAddonMessage) == "function")
	)
	Log("channels now: %s", ChannelListText())
end

local function Summary()
	Log("---- summary ----")
	local order = {
		"channel",
		"whisper-self",
		"whisper-self-short",
		"whisper",
		"guild",
		"party",
		"raid",
		"say",
		"yell",
		"general",
		"trade",
	}
	for _, route in ipairs(order) do
		local r = session.results[route]
		if r then
			local pongs = {}
			for who, s in pairs(r.pongs) do
				pongs[#pongs + 1] = ("%s (%.1f s)"):format(who, s)
			end
			Log(
				"%s: %s | came back to me: %d | pongs: %s",
				route,
				table.concat(r.sends, "; "),
				r.echoes,
				#pongs > 0 and table.concat(pongs, ", ") or "none"
			)
		end
	end
	local heard = {}
	for route, senders in pairs(db.heard) do
		for who, n in pairs(senders) do
			heard[#heard + 1] = ("%s from %s x%d"):format(route, who, n)
		end
	end
	Log("pings heard from others (all sessions): %s", #heard > 0 and table.concat(heard, ", ") or "none")
	local roster = {}
	for who, how in pairs(session.roster) do
		roster[#roster + 1] = who .. " [" .. how .. "]"
	end
	Log("channel members seen: %s", #roster > 0 and table.concat(roster, ", ") or "none")
	Log("Type /reload to save this log to disk, then tell Claude.")
end

--------------------------------------------------------------------------------
-- Phase 1: the same test through Uplink (game -> app -> server -> app -> game)
--------------------------------------------------------------------------------

local PLUGIN = "uplink-test"
local hasUplink = false

local function MyGuid()
	local ok, guid = Call(UnitGUID, "player")
	return ok and guid or nil
end

-- Queue one message for the Uplink app; it leaves at the next /reload or logout.
local function SendUp(kind, data)
	if not hasUplink then
		Log("Uplink is not installed or not loaded: nothing sent through it")
		return
	end
	local id, err = Uplink:Send(PLUGIN, kind, data)
	if id then
		Log("queued for Uplink (%s, id %s): it leaves at your next /reload or logout", kind, id)
	else
		Log("Uplink refused it: %s", tostring(err))
	end
end

local function RunSummaryData()
	local routes = {}
	for route, r in pairs(session.results) do
		local pongs = 0
		for _ in pairs(r.pongs) do
			pongs = pongs + 1
		end
		routes[route] = { sends = table.concat(r.sends, "; "), echoes = r.echoes, pongs = pongs }
	end
	local members = 0
	for _ in pairs(session.roster) do
		members = members + 1
	end
	return { run = db.runs, routes = routes, members = members }
end

local function Ago(ts)
	local now = (GetServerTime and GetServerTime()) or time()
	local d = math.max(0, now - (tonumber(ts) or now))
	if d < 3600 then
		return ("%d min ago"):format(math.floor(d / 60))
	elseif d < 86400 then
		return ("%.1f h ago"):format(d / 3600)
	end
	return ("%.1f days ago"):format(d / 86400)
end

-- Shows what other players sent through Uplink (the app wrote it to Inbound.lua).
local function ShowInbound(data, entry, onlyNew)
	if not hasUplink then
		Log("Uplink is not installed or not loaded")
		return
	end
	if type(data) ~= "table" or type(data.messages) ~= "table" then
		Log("Uplink: nothing received yet (/reload once the app says it wrote Inbound.lua)")
		return
	end
	db.seenInbound = db.seenInbound or {}
	local me = MyGuid()
	local shown, fresh, mine = 0, 0, 0
	for i = #data.messages, 1, -1 do
		local m = data.messages[i]
		if type(m) == "table" then
			if m.char and m.char == me then
				mine = mine + 1
			else
				local isNew = not db.seenInbound[m.id]
				db.seenInbound[m.id] = true
				if isNew then
					fresh = fresh + 1
				end
				if (isNew or not onlyNew) and shown < 15 then
					shown = shown + 1
					local d = type(m.data) == "table" and m.data or {}
					if m.kind == "note" then
						Log(
							"%sUplink note from %s (%s): %s",
							isNew and "NEW " or "",
							tostring(m.name),
							Ago(m.ts),
							tostring(d.text)
						)
					elseif m.kind == "gossip" then
						local parts = {}
						for route, r in pairs(type(d.routes) == "table" and d.routes or {}) do
							parts[#parts + 1] = ("%s %s/%s/%s"):format(
								route,
								tostring(r.sends),
								tostring(r.echoes),
								tostring(r.pongs)
							)
						end
						table.sort(parts)
						Log(
							"%sUplink: %s ran gossip test %s (%s), saw %s member(s): %s",
							isNew and "NEW " or "",
							tostring(m.name),
							tostring(d.run),
							Ago(m.ts),
							tostring(d.members),
							table.concat(parts, " | ")
						)
					else
						Log(
							"%sUplink %s from %s (%s)",
							isNew and "NEW " or "",
							tostring(m.kind),
							tostring(m.name),
							Ago(m.ts)
						)
					end
				end
			end
		end
	end
	Log(
		"Uplink inbound: %d message(s) from others, %d new; %d of mine came back from the server (fetched %s)",
		#data.messages - mine,
		fresh,
		mine,
		entry and entry.fetchedAt and Ago(entry.fetchedAt) or "?"
	)
end

local function Run()
	if session.running then
		Log("a run is already going")
		return
	end
	if InCombatLockdown and InCombatLockdown() then
		Log("try again out of combat")
		return
	end
	session.running = true
	session.results = {}
	db.runs = (db.runs or 0) + 1
	Log("==== run %d: takes about a minute; stay online ====", db.runs)
	Environment()

	-- 1. Join the hidden channel.
	local wasIn = JoinChannel("run")
	After(wasIn and 0.5 or 3, function()
		local number = ChannelNumber(CHANNEL)
		Log("1. hidden channel %s: %s", CHANNEL, number > 0 and ("joined as /" .. number) or "NOT joined")

		-- 2. Addon messages on the hidden channel.
		if number > 0 then
			for _ = 1, 3 do
				Ping("channel", "CHANNEL", tostring(number), CHANNEL)
			end
		end

		-- 3. Who is in it, both ways.
		After(5, function()
			Log("3. member list (pane): %s", RosterFromDisplay())
			AskChannelList()
		end)

		-- 4. Whispers: to myself, then to everyone else seen in the channel.
		After(9, function()
			Log("2. channel pings that came back to me: %d of 3", Route("channel").echoes)
			local okN, first = Call(UnitName, "player")
			local short = okN and Plain(first) or "?"
			if not session.wireName then
				-- No echo on the channel: guess my full name from the member list (one match only).
				local matches = {}
				for who in pairs(session.roster) do
					if Key(who) == Key(short) or Key(who):find("^" .. Key(short):gsub("%p", "%%%0") .. " ") then
						matches[#matches + 1] = who
					end
				end
				if #matches == 1 then
					session.wireName = matches[1]
					Log('guessed my full name from the member list: "%s"', matches[1])
				end
			end
			if session.wireName then
				Log('others see my name as "%s"', session.wireName)
				Ping("whisper-self", "WHISPER", session.wireName)
			end
			if not session.wireName or Key(session.wireName) ~= Key(short) then
				Ping("whisper-self-short", "WHISPER", short)
			end
			local n = 0
			for who in pairs(session.roster) do
				if not IsMe(who) and n < MAX_PEERS then
					n = n + 1
					Ping("whisper", "WHISPER", who)
				end
			end
			Log("4. whispering %d other player(s) from the member list", n)

			-- 5. Other routes.
			if IsInGuild and IsInGuild() then
				Ping("guild", "GUILD")
			end
			if IsInRaid and IsInRaid() then
				Ping("raid", "RAID")
			elseif (IsInGroup and IsInGroup()) or (GetNumPartyMembers and GetNumPartyMembers() > 0) then
				Ping("party", "PARTY")
			end
			Ping("say", "SAY")
			Ping("yell", "YELL")

			-- 6. The game's own channels (expected: refused).
			local general = FindGameChannel("General")
			if general then
				Ping("general", "CHANNEL", tostring(general), "General")
			end
			local trade = FindGameChannel("Trade")
			if trade then
				Ping("trade", "CHANNEL", tostring(trade), "Trade")
			end

			-- 7. Wait for pongs, then sum up.
			After(SEND_GAP * (#queue + 2) + 10, function()
				Summary()
				if hasUplink then
					SendUp("gossip", RunSummaryData())
				end
				session.running = false
			end)
		end)
	end)
end

--------------------------------------------------------------------------------
-- Profession cooldowns
--------------------------------------------------------------------------------

-- Known Classic cooldowns, read on every /ult cd even with the profession window closed.
local KNOWN_SPELLS = { 17187, 18560, 19047 } -- Transmute: Arcanite, Mooncloth, Cured Rugged Hide
local KNOWN_ITEMS = { 15846 } -- Salt Shaker

local function CharKey()
	local okN, name = Call(GetUnitName, "player", true)
	local okR, realm = Call(GetRealmName)
	return tostring(okN and Plain(name)) .. " / " .. tostring(okR and Plain(realm))
end

-- Spell and item cooldowns, on the current API (C_Spell, C_Container) or the old one.
local function SpellCooldown(id)
	if C_Spell and C_Spell.GetSpellCooldown then
		local ok, info = pcall(C_Spell.GetSpellCooldown, id)
		if ok and type(info) == "table" then
			return info.startTime, info.duration
		end
	end
	local ok, start, duration = Call(GetSpellCooldown, id)
	if ok then
		return start, duration
	end
end

local function SpellName(id)
	if C_Spell and C_Spell.GetSpellInfo then
		local ok, info = pcall(C_Spell.GetSpellInfo, id)
		if ok and type(info) == "table" then
			return Plain(info.name)
		end
	end
	local ok, name = Call(GetSpellInfo, id)
	return ok and Plain(name) or nil
end

local function ItemCooldown(id)
	local fn = (C_Container and C_Container.GetItemCooldown) or GetItemCooldown
	local ok, start, duration = Call(fn, id)
	if ok then
		return start, duration
	end
end

local function ProfessionName()
	if C_TradeSkillUI and C_TradeSkillUI.GetBaseProfessionInfo then
		local ok, info = pcall(C_TradeSkillUI.GetBaseProfessionInfo)
		if ok and type(info) == "table" and Plain(info.professionName) then
			return Plain(info.professionName)
		end
	end
	local okL, name = Call(C_TradeSkillUI and C_TradeSkillUI.GetTradeSkillLine or GetTradeSkillLine)
	if okL and type(name) == "string" then
		return Plain(name)
	end
	return "?"
end

-- One recipe (spell id = recipe id) with its cooldown signals; nil when it has none.
local function RecipeCooldown(spellID, name, remaining)
	local okB, base = Call(GetSpellBaseCooldown, spellID)
	base = okB and tonumber(base) or nil
	local start, duration = SpellCooldown(spellID)
	local isDay, charges, maxCharges
	if C_TradeSkillUI and C_TradeSkillUI.GetRecipeCooldown then
		local ok, r, day, c, m = pcall(C_TradeSkillUI.GetRecipeCooldown, spellID)
		if ok then
			remaining, isDay, charges, maxCharges = r, day, c, m
		end
	end
	remaining = tonumber(remaining)
	if
		(remaining and remaining > 0)
		or (base and base > 0)
		or (tonumber(duration) and duration > 2)
		or isDay
		or (tonumber(maxCharges) and maxCharges > 0)
	then
		return {
			name = name,
			spellID = spellID,
			remaining = remaining,
			isDayCooldown = isDay,
			charges = charges,
			maxCharges = maxCharges,
			baseCooldownMs = base,
			spellCooldownStart = start,
			spellCooldownDuration = duration,
			seen = date("%Y-%m-%d %H:%M"),
		}
	end
end

local function ScanTradeSkills()
	local profession = ProfessionName()
	local found = db.cooldowns[CharKey()] or {}
	db.cooldowns[CharKey()] = found
	local scanned, withCooldown = 0, 0

	if C_TradeSkillUI and C_TradeSkillUI.GetAllRecipeIDs then
		local ok, ids = pcall(C_TradeSkillUI.GetAllRecipeIDs)
		for _, id in ipairs(ok and type(ids) == "table" and ids or {}) do
			local okI, info = pcall(C_TradeSkillUI.GetRecipeInfo, id)
			info = okI and type(info) == "table" and info or {}
			if info.learned ~= false then
				scanned = scanned + 1
				local cd = RecipeCooldown(id, Plain(info.name) or SpellName(id) or ("#" .. id))
				if cd then
					cd.profession = profession
					found[cd.name] = cd
					withCooldown = withCooldown + 1
				end
			end
		end
	else
		local okN, count = Call(GetNumTradeSkills)
		for i = 1, (okN and tonumber(count) or 0) do
			local ok, name, kind = Call(GetTradeSkillInfo, i)
			if ok and kind ~= "header" and kind ~= "subheader" then
				scanned = scanned + 1
				local _, remaining = Call(GetTradeSkillCooldown, i)
				local _, link = Call(GetTradeSkillRecipeLink, i)
				local spellID = tonumber(type(link) == "string" and link:match("enchant:(%d+)") or nil)
				local cd = spellID and RecipeCooldown(spellID, Plain(name) or ("#" .. i), remaining)
				if cd then
					cd.profession = profession
					found[cd.name] = cd
					withCooldown = withCooldown + 1
				end
			end
		end
	end
	if scanned > 0 then
		LogQuiet("scanned %s: %d recipes, %d with a cooldown", profession, scanned, withCooldown)
	end
	return scanned, withCooldown, profession
end

local function Hours(seconds)
	if not seconds or seconds <= 0 then
		return "-"
	end
	return ("%.1f h"):format(seconds / 3600)
end

local function ShowCooldowns()
	Log("---- cooldowns (%s) ----", CharKey())
	for _, id in ipairs(KNOWN_SPELLS) do
		local name = SpellName(id)
		local start, duration = SpellCooldown(id)
		local okB, base = Call(GetSpellBaseCooldown, id)
		Log(
			"spell %d %s: cooldown %s (start %s), base %s",
			id,
			tostring(name),
			Hours(tonumber(duration)),
			tostring(start),
			okB and Hours((tonumber(base) or 0) / 1000) or "?"
		)
	end
	for _, id in ipairs(KNOWN_ITEMS) do
		local start, duration = ItemCooldown(id)
		local okN, count = Call(GetItemCount, id)
		Log(
			"item %d (Salt Shaker): have %s, cooldown %s (start %s)",
			id,
			tostring(okN and count),
			Hours(tonumber(duration)),
			tostring(start)
		)
	end
	local any = false
	for char, list in pairs(db.cooldowns) do
		for name, cd in pairs(list) do
			any = true
			Log(
				"%s | %s | %s: remaining %s, day cooldown %s, charges %s/%s, full length %s, base %s (spell %s, seen %s)",
				char,
				tostring(cd.profession),
				name,
				Hours(cd.remaining),
				tostring(cd.isDayCooldown),
				tostring(cd.charges),
				tostring(cd.maxCharges),
				Hours(cd.spellCooldownDuration),
				Hours((cd.baseCooldownMs or 0) / 1000),
				tostring(cd.spellID),
				cd.seen
			)
		end
	end
	if not any then
		Log("no cooldown recipes recorded yet: open your profession window once, then /ult cd again")
	end
end

--------------------------------------------------------------------------------
-- Chat filters: keep our channel's join/leave lines and member list out of chat
--------------------------------------------------------------------------------

local function FilterNotice(_, _, _, _, _, channelString, _, _, _, _, channelName)
	return IsOurChannel(channelName) or IsOurChannel(channelString)
end

local function FilterList(_, _, _, _, _, channelString, _, _, _, _, channelName)
	return Now() < session.listingUntil and (IsOurChannel(channelName) or IsOurChannel(channelString))
end

--------------------------------------------------------------------------------
-- Events and commands
--------------------------------------------------------------------------------

local frame = CreateFrame("Frame")
local events = {}
local unknownEvents = {} -- events this client refused to register (see the end of the file)

function events.ADDON_LOADED(name)
	if name ~= ADDON then
		return
	end
	UplinkTestDB = UplinkTestDB or {}
	db = UplinkTestDB
	db.log = db.log or {}
	db.heard = db.heard or {}
	db.cooldowns = db.cooldowns or {}
	if db.autoJoin == nil then
		db.autoJoin = true
	end
	local fn = (C_ChatInfo and C_ChatInfo.RegisterAddonMessagePrefix) or RegisterAddonMessagePrefix
	local ok, res = Call(fn, PREFIX)
	Log("loaded (type /ult for help); prefix %s registered: %s %s", PREFIX, tostring(ok), tostring(res))
	if #unknownEvents > 0 then
		Log("this client doesn't know these events: %s", table.concat(unknownEvents, ", "))
	end
	if type(Uplink) == "table" and type(Uplink.Register) == "function" then
		hasUplink = pcall(Uplink.Register, Uplink, PLUGIN, { schema = 1 })
		if hasUplink then
			Uplink:OnInbound(PLUGIN, function(data, entry)
				ShowInbound(data, entry, true)
			end)
		end
	end
	LogQuiet("Uplink hub: %s", hasUplink and "registered" or "not available")
	if ChatFrame_AddMessageEventFilter then
		ChatFrame_AddMessageEventFilter("CHAT_MSG_CHANNEL_NOTICE", FilterNotice)
		ChatFrame_AddMessageEventFilter("CHAT_MSG_CHANNEL_NOTICE_USER", FilterNotice)
		ChatFrame_AddMessageEventFilter("CHAT_MSG_CHANNEL_LIST", FilterList)
	end
end

function events.PLAYER_LOGIN()
	if db.autoJoin then
		After(JOIN_DELAY, function()
			JoinChannel("login")
		end)
	end
end

function events.CHAT_MSG_ADDON(...)
	OnAddonMessage(...)
end

function events.CHAT_MSG_CHANNEL_LIST(text, _, _, channelString, _, _, _, _, channelName)
	if Now() < session.listingUntil then
		OnChannelList(text, channelString, channelName)
	end
end

function events.CHAT_MSG_CHANNEL_JOIN(_, who, _, _, _, _, _, _, channelName)
	if IsOurChannel(channelName) then
		AddRosterName(who, "join")
		Log('"%s" joined %s', tostring(Plain(who)), CHANNEL)
	end
end

function events.CHAT_MSG_CHANNEL_LEAVE(_, who, _, _, _, _, _, _, channelName)
	if IsOurChannel(channelName) then
		Log('"%s" left %s', tostring(Plain(who)), CHANNEL)
	end
end

local function OnNotice(notice, who, channelString, channelName)
	local mine = IsOurChannel(channelName) or IsOurChannel(channelString)
	if mine or Now() < session.watchUntil then
		LogQuiet(
			"channel notice %s %s (%s)",
			tostring(Plain(notice)),
			tostring(Plain(who)),
			tostring(Plain(channelString))
		)
		local n = Plain(notice) or ""
		if n ~= "YOU_JOINED" and n ~= "YOU_CHANGED" and n ~= "YOU_LEFT" then
			Log("the game said %s on %s", n, tostring(Plain(channelString)))
		end
	end
end

function events.CHAT_MSG_CHANNEL_NOTICE(notice, who, _, channelString, _, _, _, _, channelName)
	OnNotice(notice, who, channelString, channelName)
end

function events.CHAT_MSG_CHANNEL_NOTICE_USER(notice, who, _, channelString, _, _, _, _, channelName)
	OnNotice(notice, who, channelString, channelName)
end

function events.CHAT_MSG_SYSTEM(text)
	if Now() < session.watchUntil then
		LogQuiet("system: %s", tostring(Plain(text)))
		text = Plain(text) or ""
		if text:find("No player named", 1, true) or text:find("not permitted", 1, true) then
			Log("the game said: %s", text)
		end
	end
end

function events.CHANNEL_ROSTER_UPDATE(index, count)
	LogQuiet("CHANNEL_ROSTER_UPDATE %s %s", tostring(index), tostring(count))
end

function events.TRADE_SKILL_SHOW()
	After(0.5, ScanTradeSkills)
end

function events.TRADE_SKILL_UPDATE()
	ScanTradeSkills()
end

function events.TRADE_SKILL_LIST_UPDATE()
	ScanTradeSkills()
end

frame:SetScript("OnEvent", function(_, event, ...)
	local ok, err = pcall(events[event], ...)
	if not ok then
		Write("error in " .. event .. ": " .. tostring(err))
	end
end)

local HELP = {
	"/ult run - the whole gossip test (about a minute). The other player only needs the addon loaded.",
	"/ult ping Name - whisper one player a ping (use their full name as shown in game)",
	"/ult roster - who is in the hidden channel now",
	"/ult cd - profession cooldowns (open your profession window once first)",
	"/ult report - the last run's summary again",
	"/ult join | leave - join or leave the hidden channel; /ult auto on|off - join it at login",
	"/ult note <text> - send a note to the other testers through Uplink (leaves at /reload or logout)",
	"/ult inbox - what others sent through Uplink (arrives at the next /reload)",
	"/ult clear - empty the saved log",
}

SLASH_UPLINKTEST1 = "/ult"
SLASH_UPLINKTEST2 = "/uplinktest"
SlashCmdList.UPLINKTEST = function(input)
	local cmd, rest = (input or ""):match("^%s*(%S*)%s*(.-)%s*$")
	cmd = cmd:lower()
	if cmd == "run" then
		Run()
	elseif cmd == "ping" and rest ~= "" then
		Ping("whisper", "WHISPER", rest)
	elseif cmd == "roster" then
		JoinChannel("roster")
		Log("member list (pane): %s", RosterFromDisplay())
		AskChannelList()
	elseif cmd == "cd" then
		ScanTradeSkills()
		ShowCooldowns()
	elseif cmd == "note" and rest ~= "" then
		SendUp("note", { text = rest:sub(1, 200) })
	elseif cmd == "inbox" then
		if hasUplink then
			local data, entry = Uplink:GetInbound(PLUGIN)
			ShowInbound(data, entry, false)
		else
			Log("Uplink is not installed or not loaded")
		end
	elseif cmd == "report" then
		Summary()
	elseif cmd == "join" then
		JoinChannel("command")
		After(2, function()
			Log("in %s: %s", CHANNEL, tostring(ChannelNumber(CHANNEL) > 0))
		end)
	elseif cmd == "leave" then
		Call(LeaveChannelByName, CHANNEL)
		Log("left %s", CHANNEL)
	elseif cmd == "auto" then
		db.autoJoin = rest:lower() ~= "off"
		Log("join %s at login: %s", CHANNEL, tostring(db.autoJoin))
	elseif cmd == "clear" then
		db.log = {}
		db.heard = {}
		Log("log cleared")
	else
		for _, line in ipairs(HELP) do
			DEFAULT_CHAT_FRAME:AddMessage(TAG .. line)
		end
	end
end

-- Last, so an event this client doesn't know can't stop the commands above from loading.
for event in pairs(events) do
	if not pcall(frame.RegisterEvent, frame, event) then
		unknownEvents[#unknownEvents + 1] = event
	end
end
