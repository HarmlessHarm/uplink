-- UplinkTest: internal test addon and dashboard for Uplink. Never shipped to players.
--
-- It is a plugin like any other ("uplink-test", manifest in examples/uplink-test) and uses only the
-- hub's public API, so whatever it shows is what a plugin author gets. It answers four questions:
--   * what is waiting in my outbox        /ult outbox
--   * what did the app deliver or refuse  /ult sent
--   * what does the server hold           /ult server   (the test relay sends its status along)
--   * what did others send                /ult inbox
-- plus /ult check (the hub's API, no network), /ult trip (follow one message all the way round)
-- and /ult stress (fill the outbox). /ult shows a summary of all of it.
--
-- Messages only go out through Uplink (SavedVariables at /reload or logout). Nothing is sent in game
-- and nothing happens on a timer. The in-game gossip test (Phase 0) lives on branch claude/gossip-test.

local ADDON = ...

local PLUGIN = "uplink-test"
local MAX_LOG = 1000
local MAX_TRIPS = 20
local TAG = "|cff33ff99ULT|r "
local OK = "|cff33ff99pass|r"
local FAIL = "|cffff5555FAIL|r"
local WAIT = "|cffffcc00waiting|r"

local db -- UplinkTestDB
local hub -- Uplink, when it is loaded and our plugin registered

--------------------------------------------------------------------------------
-- Helpers
--------------------------------------------------------------------------------

local function Now()
	return (GetServerTime and GetServerTime()) or time()
end

local function Write(text, quiet)
	text = tostring(text)
	if db then
		db.log[#db.log + 1] = date("%H:%M:%S ") .. text:gsub("|c%x%x%x%x%x%x%x%x", ""):gsub("|r", "")
		while #db.log > MAX_LOG do
			table.remove(db.log, 1)
		end
	end
	if not quiet then
		DEFAULT_CHAT_FRAME:AddMessage(TAG .. text)
	end
end

local function Log(fmt, ...)
	Write(fmt:format(...))
end

local function Ago(ts)
	if not tonumber(ts) then
		return "never"
	end
	local d = math.max(0, Now() - ts)
	if d < 90 then
		return d .. " s ago"
	elseif d < 5400 then
		return math.floor(d / 60) .. " min ago"
	elseif d < 172800 then
		return ("%.1f h ago"):format(d / 3600)
	end
	return ("%.1f days ago"):format(d / 86400)
end

local function MyGuid()
	local ok, guid = pcall(UnitGUID, "player")
	return ok and guid or nil
end

local function Short(id)
	return type(id) == "string" and id:sub(-6) or "?"
end

local function NeedHub()
	if hub then
		return true
	end
	Log("%s Uplink (the hub addon) is not loaded: enable it in the AddOns list and /reload", FAIL)
	return false
end

-- The inbound data the app wrote for us, split up: messages from the server and its status.
local function Inbound()
	local data, entry = hub:GetInbound(PLUGIN)
	data = type(data) == "table" and data or {}
	local messages = type(data.messages) == "table" and data.messages or {}
	local server = type(data.server) == "table" and data.server or nil
	return messages, server, entry
end

local function Text(m)
	local d = type(m.data) == "table" and m.data or {}
	if m.kind == "note" then
		return tostring(d.text)
	elseif m.kind == "trip" then
		return "round trip"
	elseif m.kind == "stress" then
		return ("stress %s/%s"):format(tostring(d.i), tostring(d.n))
	elseif m.kind == "check" then
		return "self-check"
	end
	return "(" .. tostring(m.kind) .. ")"
end

--------------------------------------------------------------------------------
-- Sending
--------------------------------------------------------------------------------

local function Send(kind, data, quiet)
	local id, err = hub:Send(PLUGIN, kind, data)
	if not id then
		Log("%s Uplink refused it: %s", FAIL, tostring(err))
	elseif not quiet then
		Log("queued %s %s; it leaves at your next /reload or logout", kind, Short(id))
	end
	return id
end

local function CmdSend(text)
	if text == "" then
		Log("usage: /ult send <text>")
		return
	end
	Send("note", { text = text:sub(1, 200) })
end

local function CmdStress(args)
	local n, bytes = args:match("^(%d+)%s*(%d*)$")
	n, bytes = tonumber(n), tonumber(bytes) or 100
	if not n or n < 1 or n > 2500 or bytes > 20000 then
		Log("usage: /ult stress <count 1-2500> [bytes per message, default 100, max 20000]")
		return
	end
	local pad = ("x"):rep(math.max(0, bytes - 20))
	local queued, refused, reason = 0, 0, nil
	local before = hub:Dropped(PLUGIN)
	for i = 1, n do
		local id, err = hub:Send(PLUGIN, "stress", { i = i, n = n, pad = pad })
		if id then
			queued = queued + 1
		else
			refused = refused + 1
			reason = err
		end
	end
	Log(
		"stress: %d queued, %d refused%s, %d older dropped to stay under the caps; %d waiting now",
		queued,
		refused,
		reason and (" (" .. tostring(reason) .. ")") or "",
		hub:Dropped(PLUGIN) - before,
		hub:Pending(PLUGIN)
	)
end

--------------------------------------------------------------------------------
-- Round trip: queued -> delivered (acked) -> on the server -> back in game
--------------------------------------------------------------------------------

local function TripState(trip, messages)
	local status, reason = hub:Status(trip.id)
	local onServer = false
	for _, m in ipairs(messages) do
		if m.id == trip.id then
			onServer = true
		end
	end
	if onServer then
		return "back", ("%s came back from the server, %s after it was queued"):format(
			OK,
			trip.backAt and (trip.backAt - trip.at .. " s") or "?"
		)
	elseif status == "rejected" then
		return "rejected", ("%s the server refused it: %s"):format(FAIL, tostring(reason))
	elseif status == "delivered" then
		return "delivered", ("%s delivered; not back yet: wait for the app's \"wrote Inbound.lua\", then /reload"):format(
			WAIT
		)
	elseif status == "queued" then
		return "queued", ("%s queued: /reload to hand it to the app"):format(WAIT)
	end
	return "lost", ("%s not in the outbox, not delivered and not on the server (outbox full?)"):format(FAIL)
end

local function CheckTrips(onlyOpen)
	local messages = Inbound()
	local shown = 0
	for i = #db.trips, 1, -1 do
		local trip = db.trips[i]
		if not onlyOpen or trip.state ~= "back" then
			local state, text = TripState(trip, messages)
			if state == "back" and not trip.backAt then
				trip.backAt = Now()
				text = select(2, TripState(trip, messages))
			end
			if state ~= trip.state or not onlyOpen then
				Log("trip %s (%s): %s", Short(trip.id), Ago(trip.at), text)
				shown = shown + 1
			end
			trip.state = state
		end
	end
	return shown
end

local function CmdTrip()
	local id = Send("trip", { at = Now() }, true)
	if not id then
		return
	end
	db.trips[#db.trips + 1] = { id = id, at = Now(), state = "queued" }
	while #db.trips > MAX_TRIPS do
		table.remove(db.trips, 1)
	end
	Log(
		"trip %s queued. /reload, wait for the app's \"wrote Inbound.lua\", /reload again: its progress shows at load",
		Short(id)
	)
end

--------------------------------------------------------------------------------
-- Views
--------------------------------------------------------------------------------

local function CmdOutbox()
	local list = hub:Outbox(PLUGIN)
	Log("outbox: %d waiting for the app (they leave at /reload or logout), %d dropped so far", #list, hub:Dropped(PLUGIN))
	for i = #list, math.max(1, #list - 9), -1 do
		local m = list[i]
		Log("  %s %s, %d bytes, queued %s", Short(m.id), tostring(m.kind), m.bytes or 0, Ago(m.ts))
	end
end

local function CmdSent()
	local list = hub:Results(PLUGIN)
	local st = hub:PluginStatus(PLUGIN)
	if st then
		Log(
			"app: last send %s (%s sent, %s accepted, %s rejected)%s",
			Ago(st.sentAt),
			tostring(st.sent),
			tostring(st.accepted),
			tostring(st.rejected),
			st.sendError and (", then an error: " .. st.sendError) or ""
		)
	end
	Log("the last %d message(s) the app confirmed, newest first:", math.min(#list, 10))
	for i = 1, math.min(#list, 10) do
		local r = list[i]
		Log(
			"  %s %s %s%s",
			Short(r.id),
			tostring(r.kind),
			r.result == "rejected" and FAIL .. " rejected" or "delivered",
			r.reason and (": " .. r.reason) or ""
		)
	end
end

local function CmdServer()
	local messages, server, entry = Inbound()
	if not entry then
		Log("%s nothing from the server yet: is the app running? /reload once it says \"wrote Inbound.lua\"", WAIT)
		return
	end
	if server then
		local kinds = {}
		for kind, n in pairs(type(server.kinds) == "table" and server.kinds or {}) do
			kinds[#kinds + 1] = kind .. " " .. tostring(n)
		end
		table.sort(kinds)
		Log(
			"server: %s stored from %s player(s) (%s), newest %s; it sends back the last %s",
			tostring(server.stored),
			tostring(server.senders),
			table.concat(kinds, ", "),
			Ago(server.newestAt),
			tostring(server.served)
		)
	else
		Log("server: this relay sends no status (older version?)")
	end
	local me = MyGuid()
	Log("as fetched %s, newest first:", Ago(entry.fetchedAt))
	for i = #messages, math.max(1, #messages - 9), -1 do
		local m = messages[i]
		if type(m) == "table" then
			Log(
				"  %s %s from %s, %s: %s",
				Short(m.id),
				tostring(m.kind),
				m.char == me and "me" or tostring(m.name or "someone"),
				Ago(m.ts),
				Text(m)
			)
		end
	end
end

local function CmdInbox(onlyNew)
	local messages, _, entry = Inbound()
	if not entry then
		if not onlyNew then
			Log("inbox: nothing received yet")
		end
		return
	end
	local me = MyGuid()
	local others, fresh, shown = 0, 0, 0
	for i = #messages, 1, -1 do
		local m = messages[i]
		if type(m) == "table" and m.char ~= me then
			others = others + 1
			local isNew = not db.seen[m.id]
			db.seen[m.id] = true
			if isNew then
				fresh = fresh + 1
			end
			if (isNew or not onlyNew) and shown < 10 and m.kind ~= "stress" then
				shown = shown + 1
				Log("%s%s from %s, %s: %s", isNew and "NEW " or "", tostring(m.kind), tostring(m.name), Ago(m.ts), Text(m))
			end
		end
	end
	-- remember only what the server still sends, so this never grows past its window
	local seen = {}
	for _, m in ipairs(messages) do
		if type(m) == "table" and db.seen[m.id] then
			seen[m.id] = true
		end
	end
	db.seen = seen
	if fresh > 0 or not onlyNew then
		Log("inbox: %d message(s) from others, %d new (fetched %s)", others, fresh, Ago(entry.fetchedAt))
	end
end

local function CmdStatus()
	local app = hub.AppStatus()
	local appText
	if not app.seen then
		appText = FAIL .. " never seen: start uplink.exe, wait for \"wrote Inbound.lua\", /reload"
	else
		appText = ("%s %s, last wrote %s%s"):format(
			app.stale and WAIT or OK,
			tostring(app.version or "?"),
			Ago(app.writtenAt),
			app.stale and " (still running?)" or ""
		)
	end
	local results = hub:Results(PLUGIN)
	local rejected = 0
	for _, r in ipairs(results) do
		if r.result == "rejected" then
			rejected = rejected + 1
		end
	end
	local messages, server, entry = Inbound()
	local st = hub:PluginStatus(PLUGIN)
	Log("hub %s (API %s), app %s", tostring(hub.version or "?"), tostring(hub.API), appText)
	Log(
		"outbox %d waiting | sent: last %d confirmed, %d rejected | server: %s | inbound: %d message(s), fetched %s%s",
		hub:Pending(PLUGIN),
		#results,
		rejected,
		server and (tostring(server.stored) .. " stored") or "?",
		#messages,
		Ago(entry and entry.fetchedAt),
		hub:IsInboundNew(PLUGIN) and " (new)" or ""
	)
	if st and (st.sendError or st.fetchError) then
		Log("%s app error %s: %s", FAIL, Ago(st.errorAt), tostring(st.sendError or st.fetchError))
	end
	if #db.trips > 0 then
		local trip = db.trips[#db.trips]
		local _, text = TripState(trip, messages)
		Log("last trip %s: %s", Short(trip.id), text)
	end
end

--------------------------------------------------------------------------------
-- Self-check: the hub's API, no network. Queues one "check" message, nothing else.
--------------------------------------------------------------------------------

local function CmdCheck()
	local passed, failed = 0, 0
	local function Expect(name, ok, detail)
		if ok then
			passed = passed + 1
		else
			failed = failed + 1
		end
		Log("%s %s%s", ok and OK or FAIL, name, detail and (": " .. tostring(detail)) or "")
	end
	Expect("API version is 1", hub.API == 1, hub.API)
	local okReg = pcall(hub.Register, hub, "Not A Slug")
	Expect("Register refuses an id that is not a lowercase slug", not okReg)
	local id, err = hub:Send("not-registered", "note", {})
	Expect("Send refuses an unregistered plugin", id == nil, err)
	id, err = hub:Send(PLUGIN, "bad kind!", {})
	Expect("Send refuses a bad kind", id == nil, err)
	id, err = hub:Send(PLUGIN, "note", { text = ("x"):rep(17000) })
	Expect("Send refuses a payload over 16 KB", id == nil, err)
	id, err = hub:Send(PLUGIN, "note", { fn = print })
	Expect("Send refuses a value SavedVariables can't store", id == nil, err)
	local before = hub:Pending(PLUGIN)
	id, err = hub:Send(PLUGIN, "check", { at = Now() })
	Expect("Send queues a valid message", type(id) == "string" and #id == 26, id or err)
	Expect("the outbox grew by one", hub:Pending(PLUGIN) == before + 1)
	Expect("Status says queued", hub:Status(id) == "queued", hub:Status(id))
	local id2 = hub:Send(PLUGIN, "check", { at = Now() })
	Expect("ids are unique and sort by time", id2 and id2 > id, id2)
	local app = hub.AppStatus()
	Expect("the app has written Inbound.lua", app.seen, app.seen and Ago(app.writtenAt) or "never")
	Log("self-check: %d passed, %d failed. The 2 check messages leave at /reload like any other", passed, failed)
end

--------------------------------------------------------------------------------
-- Commands and events
--------------------------------------------------------------------------------

local HELP = {
	"/ult - status: hub, app, outbox, sent, server, inbound, last round trip",
	"/ult send <text> - send a note to every tester through Uplink",
	"/ult trip - follow one message to the server and back; /ult trips - where each one is",
	"/ult outbox | sent | server | inbox - what is waiting, delivered, on the server, received",
	"/ult check - test the hub's API in game (no network)",
	"/ult stress <count> [bytes] - queue many messages to test the outbox caps and batching",
	"/ult log - the last 20 lines again | /ult clear - empty the log and the trips",
}

local COMMANDS = {
	send = CmdSend,
	trip = CmdTrip,
	trips = function()
		if CheckTrips(false) == 0 then
			Log("no trips yet: /ult trip")
		end
	end,
	outbox = CmdOutbox,
	sent = CmdSent,
	server = CmdServer,
	inbox = function()
		CmdInbox(false)
	end,
	check = CmdCheck,
	stress = CmdStress,
	status = CmdStatus,
}

SLASH_UPLINKTEST1 = "/ult"
SLASH_UPLINKTEST2 = "/uplinktest"
SlashCmdList.UPLINKTEST = function(input)
	local cmd, rest = (input or ""):match("^%s*(%S*)%s*(.-)%s*$")
	cmd = cmd:lower()
	if cmd == "help" or cmd == "?" then
		for _, line in ipairs(HELP) do
			DEFAULT_CHAT_FRAME:AddMessage(TAG .. line)
		end
	elseif cmd == "log" then
		for i = math.max(1, #db.log - 19), #db.log do
			DEFAULT_CHAT_FRAME:AddMessage("|cff888888" .. db.log[i] .. "|r")
		end
	elseif cmd == "clear" then
		db.log, db.trips = {}, {}
		Log("log and trips cleared")
	elseif not NeedHub() then
		return
	elseif cmd == "" then
		CmdStatus()
		DEFAULT_CHAT_FRAME:AddMessage(TAG .. "/ult help for all commands")
	elseif COMMANDS[cmd] then
		COMMANDS[cmd](rest)
	else
		Log("unknown command %q; /ult help", cmd)
	end
end

local frame = CreateFrame("Frame")
frame:RegisterEvent("ADDON_LOADED")
frame:SetScript("OnEvent", function(_, _, name)
	if name ~= ADDON then
		return
	end
	UplinkTestDB = UplinkTestDB or {}
	db = UplinkTestDB
	db.v = 2
	db.log = db.log or {}
	db.trips = db.trips or {}
	db.seen = db.seenInbound or db.seen or {}
	db.seenInbound, db.heard, db.cooldowns, db.runs, db.autoJoin = nil, nil, nil, nil, nil -- Phase 0 leftovers
	if type(Uplink) == "table" and type(Uplink.Register) == "function" and (tonumber(Uplink.API) or 0) >= 1 then
		if pcall(Uplink.Register, Uplink, PLUGIN, { schema = 1 }) then
			hub = Uplink
			hub:OnInbound(PLUGIN, function()
				CheckTrips(true)
				CmdInbox(true)
			end)
		end
	end
	local loaded = hub and "loaded; /ult for status, /ult help for commands"
		or "loaded, but the Uplink hub (API 1) is missing"
	Write(loaded, true)
end)
