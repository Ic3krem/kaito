// The brain: %APPDATA%\Kaito\brain, plain Markdown that also opens as an Obsidian vault.
// memory.md, skills\<name>.md, projects\<slug>\{spec.md,notes.md,work\}, logs\<date> <title>.md.
// The lead agent reads it (capped context, read, search) and only ever appends to it (remember, chat logs).
import fs from 'node:fs';
import path from 'node:path';
import { RpcError } from './store.mjs';
import { RULES } from './rules.mjs';

export const CAPS = { memory: 8192, spec: 8192, notes: 8192, skills: 2048, rules: 8192 };
const HEAD = 2048;
const CUT = '\n…(cut)…\n';
const LOGS_IN_CONTEXT = 10;
const bad = msg => { throw new RpcError('bad_request', msg); };
const readText = f => { try { return fs.readFileSync(f, 'utf8'); } catch { return ''; } };
const day = (ms = Date.now()) => new Date(ms - new Date(ms).getTimezoneOffset() * 60e3).toISOString().slice(0, 10);
const writeNew = (f, text) => { if (!fs.existsSync(f)) fs.writeFileSync(f, text); };

/** Over the cap: the owner's own text at the top (first 2 KB) plus the newest appends. */
export function capText(text, cap) {
  if (text.length <= cap) return text;
  return text.slice(0, HEAD) + CUT + text.slice(-(cap - HEAD - CUT.length));
}

