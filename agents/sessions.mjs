// Claude Code and Codex sessions on this computer, also those started in a terminal (spec 2026-12-30-honest-session-status).
// Read-only. "done" is what the agent says; the text next to it is what the log shows. Unknown records are skipped.
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

export const QUIET = 10 * 60e3;       // a tool call without a result for this long is "quiet"
const CODEX_SHOWN = 60 * 60e3;        // Codex has no process list: shown this long after its last record
const JOB_SHOWN = 24 * 60 * 60e3;
const CLOSED_SHOWN = 10 * 60e3;
const TAIL = 2 << 20;
export const TESTS = /\b(npm (run )?test|(pnpm|yarn|bun) (run )?test|node --test|pytest|unittest|cargo (test|nextest)|dotnet test|go test|vitest|jest|playwright test|mvn test|gradlew? test|ctest)\b/;
const ASKS = new Set(['AskUserQuestion', 'ExitPlanMode', 'request_user_input']);
const EDITS = new Set(['Edit', 'Write', 'MultiEdit', 'NotebookEdit']);

/** Session ids Kaito runs itself: the chat already shows those. */
export const own = new Set();

const time = v => { const t = Date.parse(v); return Number.isFinite(t) ? t : 0; };
const parse = l => { try { return JSON.parse(l); } catch { return null; } };
const blank = () => ({ open: new Map(), files: new Set(), tests: false, blind: false, ended: false, from: 0, at: 0, title: '', seen: false });
const newTurn = (s, at) => { s.open.clear(); s.files.clear(); s.tests = s.blind = s.ended = false; s.from = at; s.seen = true; };

/** What a Claude Code log says about its last turn. */
export function claudeLog(lines) {
  const s = blank();
  for (const line of lines) {
    const r = parse(line);
    if (!r || r.isSidechain) continue;
    if (r.type === 'ai-title' && typeof r.aiTitle === 'string') { s.title = r.aiTitle; continue; }
    if (r.type !== 'user' && r.type !== 'assistant') continue;
    const at = time(r.timestamp), content = r.message?.content;
    const parts = Array.isArray(content) ? content : [];
    s.at = at || s.at;
    if (r.type === 'user') {
      const results = parts.filter(p => p?.type === 'tool_result');
      for (const p of results) {
        const c = s.open.get(p.tool_use_id);
        s.open.delete(p.tool_use_id);
        if (c?.file && !p.is_error) s.files.add(c.file);
      }
      const text = typeof content === 'string' ? content : parts.find(p => p?.type === 'text')?.text ?? '';
      if (text.startsWith('[Request interrupted')) { s.open.clear(); s.ended = false; }
      else if (!results.length && !r.isMeta && !r.isCompactSummary) newTurn(s, at);
      continue;
    }
    s.seen = true;
    for (const p of parts) if (p?.type === 'tool_use') {
      s.open.set(p.id, { name: p.name, at, file: EDITS.has(p.name) ? p.input?.file_path ?? p.input?.notebook_path : null });
      if (typeof p.input?.command === 'string' && TESTS.test(p.input.command)) s.tests = true;
    }
    s.ended = r.message?.stop_reason === 'end_turn';
  }
  return s;
}

