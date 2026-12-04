"""End-to-end check of the two-way pipe with simulated players.

Runs the real hub addon and UplinkTest under Lua 5.1 (lupa) with a small mock of the WoW API, the
real test relay (uplink-ingest) and the real app (`uplink sync`). Each player gets their own
fake `_forever_` folder and app data folder, like two PCs. Between sessions the addons' saved
tables are written as SavedVariables files, exactly where the game would put them.

    pip install lupa
    cargo build -p uplink-cli -p uplink-ingest
    python addon/tests/simulate.py            # exits 1 on the first failed check

Not a replacement for testing in game: the mock only has what these two addons call.
"""

import json
import os
import re
import shutil
import socket
import subprocess
import sys
import tempfile
import time
from pathlib import Path

from lupa import lua51

ROOT = Path(__file__).resolve().parents[2]
ADDONS = ROOT / "addon"
TARGET = ROOT / "target" / "debug"
EXE = ".exe" if os.name == "nt" else ""

MOCK = r"""
local clock = 1000
date, time = os.date, os.time
events = {}
frames = {}
chat = {}
DEFAULT_CHAT_FRAME = { AddMessage = function(_, text) chat[#chat + 1] = text end }
SlashCmdList = {}
function CreateFrame()
    local f = { events = {} }
    function f:RegisterEvent(e) self.events[e] = true end
    function f:SetScript(_, fn) self.handler = fn end
    frames[#frames + 1] = f
    return f
end
function Fire(event, ...)
    for _, f in ipairs(frames) do
        if f.events[event] and f.handler then f.handler(f, event, ...) end
    end
end
function GetServerTime() return SERVER_TIME end
function GetTime() clock = clock + 0.001; return clock end
function debugprofilestop() return clock * 1000 end
function UnitGUID() return PLAYER_GUID end
function UnitName() return PLAYER_FIRST, PLAYER_LAST end
function GetUnitName() return PLAYER_FIRST .. " " .. PLAYER_LAST end
function GetAddOnMetadata(_, key) if key == "Version" then return "0.2.0" end end
function Slash(text)
    local cmd, rest = text:match("^(/%S+)%s*(.*)$")
    for key, fn in pairs(SlashCmdList) do
        local i = 1
        while _G["SLASH_" .. key .. i] do
            if _G["SLASH_" .. key .. i] == cmd then return fn(rest) end
            i = i + 1
        end
    end
    error("no slash command " .. cmd)
end

-- SavedVariables writer: plain tables, strings, numbers, booleans.
local function ser(v, indent, out)
    local t = type(v)
    if t == "string" then out[#out + 1] = string.format("%q", v)
    elseif t == "number" or t == "boolean" then out[#out + 1] = tostring(v)
    elseif t == "table" then
        out[#out + 1] = "{\n"
        local keys = {}
        for k in pairs(v) do keys[#keys + 1] = k end
        table.sort(keys, function(a, b)
            if type(a) == type(b) then return a < b end
            return type(a) == "number"
        end)
        for _, k in ipairs(keys) do
            out[#out + 1] = indent .. "\t["
            ser(k, "", out)
            out[#out + 1] = "] = "
            ser(v[k], indent .. "\t", out)
            out[#out + 1] = ",\n"
        end
        out[#out + 1] = indent .. "}"
    else out[#out + 1] = "nil" end
end
function SaveVariables(names)
    local out = {}
    for _, name in ipairs(names) do
        if _G[name] ~= nil then
            out[#out + 1] = name .. " = "
            ser(_G[name], "", out)
            out[#out + 1] = "\n"
        end
    end
    return table.concat(out)
end
"""

failures = 0


def check(name, ok, detail=""):
    global failures
    print(("  ok    " if ok else "  FAIL  ") + name + (f": {detail}" if detail and not ok else ""))
    if not ok:
        failures += 1


