<#
.SYNOPSIS
  Puts one of the repo's addons (addon/<Name>, default UplinkTest) into the WoW client's
  Interface\AddOns folder.

.DESCRIPTION
  Default mode copies (mirrors) addon/<Name> into AddOns\<Name>. Run it after
  every change, then /reload in game. This is the recommended mode: the installed
  addon does not depend on the repo, an addon manager or launcher repair can never
  delete repo files through it, and switching branches does not change what the
  running game loads.

  -Link replaces AddOns\<Name> with a directory junction to addon/<Name>, so
  edits show up on /reload without deploying. Faster loop, but whatever branch is
  checked out is what WoW loads, and anything that deletes the AddOns\<Name>
  folder's contents deletes the repo's files.

  A folder that this script did not create (a manual install) is moved to
  .dev-data/addon-backups/ once, never deleted. A junction pointing anywhere other
  than this repo is left alone unless -Force is given.

  Windows PowerShell 5.1 compatible. Needs no admin rights as long as your user
  can write to the AddOns folder (true for a default WoW install).

.PARAMETER WowPath
  The flavor folder (the one holding Interface and WTF). Defaults to
  $env:UPLINK_WOW_PATH, else C:\Program Files (x86)\World of Warcraft\_forever_.

.PARAMETER Name
  The addon folder under addon/ to install: UplinkTest (default) or, once it exists, Uplink.

.PARAMETER Link
  Install as a junction instead of a copy.

.PARAMETER Remove
  Remove the installed addon (a junction is unlinked, a deployed copy deleted).
  A manual install is backed up rather than deleted.

.PARAMETER Force
  Also replace a junction that points somewhere other than this repo.

.EXAMPLE
  npm run addon:deploy
  npm run addon:link
  powershell -File scripts/deploy-addon.ps1 -WowPath "D:\Games\World of Warcraft\_forever_"
#>
[CmdletBinding()]
param(
  [string]$Name = 'UplinkTest',
  [string]$WowPath,
  [switch]$Link,
  [switch]$Remove,
  [switch]$Force
)

$ErrorActionPreference = 'Stop'
$Marker = '.uplink-deploy'

$RepoRoot = Split-Path -Parent $PSScriptRoot
$Source = Join-Path (Join-Path $RepoRoot 'addon') $Name

if (-not $WowPath) { $WowPath = $env:UPLINK_WOW_PATH }
if (-not $WowPath) { $WowPath = 'C:\Program Files (x86)\World of Warcraft\_forever_' }

$AddOns = Join-Path $WowPath 'Interface\AddOns'
$Dest = Join-Path $AddOns $Name

if (-not (Test-Path (Join-Path $Source ($Name + '.toc')))) { throw "Addon source not found: $Source" }
if (-not (Test-Path $AddOns)) { throw "AddOns folder not found: $AddOns. Pass -WowPath or set UPLINK_WOW_PATH." }

