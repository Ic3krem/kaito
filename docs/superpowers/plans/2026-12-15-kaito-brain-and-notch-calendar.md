# Kaito brain, simpler Agents page, notch Calendar tab — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Markdown "brain" folder the lead agent reads and appends to, name-only projects inside it, a simpler Agents page, a Brain page in the menu, and a Calendar tab on the notch.

**Architecture:** New `agents/brain.mjs` owns the folder (init, capped context, safe read, search, append, chat logs); store and orchestrator call it. The menu reads the folder straight from Rust (`src/menu/brain.rs`) for the Brain page. The notch gets `Tab::Calendar` drawn in Skia from the existing `calendar.range` data.

**Tech Stack:** Node 22 ESM + `node --test` (agents), Rust + Slint menu + Skia notch (kaito-notch), `cargo test`.

**Spec:** `docs/superpowers/specs/2026-12-15-kaito-brain-and-notch-calendar-design.md`

## Global Constraints

- Brain root: `%APPDATA%\Kaito\brain`. Layout: `memory.md`, `skills\<name>.md`, `projects\<slug>\{spec.md,notes.md,work\}`, `logs\<YYYY-MM-DD> <chat title>.md`, `.obsidian\app.json` with `userIgnoreFilters: ["projects/*/work/"]`.
- Caps: memory 8 KB, spec 8 KB, notes 8 KB, skills list 2 KB. Over cap: first 2 KB + `\n…(cut)…\n` + newest tail.
- `remember` only appends (dated line); nothing ever rewrites or deletes notes.
- `brain_read` rejects anything resolving outside the brain root.
- `projects\*\work\` is excluded from graph, search, skills and logs lists.
- AI off: no brain folder created, Brain page hidden. Calendar tab does not depend on AI.
- Project modes: `readonly` | `approvals` | `autonomous` (UI: Look only / Ask me first / Go ahead).
- Repo line endings: LF except files already CRLF (keep them as they are).

## Review Focus

1. Project names with Windows-illegal or duplicate characters (`a/b`, `CON`, two projects "App") → unique, safe slug; never overwrite another project's folder. Test in Task 2.
2. `brain_read("..\\..\\ai\\projects.json")`, absolute paths, `C:` drive-relative → refused. Test in Task 1.
3. Chat titles with `:` `?` `"` or very long → log file name sanitized and ≤ 80 chars. Test in Task 1.
4. Brain folder deleted or a note missing while Kaito runs → context/graph treat as empty, no crash. Tests in Tasks 1 and 6.
5. Month with 6 week rows (e.g. a month starting on Sunday with 31 days) and all-day / multi-day events → grid has 42 cells, event marked on each day it covers. Test in Task 7.

---

### Task 1: `agents/brain.mjs`

**Files:** Create `agents/brain.mjs`, `agents/brain.test.mjs`.

**Interfaces — Produces:** `openBrain(root) -> { root, init(projects), projectDir(slug), ensureProject(slug), context(slug) -> string, read(rel) -> string, search(text) -> [{file, line, text}], remember(where, text, slug), writeLog(chatId, title, events, slug) }`. `capText(text, cap) -> string`. `safeName(s, max=80) -> string`.

- [ ] Tests (`node --test brain.test.mjs`): `init_creates_layout` (memory.md, skills/README.md, logs/, .obsidian/app.json with the ignore filter; existing files untouched); `cap_keeps_head_and_tail` (20 KB text, cap 8 KB → starts with first 2 KB, contains `…(cut)…`, ends with last chars, length ≤ cap + 20); `read_refuses_escape` (`../x`, `..\\x`, absolute, `C:x` throw RpcError `bad_request`); `search_skips_work` (hit in `projects/a/notes.md` found, hit in `projects/a/work/README.md` not); `remember_appends` (twice to memory → both lines present with `YYYY-MM-DD` prefix, original text intact; `skill:git tips` creates `skills/git tips.md`; `notes` without slug → bad_request); `context_includes_parts` (memory, spec, notes, skill first lines, last 10 log titles of that project only); `missing_files_are_empty` (rm -r root after init → context returns '' parts, no throw); `log_name_safe` (title `a:b?"c` + 200 chars → file under logs, name ≤ 80 + date + `.md`, no illegal chars; second write same chat overwrites same file).
- [ ] Run, expect FAIL (module missing).
- [ ] Implement. Logs list the slug in a first line `project: <slug>` so `context` can filter. `writeLog` file name keyed by chatId's first log date + title; keep a `chatId -> filename` lookup by scanning `logs` for a `chat: <id>` line.
- [ ] Run, expect PASS. Commit `feat(agents): brain folder module`.

### Task 2: Store — slugs, look-only mode, projects in the brain

**Files:** Modify `agents/store.mjs`, `agents/store.test.mjs`, `agents/rpc.mjs` (if it validates folder).

**Interfaces — Consumes:** `openBrain` (Task 1). **Produces:** `openStore(dir, brain?)`; project gains `slug` (fixed at creation); `MODES = ['readonly','approvals','autonomous']`; `projects.save({name, folder?})` with empty folder → `brain.ensureProject(slug)` and `folder = brain.projectDir(slug)/work`.

- [ ] Tests: `project_without_folder_lives_in_brain` (save name "My App" no folder → folder ends `projects\my-app\work`, exists, spec.md + notes.md exist); `slugs_unique_and_fixed` (two "App" → `app`, `app-2`; rename keeps slug; `CON` → `con-project`; `a/b` → `a-b`); `readonly_project_mode_ok`; `existing_projects_get_slug_on_open` (projects.json without slug → list() returns slugs and brain notes exist). Keep `project_requires_existing_folder` for an explicitly given missing folder.
- [ ] Run, expect FAIL. Implement. Run, PASS. Commit `feat(agents): name-only projects in the brain`.

