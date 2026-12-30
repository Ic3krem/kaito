// Local AI data under %APPDATA%\Kaito\ai: projects.json, agents.json, chats\<id>.jsonl (append-only, one event per line).
import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';

export const CAP = 64 * 1024; // longest text kept per event (step output, logs)
export const MODES = ['readonly', 'approvals', 'autonomous']; // Look only / Ask me first / Go ahead
export const AGENT_MODES = MODES;
export const CLASSES = ['edit', 'command', 'install', 'git', 'outside', 'network'];
export const RUNTIMES = ['claude', 'codex', 'http', 'agy'];
export const LEADS = ['claude', 'codex', 'http']; // agy (Gemini by sign-in) takes no hand-off tools

export class RpcError extends Error {
  constructor(code, message = code) { super(message); this.code = code; }
}

const DEFAULT_AGENTS = [
  { name: 'Planner', goodAt: 'Breaks work into steps and writes plans.', runtime: 'claude', mode: 'readonly' },
  { name: 'Coder', goodAt: 'Implements code changes and runs tests.', runtime: 'codex' },
  { name: 'Reviewer', goodAt: 'Reviews diffs for bugs.', runtime: 'claude', mode: 'readonly' },
];

const newId = () => crypto.randomBytes(6).toString('hex');
const bad = msg => { throw new RpcError('bad_request', msg); };
const str = (v, name, required = true) => {
  if (v == null || v === '') return required ? bad(`${name} required`) : '';
  return typeof v === 'string' ? v.trim() : bad(`${name} must be text`);
};
const isDir = p => { try { return fs.statSync(p).isDirectory(); } catch { return false; } };

export function readJson(file, fallback) {
  try { return JSON.parse(fs.readFileSync(file, 'utf8')); } catch (e) { if (e.code === 'ENOENT') return fallback; throw e; }
}
export function writeJson(file, value) { // temp + rename: a crash never leaves half a file
  const tmp = `${file}.${process.pid}.tmp`;
  fs.writeFileSync(tmp, JSON.stringify(value, null, 1));
  fs.renameSync(tmp, file);
}

export function cut(text) {
  return typeof text === 'string' && text.length > CAP ? '…(cut)' + text.slice(-CAP) : text;
}

// A project's folder name in the brain: fixed when the project is made, unique, Windows-safe.
function projectSlug(name, others, taken = () => false) {
  let base = name.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 40).replace(/-+$/, '') || 'project';
  if (/^(con|prn|aux|nul|com\d|lpt\d)$/.test(base)) base += '-project';
  let slug = base;
  // a removed project keeps its brain folder: never hand that folder to a new project
  for (let n = 2; others.some(p => p.slug === slug) || taken(slug); n++) slug = `${base}-${n}`;
  return slug;
}