class Player:
    def __init__(self, base: Path, first: str, last: str, guid: str, api: str):
        self.first, self.last, self.guid = first, last, guid
        self.wow = base / first / "_forever_"
        self.data = base / first / "app"
        self.plugins = base / first / "plugins"
        self.sv = self.wow / "WTF" / "Account" / "TEST" / "SavedVariables"
        for name in ("Uplink", "UplinkTest"):
            dest = self.wow / "Interface" / "AddOns" / name
            shutil.copytree(ADDONS / name, dest)
        self.sv.mkdir(parents=True)
        self.plugins.mkdir(parents=True)
        manifest = json.loads((ROOT / "examples" / "uplink-test" / "manifest.json").read_text())
        manifest["push"]["url"] = f"{api}/v1/plugins/uplink-test/messages"
        manifest["pull"]["url"] = f"{api}/v1/plugins/uplink-test/inbound"
        (self.plugins / "uplink-test.json").write_text(json.dumps(manifest))
        self.lua = None
        self.now = int(time.time())

    def login(self):
        """A fresh UI: load SavedVariables and Inbound.lua, run both addons, fire the load events."""
        self.now += 5
        lua = lua51.LuaRuntime(unpack_returned_tuples=True)
        g = lua.globals()
        g.SERVER_TIME = self.now
        g.PLAYER_GUID, g.PLAYER_FIRST, g.PLAYER_LAST = self.guid, self.first, self.last
        lua.execute(MOCK)
        for file in ("Uplink.lua", "UplinkTest.lua"):
            path = self.sv / file
            if path.exists():
                lua.execute(path.read_text())
        # Like luacheck: an addon may only create the globals it owns.
        lua.execute("""
            local allowed = { Uplink = true, UplinkDB = true, UplinkInbound = true, UplinkTestDB = true,
                SLASH_UPLINK1 = true, SLASH_UPLINKTEST1 = true, SLASH_UPLINKTEST2 = true }
            setmetatable(_G, { __newindex = function(t, k, v)
                if not allowed[k] then error("addon wrote global " .. tostring(k), 2) end
                rawset(t, k, v)
            end })
        """)
        for addon, files in (("Uplink", ["Inbound.lua", "Uplink.lua"]), ("UplinkTest", ["UplinkTest.lua"])):
            for f in files:
                code = (self.wow / "Interface" / "AddOns" / addon / f).read_text()
                lua.execute(f"return function(...) {code}\nend")(addon)
            g.Fire("ADDON_LOADED", addon)
        g.Fire("PLAYER_LOGIN")
        self.lua = lua

    def logout(self):
        """What the game does at /reload or logout: write SavedVariables."""
        g = self.lua.globals()
        (self.sv / "Uplink.lua").write_text(g.SaveVariables(self.lua.table_from(["UplinkDB"])))
        (self.sv / "UplinkTest.lua").write_text(g.SaveVariables(self.lua.table_from(["UplinkTestDB"])))

    def reload(self):
        self.logout()
        self.login()

    def slash(self, text):
        g = self.lua.globals()
        start = len(g.chat)
        g.Slash(text)
        return [g.chat[i] for i in range(start + 1, len(g.chat) + 1)]

    def chat(self):
        g = self.lua.globals()
        return [re.sub(r"\|c\w{8}|\|r", "", g.chat[i]) for i in range(1, len(g.chat) + 1)]

    def hub(self, expr):
        return self.lua.eval(expr)

    def sync(self):
        out = subprocess.run(
            [str(TARGET / f"uplink{EXE}"), "sync", "--wow", str(self.wow), "--plugins", str(self.plugins),
             "--data", str(self.data)],
            capture_output=True, text=True, timeout=60,
        )
        if out.returncode != 0:
            print(out.stdout, out.stderr)
        return out.stdout


def strip(lines):
    return [re.sub(r"\|c\w{8}|\|r", "", line) for line in lines]


def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def main():
    for exe in ("uplink", "uplink-ingest"):
        if not (TARGET / f"{exe}{EXE}").exists():
            sys.exit(f"build first: cargo build -p uplink-cli -p uplink-ingest ({exe} missing)")
    base = Path(tempfile.mkdtemp(prefix="uplink-sim-"))
    port = free_port()
    relay = subprocess.Popen(
        [str(TARGET / f"uplink-ingest{EXE}")],
        env={**os.environ, "UPLINK_INGEST_BIND": f"127.0.0.1:{port}", "UPLINK_INGEST_DATA": str(base / "relay")},
        stdout=subprocess.DEVNULL,
    )
    try:
        api = f"http://127.0.0.1:{port}"
        for _ in range(50):
            try:
                socket.create_connection(("127.0.0.1", port), timeout=0.2).close()
                break
            except OSError:
                time.sleep(0.1)
        run(base, api)
    finally:
        relay.terminate()
        relay.wait()
        shutil.rmtree(base, ignore_errors=True)
    print("all checks passed" if failures == 0 else f"{failures} check(s) failed")
    sys.exit(1 if failures else 0)