/** A Windows-safe file name part. */
export function safeName(s, max = 80) {
  let n = String(s ?? '').replace(/[<>:"/\\|?*\x00-\x1f]/g, ' ').replace(/\s+/g, ' ').trim().slice(0, max).replace(/[. ]+$/, '');
  if (!n) n = 'untitled';
  return /^(con|prn|aux|nul|com\d|lpt\d)$/i.test(n) ? `${n}_` : n;
}

const STARTER = {
  memory: '# Memory\n\nWho I am, how I like to work, and rules every agent should follow. Agents add what they learn below.\n',
  skills: '# Skills\n\nOne file per skill. The first line is a one-line summary the agents see.\n',
  spec: name => `# ${name}\n\nWhat this project is, its goals and decisions.\n`,
  notes: '# Notes\n\nWhat agents learned while working on this project.\n',
};

export function openBrain(root) {
  const projectDir = slug => /^[a-z0-9][a-z0-9-]*$/.test(slug ?? '') ? path.join(root, 'projects', slug) : bad('bad project');

  function init() {
    for (const d of ['skills', 'logs', 'projects', '.obsidian']) fs.mkdirSync(path.join(root, d), { recursive: true });
    writeNew(path.join(root, 'memory.md'), STARTER.memory);
    writeNew(path.join(root, 'rules.md'), RULES);
    writeNew(path.join(root, 'skills', 'README.md'), STARTER.skills);
    const appFile = path.join(root, '.obsidian', 'app.json');
    let app = {};
    try { app = JSON.parse(fs.readFileSync(appFile, 'utf8')); } catch {}
    const filters = Array.isArray(app.userIgnoreFilters) ? app.userIgnoreFilters : [];
    if (!filters.includes('projects/*/work/')) fs.writeFileSync(appFile, JSON.stringify({ ...app, userIgnoreFilters: [...filters, 'projects/*/work/'] }, null, 2));
  }

  function ensureProject(slug, name = slug) {
    const dir = projectDir(slug);
    fs.mkdirSync(path.join(dir, 'work'), { recursive: true });
    writeNew(path.join(dir, 'spec.md'), STARTER.spec(name));
    writeNew(path.join(dir, 'notes.md'), STARTER.notes);
    return dir;
  }

  // every .md file except code under projects\*\work and Obsidian's own folder; paths relative, with /
  function notes(dir = root, rel = '') {
    let ents;
    try { ents = fs.readdirSync(dir, { withFileTypes: true }); } catch { return []; }
    return ents.flatMap(e => {
      const r = rel ? `${rel}/${e.name}` : e.name;
      if (e.isDirectory()) return e.name === '.obsidian' || /^projects\/[^/]+\/work$/.test(r) ? [] : notes(path.join(dir, e.name), r);
      return e.isFile() && e.name.endsWith('.md') ? [r] : [];
    });
  }

  function logs() { // [{file, chat, project}] newest first
    let files;
    try { files = fs.readdirSync(path.join(root, 'logs')).filter(f => f.endsWith('.md')); } catch { return []; }
    return files.map(file => {
      const head = readText(path.join(root, 'logs', file)).slice(0, 300);
      return { file, chat: head.match(/^chat: (\S+)/m)?.[1], project: head.match(/^project: (\S+)/m)?.[1] };
    }).sort((a, b) => b.file.localeCompare(a.file));
  }

  function context(slug) {
    const part = (title, text) => text.trim() ? `## ${title}\n${text.trim()}\n` : '';
    const skills = notes(path.join(root, 'skills'), 'skills').filter(f => f !== 'skills/README.md')
      .map(f => `- ${path.basename(f, '.md')}: ${readText(path.join(root, f)).split('\n', 1)[0].replace(/^#+\s*/, '')}`).join('\n');
    const proj = slug ? projectDir(slug) : null;
    const recent = slug ? logs().filter(l => l.project === slug).slice(0, LOGS_IN_CONTEXT).map(l => `- ${l.file.slice(0, -3)}`).join('\n') : '';
    return [
      part('Owner memory (memory.md)', capText(readText(path.join(root, 'memory.md')), CAPS.memory)),
      proj ? part(`Project spec (projects/${slug}/spec.md)`, capText(readText(path.join(proj, 'spec.md')), CAPS.spec)) : '',
      proj ? part(`Project notes (projects/${slug}/notes.md)`, capText(readText(path.join(proj, 'notes.md')), CAPS.notes)) : '',
      part('Skills (skills/<name>.md)', capText(skills, CAPS.skills)),
      part('Recent chat logs (logs/)', recent),
    ].filter(Boolean).join('\n');
  }

  function inside(rel) {
    if (typeof rel !== 'string' || !rel.trim() || path.isAbsolute(rel) || /^[a-zA-Z]:/.test(rel)) bad('path must be inside the brain');
    const full = path.resolve(root, rel);
    if (path.relative(root, full).startsWith('..')) bad('path must be inside the brain');
    // a link or junction inside the brain must not lead out of it
    let real;
    try { real = fs.realpathSync(full); } catch { return full; }
    const back = path.relative(fs.realpathSync(root), real);
    if (back.startsWith('..') || path.isAbsolute(back)) bad('path must be inside the brain');
    return full;
  }

  function read(rel) {
    const full = inside(rel);
    try { return fs.readFileSync(full, 'utf8'); } catch { throw new RpcError('not_found'); }
  }

  function search(text, max = 50) {
    const q = String(text ?? '').trim().toLowerCase();
    if (!q) return [];
    const hits = [];
    for (const file of notes()) {
      readText(path.join(root, file)).split('\n').forEach((l, i) => { if (hits.length < max && l.toLowerCase().includes(q)) hits.push({ file, line: i + 1, text: l.trim().slice(0, 300) }); });
      if (hits.length >= max) break;
    }
    return hits;
  }

  function remember(where, text, slug) {
    if (typeof text !== 'string' || !text.trim()) bad('text required');
    // ponytail: catches common key shapes only; the prompt also says never to remember secrets
    if (/sk-[A-Za-z0-9_-]{16,}|gh[pousr]_[A-Za-z0-9]{20,}|AKIA[0-9A-Z]{16}|-----BEGIN [A-Z ]*KEY-----|xox[abps]-[A-Za-z0-9-]{10,}/.test(text)) bad('that looks like a secret');
    let file;
    if (where === 'memory') file = path.join(root, 'memory.md');
    else if (where === 'notes') { if (!slug) bad('no project'); file = path.join(ensureProject(slug), 'notes.md'); }
    else if (typeof where === 'string' && where.startsWith('skill:')) {
      const name = where.slice(6).trim();
      if (!name || /[\\/]|\.\./.test(name)) bad('bad skill name');
      fs.mkdirSync(path.join(root, 'skills'), { recursive: true });
      file = path.join(root, 'skills', `${safeName(name)}.md`);
    } else bad('where must be memory, notes or skill:<name>');
    fs.mkdirSync(path.dirname(file), { recursive: true });
    const cur = readText(file);
    fs.appendFileSync(file, `${cur && !cur.endsWith('\n') ? '\n' : ''}- ${day()} (agent): ${text.trim().replace(/\n+/g, ' ')}\n`);
    return path.relative(root, file).replaceAll('\\', '/');
  }

  /** Rewrites one readable log per chat (the .jsonl stays the source). */
  function writeLog(chatId, title, events, slug) {
    const dir = path.join(root, 'logs');
    fs.mkdirSync(dir, { recursive: true });
    let file = logs().find(l => l.chat === chatId)?.file;
    if (!file) {
      const base = `${day(events.find(e => e.at)?.at)} ${safeName(title || 'chat')}`;
      file = `${base}.md`;
      for (let n = 2; fs.existsSync(path.join(dir, file)); n++) file = `${base} ${n}.md`;
    }
    const line = e => e.kind === 'user' ? `**You:** ${e.text}` : e.kind === 'assistant' ? `**Kaito:** ${e.text}`
      : e.kind === 'step' && e.status !== 'running' ? `- ${e.agent} ${e.status}: ${String(e.task ?? '').split('\n', 1)[0].slice(0, 200)}` : null;
    const body = [`chat: ${chatId}`, ...(slug ? [`project: ${slug}`] : []), '', `# ${title || 'Chat'}`, '', ...events.map(line).filter(Boolean).flatMap(l => [l, ''])].join('\n');
    fs.writeFileSync(path.join(dir, file), body);
    return file;
  }

  /** The shared rules; a missing or empty file means Kaito's own. */
  const rules = () => capText(readText(path.join(root, 'rules.md')).trim() || RULES, CAPS.rules);

  return { root, rules, init, projectDir, ensureProject, context, read, search, remember, writeLog, notes };
}