// brain (optional, brain.mjs): projects get projects\<slug>\ there; a project with no folder works in its work\.
export function openStore(dir, brain = null) {
  const taken = slug => brain ? fs.existsSync(brain.projectDir(slug)) : false;
  const chatsDir = path.join(dir, 'chats');
  fs.mkdirSync(chatsDir, { recursive: true });
  const pFile = path.join(dir, 'projects.json'), aFile = path.join(dir, 'agents.json');
  const chatFile = id => /^[a-f0-9]{12}$/.test(id ?? '') ? path.join(chatsDir, `${id}.jsonl`) : bad('bad chat id');

  const projects = {
    list() {
      const all = readJson(pFile, []);
      if (!brain || all.every(p => p.slug)) return all;
      for (const p of all) if (!p.slug) { p.slug = projectSlug(String(p.name ?? 'project'), all, taken); brain.ensureProject(p.slug, p.name); }
      writeJson(pFile, all);
      return all;
    },
    get(id) { return projects.list().find(p => p.id === id) ?? (() => { throw new RpcError('not_found'); })(); },
    save(d) {
      const all = projects.list();
      const prev = d.id ? all.find(x => x.id === d.id) : null;
      if (d.id && !prev) throw new RpcError('not_found');
      const name = str(d.name, 'name');
      const slug = prev?.slug ?? projectSlug(name, all, taken);
      const given = brain ? str(d.folder, 'folder', false) : str(d.folder, 'folder');
      const p = {
        id: prev?.id ?? newId(),
        name, slug,
        folder: given ? path.resolve(given) : path.join(brain.ensureProject(slug, name), 'work'),
        mode: MODES.includes(d.mode) ? d.mode : bad('mode'),
        approve: Array.isArray(d.approve ?? []) && (d.approve ?? []).every(c => CLASSES.includes(c)) ? [...new Set(d.approve ?? [])] : bad('approve'),
        brain: { runtime: LEADS.includes(d.brain?.runtime ?? 'claude') ? d.brain?.runtime ?? 'claude' : bad('brain'), model: str(d.brain?.model, 'model', false), ...(d.brain?.provider ? { provider: str(d.brain.provider, 'provider') } : {}) },
      };
      if (!isDir(p.folder)) throw new RpcError('folder_missing');
      if (brain) brain.ensureProject(slug, name);
      const i = all.findIndex(x => x.id === p.id);
      if (i < 0) all.push(p); else all[i] = p;
      writeJson(pFile, all);
      return p;
    },
    remove(id) {
      const all = projects.list();
      if (!all.some(p => p.id === id)) throw new RpcError('not_found');
      writeJson(pFile, all.filter(p => p.id !== id)); // chats stay on disk; they list under no project
    },
  };

  const agents = {
    list() {
      if (!fs.existsSync(aFile)) writeJson(aFile, DEFAULT_AGENTS.reduce((all, a) => [...all, build(a, all)], []));
      return readJson(aFile, []);
    },
    save(d) {
      const all = agents.list();
      const i = d.id ? all.findIndex(a => a.id === d.id) : -1;
      if (d.id && i < 0) throw new RpcError('not_found');
      const a = build(d, all.filter((_, j) => j !== i), all[i]);
      if (i < 0) all.push(a); else all[i] = a;
      writeJson(aFile, all);
      return a;
    },
    remove(id) {
      const all = agents.list();
      if (!all.some(a => a.id === id)) throw new RpcError('not_found');
      writeJson(aFile, all.filter(a => a.id !== id));
    },
  };

  function build(d, others, prev) {
    const name = str(d.name, 'name');
    const runtime = RUNTIMES.includes(d.runtime) ? d.runtime : bad('runtime');
    if (d.mode != null && !AGENT_MODES.includes(d.mode)) bad('mode');
    let slug = prev?.slug;
    if (!slug || prev.name !== name) {
      const base = name.toLowerCase().replace(/[^a-z0-9]/g, '_');
      slug = base;
      for (let n = 2; others.some(a => a.slug === slug); n++) slug = `${base}_${n}`;
    }
    return {
      id: prev?.id ?? newId(), name, slug,
      goodAt: str(d.goodAt, 'goodAt', false),
      runtime, model: str(d.model, 'model', false),
      ...(runtime === 'http' ? { provider: str(d.provider, 'provider', false) } : {}),
      auth: d.auth === 'key' || d.auth === 'signin' ? d.auth : runtime === 'http' ? 'key' : 'signin',
      instructions: str(d.instructions, 'instructions', false),
      tools: Array.isArray(d.tools) ? d.tools.filter(t => typeof t === 'string') : [],
      ...(d.mode != null ? { mode: d.mode } : {}),
    };
  }

  // simple = Kaito's suggested team (team.mjs), advanced = the list above. Whoever changed that list starts in advanced.
  const tFile = path.join(dir, 'team.json');
  const plain = all => JSON.stringify(all.map(a => [a.name, a.goodAt, a.runtime, a.model, a.instructions, a.mode ?? '', a.auth, a.tools?.length ?? 0]));
  const untouched = () => !fs.existsSync(aFile) || plain(readJson(aFile, [])) === plain(DEFAULT_AGENTS.reduce((all, a) => [...all, build(a, all)], []));
  const team = {
    mode: () => readJson(tFile, {}).mode ?? (untouched() ? 'simple' : 'advanced'),
    /** Advanced starts from the suggested team unless the owner has a list of their own. */
    setMode(mode, suggested = []) {
      if (!['simple', 'advanced'].includes(mode)) bad('team mode');
      if (mode === 'advanced' && untouched() && suggested.length) writeJson(aFile, suggested.reduce((all, a) => [...all, build(a, all)], []));
      writeJson(tFile, { mode });
    },
  };

  const chats = {
    meta(id) {
      const line = fs.readFileSync(chatFile(id), 'utf8').split('\n', 1)[0];
      try { return JSON.parse(line); } catch { return null; }
    },
    list(projectId) {
      return fs.readdirSync(chatsDir).filter(f => f.endsWith('.jsonl'))
        .map(f => { try { return chats.meta(f.slice(0, -6)); } catch { return null; } })
        .filter(m => m?.projectId === projectId)
        .sort((a, b) => b.created - a.created);
    },
    /** The chat used last (its file changes with every event) whose project is still there; null when there is none. */
    latest() {
      const usable = new Map(projects.list().filter(p => isDir(p.folder)).map(p => [p.id, p]));
      return fs.readdirSync(chatsDir).filter(f => f.endsWith('.jsonl'))
        .map(f => { try { return { ...chats.meta(f.slice(0, -6)), used: fs.statSync(path.join(chatsDir, f)).mtimeMs }; } catch { return null; } })
        .filter(m => usable.has(m?.projectId))
        .sort((a, b) => b.used - a.used || b.created - a.created)[0] ?? null;
    },
    create(projectId) {
      projects.get(projectId);
      const id = newId();
      fs.writeFileSync(chatFile(id), JSON.stringify({ kind: 'meta', id, projectId, created: Date.now() }) + '\n');
      return id;
    },
    append(id, event) {
      const file = chatFile(id);
      if (!fs.existsSync(file)) throw new RpcError('not_found');
      const line = JSON.stringify({ ...event, text: cut(event.text), at: event.at ?? Date.now() });
      // a crash can leave a half line: start ours on a fresh line so it parses
      const fd = fs.openSync(file, 'r');
      const size = fs.fstatSync(fd).size, last = Buffer.alloc(1);
      if (size) fs.readSync(fd, last, 0, 1, size - 1);
      fs.closeSync(fd);
      fs.appendFileSync(file, (size && last[0] !== 10 ? '\n' : '') + line + '\n');
    },
    read(id) {
      const file = chatFile(id);
      if (!fs.existsSync(file)) throw new RpcError('not_found');
      return fs.readFileSync(file, 'utf8').split('\n').slice(1)
        .flatMap(l => { try { return l ? [JSON.parse(l)] : []; } catch { return []; } });
    },
  };

  return { dir, projects, agents, chats, team };
}
