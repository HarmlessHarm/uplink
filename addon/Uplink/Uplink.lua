-- Uplink hub addon: lets other addons (plugins) send data out of the game and receive data back,
-- through the Uplink app on the player's PC. See docs/architecture.md, section 4.
--
-- Out: Uplink:Send() appends an envelope to UplinkDB.outbox. The game writes SavedVariables at
-- /reload and logout; the app reads them and delivers the envelopes.
-- In: the app rewrites Inbound.lua (UplinkInbound) when new data arrives. It is read at load (login
-- or /reload): acks prune the outbox (each pruned message's result is kept for Uplink:Status), and
-- each plugin's data is handed over at PLAYER_LOGIN. Inbound.lua also tells what the app last did
-- (sent, fetched, errors) and its version, for Uplink:AppStatus and Uplink:PluginStatus.
--
-- Never acts on a timer and never touches chat, mail or the auction house.

local ADDON = ...

local VERSION = 1 -- envelope version
local MAX_MESSAGES = 2000 -- per plugin; oldest dropped first
local MAX_MESSAGE_BYTES = 16384 -- rough serialized size of one envelope's data
local MAX_PLUGIN_BYTES = 512 * 1024 -- per plugin, all waiting messages together; oldest dropped first
local MAX_RESULTS = 100 -- per plugin: delivered or rejected messages remembered for Status
local STALE_AFTER = 30 * 60 -- seconds; Inbound.lua older than this means the app is probably not running
local TAG = "|cff4fc3f7Uplink|r "

Uplink = Uplink or {}
local hub = Uplink
hub.API = 1 -- bumped only when a function below changes in a way that breaks plugins
hub.version = (C_AddOns and C_AddOns.GetAddOnMetadata or GetAddOnMetadata or function() end)(ADDON, "Version")
hub.plugins = hub.plugins or {}
hub.callbacks = hub.callbacks or {}

local db
local loggedIn = false
local acked = 0
local newInbound = {} -- pluginId -> true when its inbound data changed since the last load

local function Print(text)
	DEFAULT_CHAT_FRAME:AddMessage(TAG .. tostring(text):gsub("|", "||"))
end

local function ValidId(id)
	return type(id) == "string" and #id <= 64 and id:match("^[a-z0-9][a-z0-9%-]*$") ~= nil
end

local function ValidKind(kind)
	return type(kind) == "string" and #kind <= 32 and kind:match("^[%w_%-]+$") ~= nil
end

--------------------------------------------------------------------------------
-- Ids: ULID-like, 10 chars of milliseconds + 16 random chars (Crockford base32)
--------------------------------------------------------------------------------

local B32 = "0123456789ABCDEFGHJKMNPQRSTVWXYZ"
local lastMs, seq = 0, 0

-- djb2 over a string, kept under 2^30
local function Hash(text)
	local h = 5381
	for i = 1, #text do
		h = (h * 33 + text:byte(i)) % 1073741824
	end
	return h
end

local charHash
local function CharHash()
	if not charHash then
		local ok, guid = pcall(UnitGUID, "player")
		charHash = Hash(tostring(ok and guid or "") .. tostring((GetServerTime and GetServerTime()) or time()))
	end
	return charHash
end

-- A small generator seeded from the clock, mixed into math.random.
local noise
local function Noise()
	if not noise then
		local clock = debugprofilestop and debugprofilestop() or ((GetTime and GetTime()) or 0) * 1000
		noise = Hash(tostring(clock) .. tostring(time()))
	end
	noise = (noise * 1103515245 + 12345) % 2147483648
	return math.floor(noise / 65536) % 32
end

local function NewId()
	local now = (GetServerTime and GetServerTime()) or time()
	local ms = now * 1000 + math.floor(((GetTime and GetTime()) or 0) * 1000) % 1000
	if ms <= lastMs then
		seq = seq + 1
		ms = lastMs
	else
		seq = 0
	end
	lastMs = ms
	local out = {}
	for i = 10, 1, -1 do
		local d = ms % 32
		out[i] = B32:sub(d + 1, d + 1)
		ms = (ms - d) / 32
	end
	-- seq keeps ids from the same millisecond in order
	local s = seq
	for i = 11, 13 do
		local d = s % 32
		out[24 - i] = B32:sub(d + 1, d + 1)
		s = (s - d) / 32
	end
	-- 6 chars from this character's GUID, so two players never share an id even if their random
	-- numbers repeat; 7 random chars on top.
	local h = CharHash()
	for i = 19, 14, -1 do
		local d = h % 32
		out[i] = B32:sub(d + 1, d + 1)
		h = (h - d) / 32
	end
	for i = 20, 26 do
		local d = (math.random(0, 31) + Noise()) % 32
		out[i] = B32:sub(d + 1, d + 1)
	end
	return table.concat(out)
end

--------------------------------------------------------------------------------
-- Size and data checks
--------------------------------------------------------------------------------

-- Rough serialized size; stops counting past the limit. nil when the value can't be saved.
local function Size(value, budget, depth)
	local t = type(value)
	if t == "string" then
		return #value + 4
	elseif t == "number" or t == "boolean" or t == "nil" then
		return 8
	elseif t ~= "table" or depth > 20 then
		return nil
	end
	local total = 4
	for k, v in pairs(value) do
		local tk = type(k)
		if tk ~= "string" and tk ~= "number" then
			return nil
		end
		local sk = Size(k, budget, depth + 1)
		local sv = Size(v, budget, depth + 1)
		if not sk or not sv then
			return nil
		end
		total = total + sk + sv + 6
		if total > budget then
			return total
		end
	end
	return total
end

local function CharGuid()
	local ok, guid = pcall(UnitGUID, "player")
	return ok and guid or nil
end

local function CharName()
	local ok, name = pcall(GetUnitName, "player", true)
	if ok and type(name) == "string" then
		return name
	end
	ok, name = pcall(UnitName, "player")
	return ok and name or nil
end

--------------------------------------------------------------------------------
-- Public API
--------------------------------------------------------------------------------

--- Register a plugin. opts.schema: the plugin's own data version (default 1).
function hub:Register(pluginId, opts)
	if not ValidId(pluginId) then
		error("Uplink:Register: plugin id must be a lowercase slug", 2)
	end
	self.plugins[pluginId] = { schema = (type(opts) == "table" and tonumber(opts.schema)) or 1 }
	return true
end

--- Queue one message for the app to deliver. Returns the message id, or nil and a reason.
function hub:Send(pluginId, kind, payload)
	local plugin = self.plugins[pluginId]
	if not plugin then
		return nil, "plugin not registered"
	end
	if not ValidKind(kind) then
		return nil, "invalid kind"
	end
	local size = Size(payload, MAX_MESSAGE_BYTES + 1, 0)
	if not size then
		return nil, "payload holds something SavedVariables can't store"
	end
	if size > MAX_MESSAGE_BYTES then
		return nil, "payload too large"
	end
	if not db then
		return nil, "not loaded yet"
	end
	local box = db.outbox[pluginId] or {}
	db.outbox[pluginId] = box
	db.bytes[pluginId] = (db.bytes[pluginId] or 0) + size
	local envelope = {
		id = NewId(),
		plugin = pluginId,
		v = VERSION,
		schema = plugin.schema,
		ts = (GetServerTime and GetServerTime()) or time(),
		kind = kind,
		char = CharGuid(),
		name = CharName(),
		data = payload,
	}
	box[#box + 1] = envelope
	while #box > MAX_MESSAGES or (#box > 1 and db.bytes[pluginId] > MAX_PLUGIN_BYTES) do
		local old = table.remove(box, 1)
		db.bytes[pluginId] = db.bytes[pluginId] - (Size(old.data, MAX_MESSAGE_BYTES + 1, 0) or 0)
		db.dropped[pluginId] = (db.dropped[pluginId] or 0) + 1
	end
	return envelope.id
end

--- The data the app delivered for this plugin at the last load, or nil.
function hub.GetInbound(_, pluginId)
	local inbound = UplinkInbound
	local entry = type(inbound) == "table" and type(inbound.plugins) == "table" and inbound.plugins[pluginId]
	if type(entry) == "table" then
		return entry.data, entry
	end
	return nil
end

--- fn(data, entry, isNew) is called once at login with this plugin's inbound data (also when there is
--- none: data is nil then). isNew is true when the data changed since the previous load. Registered
--- after login, it is called right away.
function hub:OnInbound(pluginId, fn)
	if type(fn) ~= "function" then
		return
	end
	if loggedIn then
		local data, entry = self:GetInbound(pluginId)
		local ok, err = pcall(fn, data, entry, newInbound[pluginId] == true)
		if not ok then
			Print("error in " .. pluginId .. " inbound handler: " .. tostring(err))
		end
		return
	end
	self.callbacks[pluginId] = self.callbacks[pluginId] or {}
	table.insert(self.callbacks[pluginId], fn)
end

--- Messages waiting for the app, per plugin.
function hub.Pending(_, pluginId)
	local box = db and db.outbox[pluginId]
	return box and #box or 0
end

--- True when this plugin's inbound data changed since the previous load.
function hub.IsInboundNew(_, pluginId)
	return newInbound[pluginId] == true
end

--- What became of a message: "queued", "delivered" or "rejected" (then also the server's reason),
--- or "unknown" (never sent, or forgotten: only the last MAX_RESULTS per plugin are kept).
function hub.Status(_, id)
	if not db or type(id) ~= "string" then
		return "unknown"
	end
	for _, box in pairs(db.outbox) do
		for _, envelope in ipairs(box) do
			if envelope.id == id then
				return "queued"
			end
		end
	end
	for _, list in pairs(db.results) do
		for _, r in ipairs(list) do
			if r.id == id then
				return r.result, r.reason
			end
		end
	end
	return "unknown"
end

--- Copies of the messages waiting for the app: { id, kind, ts, bytes }, oldest first.
function hub.Outbox(_, pluginId)
	local out = {}
	for _, envelope in ipairs(db and db.outbox[pluginId] or {}) do
		out[#out + 1] = {
			id = envelope.id,
			kind = envelope.kind,
			ts = envelope.ts,
			bytes = Size(envelope.data, MAX_MESSAGE_BYTES + 1, 0),
		}
	end
	return out
end

--- Copies of the last delivered or rejected messages: { id, kind, ts, result, reason, at }, newest first.
function hub.Results(_, pluginId)
	local out = {}
	local list = db and db.results[pluginId] or {}
	for i = #list, 1, -1 do
		local r = list[i]
		out[#out + 1] = { id = r.id, kind = r.kind, ts = r.ts, result = r.result, reason = r.reason, at = r.at }
	end
	return out
end

--- Messages dropped because the outbox was full, per plugin.
function hub.Dropped(_, pluginId)
	return db and db.dropped[pluginId] or 0
end

--- Whether the Uplink app is around: { seen, version, writtenAt, age, stale }. Based on the last
--- Inbound.lua it wrote, as read at this load: "seen" means it ran at some point, "stale" that it
--- has not written for a while (it rewrites the file after every fetch, every 15 minutes at least).
function hub.AppStatus()
	local inbound = UplinkInbound
	if type(inbound) ~= "table" or not tonumber(inbound.generatedAt) then
		return { seen = false }
	end
	local now = (GetServerTime and GetServerTime()) or time()
	local age = math.max(0, now - inbound.generatedAt)
	return {
		seen = true,
		version = type(inbound.app) == "table" and inbound.app.version or nil,
		writtenAt = inbound.generatedAt,
		age = age,
		stale = age > STALE_AFTER,
	}
end

--- What the app last did for this plugin, or nil: { sentAt, sent, accepted, rejected, fetchedAt,
--- sendError, fetchError, errorAt }. As of the last load.
function hub.PluginStatus(_, pluginId)
	local inbound = UplinkInbound
	local entry = type(inbound) == "table" and type(inbound.plugins) == "table" and inbound.plugins[pluginId]
	return type(entry) == "table" and type(entry.status) == "table" and entry.status or nil
end

--------------------------------------------------------------------------------
-- Load: prune acked messages, hand over inbound data
--------------------------------------------------------------------------------

local function Remember(pluginId, envelope, result, reason, at)
	local list = db.results[pluginId] or {}
	db.results[pluginId] = list
	list[#list + 1] = {
		id = envelope.id,
		kind = envelope.kind,
		ts = envelope.ts,
		result = result,
		reason = reason,
		at = at,
	}
	while #list > MAX_RESULTS do
		table.remove(list, 1)
	end
end

local function PruneAcks()
	local inbound = UplinkInbound
	if type(inbound) ~= "table" or type(inbound.acks) ~= "table" then
		return
	end
	local done = {}
	for _, id in ipairs(inbound.acks) do
		done[id] = true
	end
	local rejected = type(inbound.rejected) == "table" and inbound.rejected or {}
	for pluginId, box in pairs(db.outbox) do
		local keep = {}
		for _, envelope in ipairs(box) do
			if type(envelope) ~= "table" then
				acked = acked + 1
			elseif done[envelope.id] then
				acked = acked + 1
				local reason = rejected[envelope.id]
				Remember(pluginId, envelope, reason and "rejected" or "delivered", reason, inbound.generatedAt)
			else
				keep[#keep + 1] = envelope
			end
		end
		db.outbox[pluginId] = #keep > 0 and keep or nil
	end
end

-- Recounts the bytes waiting per plugin (also repairs the count after an older version).
local function CountBytes()
	db.bytes = {}
	for pluginId, box in pairs(db.outbox) do
		local total = 0
		for _, envelope in ipairs(box) do
			total = total + (Size(envelope.data, MAX_MESSAGE_BYTES + 1, 0) or 0)
		end
		db.bytes[pluginId] = total
	end
end

-- Which plugins got changed data since the previous load.
local function MarkNew()
	local inbound = UplinkInbound
	local plugins = type(inbound) == "table" and type(inbound.plugins) == "table" and inbound.plugins or {}
	for pluginId, entry in pairs(plugins) do
		if type(entry) == "table" and entry.data ~= nil then
			local mark = tostring(entry.changedAt or entry.etag or entry.fetchedAt)
			if db.inboundSeen[pluginId] ~= mark then
				newInbound[pluginId] = true
				db.inboundSeen[pluginId] = mark
			end
		end
	end
end

local frame = CreateFrame("Frame")
frame:RegisterEvent("ADDON_LOADED")
frame:RegisterEvent("PLAYER_LOGIN")
frame:SetScript("OnEvent", function(_, event, name)
	if event == "ADDON_LOADED" and name == ADDON then
		UplinkDB = UplinkDB or {}
		db = UplinkDB
		db.v = 1
		db.outbox = db.outbox or {}
		db.dropped = db.dropped or {}
		db.results = db.results or {}
		db.inboundSeen = db.inboundSeen or {}
		PruneAcks()
		CountBytes()
		MarkNew()
	elseif event == "PLAYER_LOGIN" then
		loggedIn = true
		for pluginId, list in pairs(hub.callbacks) do
			local data, entry = hub:GetInbound(pluginId)
			for _, fn in ipairs(list) do
				local ok, err = pcall(fn, data, entry, newInbound[pluginId] == true)
				if not ok then
					Print("error in " .. pluginId .. " inbound handler: " .. tostring(err))
				end
			end
		end
		hub.callbacks = {}
	end
end)

local function Ago(seconds)
	seconds = math.max(0, math.floor(tonumber(seconds) or 0))
	if seconds < 90 then
		return seconds .. " s ago"
	elseif seconds < 5400 then
		return math.floor(seconds / 60) .. " min ago"
	elseif seconds < 172800 then
		return ("%.1f h ago"):format(seconds / 3600)
	end
	return ("%.1f days ago"):format(seconds / 86400)
end

local function Since(ts)
	local now = (GetServerTime and GetServerTime()) or time()
	return ts and Ago(now - ts) or "never"
end

SLASH_UPLINK1 = "/uplink"
SlashCmdList.UPLINK = function()
	Print(("hub %s (API %d)"):format(tostring(hub.version or "?"), hub.API))
	local app = hub.AppStatus()
	if not app.seen then
		Print("app: never seen. Addon data waits here until the Uplink app runs: uplink.harmless.tools")
		Print("if the app is running, wait a moment and then /reload")
	else
		Print(
			("app %s: last wrote Inbound.lua %s%s; %d message(s) confirmed at this load"):format(
				tostring(app.version or "?"),
				Ago(app.age),
				app.stale and " (is it still running?)" or "",
				acked
			)
		)
	end
	local ids = {}
	for pluginId in pairs(hub.plugins) do
		ids[#ids + 1] = pluginId
	end
	table.sort(ids)
	for _, pluginId in ipairs(ids) do
		local delivered, rejected = 0, 0
		for _, r in ipairs(db.results[pluginId] or {}) do
			if r.result == "rejected" then
				rejected = rejected + 1
			else
				delivered = delivered + 1
			end
		end
		local _, entry = hub:GetInbound(pluginId)
		Print(
			("%s: %d waiting (%d KB), last %d: %d delivered, %d rejected; %d dropped; inbound %s%s"):format(
				pluginId,
				hub:Pending(pluginId),
				math.ceil((db.bytes[pluginId] or 0) / 1024),
				delivered + rejected,
				delivered,
				rejected,
				db.dropped[pluginId] or 0,
				entry and ("fetched " .. Since(entry.fetchedAt)) or "none",
				newInbound[pluginId] and " (new)" or ""
			)
		)
		local st = hub:PluginStatus(pluginId)
		if st and (st.sendError or st.fetchError) then
			Print(("  app error %s: %s"):format(Since(st.errorAt), tostring(st.sendError or st.fetchError)))
		end
	end
	if #ids == 0 then
		Print("no plugins registered")
	end
	Print("messages leave at /reload or logout; replies arrive at the next /reload")
end
