# Builds LarpChess and installs it into LARP's mods folder.
# Usage:  .\installer.ps1            (default LARP folder: C:\Games\larp)
#         .\installer.ps1 -Larp "D:\Games\Larp"
#         .\installer.ps1 -Uninstall
param(
    [string]$Larp = "C:\Games\larp",
    [switch]$Uninstall
)
$ErrorActionPreference = "Stop"
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$mods = Join-Path $Larp "mods"

if (Get-Process -Name "larp" -ErrorAction SilentlyContinue) {
    throw "The game is running: close LARP before installing."
}

if ($Uninstall) {
    Remove-Item (Join-Path $mods "LarpChess.dll") -ErrorAction SilentlyContinue
    Remove-Item (Join-Path $mods "LarpChess") -Recurse -ErrorAction SilentlyContinue
    Write-Host "LarpChess removed from $mods"
    return
}

if (-not (Test-Path (Join-Path $Larp "bin\larp.exe"))) {
    throw "bin\larp.exe not found in $Larp : give your LARP folder with -Larp."
}

Push-Location (Join-Path $here "mod")
try { cargo build --release; if ($LASTEXITCODE -ne 0) { throw "the mod failed to build" } } finally { Pop-Location }
Push-Location (Join-Path $here "loader")
try { cargo build --release; if ($LASTEXITCODE -ne 0) { throw "the loader failed to build" } } finally { Pop-Location }

$dest = Join-Path $mods "LarpChess\mods"
New-Item -ItemType Directory -Force $dest | Out-Null
Copy-Item (Join-Path $here "loader\target\release\LarpChess.dll") $mods -Force
Copy-Item (Join-Path $here "mod\target\x86_64-pc-windows-msvc\release\larp_chess.dll") $dest -Force
Copy-Item (Join-Path $here "mod\larp_chess.toml") $dest -Force

# Maia (Lc0 and its networks), if it was downloaded into the maia folder: without it the mod
# plays with its small built-in opponent.
$maia = Join-Path $here "maia"
if (Test-Path (Join-Path $maia "lc0.exe")) {
    $destMaia = Join-Path $mods "LarpChess\maia"
    New-Item -ItemType Directory -Force $destMaia | Out-Null
    Copy-Item (Join-Path $maia "*") $destMaia -Force
    Write-Host "Maia installed in $destMaia"
} else {
    Write-Host "Maia not found (maia folder): the built-in opponent will play."
}

Write-Host "LarpChess installed in $mods"
Write-Host "Logs after a launch: $mods\LarpChess\LarpChess.log and zrox.log"