/** The same for a Codex log. */
export function codexLog(lines) {
  const s = { ...blank(), id: '', cwd: '', sub: false, running: false };
  for (const line of lines) {
    const r = parse(line), p = r?.payload;
    if (!p) continue;
    s.at = time(r.timestamp) || s.at;
    if (r.type === 'session_meta') { s.id = p.id ?? p.session_id ?? ''; s.cwd = p.cwd ?? ''; s.sub = typeof p.source === 'object' && !!p.source?.subagent; }
    else if (r.type === 'turn_context' && p.cwd) s.cwd = p.cwd;
    else if (p.type === 'task_started') { newTurn(s, s.at); s.running = true; }
    else if (p.type === 'task_complete') { s.running = false; s.ended = true; }
    else if (p.type === 'turn_aborted') { s.running = s.ended = false; s.open.clear(); }
    else if (p.type === 'function_call' || p.type === 'custom_tool_call') {
      s.open.set(p.call_id, { name: p.name ?? 'tool', at: s.at });
      const text = p.input ?? p.arguments;
      if (typeof text !== 'string') { s.blind = true; continue; }
      for (const m of text.matchAll(/\*\*\* (?:Add|Update|Delete) File: ([^\r\n"\\]+)/g)) s.files.add(m[1].trim());
      if (TESTS.test(text)) s.tests = true;
    } else if (p.type === 'function_call_output' || p.type === 'custom_tool_call_output') s.open.delete(p.call_id);
  }
  return s;
}

function says(s) {
  if (!s.from) return 'Says done · too long to check what it changed'; // the turn began before TAIL
  if (s.blind) return "Says done · Kaito can't see what it changed";
  const n = s.files.size;
  return `Says done · ${n ? `${n} file${n > 1 ? 's' : ''} edited` : 'no file edits seen'}${s.tests ? ', tests ran' : n ? ', no test run seen' : ''}`;
}

/** state, text and since (Unix ms) of one session. `status` is the tool's own word for it. */
export function judge(s, status, now) {
  const calls = [...s.open.values()], ask = calls.find(c => ASKS.has(c.name));
  const call = calls.reduce((a, b) => !a || b.at < a.at ? b : a, null);
  if (/wait|block|permission|input/.test(status) || ask) return { state: 'waiting', text: 'Waiting for you', since: ask?.at ?? s.at };
  if (status === 'shell') return { state: 'working', text: 'Stopped talking, but a command still runs', since: s.at };
  if (status === 'idle') {
    return s.ended && !call ? { state: 'done', text: says(s), since: s.at, took: s.from ? s.at - s.from : null }
      : { state: 'stopped', text: 'Stopped before it finished', since: s.at };
  }
  if (call) return now - call.at >= QUIET ? { state: 'quiet', text: `No result from ${call.name}`, since: call.at } : { state: 'working', text: `Running ${call.name}`, since: call.at };
  return now - s.at >= QUIET ? { state: 'quiet', text: 'Nothing new', since: s.at } : { state: 'working', text: 'Thinking', since: s.from || s.at };
}

const alive = pid => { try { process.kill(pid, 0); return true; } catch (e) { return e.code === 'EPERM'; } };
const list = d => { try { return fs.readdirSync(d); } catch { return []; } };
const json = p => { try { return JSON.parse(fs.readFileSync(p, 'utf8')); } catch { return null; } };

/** The last TAIL bytes as lines; `head` also returns the first line (Codex keeps its session facts there). */
function lines(file, size, head) {
  const fd = fs.openSync(file, 'r');
  try {
    const from = Math.max(0, size - TAIL), buf = Buffer.alloc(size - from);
    const n = fs.readSync(fd, buf, 0, buf.length, from);
    const out = buf.toString('utf8', 0, n).split('\n');
    if (from) {
      out.shift(); // cut in the middle
      if (head) { const h = Buffer.alloc(256 << 10); out.unshift(h.toString('utf8', 0, fs.readSync(fd, h, 0, h.length, 0)).split('\n')[0]); }
    }
    return out;
  } finally { fs.closeSync(fd); }
}

export function createSessions({ home = os.homedir(), isAlive = alive } = {}) {
  const cache = new Map(); // log file -> { key, log }: a log is read again only when it changed
  let last = new Map(), closed = [];

  function log(file, read, head, used) {
    let st; try { st = fs.statSync(file); } catch { return null; }
    used.add(file);
    const key = `${st.size}:${st.mtimeMs}`;
    if (cache.get(file)?.key !== key) { try { cache.set(file, { key, log: read(lines(file, st.size, head)) }); } catch { return null; } }
    return cache.get(file).log;
  }

  function claude(now, used) {
    const root = process.env.CLAUDE_CONFIG_DIR && home === os.homedir() ? process.env.CLAUDE_CONFIG_DIR : path.join(home, '.claude');
    const live = [
      ...list(path.join(root, 'sessions')).filter(f => f.endsWith('.json')).map(f => json(path.join(root, 'sessions', f)))
        .filter(j => j?.sessionId && isAlive(j.pid)),
      ...list(path.join(root, 'jobs')).map(d => json(path.join(root, 'jobs', d, 'state.json')))
        .filter(j => j?.sessionId && now - time(j.updatedAt) < JOB_SHOWN).map(j => ({ ...j, job: true, status: j.state === 'done' ? 'idle' : String(j.state) })),
    ];
    const out = new Map();
    for (const j of live) {
      if (own.has(j.sessionId) || out.has(j.sessionId) || typeof j.cwd !== 'string') continue;
      const s = log(path.join(root, 'projects', j.cwd.replace(/[^a-zA-Z0-9]/g, '-'), `${j.sessionId}.jsonl`), claudeLog, false, used);
      if (!s?.seen) continue; // nothing was asked yet (also Kaito's own plan-limits reader)
      const name = j.name && j.nameSource !== 'derived' ? j.name : s.title || path.basename(j.cwd);
      out.set(j.sessionId, { id: j.sessionId, tool: 'Claude', name, folder: j.cwd, ...judge(s, String(j.status ?? ''), now) });
    }
    return [...out.values()];
  }

  function codex(now, used) {
    const root = path.join(home, '.codex', 'sessions'), out = [];
    // ponytail: only logs begun in the last 7 days; an older chat that is resumed is not shown
    for (let i = 0; i < 7; i++) {
      const d = new Date(now - i * 864e5);
      const dir = path.join(root, String(d.getFullYear()), String(d.getMonth() + 1).padStart(2, '0'), String(d.getDate()).padStart(2, '0'));
      for (const f of list(dir).filter(f => f.endsWith('.jsonl'))) {
        const file = path.join(dir, f);
        try { if (now - fs.statSync(file).mtimeMs > CODEX_SHOWN) continue; } catch { continue; }
        const s = log(file, codexLog, true, used);
        if (!s?.seen || !s.id || s.sub || own.has(s.id)) continue;
        out.push({ id: s.id, tool: 'Codex', name: path.basename(s.cwd) || 'Codex', folder: s.cwd, ...judge(s, s.running ? 'busy' : 'idle', now) });
      }
    }
    return out;
  }

  return {
    read(now = Date.now()) {
      const used = new Set(), found = [...claude(now, used), ...codex(now, used)];
      for (const f of cache.keys()) if (!used.has(f)) cache.delete(f);
      const ids = new Set(found.map(s => s.id));
      for (const s of last.values()) {
        if (s.tool === 'Claude' && !ids.has(s.id) && ['working', 'quiet', 'waiting'].includes(s.state)) closed.push({ ...s, state: 'stopped', text: 'Closed before it finished', since: now });
      }
      closed = closed.filter(s => !ids.has(s.id) && now - s.since < CLOSED_SHOWN);
      last = new Map(found.map(s => [s.id, s]));
      const order = ['waiting', 'quiet', 'working', 'stopped', 'done'];
      return [...found, ...closed].sort((a, b) => order.indexOf(a.state) - order.indexOf(b.state) || b.since - a.since).slice(0, 30);
    },
  };
}
