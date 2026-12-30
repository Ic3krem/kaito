# Builds out\release\Kaito-<version>-Setup.exe (Inno Setup 6, tools\kaito.iss) from the release builds (see README → Build).
# Layout: kaito.exe, Kaito.Core.exe, agents\ (no tests; its npm packages installed fresh), chat\ (no tests),
# icon, licenses.
param([Parameter(Mandatory)][string]$Version)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$dir = "$root\out\release\Kaito"
# the app compares its own version with the newest release
if ((Get-Content "$root\kaito-notch\Cargo.toml" -Raw) -notmatch "(?m)^version = `"$([regex]::Escape($Version))`"") { throw "kaito-notch\Cargo.toml has another version than $Version" }
$need = @("$root\kaito-notch\target\release\kaito.exe", "$root\out\core-pub\Kaito.Core.exe")
foreach ($f in $need) { if (-not (Test-Path $f)) { throw "Build first: $f is missing" } }

if (Test-Path $dir) { Remove-Item $dir -Recurse -Force }
New-Item -ItemType Directory -Force "$dir\licenses" | Out-Null
Copy-Item $need $dir
Copy-Item "$root\assets\kaito.ico", "$root\LICENSE", "$root\README.md" $dir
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
# Runtime packages only; Claude Code itself comes from the user's own install (its optional binaries are left out).
Push-Location "$dir\agents"
try { npm ci --omit=dev --omit=optional --no-audit --no-fund | Out-Host; if ($LASTEXITCODE) { throw "npm ci failed" } } finally { Pop-Location }

$iscc = @("$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe", "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe") |
    Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw 'Inno Setup 6 is missing: winget install JRSoftware.InnoSetup' }
& $iscc /Q "/DVersion=$Version" "$PSScriptRoot\kaito.iss"
if ($LASTEXITCODE) { throw "ISCC failed ($LASTEXITCODE)" }
"-> $root\out\release\Kaito-$Version-Setup.exe"