### Task 3: Orchestrator — brain context, brain tools, logs

**Files:** Modify `agents/orchestrator.mjs`, `agents/orchestrator.test.mjs`, `agents/index.js`.

**Interfaces — Consumes:** `brain.context/read/search/remember/writeLog`. **Produces:** `createOrchestrator({..., brain})`; lead tools `brain_read {path}`, `brain_search {text}`, `remember {where: 'memory'|'notes'|'skill:<name>', text}`.

- [ ] Tests: `lead_prompt_has_brain_context` (fake runtime captures `instructions` containing memory text and spec text); `lead_prompt_look_only_line` (`readonly` project → "Mode: Look only"); `lead_has_brain_tools` (tool names include the three, plus delegate_*); `remember_tool_appends` (call handler → memory.md grows); `log_written_after_run` (after `chat.done`, a logs file contains the user text and the answer).
- [ ] Run, expect FAIL. Implement: `brainPrompt(project, agents, context)` adds a "Your brain" section and the rule "check the brain before asking; remember durable facts at the end of a task". `index.js`: `const brain = openBrain(path.join(KAITO,'brain')); brain.init(...)`, pass to store and orchestrator.
- [ ] Run all agents tests (`npm test`), PASS. Commit `feat(agents): lead reads and writes the brain`.

### Task 4: Menu Agents page — simpler layout

**Files:** Modify `kaito-notch/src/menu/ai.rs` (+ its tests), `kaito-notch/ui/menu/team.slint`, `kaito-notch/src/menu/ui.rs`.

**Interfaces — Produces:** `ProjectRow.slug`; `validate_project` no longer requires folder; `project_json` omits empty folder; callback `open-brain(string)` (path) on TeamSection → `open_path` (shell open).

- [ ] Tests (ai.rs): `project_without_folder_is_valid`, `project_json_omits_empty_folder`, `project_rows_read_slug_and_readonly`.
- [ ] Run (`cargo test --lib menu::ai`), FAIL. Implement Slint per mockup: project editor = Name + link "Use an existing folder instead" (reveals folder + Browse); three mode cards; team cards in a wrap grid (name, runtime, good-at; click = edit); "Brain for this project" chips (spec.md, notes.md, skills, chat logs) calling `open-brain(path)`; brain model, approval ticks and model id under a collapsed "Advanced" toggle.
- [ ] `cargo test` + `cargo build --release` PASS; look check via `tests/menu_shot.rs` if it covers Agents. Commit `feat(menu): simpler Agents page`.

### Task 5–6: Menu Brain page

**Files:** Create `kaito-notch/src/menu/brain.rs`, `kaito-notch/ui/menu/brain.slint`. Modify `src/menu/mod.rs` (`Page::Brain`, AI group, before Agents), `src/menu/ui.rs`, `ui/menu/*.slint` main window page switch.

**Interfaces — Produces:** `brain::root() -> PathBuf`; `brain::scan(root) -> Vec<Note{ path, name, kind: Memory|Project|Spec|Notes|Skill|Log, links: Vec<usize> }>` (links from `[[name]]` + project → its spec/notes/logs; `work\` skipped); `brain::layout(notes, w, h, iters) -> Vec<(f32,f32)>` (deterministic force layout, seeded positions on a circle); `brain::search(notes, q)`.

- [ ] Tests: `scan_kinds_and_links`, `scan_skips_work`, `scan_missing_root_is_empty`, `layout_stays_in_bounds_and_is_stable` (same input → same output; all points inside margins).
- [ ] FAIL → implement → PASS. Slint page: search, Graph/Files toggle, graph (edges as `Path`, nodes as circles with labels, colour per kind from theme), Files list, side panel with note text, Edit (shell open file), New note (creates `notes\untitled N.md`… my call: in root, opens it), Open in Obsidian (`obsidian://open?path=` via shell open; if no handler, open folder).
- [ ] `cargo test`, release build, menu shot. Commit `feat(menu): Brain page`.

### Task 7: Notch Calendar tab

**Files:** Modify `kaito-notch/src/calendar.rs` (+ tests), `kaito-notch/src/ui/island.rs`, `kaito-notch/tests/notch_state.rs`.

**Interfaces — Produces:** `cal::month_cells(year, month) -> [ (y,m,d,in_month); 42 ]` (weeks start Sunday); `cal::days_with_events(events, from_local, to_local) -> HashSet<(y,m,d)>`; `Tab::Calendar`; island state `cal_month: (i32,u32)`, `cal_day: (i32,u32,u32)`, `cal_week: bool`; hits `CalPrev`, `CalNext`, `CalDay(i)`, `CalView`, `CalAdd`.

- [ ] Tests: `month_cells_42` (Feb 2026, Aug 2026 start/end cells correct), `multi_day_event_marks_each_day`, notch_state `calendar_tab_shows_when_calendar_live` and `next_month_requests_range`.
- [ ] FAIL → implement: tabs = Today, Calendar (when `live == Some(true)`), Agents, Music, Approvals; pane height ~230; left month grid with today ring + dot under event days; right Day/Week agenda with now-line; `request_calendar` asks for visible month ±7 days; `CalAdd` opens the menu Calendar page (existing open-menu hook with page "calendar").
- [ ] `cargo test`, release build, notch look test. Commit `feat(notch): Calendar tab`.

### Task 8: Wrap-up

- [ ] Full `npm test` (agents) and `cargo test` (kaito-notch) pass; release build.
- [ ] README: short "The brain" section. BOARD + memory updated. No push without owner OK.
