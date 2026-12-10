<#
.SYNOPSIS
  Operator-only per-user installer template for a Real World Interaction Windows
  release bundle (x64 or ARM64).

.DESCRIPTION
  Verifies SHA256SUMS and copies the gateway and device agent under one user-owned
  directory. It never elevates, registers a service or scheduled task, changes
  firewall rules/ACL policy/UAC, imports a pairing bundle or edits Host MCP
  configuration; it prints those explicit next steps instead. This script is a
  deployment helper, not part of the Rust product runtime.

.PARAMETER InstallDir
  Absolute install root. Default: $env:LOCALAPPDATA\RealWorldInteraction

.PARAMETER Replace
  Replace an existing installation; the old copy moves to <InstallDir>\rollback\<UTC time>\

.PARAMETER DryRun
  Verify the bundle and print the plan without writing anything.
#>
[CmdletBinding()]
param(
  [string]$InstallDir = (Join-Path $env:LOCALAPPDATA 'RealWorldInteraction'),
  [switch]$Replace,
  [switch]$DryRun
)
Set-StrictMode -Version 3.0
$ErrorActionPreference = 'Stop'

if (-not [System.IO.Path]::IsPathRooted($InstallDir)) { throw 'Use an absolute -InstallDir.' }
$principal = New-Object Security.Principal.WindowsPrincipal([Security.Principal.WindowsIdentity]::GetCurrent())
if ($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
  Write-Warning 'Running elevated. RWI installs per user; prefer a normal (non-elevated) shell for the target user.'
}

$bundle = Split-Path -Parent $MyInvocation.MyCommand.Path
$bundleRoot = [System.IO.Path]::GetFullPath($bundle).TrimEnd('\') + '\'
$sums = Join-Path $bundle 'SHA256SUMS'
if (-not (Test-Path -LiteralPath $sums) -or -not (Test-Path -LiteralPath (Join-Path $bundle 'MANIFEST.json'))) {
  throw 'Run from an extracted release bundle.'
}
$count = 0
foreach ($line in Get-Content -LiteralPath $sums) {
  if ($line -notmatch '^([0-9a-f]{64})  (.+)$') { throw "Malformed SHA256SUMS line: $line" }
  $expected = $Matches[1]; $relative = $Matches[2]
  if ($relative -match '(^|[\\/])\.\.([\\/]|$)' -or $relative -match '^[\\/]' -or $relative -match '^[A-Za-z]:' -or [System.IO.Path]::IsPathRooted($relative)) {
    throw "Unsafe path: $relative"
  }
  $candidate = Join-Path $bundle ($relative -replace '/', '\')
  $fullPath = [System.IO.Path]::GetFullPath($candidate)
  if (-not $fullPath.StartsWith($bundleRoot, [System.StringComparison]::OrdinalIgnoreCase)) {
    throw "Path escapes bundle root: $relative"
  }
  $item = Get-Item -LiteralPath $fullPath -Force
  if ($item.PSIsContainer -or ($item.Attributes -band [System.IO.FileAttributes]::ReparsePoint)) {
    throw "Non-regular or reparse-point entry in SHA256SUMS: $relative"
  }
  $dir = $item.Directory
  while ($null -ne $dir -and $dir.FullName.Length -ge $bundleRoot.TrimEnd('\').Length) {
    if ($dir.Attributes -band [System.IO.FileAttributes]::ReparsePoint) {
      throw "Reparse-point directory in SHA256SUMS path: $relative"
    }
    if ($dir.FullName.Equals($bundleRoot.TrimEnd('\'), [System.StringComparison]::OrdinalIgnoreCase)) { break }
    $dir = $dir.Parent
  }
  $actual = (Get-FileHash -LiteralPath $fullPath -Algorithm SHA256).Hash.ToLowerInvariant()
  if ($actual -ne $expected) { throw "Checksum mismatch: $relative" }
  $count++
}
if ($count -le 0) { throw 'SHA256SUMS is empty.' }
Write-Host "Bundle integrity verified: $count files."

$sourceBin = Join-Path $bundle 'bin'
foreach ($exe in 'rwi-mcp.exe', 'rwi-agent.exe') {
  if (-not (Test-Path -LiteralPath (Join-Path $sourceBin $exe))) { throw "Bundle is missing bin\$exe" }
}
$targetBin = Join-Path $InstallDir 'bin'
if ((Test-Path -LiteralPath $targetBin) -and -not $Replace) {
  Write-Error "An installation already exists under $InstallDir; re-run with -Replace."
  exit 3
}
Write-Host "Install directory: $InstallDir"
if ($DryRun) { Write-Host 'Dry run: nothing written.'; exit 0 }

New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
# Copy into staging BEFORE moving any existing live installation so a copy
# failure never leaves the install directory broken.
$staging = Join-Path $InstallDir ('.install-' + [guid]::NewGuid().ToString('N'))
try {
  Copy-Item -LiteralPath $sourceBin -Destination $staging -Recurse
  if (Test-Path -LiteralPath $targetBin) {
    $stamp = (Get-Date).ToUniversalTime().ToString('yyyyMMddTHHmmssZ')
    $rollback = Join-Path $InstallDir "rollback\$stamp"
    New-Item -ItemType Directory -Force -Path $rollback | Out-Null
    Move-Item -LiteralPath $targetBin -Destination (Join-Path $rollback 'bin')
    Write-Host "Previous installation moved to $rollback"
  }
  Move-Item -LiteralPath $staging -Destination $targetBin
} finally {
  if (Test-Path -LiteralPath $staging) { Remove-Item -LiteralPath $staging -Recurse -Force }
}
Copy-Item -LiteralPath (Join-Path $bundle 'MANIFEST.json') -Destination (Join-Path $InstallDir 'MANIFEST.json') -Force

$mcp = Join-Path $targetBin 'rwi-mcp.exe'
$agent = Join-Path $targetBin 'rwi-agent.exe'
$snippet = @{ mcpServers = @{ real_world_interaction = @{ command = $mcp; args = @('--profile', '<ABS_PRIVATE_PROFILE_JSON>') } } } | ConvertTo-Json -Depth 5
Write-Host @"

Installed. Nothing was started and no permission was changed. Next steps (explicit, operator-run):
  1. On the Unix pairing host, build this device's private import bundle with rwi-agent-package,
     transfer it over an authorized channel, then import it here (prints only public pins):
       & '$agent' --import-bundle-transfer <ABS_LOCAL_TRANSFER_PACKAGE> <LOWERCASE_SHA256>
  2. Validate the private service config without starting anything:
       & '$agent' --check-config <ABS_PRIVATE_CONFIG> <ABS_CREATE_ONLY_PRIVATE_REPORT>
  3. Start the agent in the target user's interactive session yourself:
       & '$agent' --config <ABS_PRIVATE_SERVICE_CONFIG>
  4. Register the MCP gateway with your Host (on the Host machine), for example:
$snippet
  5. Start a fresh Host task and confirm computer.targets lists the paired device.
"@
