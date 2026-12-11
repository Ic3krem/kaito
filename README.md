<p align="center"><img src="assets/kaito.png" width="96" alt="Kaito icon: two white eyes on a black head"></p>

# Kaito

A small notch for Windows. Kaito sits on a screen edge as a black island and wakes up to show what is going on:
music with synced lyrics, volume and output changes, battery, your next meeting, tasks, quick tiles, system stats,
and (optionally) your AI tools' usage limits. Long-press, right-click or the gear opens the full menu.

Runs on Windows 10 1809+ and Windows 11 (x64). Idle use is about 20 MB of RAM and near-zero CPU.

## Install

1. Download the zip from [Releases](../../releases) and unzip it anywhere.
2. Run `start-kaito.ps1` (right-click → Run with PowerShell), or make a shortcut to
   `powershell.exe -WindowStyle Hidden -ExecutionPolicy Bypass -File "<folder>\start-kaito.ps1"` with `kaito.ico` as its icon.
3. Optional: the AI limits page needs [Node.js](https://nodejs.org) 20+ and runs `npm i --omit=optional` in `agents\` once.

Settings → *Start at sign-in* adds Kaito to your startup apps.

## Parts

| Folder | What | Built with |
|---|---|---|
| `kaito-notch/` | The notch and its menu window (`kaito.exe`) | Rust, Skia, Slint |
| `core/` | `Kaito.Core.exe`: tasks, calendar, settings, a local WebSocket the notch talks to | .NET 10 Native AOT |
| `agents/` | Optional reader for Claude / Codex / Antigravity usage limits | Node.js |
| `tools/` | Launcher script and the icon generator | PowerShell, Python |

Data stays on your PC in `%APPDATA%\Kaito` and `%LOCALAPPDATA%\Kaito`. Lyrics come from [LRCLIB](https://lrclib.net) only after you allow it.

## Build

Needs Rust (stable), the .NET 10 SDK and the Visual Studio C++ build tools.

```powershell
cargo build --release --manifest-path kaito-notch/Cargo.toml          # kaito-notch\target\release\kaito.exe
$env:PATH = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer;$env:PATH"
dotnet publish core/src/Kaito.Core -c Release -r win-x64 -o out/core-pub
cd agents; npm i --omit=optional
```

Then run `tools\start-kaito.ps1`. `kaito.exe --dev` opens a control panel for trying states by hand.

## Test

```powershell
dotnet test core/Kaito.sln
cargo test --manifest-path kaito-notch/Cargo.toml
node --test agents/limits.test.mjs
```

Tests marked `#[ignore]` need a desktop session or the network; run them with `-- --ignored`. Their screenshots go to `out/shots/`.

## License

[Apache License 2.0](LICENSE). Bundled fonts Inter and Space Grotesk are under the SIL Open Font License (`kaito-notch/ui/fonts/`).