def run(base: Path, api: str):
    ana = Player(base, "Ana", "Smith", "Player-6944-0A000001", api)
    bo = Player(base, "Bo", "Jones", "Player-6944-0A000002", api)

    print("first login, no app yet")
    ana.login()
    out = strip(ana.slash("/ult"))
    check("status says the app was never seen", any("never seen" in line for line in out), out)
    out = strip(ana.slash("/ult check"))
    check("self-check: every check but 'app has written' passes", sum("FAIL" in line for line in out) == 1, out)
    out = strip(ana.slash("/uplink"))
    check("/uplink lists the plugin", any(line.startswith("Uplink uplink-test: 2 waiting") for line in out), out)

    print("send, trip, stress")
    ana.slash("/ult send hello from Ana")
    ana.slash("/ult trip")
    trip_id = ana.hub("UplinkTestDB.trips[#UplinkTestDB.trips].id")
    check("trip is queued", ana.hub(f'(Uplink:Status("{trip_id}"))') == "queued")
    out = strip(ana.slash("/ult stress 3 200"))
    check("stress queues 3", any("3 queued, 0 refused" in line for line in out), out)
    check("outbox holds 2 checks + note + trip + 3 stress", ana.hub('Uplink:Pending("uplink-test")') == 7)

    print("/reload: the app delivers and fetches")
    ana.logout()
    log = ana.sync()
    check("app sent 7, all accepted", "sent 7, accepted 7, rejected 0" in log, log)
    ana.login()
    check("acked messages left the outbox", ana.hub('Uplink:Pending("uplink-test")') == 0)
    check("trip is delivered", ana.hub(f'(Uplink:Status("{trip_id}"))') == "delivered")
    check("trip came back from the server at login", any("came back from the server" in line for line in ana.chat()),
          ana.chat())
    check("app status: seen, version set", ana.hub("Uplink.AppStatus().seen") and ana.hub("Uplink.AppStatus().version"))
    check("inbound is new at this load", ana.hub('Uplink:IsInboundNew("uplink-test")') is True)
    out = strip(ana.slash("/ult server"))
    check("server view counts 7 stored from 1 player", any("server: 7 stored from 1 player" in line for line in out),
          out)
    check("server view marks my own messages", any("from me" in line for line in out), out)
    out = strip(ana.slash("/ult sent"))
    check("sent view shows 7 accepted", any("7 sent, 7 accepted" in line for line in out), out)

    print("a second player")
    bo.login()
    bo.slash("/ult send hi Ana, Bo here")
    bo.logout()
    bo.sync()
    bo.login()
    check("Bo sees Ana's note at login", any("NEW note from Ana Smith" in line for line in bo.chat()), bo.chat())
    out = strip(bo.slash("/ult inbox"))
    check("Bo's inbox: 7 from others (stress hidden from the list)", any("7 message(s) from others" in line
                                                                          for line in out), out)

    print("Ana reloads twice")
    ana.logout()
    ana.sync()
    ana.login()
    check("Ana sees Bo's note", any("NEW note from Bo Jones" in line for line in ana.chat()), ana.chat())
    ana.reload()
    check("nothing new on a reload without a fetch", ana.hub('Uplink:IsInboundNew("uplink-test")') is False)
    check("and no NEW lines", not any("NEW" in line for line in ana.chat()), ana.chat())

    print("outbox caps")
    out = strip(bo.slash("/ult stress 40 15000"))
    check("byte budget drops the oldest", any("40 queued, 0 refused, 6 older dropped" in line for line in out), out)
    out = strip(bo.slash("/ult stress 2100 50"))
    check("count cap keeps 2000", bo.hub('Uplink:Pending("uplink-test")') == 2000, out)
    out = strip(bo.slash("/ult stress 1 17000"))
    check("an oversized message is refused", any("0 queued, 1 refused (payload too large)" in line for line in out), out)
    bo.logout()
    log = bo.sync()
    check("the app sends 2000 in batches of 200", log.count("sent 200, accepted 200") == 10, log)

    print("rejected messages")
    ana.slash("/ult send the server refuses this one (dated in the future)")
    ana.hub('(function() local m = UplinkDB.outbox["uplink-test"][1]; m.ts = m.ts + 86400 end)()')
    bad = ana.hub('UplinkDB.outbox["uplink-test"][1].id')
    ana.slash("/ult send the app refuses this one (kind not in the manifest)")
    ana.hub('(function() UplinkDB.outbox["uplink-test"][2].kind = "secret" end)()')
    local_bad = ana.hub('UplinkDB.outbox["uplink-test"][2].id')
    ana.logout()
    log = ana.sync()
    check("server rejected one", "sent 1, accepted 0, rejected 1" in log, log)
    check("app refused the other", "kind secret is not in the manifest" in log, log)
    ana.login()
    check("Status says rejected", ana.hub(f'(Uplink:Status("{bad}"))') == "rejected")
    check("both left the outbox", ana.hub('Uplink:Pending("uplink-test")') == 0)
    out = strip(ana.slash("/ult sent"))
    check("sent view shows the server's reason", any("rejected: timestamp in the future" in line for line in out), out)
    check("sent view shows the app's reason", any(local_bad[-6:] in line and "not in the manifest" in line
                                                  for line in out), out)

    print("privacy: no characters permission, no names")
    for p in (ana,):
        m = json.loads((p.plugins / "uplink-test.json").read_text())
        m["permissions"]["identity"] = []
        (p.plugins / "uplink-test.json").write_text(json.dumps(m))
    ana.slash("/ult send anonymous")
    ana.logout()
    ana.sync()
    stored = (base / "relay" / "uplink-test.jsonl").read_text().splitlines()
    last = json.loads(stored[-1])
    check("the relay got no name or GUID", "name" not in last and "char" not in last, last)

    print("app down: the error reaches the game")
    m = json.loads((ana.plugins / "uplink-test.json").read_text())
    m["push"]["url"] = "http://127.0.0.1:9/v1/plugins/uplink-test/messages"
    (ana.plugins / "uplink-test.json").write_text(json.dumps(m))
    ana.login()
    ana.slash("/ult send nobody listens")
    ana.logout()
    ana.sync()
    ana.login()
    out = strip(ana.slash("/ult"))
    check("status shows the app's send error", any("app error" in line for line in out), out)
    check("the message is still queued", ana.hub('Uplink:Pending("uplink-test")') == 1)


if __name__ == "__main__":
    main()
