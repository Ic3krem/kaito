# Kaito: the brain, simpler Agents settings, and a Calendar tab on the notch

Date: 2026-12-15. Status: draft for owner approval. Mockups approved 2026-12-15:
https://claude.ai/artifact/AaxH7Eb3U8DCRTqFMpdwXi (Main = Brain page, Agents, NotchCalendar).

## Intent

Today a project is "a folder you pick", and every chat starts from zero: the agents don't know the owner, the
project's goal, or what was done last time. The owner wants Kaito to act like a **brain**: one folder of plain notes
(memory, skills, project specs, past chat logs) that the owner can browse like Obsidian, and that agents read before
they work and write back to after. Making a project should be just a name. The Agents settings should be simpler to
read. Separately, the notch should show the whole calendar in its own tab, not only in the menu.

Success:
- New project = type a name. Its folder exists, and a chat in it already knows the owner's memory and the project spec.
- After a chat, what the agents learned is in the brain, and the next chat uses it.
- The owner opens the brain in Obsidian, or on the menu's Brain page as a graph, and edits notes by hand.
- On the notch, a Calendar tab shows this month and the day's (or week's) events without opening the menu.

## Goals

### 1. The brain folder

`%APPDATA%\Kaito\brain\` is plain Markdown and works as an Obsidian vault:

```
brain\
  memory.md                 who the owner is, preferences, standing rules (owner + agents write)
  skills\<name>.md          reusable how-tos; first line = one-line summary
  projects\<slug>\
    spec.md                 what the project is, goals, decisions
    notes.md                what agents learned while working
    work\                   the project's folder when made "in the brain"
  logs\<YYYY-MM-DD> <chat title>.md   one readable log per chat (Markdown, rewritten after each run)
```

- Created on first AI start, with short starter text in `memory.md`, `skills\README.md`.
- Notes link each other with `[[name]]` (Obsidian style). The graph uses those links plus folder membership.
- `projects\*\work\` is code, not notes: it is left out of the graph, `brain_search` and the skills/log lists,
  and Kaito writes `.obsidian\app.json` with `userIgnoreFilters: ["projects/*/work/"]` so Obsidian skips it too.
- Chat `.jsonl` files stay where they are (`%APPDATA%\Kaito\ai\chats`); the `logs\` files are a readable copy.

### 2. Projects

- **New project = a name.** Kaito makes `projects\<slug>\` with `spec.md`, `notes.md` and `work\`, and the project's
  folder is `work\`. "Use an existing folder instead" keeps today's folder picker; the project still gets its
  `projects\<slug>\spec.md` + `notes.md` in the brain.
- Each project stores a `slug`, fixed when it is made (renaming keeps the folder). Existing projects get a slug
  and empty `spec.md` + `notes.md` when the brain folder is first created.
- Removing a project never deletes its files (as today).

### 3. Agents use the brain

Every run, the lead (brain model) gets, in its instructions:
- `memory.md`, the project's `spec.md` and `notes.md`, each capped: when over the cap, the first 2 KB (the
  owner's own text) plus the newest appends are kept, with a "(cut)" line between,
- the skills list (file name + first line),
- the titles and dates of the project's last 10 logs.

New lead tools (same for every lead runtime: they are plain hand-off-style tools, like `delegate_*`):
- `brain_read(path)` — read any file under `brain\`.
- `brain_search(text)` — plain case-insensitive search over the brain's `.md` files; returns file + matching lines.
- `remember(where, text)` — append to `memory`, `notes` (this project) or `skill:<name>` (creates the skill file).
  Writes are appends with a date line; the lead never rewrites or deletes notes.

The lead prompt tells it to check the brain before asking the owner, and to `remember` durable facts at the end
of a task (not chatter). Agents it delegates to get brain context only through the task text the lead writes.

After each run, Kaito writes the chat's log file in `logs\` (owner messages, answers, one line per step).

### 4. Simpler Agents page (menu)

Per the mockup:
- Projects list on the left; "New project" asks only for a name.
- **Permission as three cards**: Look only / Ask me first / Go ahead (= `readonly` / `approvals` / `autonomous`).
  Project-level `readonly` is new; it works through the existing "stricter of project and agent" rule, and the
  lead prompt gets a "Mode: Look only" line. Look only covers the project folder, not the brain: `remember` and
  the log file still work, so a look-only project still learns.
- Team as cards (lead + agents), each showing name, runtime and what it's good at; click to edit.
- "Brain for this project" chips: spec.md, notes.md, skills, chat logs — each opens the file/folder.
- Everything else (approval checklist, model ids, API keys, instructions) under a collapsed **Advanced**.

### 5. Brain page (menu, AI group)

Per the mockup: search box, Graph / Files toggle, "Open in Obsidian".
- **Graph**: nodes = notes (memory, projects, skills, logs; colour per kind), edges = `[[links]]` + project→its
  notes/logs. Simple force layout computed in Rust, drawn in Slint; click a node to select.
- **Files**: the folder tree.
- **Side panel**: the selected note's text (read-only render), with **Edit** (opens the file in the default
  editor) and **New note**.
- "Open in Obsidian" uses `obsidian://open?path=<brain>`; if Obsidian isn't installed, opens the folder in Explorer.
- The page reads the folder directly from Rust; it doesn't need the agents process.

