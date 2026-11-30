# Stamp a version into the build (not committed): tauri.conf.json, the workspace Cargo.toml and
# package.json. Used by the release workflow on every platform (pwsh runs on all runners).
param([Parameter(Mandatory)][string]$Version)
$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot -Parent
$utf8 = New-Object Text.UTF8Encoding $false

$confPath = Join-Path $root "apps/desktop/src-tauri/tauri.conf.json"
$conf = [IO.File]::ReadAllText($confPath)
$conf = [regex]::Replace($conf, '("version":\s*")[^"]+(")', "`${1}$Version`${2}", 1)
[IO.File]::WriteAllText($confPath, $conf, $utf8)

$cargoPath = Join-Path $root "Cargo.toml"
$cargo = [IO.File]::ReadAllText($cargoPath)
$cargo = [regex]::Replace($cargo, '(\[workspace\.package\]\s*\r?\nversion = ")[^"]+(")', "`${1}$Version`${2}")
[IO.File]::WriteAllText($cargoPath, $cargo, $utf8)

Push-Location (Join-Path $root "apps/desktop")
npm version $Version --no-git-tag-version --allow-same-version | Out-Null
Pop-Location
Write-Host "Stamped $Version"
