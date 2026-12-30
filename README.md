<p align="center"><img src="assets/kaito.png" width="96" alt="Kaito icon: two white eyes on a black head"></p>

<h1 align="center">Kaito</h1>

<p align="center">A small notch for Windows and the Mac. Music, meetings, tasks and your AI agents, one glance away.</p>

<p align="center">
<a href="https://github.com/Ic3krem/kaito/releases/latest"><b>Download</b></a> ·
<a href="https://kaito.jcd.quest/docs">Docs</a> ·
<a href="https://kaito.jcd.quest">Website</a> ·
<a href="https://kaito.jcd.quest/community">Community</a>
</p>

Kaito is a black island on the edge of your screen. It wakes when something happens, such as a new song, a meeting or an AI agent that needs you, and sinks back when it is done. It is free and open source, and idles at about 20 MB of RAM.

![Kaito's Home page: what waits for your yes, the next meeting, tasks, the focus timer, agents at work and Claude limits](docs/img/menu-home.png)

**In this guide:** [Install](#install) · [First steps](#first-steps) · [The notch](#the-notch) · [The menu](#the-menu) · [Calendar and tasks](#calendar-and-tasks) · [AI agents](#ai-agents) · [Workflow API](#workflow-api) · [Settings](#settings) · [Updates](#updates) · [Privacy and your data](#privacy-and-your-data) · [Mac version](#mac-version) · [Fix a problem](#fix-a-problem) · [For developers](#for-developers)

<!-- tools/make-docs.mjs turns everything from here to "For developers" into https://kaito.jcd.quest/docs. One line per paragraph. -->

## Install

### Windows

You need Windows 10 (1809 or later) or Windows 11, 64-bit. You do not need admin rights.

1. Download `Kaito-<version>-Setup.exe` from the [latest release](https://github.com/Ic3krem/kaito/releases/latest).
2. Run it. Kaito is not code-signed, so Windows may warn you: choose **More info → Run anyway**.
3. Kaito appears at the top of your screen.

### Mac

You need macOS 14 or later, on an Apple or Intel chip.

1. Download `Kaito-<version>.dmg` from the [latest release](https://github.com/Ic3krem/kaito/releases/latest), open it and drag Kaito to Applications.
2. Open Kaito. Apple has not checked this app, so macOS refuses the first time.
3. Go to **System Settings → Privacy & Security** and press **Open Anyway**.

### For the AI agents (optional)

Everything else works without this. The agents need [Node.js](https://nodejs.org) 20 or newer and at least one of these:

- **Your own subscription:** Claude Code, Codex or Antigravity, installed on this computer and signed in.
- **An API key:** OpenAI, Google Gemini, OpenRouter or Anthropic.
- **A local model:** Ollama.

## First steps

1. **Open it.** Click the island once for the status line, and again to open it. On a side edge the first click opens it.
2. **Move it.** Drag it to any edge of the screen.
3. **Open the menu.** Press and hold the island, right-click it, or press the gear.
4. **Add a task.** Type in the box at the bottom of the open island and press Enter.
5. **Start Kaito with your computer.** Turn it on in **Settings → General**.

## The notch

The status line shows the most important thing: an agent that needs you, a meeting that starts within 15 minutes, a message such as low battery, your focus timer, the song playing, or the time.

| Tab | What it shows |
|---|---|
| Today | Next meeting, tasks and the focus timer |
| Calendar | The month and each day's events, once you add an event or a calendar |
| Chat | Your chat with the AI agents, when they are on |
| Agents | Who is working, and how much of your AI plans is left |
| GitHub | News from a repository you watch |
| Music | The song, playback, volume and synced lyrics |

### Shortcuts

| Do this | What happens |
|---|---|
| Ctrl+Alt+K (Mac: Ctrl+Option+K) | Opens the box so you can type. Press again to put it away |
| Enter | Sends the message or adds the task |
| Esc | Puts the island away |
| Press and hold, right-click or Shift+F10 | Opens the menu |
| Double-click an empty part of the open island | Puts it away |
| Drop files on it | Parks them on a shelf, or puts them in the chat box for the agents |

### Lyrics

Kaito asks once before it looks up lyrics. If you say yes, it sends the song title and artist to [LRCLIB](https://lrclib.net) and shows the lines in time with the music.

### Watch a GitHub repository

Type `owner/name` in **Settings → GitHub repository**. The **GitHub** tab then shows the latest release and its downloads, open pull requests, issues and comments. It only reads, works without an account, and only for public repositories.

## The menu

| Page | Use it to |
|---|---|
| Home | See what waits for your yes, your day, and the agents at work |
| Media | Play, pause and skip, and set the volume |
| Controls | Switch Wi-Fi, Bluetooth and the microphone, keep the PC awake, set brightness and power mode, take a screenshot, pick a colour, run a timer, watch CPU and memory, lock or shut down |
| Calendar | See the week and add events |
| Tasks | Move your tasks, and follow the agents' jobs |
| Chat, Team, Skills, Sessions, Brain, AI connections | Work with the AI agents. They show only while **AI agents** is on |
| Settings | Change how Kaito behaves |

The window can be as small as 600 × 400. Maximize it to use the whole screen.

![Kaito's Controls page with quick tiles, sound, display, timers and system stats](docs/img/menu-controls.png)

## Calendar and tasks

**Your own events.** On the **Calendar** page, type a title, a day, a start such as `9:30` or `2 pm`, and a length. A join link is optional. The **‹ ›** arrows go to other weeks; **+ Event** on the notch opens the week of the day you picked. Click an event you made in Kaito to remove it.

**A calendar you already have.** Paste its ICS address in **Settings → ICS link**. Google Calendar, Outlook and Apple's iCloud can all give you one. It must start with `https://`, and Kaito reads it again every 15 minutes, up to 100 days ahead. Direct sign-in to Microsoft 365 and Google is not ready yet.

> Anyone who has a private ICS address can read that calendar, so do not share it.

**Your tasks.** They are on a small board under **Tasks → Mine**. Drag a card to the next column, or press its arrow. Tasks due today also show on the notch.

## AI agents

The agents are off by default. While they are off, Kaito starts no AI process and calls no model.

### Start your first chat

1. Turn on **AI agents** at the bottom of the menu.
2. Press Ctrl+Alt+K, type what you want, and press Enter.
3. Read the answer in the notch, or press **Full chat** to see it in the window with every step.

Your first message makes a project called *General*, which asks you before the agents change anything.

![The notch asking to allow or deny a command](docs/img/notch-top-approval.png)

### Projects

A project is a folder, plus what the agents may do in it. To add one, open **Team**, press **Add one** or **Manage** beside Projects, then **+ Project**. Kaito can make the folder, or you can pick one you have.

| Permission | What the agents may do |
|---|---|
| Look only | Read and answer. They change nothing in the project |
| Ask me first | Work, but ask you before the kinds of action you tick: editing files, commands, installs, git, leaving the folder, network |
| Go ahead | Edit, run commands and install without asking |

> **Go ahead** is not confined to the project folder. Use it only where you can afford to lose files, ideally with git.

### The team

**Simple** suggests a team that matches the tools you are signed in to. If one is missing, another model steps in.

| Agent | What it does | Model | If that is missing |
|---|---|---|---|
| Main | Leads and builds | Claude Opus 5.6 | GPT-6.3 Astra |
| Planner | Splits big jobs into steps | GPT-6.3 Astra | Claude Fable 5.2 |
| Researcher | Searches the web and long documents | Gemini Neon | Main's model |
| Quick helper | Answers small questions | Gemini Hydrogen | Main's model |

Only Main can change files; the others look only. **Advanced** lets you change the agents, their models and instructions, or add your own. To ask for one by name, type `@` and pick it, for example `@planner`.

![The Team page with the suggested team](docs/img/menu-team.png)

### The agents' board

**Tasks → Agents** shows each job as *To do*, *Working*, *Needs you*, *Says done* or *Checked*. "Says done" is only the agent's word, so Kaito also shows what it saw: files changed, whether tests ran, or a tool that has gone quiet. Only you can mark a job as checked.

Claude Code and Codex sessions in your terminal show there too. Kaito reads their logs on your computer and does not control them.

![The agents' board with the columns To do, Working, Needs you and Says done](docs/img/menu-board.png)

### Skills

Skills are short ways of working that every agent follows. Switch them on the **Skills** page: *Plan first*, *Find the real cause*, *Check before saying done*, *Keep it simple* and *Short answers*. They are short versions of open-source skills, credited in [LICENSES.md](https://github.com/Ic3krem/kaito/blob/main/agents/skills/LICENSES.md).

### The brain

The brain is a folder of plain Markdown notes that the agents share. You can read and edit them on the **Brain** page or in Obsidian.

- `memory.md`: about you and how you like to work
- `rules.md`: the rules every agent follows
- `skills`: how-to notes, one per file
- `projects`: each project's spec and notes
- `logs`: a readable copy of every chat

Agents add to the end of a note. They never rewrite or delete yours.

### Sign-in or API key

Agents use your own sign-in to Claude Code, Codex and Antigravity by default, so they count against those plans. To use an API key instead, add it under **AI connections → API keys**, then choose it for the agent.

Claude agents also follow your global `~/.claude/CLAUDE.md`, and Codex agents your `~/.codex/AGENTS.md`. Your Claude Code hooks and allow rules are not used: the project's permission decides.

## Workflow API

A script, n8n or another app on the same computer can ask a project's agents over HTTP.

1. Open **AI connections → Workflow API** and press **+ API key**. Name it and pick a project.
2. Paste the key into your workflow straight away. Kaito copies it once and never shows it again.
3. Press **Copy address**. It looks like `http://127.0.0.1:51234`.

Ask, and wait for the answer:

```sh
curl -s http://127.0.0.1:51234/v1/ask \
  -H "Authorization: Bearer kaito_..." \
  -d '{"text":"What does this project do?"}'
```

The reply holds `chatId`, `runId`, `ok` and `text`. Send the `chatId` back to go on with the same chat.

For long work, return at once and listen to the events (`user`, `step`, `delta`, `assistant`, `error`, `done`):

```sh
curl -s http://127.0.0.1:51234/v1/ask \
  -H "Authorization: Bearer kaito_..." \
  -d '{"text":"Add tests","wait":false}'

curl -N http://127.0.0.1:51234/v1/chats/<chatId>/events \
  -H "Authorization: Bearer kaito_..."
```

In n8n, use an HTTP Request node: POST to `/v1/ask`, the same header, a JSON body and a long timeout.

> **API runs do not stop to ask you.** An "Ask me first" project runs as "Go ahead" for API calls, and "Look only" stays look only. An agent that is itself set to ask has its risky steps refused. Give keys only to your own workflows.

A key works for one project and only on this computer, while AI agents is on. **Revoke** removes it at once.

## Settings

| Setting | What it does |
|---|---|
| Look for updates once a day | Asks GitHub for a newer Kaito |
| Start with the computer | Opens Kaito when you sign in |
| Open the menu with a long press | 0.5 s, 0.8 s or off |
| Sounds | Two soft notes when AI work or focus time ends, or an agent needs you. Silent in focus time and over full-screen apps |
| Edge | Top, bottom, left or right |
| When a full-screen app or game runs | Hide Kaito, or show CPU, GPU and memory |
| ICS link, GitHub repository | Connect a calendar or a repository |
| AI agents | Turns everything about AI on or off. Nothing is deleted |
| Quit Kaito | Stops Kaito and its agents until you open it again |

## Updates

From 3.1.0 on, Kaito updates itself. When a newer version is out, press **Update** in the menu. Kaito downloads it, checks that the file is the one GitHub lists, closes, installs and opens again. Running AI work stops, and your data stays.

To look now, press **Check** in **Settings → Updates**. Versions before 3.1.0 cannot update themselves, so install the new one by hand once.

## Privacy and your data

Kaito has no cloud and no account. It goes online only for these:

- **Updates:** asks GitHub once a day. You can turn this off.
- **Lyrics:** sends the song title and artist to LRCLIB, only after you say yes.
- **ICS calendar and GitHub repository:** only the ones you add.
- **AI agents:** your messages, and what the agents read for them, go to the AI companies whose models you use. Agents may also use the web.

| What | Windows | Mac |
|---|---|---|
| Settings, tasks, chats and the brain | `%APPDATA%\Kaito` | `~/Library/Application Support/Kaito` |
| Lyrics and other files Kaito can make again | `%LOCALAPPDATA%\Kaito` | `~/Library/Caches/Kaito` |
| API keys | Windows Credential Manager | Keychain |

**Uninstall.** On Windows, use **Settings → Apps**. On a Mac, quit Kaito and move it to the Bin. Your data stays; to remove it too, delete the folders above.

## Mac version

On a MacBook with a camera notch, Kaito lives around the notch. These parts are Windows only for now:

- Quick tiles, brightness, power mode and the Bluetooth list
- The colour picker and GPU load
- Plan limits for Gemini
- Playback for more than one app at a time

## Fix a problem

| Problem | Try this |
|---|---|
| The island is gone | It hides over full-screen apps. Change that in **Settings → Notch** |
| Ctrl+Alt+K does nothing | Another app may use the same shortcut. Close it, then restart Kaito |
| "Kaito's AI needs Node.js" | Install Node.js 20 or newer, then switch **AI agents** off and on |
| "Sign in to this AI tool" | Open Claude Code, Codex or Antigravity, sign in there, then try again |
| "The model is over its limit" | Wait for your plan to reset, or use another model |
| The Chat page stays empty on Windows 10 | Install the [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/) from Microsoft |
| An update does not install | Download it from the [latest release](https://github.com/Ic3krem/kaito/releases/latest) and run it |

Still stuck, or have an idea? Write on the [community page](https://kaito.jcd.quest/community) or [open an issue](https://github.com/Ic3krem/kaito/issues). Say which Kaito version and which system you use. Never post keys or private files.

## For developers

### Parts

| Folder | What | Built with |
|---|---|---|
| `kaito-notch/` | The notch and its menu window (`kaito.exe`) | Rust, Skia, Slint |
| `core/` | `Kaito.Core.exe`: tasks, calendar, settings and a local WebSocket the notch talks to | .NET 10 Native AOT |
| `agents/` | Optional `kaito-agents`: AI limits, agents, chats, approvals, workflow API | Node.js (Claude Agent SDK, Codex app-server) |
| `chat/` | The Chat page, shown in the system's own web view | HTML, JavaScript |
| `docs/` | The website, [kaito.jcd.quest](https://kaito.jcd.quest) | HTML, JavaScript |
| `tools/` | Installers, the icon and the docs page | PowerShell, shell, Python, Node.js |

### Build on Windows

You need Rust (stable), the .NET 10 SDK, Node.js and the Visual Studio C++ build tools.

```powershell
$env:CARGO_ENCODED_RUSTFLAGS = "--remap-path-prefix=$env:USERPROFILE=~$([char]0x1f)--remap-path-prefix=$PWD=kaito"  # keeps your folders out of the exe
cargo build --release --manifest-path kaito-notch/Cargo.toml          # kaito-notch\target\release\kaito.exe
$env:PATH = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer;$env:PATH"
dotnet publish core/src/Kaito.Core -c Release -r win-x64 -o out/core-pub
cd agents; npm i --omit=optional
```

Then run `kaito-notch\target\release\kaito.exe`; it starts Kaito.Core itself, hidden. `kaito.exe --dev` opens a control panel for trying states by hand.

`tools\pack-release.ps1 -Version x.y.z` builds the installer into `out\release\`. It needs Inno Setup 6: `winget install JRSoftware.InnoSetup`. For the Mac, see `tools/pack-mac.sh` and `.github/workflows/mac-app.yml`.

### Test

```powershell
dotnet test core/Kaito.sln
cargo test --manifest-path kaito-notch/Cargo.toml
node --test agents/*.test.mjs agents/runtimes/*.test.mjs chat/*.test.mjs
```

Tests marked `#[ignore]` need a desktop session or the network; run them with `-- --ignored`. Their screenshots go to `out/shots/`.

### Docs

The [docs page](https://kaito.jcd.quest/docs) is made from this README. After a change here, run `node tools/make-docs.mjs`.

## License

[Apache License 2.0](LICENSE). The bundled fonts Inter and Space Grotesk are under the SIL Open Font License (`kaito-notch/ui/fonts/`).
