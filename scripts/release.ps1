# Every push to main is released by CI automatically (next patch version, notes from commits).
# Use this script for a minor/major version or to publish CHANGELOG notes:
#   ./scripts/release.ps1 -Version 0.3.0
# It sets the version everywhere and stamps the changelog; then commit and push.
param([Parameter(Mandatory)][ValidatePattern('^\d+\.\d+\.\d+$')][string]$Version)
$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot -Parent
Set-Location $root
# UTF-8 without BOM regardless of PowerShell edition (5.1 defaults to ANSI).
function Write-Utf8($Path, $Text) { [IO.File]::WriteAllText((Resolve-Path $Path), $Text, (New-Object Text.UTF8Encoding $false)) }
function Read-Utf8($Path) { [IO.File]::ReadAllText((Resolve-Path $Path)) }

# Cargo workspace version (first `version = ` under [workspace.package]).
$cargo = Read-Utf8 Cargo.toml
$cargo = [regex]::Replace($cargo, '(\[workspace\.package\]\s*\r?\nversion = ")[^"]+(")', "`${1}$Version`${2}")
Write-Utf8 Cargo.toml $cargo

# Tauri app version (drives the installer name and update comparisons).
$confPath = "apps/desktop/src-tauri/tauri.conf.json"
$conf = Read-Utf8 $confPath
$conf = [regex]::Replace($conf, '("version":\s*")[^"]+(")', "`${1}$Version`${2}", 1)
Write-Utf8 $confPath $conf

# Frontend package version (+ lockfile).
Push-Location apps/desktop
npm version $Version --no-git-tag-version --allow-same-version | Out-Null
Pop-Location

# Refresh Cargo.lock entries for workspace crates.
cargo update --workspace --quiet

# Changelog: turn [Unreleased] into the new version and open a fresh Unreleased section.
$date = Get-Date -Format "yyyy-MM-dd"
$log = Read-Utf8 CHANGELOG.md
if ($log -notmatch "## \[$([regex]::Escape($Version))\]") {
  $log = $log -replace '## \[Unreleased\]', "## [Unreleased]`n`n## [$Version] - $date"
  Write-Utf8 CHANGELOG.md $log
}

Write-Host "Version set to $Version. Review the diff, then:" -ForegroundColor Green
Write-Host "  git commit -am `"Release v$Version`""
Write-Host "  git push"
Write-Host "CI publishes v$Version once the checks pass; installed copies then update themselves."