### 6. Calendar tab on the notch

Tabs become: Today · Calendar · Agents · Music · Approvals (Calendar shows only when a calendar is connected).
- Left: month grid, today marked, a small mark under days with events; arrows change month.
- Right: Day / Week agenda for the selected day with a now-line; click an event for its time, title and Join link.
- "+ Event" opens the menu's Calendar page on its new-event form (no event editing on the notch).
- Data: the existing `calendar.range` call, widened to the visible month (today it asks for ±8 days).

## Non-goals

- No in-app Markdown editor (Edit opens the default editor; Obsidian is the full editor).
- No vector search or embeddings over the brain; plain text search only.
- Agents other than the lead don't get brain tools in this version.
- No sync of the brain to the cloud. No editing or deleting events from the notch.
- No admin elevation: nothing here needs it.

## Anti-goals

- AI off = v1 behaviour: no brain folder created, Brain page hidden, no Node process. (The Calendar tab doesn't
  depend on AI.)
- Agents must never delete or overwrite the owner's notes; `remember` only appends.
- The prompt must not balloon: brain context is capped (memory 8 KB, spec 8 KB, notes 8 KB, skills list 2 KB).

## Constraints

- Lead runtimes take tools as `{name, description, schema, handler}` (claude.mjs via SDK MCP, codex.mjs via
  dynamic tools, http.mjs via function calling); the brain tools must fit that flat-schema shape.
- `store.mjs` `projects.save` requires an existing folder (`folder_missing`); "in the brain" creates it first.
- The notch is Skia-drawn (`island.rs`); the menu is Slint. Calendar data comes from kaito-core.
- `brain_read` must reject paths that leave `brain\` (`..`, absolute paths, links).

## Approaches

1. **Brain as plain Markdown folder, lead gets context + 3 tools (picked).** Works with Obsidian as-is, every lead
   runtime already supports custom tools, nothing new to install.
2. Brain in a database (SQLite) with an export to Markdown: better queries, but two copies and Obsidian edits don't
   flow back. Rejected.
3. Give every agent direct read/write on the brain folder (e.g. as an extra working directory): simplest wiring for
   Claude, but Codex/API agents differ, and agents could overwrite notes. Rejected for now.

## Left to the builder

- Graph layout details, colours per kind (from the theme), node limit before it clusters.
- Exact starter text for `memory.md` and the skills README.
- Slug rules for project and log names (Windows-safe, unique).
- Prompt wording for when to `remember`.
