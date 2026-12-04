<#
.SYNOPSIS
  Builds the tester zip for Phase 1: Uplink.exe, the uplink-test plugin manifest and both addons.

.DESCRIPTION
  Output: .dev-data\dist\Uplink-test-<version>.zip, holding
    Uplink.exe                     the app: a tray icon and a small window (the desktop app)
    plugins\uplink-test.json       manifest pointing at -Api
    AddOns\Uplink, AddOns\UplinkTest
    README.txt                     what to do with it

.PARAMETER Api
  Base URL of the relay. Default https://api.uplink.harmless.tools
#>
[CmdletBinding()]
param([string]$Api = 'https://api.uplink.harmless.tools')

$ErrorActionPreference = 'Stop'
$Root = Split-Path -Parent $PSScriptRoot
Push-Location $Root
try {
  # The desktop app (tray icon + window), without an installer. Its exe is uplink-desktop.exe in
  # target\release; it is renamed to Uplink.exe in the kit. (The console app is uplink.exe; the
  # two can't sit side by side as Uplink.exe and uplink.exe on Windows, so the kit has only this.)
  & npm run build
  if ($LASTEXITCODE -ne 0) { throw 'desktop build failed' }

  $version = (Select-String -Path (Join-Path $Root 'Cargo.toml') -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
  $dist = Join-Path $Root '.dev-data\dist'
  $stage = Join-Path $dist "Uplink-test-$version"
  if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
  New-Item -ItemType Directory -Force -Path (Join-Path $stage 'plugins'), (Join-Path $stage 'AddOns') | Out-Null

  Copy-Item (Join-Path $Root 'target\release\uplink-desktop.exe') (Join-Path $stage 'Uplink.exe')
  Copy-Item -Recurse (Join-Path $Root 'addon\Uplink') (Join-Path $stage 'AddOns\Uplink')
  Copy-Item -Recurse (Join-Path $Root 'addon\UplinkTest') (Join-Path $stage 'AddOns\UplinkTest')

  $apiHost = ([Uri]$Api).Host
  $manifest = Get-Content -Raw (Join-Path $Root 'examples\uplink-test\manifest.json') | ConvertFrom-Json
  $manifest.push.url = "$Api/v1/plugins/uplink-test/messages"
  $manifest.pull.url = "$Api/v1/plugins/uplink-test/inbound"
  $manifest.permissions.network = @($apiHost)
  $json = $manifest | ConvertTo-Json -Depth 10
  [IO.File]::WriteAllText((Join-Path $stage 'plugins\uplink-test.json'), $json)

  $readme = @"
Uplink test kit $version (internal, for testers)

1. Copy the addons in (WoW may stay open; /reload picks them up).
2. The two folders in AddOns go into
   C:\Program Files (x86)\World of Warcraft\_forever_\Interface\AddOns
3. Start Uplink.exe (double-click). A window opens and an Uplink icon appears in the tray
   (bottom right, maybe under the ^ arrow). Closing the window keeps Uplink running;
   to stop it, right-click the tray icon and choose Quit Uplink.
   Windows may warn that it is unsigned: More info, Run anyway.
   If WoW is installed elsewhere, start it from a terminal with:  Uplink.exe --wow "D:\path\to\_forever_"
4. Start WoW. In game:
     /ult note hello      queue a note for the other testers
     /ult run             the gossip test; its summary also goes through Uplink
     /reload              sends what you queued (the Uplink window says "sent ...")
     /ult inbox           what others sent (it arrives at a later /reload)
     /uplink              the hub's status
5. To receive: when the Uplink window says "wrote Inbound.lua", /reload.
   Every /reload makes it fetch (and every 15 minutes), so to see what others sent:
   /reload, wait for "wrote Inbound.lua", /reload again.

Relay: $Api
"@
  [IO.File]::WriteAllText((Join-Path $stage 'README.txt'), $readme)

  $zip = "$stage.zip"
  if (Test-Path $zip) { Remove-Item -Force $zip }
  Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $zip
  Write-Host "Built $zip"
} finally {
  Pop-Location
}
