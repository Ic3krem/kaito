# Starts Kiro: kiro-core first (hidden, the notch reads its port from %APPDATA%\Kiro\core.json), then Kiro Utility.
# Either one already running is left alone. Used by the desktop shortcut.
$root = Split-Path $PSScriptRoot -Parent
if (-not (Get-Process Kiro.Core -ErrorAction SilentlyContinue)) {
    Start-Process "$root\spike-out\core-pub\Kiro.Core.exe" -ArgumentList '--agents', "`"$root\agents\index.js`"" -WindowStyle Hidden  # kiro-agents (AI limits) runs from the repo
    Start-Sleep -Seconds 2
}
if (-not (Get-Process kiro-utility -ErrorAction SilentlyContinue)) {
    Start-Process "$root\kiro-notch\target\release\kiro-utility.exe"
}
