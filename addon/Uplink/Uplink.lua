-- Uplink hub addon: lets other addons (plugins) send data out of the game and receive data back,
-- through the Uplink app on the player's PC. See docs/architecture.md, section 4.
--
-- Out: Uplink:Send() appends an envelope to UplinkDB.outbox. The game writes SavedVariables at
-- /reload and logout; the app reads them and delivers the envelopes.
-- In: the app rewrites Inbound.lua (UplinkInbound) when new data arrives. It is read at load (login
-- or /reload):
-- acks prune the outbox, and each plugin's data is handed over at PLAYER_LOGIN.
--
-- Never acts on a timer and never touches chat, mail or the auction house.

local ADDON = ...

local VERSION = 1 -- envelope version
local MAX_MESSAGES = 2000 -- per plugin; oldest dropped first
local MAX_MESSAGE_BYTES = 16384 -- rough serialized size of one envelope's data
local TAG = "|cff4fc3f7Uplink|r "

Uplink = Uplink or {}
local hub = Uplink
hub.plugins = hub.plugins or {}
hub.callbacks = hub.callbacks or {}

local db
local loggedIn = false
local acked = 0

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
	while #box > MAX_MESSAGES do
		table.remove(box, 1)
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

--- fn(data, entry) is called once at login with this plugin's inbound data (also when there is none:
--- data is nil then). Registered after login, it is called right away.
function hub:OnInbound(pluginId, fn)
	if type(fn) ~= "function" then
		return
	end
	if loggedIn then
		local ok, err = pcall(fn, self:GetInbound(pluginId))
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

--------------------------------------------------------------------------------
-- Load: prune acked messages, hand over inbound data
--------------------------------------------------------------------------------

local function PruneAcks()
	local inbound = UplinkInbound
	if type(inbound) ~= "table" or type(inbound.acks) ~= "table" then
		return
	end
	local done = {}
	for _, id in ipairs(inbound.acks) do
		done[id] = true
	end
	for pluginId, box in pairs(db.outbox) do
		local keep = {}
		for _, envelope in ipairs(box) do
			if type(envelope) == "table" and not done[envelope.id] then
				keep[#keep + 1] = envelope
			else
				acked = acked + 1
			end
		end
		db.outbox[pluginId] = #keep > 0 and keep or nil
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
		PruneAcks()
	elseif event == "PLAYER_LOGIN" then
		loggedIn = true
		for pluginId, list in pairs(hub.callbacks) do
			for _, fn in ipairs(list) do
				local ok, err = pcall(fn, hub:GetInbound(pluginId))
				if not ok then
					Print("error in " .. pluginId .. " inbound handler: " .. tostring(err))
				end
			end
		end
		hub.callbacks = {}
	end
end)

SLASH_UPLINK1 = "/uplink"
SlashCmdList.UPLINK = function()
	local inbound = UplinkInbound
	if type(inbound) == "table" then
		Print(
			("inbound from the app: written %s, %d acks (%d messages pruned)"):format(
				inbound.generatedAt and date("%Y-%m-%d %H:%M", inbound.generatedAt) or "?",
				type(inbound.acks) == "table" and #inbound.acks or 0,
				acked
			)
		)
	else
		Print("no inbound data yet: is the Uplink app running? /reload once it says it wrote Inbound.lua")
	end
	local any = false
	for pluginId in pairs(hub.plugins) do
		any = true
		local data = hub:GetInbound(pluginId)
		Print(
			("%s: %d waiting to be sent, %d dropped, inbound %s"):format(
				pluginId,
				hub:Pending(pluginId),
				db.dropped[pluginId] or 0,
				data and "yes" or "none"
			)
		)
	end
	if not any then
		Print("no plugins registered")
	end
	Print("messages leave at /reload or logout; replies arrive at the next /reload")
end
