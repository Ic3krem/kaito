<p align="center"><img src="assets/kaito.png" width="96" alt="Kaito icon: two white eyes on a black head"></p>

# Kaito

A small notch for Windows, and for the Mac. Kaito sits on a screen edge as a black island and wakes up to show what is going on:
music with synced lyrics, volume and output changes, battery, your next meeting and the month's calendar, tasks, quick
tiles, system stats, and (optionally) your AI tools' usage limits and a small team of AI agents that work in your
project folders and keep a shared brain of notes.
Long-press, right-click or the gear opens the full menu.

Runs on Windows 10 1809+ and Windows 11 (x64). Idle use is about 20 MB of RAM and near-zero CPU.

## Install

1. Download `Kaito-<version>-Setup.exe` from [Releases](../../releases) and run it. It installs for your user only
   (no admin) into `%LOCALAPPDATA%\Programs\Kaito`, with a Start menu entry and, if you like, a desktop shortcut.
2. Optional, for AI: install [Node.js](https://nodejs.org) 20+; the agents' packages ship with Kaito. The Chat
   page needs the Microsoft Edge WebView2 Runtime (already on Windows 11 and most Windows 10 PCs).

**Updates:** from 3.1.0 on, Kaito asks GitHub once a day for a newer version (Settings → Updates turns that off).
Press **Update** and it downloads the installer, checks its SHA-256, closes, installs and opens again.

Uninstall from Windows Settings → Apps. Your data in `%APPDATA%\Kaito` is kept.

**On a Mac** (macOS 14 or later, Apple or Intel chip): open `Kaito-<version>.dmg` and drag Kaito to Applications. Apple has
not checked this app, so the first time macOS refuses to open it: go to System Settings → Privacy & Security and press
*Open Anyway*. On a MacBook with a camera notch, Kaito lives around the notch.

Settings → *Start at sign-in* adds Kaito to your startup apps.

## AI agents (optional)

Off by default. With *AI agents* off, Kaito starts no Node process, no browser view and makes no model calls.

Switch it on in the menu, press Ctrl+Alt+K and type: the answer appears right in the notch, on its **Chat** tab. The
button beside the box stops a run, *New* starts another chat, Esc or Ctrl+Alt+K again puts the notch away (the run
goes on and the pill shows the answer), and *Full chat* opens the same chat in Kaito's window with full formatting and every
step's output. Your first message makes a project called *General* that asks you before every change.

To work on something of your own, on the **Team** page press *Manage* beside Projects and add a **project**: give it a name and Kaito makes its folder
in the brain (or pick a folder you already have). The notch continues the chat you used last. The lead reads your
message, answers or hands steps to agents (`@planner` asks for one by name), and you watch each step in the chat; the
notch shows what is running.

**The team.** *Simple* uses the team Kaito suggests, matched to what you are signed in to:

| Agent | Does | Model | Stand-in |
|---|---|---|---|
| Main | leads and builds | Claude Opus 5.6 | GPT-6.3 Astra |
| Planner | splits big jobs into steps (look only) | GPT-6.3 Astra | Claude Fable 5.2 |
| Researcher | searches the web and long documents (look only) | Gemini Neon | Main's model |
| Quick helper | small, simple questions (look only) | Gemini Hydrogen | Main's model |

*Advanced* lets you change the agents, their models and instructions, or add more. Every agent follows the same short
shared rules (`rules.md` in the brain folder), and the **Skills** page switches starter skills on or off: plan first, find the cause, check
before saying done, keep it simple, short answers. They are short versions of open-source skills; sources and licenses
are in `agents/skills/LICENSES.md`.

**The board.** *Tasks → Agents* shows every hand-off as To do, Working, Needs you, Says done or Checked. "Says done" is
the agent's word; beside it Kaito shows what it saw: files changed, whether tests ran, or a tool that has been quiet for
long. Only you can mark a job as checked. Claude Code and Codex sessions running in your terminals are listed too: Kaito
reads their logs on this PC and does not control them. Two soft notes tell you when work ends or needs you
(Settings → *Sounds*).

**Sign-in or API key.** Claude, ChatGPT and Gemini agents use your own sign-in to Claude Code, Codex and Antigravity (`agy`) on this PC by default,
so they count against those plans. An agent or brain can use an API key instead (OpenAI, Gemini, OpenRouter,
Anthropic, or a local Ollama): add keys under **AI connections → API keys**. Keys are stored in Windows Credential
Manager and handed only to the local `kaito-agents` process; Kaito never shows them again.

**Your own instructions carry over.** Claude agents get the text of your global `~/.claude/CLAUDE.md`, and Codex
agents read your `~/.codex/AGENTS.md` as Codex always does, so the rules and memory setup you use in the terminal
apply inside Kaito too. Claude agents don't load your Claude Code settings, hooks or allow-rules: Kaito's permission
mode decides what they may do.

**Permission modes** (per project, an agent can be stricter):

- **Look only**: agents read and answer, and change nothing in the project. They can still add what they learn to
  the brain.
- **Ask me first**: before the kinds of action you tick (edit files, commands, installs, git, outside the folder,
  network) the notch and the chat ask; Deny stops that action. With any box ticked, Kaito asks before every shell
  command that can change something, because a command line can hide any of these.
  Codex agents stay inside the project folder unless you tick *outside the folder* together with *edit files* and
  *commands*, so that each step that could leave it asks you first.
- **Go ahead — not confined**: agents edit, run commands and install without asking, and nothing keeps them inside
  the project folder. Use it only on folders you can afford to lose, ideally under git.

**The brain.** `%APPDATA%\Kaito\brain` is a folder of Markdown notes that opens as an Obsidian vault:
`memory.md` (about you and how you like to work), `skills\` (one how-to per file), `projects\<name>\` (each
project's `spec.md`, `notes.md` and, for projects made in the brain, its `work\` folder) and `logs\` (a readable
copy of every chat). Before each run the lead agent gets your memory, the project's spec and notes, the list of
skills and the project's recent logs; it can search and read the brain, and it adds what it learns to the end of a
note. It never rewrites or deletes your notes. Browse it on the menu's **Brain** page (a graph or a file list), or
with **Open in Obsidian**.

Chats, agents and projects are files in `%APPDATA%\Kaito\ai`. Nothing is sent anywhere except to the model you picked.

## Use Kaito from a workflow (optional)

A script, n8n or any small app on the same PC can ask a project's agents over HTTP and listen to the run.

1. Menu > AI connections > Workflow API: press **+ API key**, name it and pick the project. The key is copied once (`kaito_…`); Kaito keeps only its hash.
2. The same section shows the address, e.g. `http://127.0.0.1:51234` (**Copy address**). It is also in `%APPDATA%\Kaito\api.json`.
   Kaito holds no port while there is no key; with a key it takes a free port and takes the same one again when it can.

```sh
# ask and wait for the answer
curl -s http://127.0.0.1:51234/v1/ask -H "Authorization: Bearer kaito_..." -d '{"text":"What does this project do?"}'
# -> {"chatId":"…","runId":"…","ok":true,"text":"…"}        add "chatId" to continue the same chat

# long work: return at once, then listen (Server-Sent Events: user, step, delta, assistant, error, done)
curl -s http://127.0.0.1:51234/v1/ask -H "Authorization: Bearer kaito_..." -d '{"text":"Add tests","wait":false}'
curl -N http://127.0.0.1:51234/v1/chats/<chatId>/events -H "Authorization: Bearer kaito_..."
```

In n8n: an HTTP Request node, POST to `/v1/ask`, header `Authorization: Bearer kaito_…`, JSON body, and a long timeout
(or `"wait": false` and poll the events).

- A key works for one project: it can ask and listen there, and nothing else (no settings, keys, agents or approvals).
- **API runs do not stop to ask you.** An "Ask me first" project runs as "Go ahead" for API calls; "Look only" stays look only.
  An agent that is itself set to "Ask me first" has its risky steps refused, since nobody is there to answer.
  Anyone holding the key can make the agents edit files and run commands on this PC, so give keys only to your own workflows.
- Local only (127.0.0.1), and only while AI is on. Web pages are refused. **Revoke** removes a key at once.

## Parts

| Folder | What | Built with |
|---|---|---|
| `kaito-notch/` | The notch and its menu window (`kaito.exe`) | Rust, Skia, Slint |
| `core/` | `Kaito.Core.exe`: tasks, calendar, settings, a local WebSocket the notch talks to | .NET 10 Native AOT |
| `agents/` | Optional `kaito-agents`: AI limits, agents, chats, approvals | Node.js (Claude Agent SDK, Codex app-server) |
| `chat/` | The Chat page of the menu window (shown in the system's own web view) | HTML, JavaScript |
| `tools/` | Launcher script and the icon generator | PowerShell, Python |

Data stays on your PC in `%APPDATA%\Kaito` and `%LOCALAPPDATA%\Kaito`. Lyrics come from [LRCLIB](https://lrclib.net) only after you allow it.
If you name a GitHub repository in Settings, Kaito asks api.github.com about it every 10 minutes, without an account.

## Watch a GitHub repository (optional)

Menu → Settings → *GitHub repository*: type `owner/name`. A **GitHub** tab on the notch keeps the latest release and its
downloads on top, then open pull requests, issues and comments; click one to open it on GitHub. The pill tells you about
new ones, merges, stars, forks and downloads. It only reads, and only public repositories.

## Build

Needs Rust (stable), the .NET 10 SDK and the Visual Studio C++ build tools.

```powershell
$env:CARGO_ENCODED_RUSTFLAGS = "--remap-path-prefix=$env:USERPROFILE=~$([char]0x1f)--remap-path-prefix=$PWD=kaito"  # keeps your folders out of the exe
cargo build --release --manifest-path kaito-notch/Cargo.toml          # kaito-notch\target\release\kaito.exe
$env:PATH = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer;$env:PATH"
dotnet publish core/src/Kaito.Core -c Release -r win-x64 -o out/core-pub
cd agents; npm i --omit=optional
```

Then run `kaito-notch\target\release\kaito.exe` (it starts Kaito.Core itself, hidden). `kaito.exe --dev` opens a control panel for trying states by hand.
`tools\pack-release.ps1 -Version x.y.z` builds the installer into `out\release\` (needs Inno Setup 6:
`winget install JRSoftware.InnoSetup`).

## Test

```powershell
dotnet test core/Kaito.sln
cargo test --manifest-path kaito-notch/Cargo.toml
node --test agents/*.test.mjs agents/runtimes/*.test.mjs chat/*.test.mjs
```

Tests marked `#[ignore]` need a desktop session or the network; run them with `-- --ignored`. Their screenshots go to `out/shots/`.

## License

[Apache License 2.0](LICENSE). Bundled fonts Inter and Space Grotesk are under the SIL Open Font License (`kaito-notch/ui/fonts/`).
