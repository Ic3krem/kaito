# Kaito v2: AI chat, orchestration and agents

Date: 2026-12-11. Status: draft for owner approval. Repo: Ic3krem/kaito (public, Apache-2.0).

## Intent

Kaito v1 is a notch with an optional AI switch that today only reads usage limits. v2 makes the AI side useful:
one chat where the owner asks for real work ("build feature X in this repo") and a **brain** model plans it and
hands steps to the agent best suited to each, e.g. Claude plans, Codex codes. The owner can define their own agents
and either let the brain choose or name one directly. Work happens in a real project folder on the PC.

Success: from the chat, the owner can ask for a small feature in one of their repos, watch Claude plan and Codex
implement it, approve the risky steps on the notch (or let it run autonomously), and end with working changes in the
folder.

## Goals

- **Chat window**: one conversation at a time per project, streaming answers, markdown, code blocks, diffs. The
  model of the brain is switchable at any point (next turn uses the new model).
- **Orchestration**: the brain gets the list of agents as tools and delegates steps. Each hand-off shows in the chat
  as a step card (agent, model, status, output, files touched). `@agent` in a message forces that agent.
- **Agents**: created and edited in the menu's Agents page: name, what it is good at (shown to the brain), runtime +
  model, instructions, tools allowed, and an optional stricter permission mode.
- **Projects**: a project = a folder + default permission mode + default brain. Chats belong to a project.
- **Permission modes** per project, tightenable per agent:
  - **Autonomous**: never asks and is **not confined** (owner decision 2026-12-11): the agent runs in the project
    folder but may read/write elsewhere and use the network (installs work). Claude: SDK `bypassPermissions`;
    Codex: `danger-full-access` sandbox, approval policy `never`. The UI says so plainly when this mode is picked.
  - **Approvals**: asks before the steps the owner ticks: shell commands, package installs, git push/commit,
    anything outside the project folder, network fetches. File edits inside the folder are tickable too.
  - Read-only (agent-level only): no edits, no commands.
  Approval requests appear in the notch's existing approvals spot (Allow / Deny) and in the chat.
- **Runtimes** (how an agent runs):
  - **Claude** via the Claude Agent SDK (already a dependency) using the user's Claude Code sign-in or an
    Anthropic API key.
  - **Codex** via `codex app-server` JSON-RPC (already used for limits), user's Codex sign-in or OpenAI key.
  - **API chat models** (OpenAI, Gemini, OpenRouter, local Ollama; any OpenAI-compatible endpoint) with a key.
    These answer text only: no file or shell tools (they can plan, review, write text the brain applies).
