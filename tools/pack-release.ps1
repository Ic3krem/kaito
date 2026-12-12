# Builds out\release\Kaito-<version>-win-x64.zip from the release builds (see README → Build).
# Layout: kaito.exe, Kaito.Core.exe, agents\ (no tests, no node_modules), chat\ (no tests), start-kaito.ps1, icon, licenses.
param([Parameter(Mandatory)][string]$Version)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$dir = "$root\out\release\Kaito"
$need = @("$root\kaito-notch\target\release\kaito.exe", "$root\out\core-pub\Kaito.Core.exe")
foreach ($f in $need) { if (-not (Test-Path $f)) { throw "Build first: $f is missing" } }

if (Test-Path $dir) { Remove-Item $dir -Recurse -Force }
New-Item -ItemType Directory -Force "$dir\licenses" | Out-Null
Copy-Item $need $dir
Copy-Item "$root\tools\start-kaito.ps1", "$root\assets\kaito.ico", "$root\LICENSE", "$root\README.md" $dir
Copy-Item "$root\kaito-notch\ui\fonts\OFL-*.txt" "$dir\licenses"
foreach ($part in 'agents', 'chat') {
    $src = "$root\$part"
    Get-ChildItem $src -Recurse -File | Where-Object {
        $rel = $_.FullName.Substring($src.Length + 1)
        $rel -notmatch '^(node_modules|fixtures)\\' -and $_.Name -notmatch '\.test\.mjs$'
    } | ForEach-Object {
        $to = Join-Path "$dir\$part" $_.FullName.Substring($src.Length + 1)
        New-Item -ItemType Directory -Force (Split-Path $to) | Out-Null
        Copy-Item $_.FullName $to
    }
}
$zip = "$root\out\release\Kaito-$Version-win-x64.zip"
if (Test-Path $zip) { Remove-Item $zip }
Compress-Archive -Path $dir -DestinationPath $zip
Get-ChildItem $dir -Recurse -File | ForEach-Object { $_.FullName.Substring($dir.Length + 1) }
"-> $zip"