function Get-LinkTarget([string]$Path) {
  $item = Get-Item -LiteralPath $Path -Force
  if ($item.LinkType -ne 'Junction' -and $item.LinkType -ne 'SymbolicLink') { return $null }
  $t = @($item.Target)[0]
  if (-not $t) { return '?' }
  return [IO.Path]::GetFullPath($t).TrimEnd('\')
}

function Remove-Link([string]$Path) {
  # Deletes only the reparse point, never the target's contents.
  [IO.Directory]::Delete($Path, $false)
}

function Backup-Folder([string]$Path) {
  $backups = Join-Path $RepoRoot '.dev-data\addon-backups'
  New-Item -ItemType Directory -Force -Path $backups | Out-Null
  $to = Join-Path $backups ($Name + '-' + (Get-Date -Format 'yyyyMMdd-HHmmss'))
  # Copy then delete: Move-Item cannot cross volumes.
  Copy-Item -LiteralPath $Path -Destination $to -Recurse
  Remove-Item -LiteralPath $Path -Recurse -Force
  Write-Host "Backed up the existing install to $to"
}

$sourceFull = [IO.Path]::GetFullPath($Source).TrimEnd('\')

# --- clear whatever is at $Dest when it is in the way ---------------------
$state = 'none'
if (Test-Path -LiteralPath $Dest) {
  $target = Get-LinkTarget $Dest
  if ($target) {
    if ($target -ieq $sourceFull) { $state = 'our-link' } else { $state = 'foreign-link' }
  } elseif (Test-Path -LiteralPath (Join-Path $Dest $Marker)) {
    $state = 'our-copy'
  } else {
    $state = 'manual'
  }
}

if ($state -eq 'foreign-link' -and -not $Force) {
  throw "$Dest is a junction to $target, not to this repo. Re-run with -Force to replace it."
}

if ($Remove) {
  switch ($state) {
    'none'         { Write-Host "Nothing installed at $Dest" }
    'manual'       { Backup-Folder $Dest }
    'our-copy'     { Remove-Item -LiteralPath $Dest -Recurse -Force; Write-Host "Removed deployed copy at $Dest" }
    default        { Remove-Link $Dest; Write-Host "Removed junction at $Dest" }
  }
  return
}

if ($Link) {
  if ($state -eq 'our-link') { Write-Host "Already linked: $Dest -> $sourceFull"; return }
  switch ($state) {
    'manual'       { Backup-Folder $Dest }
    'our-copy'     { Remove-Item -LiteralPath $Dest -Recurse -Force }
    'foreign-link' { Remove-Link $Dest }
  }
  New-Item -ItemType Junction -Path $Dest -Target $sourceFull | Out-Null
  Write-Host "Linked $Dest -> $sourceFull"
  Write-Host "Edits now show up on /reload. Switch branches with the game closed, and use 'npm run addon:deploy' to go back to a copy."
  return
}

# --- copy mode -------------------------------------------------------------
$oldToc = $null
$tocPath = Join-Path $Dest ($Name + '.toc')
if (Test-Path -LiteralPath $tocPath) { $oldToc = (Get-FileHash -LiteralPath $tocPath).Hash }
switch ($state) {
  'manual'       { Backup-Folder $Dest }
  'our-link'     { Remove-Link $Dest; Write-Host "Replaced the junction with a copy." }
  'foreign-link' { Remove-Link $Dest }
}

# /MIR also removes files that no longer exist in the repo; the marker is excluded so it survives.
# Inbound.lua belongs to the Uplink app once it exists: the repo only ships an empty stub.
$exclude = @($Marker)
if (Test-Path -LiteralPath (Join-Path $Dest 'Inbound.lua')) { $exclude += 'Inbound.lua' }
& robocopy $sourceFull $Dest /MIR /XF @exclude /NJH /NJS /NDL /NP /R:2 /W:1 | Out-Null
if ($LASTEXITCODE -ge 8) { throw "robocopy failed with exit code $LASTEXITCODE" }
$global:LASTEXITCODE = 0

$sha = ''
try { $sha = (& git -C $RepoRoot rev-parse --short HEAD 2>$null) } catch { }
Set-Content -LiteralPath (Join-Path $Dest $Marker) -Encoding ASCII -Value @(
  ('Deployed by scripts/deploy-addon.ps1. Do not edit files here; edit addon/' + $Name + ' in the repo.'),
  "source: $sourceFull",
  "commit: $sha",
  ('time:   ' + (Get-Date -Format 's'))
)

$files = @(Get-ChildItem -LiteralPath $Dest -File | Where-Object { $_.Name -ne $Marker }).Count
Write-Host "Deployed $files file(s) to $Dest"
$newToc = (Get-FileHash -LiteralPath $tocPath).Hash
if ($oldToc -and $oldToc -ne $newToc) {
  Write-Host "$Name.toc changed: /reload in game (Forever re-reads .toc files on /reload)."
} elseif (-not $oldToc) {
  Write-Host "First install: /reload in game, then enable $Name in the AddOns list if needed."
} else {
  Write-Host 'Type /reload in game to load the new code.'
}