- **Brain**: Claude by default. **Any model can be brain from v2.0** (owner decision 2026-12-11), switchable per
  turn: Claude (Agent SDK, hand-offs as SDK MCP tools), Codex (`codex app-server` dynamic tools: the server calls
  back `DynamicToolCall`, verified in codex-cli 0.175 schema), API models (own function-calling loop over the
  OpenAI-compatible chat API: OpenAI, Gemini's OpenAI endpoint, OpenRouter, Ollama).
- **Brain tools** (owner decision 2026-12-11): **read files + delegate only**. The brain can read/search the
  project and call hand-off tools; every edit and command goes through an agent. Same rule for every brain model.
  Text-only API agents return text; the brain passes it to an agent that can edit if a change is needed.
- Notch: pill shows the running step ("Codex coding…"), approvals badge, done/failed toast. Home page shows running
  chats. Connections page gets "Add API key" rows.

## Non-goals (v2)

- Automations editor and Scheduler (pages stay hidden; later).
- Multiple chats running in parallel in one project (one active run per project; others queue).
- Cloud sync, accounts, sharing chats. Everything stays local.
- Kaito Office (the game).
- Voice.

## Anti-goals

- Kaito must not get heavy when AI is off: no WebView2, no Node, no model calls. AI off = v1 behaviour.
- Never act outside the project folder in Approvals mode without asking.
- Never store API keys in plain files: Windows Credential Manager only (pattern exists: `CredentialStore`).
- Never spend model tokens in the background without the owner asking (no hidden probing turns; the limits rule
  "don't run `agy -p /usage`" generalises).
- No telemetry.

## Constraints

- Windows 10 1809+ / 11 x64. Public open-source repo: no secrets, no owner-specific paths.
- Keys (builder call): core passes API keys to kaito-agents over the stdin pipe it already owns (`keys` message
  at start and on change); never over the WebSocket. The chat window and notch only see "set / not set".
- Existing process split stays: `kaito.exe` (Rust notch + Slint menu) ↔ WebSocket ↔ `Kaito.Core.exe` (.NET,
  always on) ↔ stdin/WebSocket ↔ `kaito-agents` (Node, only while AI is on). Core relays agent events to the notch.
- Subscription sign-ins (Claude Code, Codex) are for the user's own use on their own PC; API keys are the path for
  everyone else. Both must work.
- Node 20+ is required for AI (already true for limits).

## Approaches considered

1. **Picked: own orchestrator in `kaito-agents` with in-process MCP hand-off tools.** The brain runs in the Claude
   Agent SDK; each agent is exposed to it as a tool from an SDK MCP server (`createSdkMcpServer`), e.g.
   `delegate_codex_coder(task, files?)`. The tool handler drives that agent's runtime (SDK sub-run, `codex
   app-server` thread, or HTTP chat call), streams progress to the chat, and returns a summary to the brain.
   Approvals use the SDK's `canUseTool` hook and Codex app-server approval requests, both routed to the notch.
   Reuses what exists, supports sign-ins and keys. Non-Claude brains get the same tool list via function calling.
2. Adopt a multi-agent framework (LangGraph, Mastra…): more ready-made, heavier, poor fit for driving the Claude
   Code / Codex sign-ins. Rejected.
3. Codex as an MCP server (`codex mcp-server`): not available in codex-cli 0.175; app-server is. Folded into 1.

Chat UI: **picked WebView2 window, created on open and destroyed on close** (rich rendering of markdown, code,
diffs, streaming). Costs ~120 MB only while open; owner accepted 2026-12-11. Native Slint chat was the light
alternative, rejected for weak rich-text rendering.

## Design

### Processes and messages

```
kaito.exe ──ws── Kaito.Core.exe ──ws── kaito-agents (Node)
   │                                     ├─ brain run (Agent SDK, or function-calling loop for other brains)
   └─ chat window (WebView2, own ws      ├─ agent runtimes: claude (SDK) · codex (app-server) · http chat
      to core with the core token)       └─ stores: chats/, agents.json, projects.json under %APPDATA%\Kaito\ai\
```

- Chat window: a second exe-less window owned by `kaito.exe`, hosting WebView2 with a local HTML/JS bundle shipped
  next to the exe (`chat/`). It connects to core's WebSocket with the token from `core.json` and speaks the same
  envelope. Opened from the notch (new "Chat" item, and Tell Kaito when AI is on) and from the menu.
- New protocol families (core relays between chat window/notch and kaito-agents):
  `chat.list / open / send / cancel / setBrain`, events `chat.delta`, `chat.step` (step card create/update),
  `chat.done`; `approval.request` / `approval.answer` (the notch already shows approvals; this makes them real);
  `agents.list / save / remove`; `projects.list / save / remove`; `keys.set / remove` (core stores in Credential
  Manager, never sends values to the UI).
- Storage (kaito-agents owns): `%APPDATA%\Kaito\ai\projects.json`, `agents.json`, `chats\<id>.jsonl` (append-only
  events, so a crash loses at most the last event).

### Run flow

1. User sends a message in a project chat. kaito-agents starts a brain run with: system prompt (project folder,
   mode, agent roster with "good at" text), history, and the hand-off tools.
2. Brain answers directly or calls `delegate_<agent>`. `@name` in the message adds "use <name> for this" to the
   turn.
3. The delegate handler starts the agent's runtime in the project folder with the agent's instructions and the
   effective permission mode (stricter of project and agent), streams `chat.step` updates, collects the result
   (final text + files changed via `git status --porcelain` when the folder is a repo) and returns it to the brain.
4. Permission requests from any runtime → `approval.request` → notch + chat; the run waits; Deny returns a refusal
   to the runtime. Autonomous mode never emits requests (SDK `bypassPermissions` scoped to cwd; Codex
   workspace-write sandbox with approval policy never).
5. Cancel stops the brain and any running delegate.

### Default agents (editable, deletable)

- **Planner**: Claude, read-only, "breaks work into steps, writes plans".
- **Coder**: Codex, project mode, "implements code changes and runs tests".
- **Reviewer**: Claude, read-only, "reviews diffs for bugs".
Default brain: Claude.

### UI

- Chat window: project picker + brain model switch at top; messages; step cards (collapsible, with diff view);
  composer with `@` autocomplete for agents; Stop button; mode badge (Autonomous / Approvals).
- Menu: Agents page becomes real (list + editor); Connections page adds API-key providers; new Projects section in
  Settings or the Agents page; `AGENTS_READY` flips for Agents only (Automations/Scheduler stay hidden).
- Notch: running step text in the pill, approvals with Allow/Deny, toast on done/failed.

### Testing

- kaito-agents: unit tests with fake runtimes (brain picks tool, delegate streams, approval round-trip, cancel,
  stricter-mode rule, jsonl replay). One opt-in live test per runtime (`--live`), using a scratch git repo.
- Core: protocol relay + key storage tests (existing patterns).
- Notch: approval/pill state tests (existing island tests).
- Chat window: a headless check that the bundle renders a recorded chat transcript.

## Calls made in review (owner can override)

- Agents keep their context across hand-offs within one chat (resume the SDK session / Codex thread per agent per
  chat; ids stored in the chat jsonl).
- Each agent picks its auth: sign-in or API key. Default = sign-in when one exists (this decides billing).
- "Tools allowed" is runtime-specific in the agent editor: Claude = SDK tool names; Codex = sandbox + network
  toggles; API models = none (text only).
- Stopping AI or closing the chat window: closing the window keeps the run going (notch shows it); AI off cancels
  runs after asking.

## Left to the builder

- Exact brain system prompt and tool descriptions.
- WebView2 bootstrapping details (fixed vs evergreen runtime; evergreen is on every supported Windows 11 and most 10).
- Diff rendering library for the chat bundle (keep it small, no framework required).
- How non-Claude brains map the hand-off tools to function calling.
