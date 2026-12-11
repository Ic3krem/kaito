# Starts Kaito: Kaito.Core first (hidden; the notch reads its port from %APPDATA%\Kaito\core.json), then the notch.
# Either one already running is left alone. Used by the desktop shortcut.
# Works from a release folder (exes next to this script) or from a source checkout (built outputs).
$here = $PSScriptRoot
$root = Split-Path $here -Parent
function First-Path([string[]]$paths) { $paths | Where-Object { Test-Path $_ } | Select-Object -First 1 }
$core   = First-Path @("$here\Kaito.Core.exe", "$root\out\core-pub\Kaito.Core.exe")
$notch  = First-Path @("$here\kaito.exe", "$root\kaito-notch\target\release\kaito.exe")
$agents = First-Path @("$here\agents\index.js", "$root\agents\index.js")

# One-time move from the old name: copy %APPDATA%\Kiro and %LOCALAPPDATA%\Kiro to ...\Kaito if Kaito has none yet.
foreach ($base in @($env:APPDATA, $env:LOCALAPPDATA)) {
    if ((Test-Path "$base\Kiro") -and -not (Test-Path "$base\Kaito")) { Copy-Item "$base\Kiro" "$base\Kaito" -Recurse }
}

if ($core -and -not (Get-Process Kaito.Core -ErrorAction SilentlyContinue)) {
    if ($agents) { Start-Process $core -ArgumentList '--agents', "`"$agents`"" -WindowStyle Hidden }  # kaito-agents (AI limits) needs Node
    else { Start-Process $core -WindowStyle Hidden }
    Start-Sleep -Seconds 2
}
if ($notch -and -not (Get-Process kaito -ErrorAction SilentlyContinue)) { Start-Process $notch }
