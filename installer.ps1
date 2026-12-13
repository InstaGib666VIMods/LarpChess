# Compile LarpChess et l'installe dans le dossier mods de LARP.
# Usage :  .\installer.ps1            (dossier LARP par defaut : C:\Games\larp)
#          .\installer.ps1 -Larp "D:\Jeux\Larp"
#          .\installer.ps1 -Desinstaller
param(
    [string]$Larp = "C:\Games\larp",
    [switch]$Desinstaller
)
$ErrorActionPreference = "Stop"
$ici = Split-Path -Parent $MyInvocation.MyCommand.Path
$mods = Join-Path $Larp "mods"

if (Get-Process -Name "larp" -ErrorAction SilentlyContinue) {
    throw "Le jeu tourne : ferme LARP avant d'installer."
}

if ($Desinstaller) {
    Remove-Item (Join-Path $mods "LarpChess.dll") -ErrorAction SilentlyContinue
    Remove-Item (Join-Path $mods "LarpChess") -Recurse -ErrorAction SilentlyContinue
    Write-Host "LarpChess desinstalle de $mods"
    return
}

if (-not (Test-Path (Join-Path $Larp "bin\larp.exe"))) {
    throw "bin\larp.exe introuvable dans $Larp : indique ton dossier LARP avec -Larp."
}

Push-Location (Join-Path $ici "mod")
try { cargo build --release; if ($LASTEXITCODE -ne 0) { throw "echec de la compilation du mod" } } finally { Pop-Location }
Push-Location (Join-Path $ici "loader")
try { cargo build --release; if ($LASTEXITCODE -ne 0) { throw "echec de la compilation du chargeur" } } finally { Pop-Location }

$dest = Join-Path $mods "LarpChess\mods"
New-Item -ItemType Directory -Force $dest | Out-Null
Copy-Item (Join-Path $ici "loader\target\release\LarpChess.dll") $mods -Force
Copy-Item (Join-Path $ici "mod\target\x86_64-pc-windows-msvc\release\larp_chess.dll") $dest -Force
Copy-Item (Join-Path $ici "mod\larp_chess.toml") $dest -Force

# Maia (Lc0 et ses reseaux), si elle a ete telechargee dans le dossier maia : sans elle, le mod
# joue avec son petit adversaire integre.
$maia = Join-Path $ici "maia"
if (Test-Path (Join-Path $maia "lc0.exe")) {
    $destMaia = Join-Path $mods "LarpChess\maia"
    New-Item -ItemType Directory -Force $destMaia | Out-Null
    Copy-Item (Join-Path $maia "*") $destMaia -Force
    Write-Host "Maia installee dans $destMaia"
} else {
    Write-Host "Maia absente (dossier maia) : l adversaire integre jouera."
}

Write-Host "LarpChess installe dans $mods"
Write-Host "Journaux apres un lancement : $mods\LarpChess\LarpChess.log et zrox.log"
