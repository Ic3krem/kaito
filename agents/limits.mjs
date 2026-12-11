// AI plan limits, read from the user's own tools on this PC (spec 2026-12-02 section 12a).
// Each reader returns one item: { id, name, plan, status: 'ok'|'off'|'error', note, source, at, bars: [{ label, pct, resets }] }
// (at and resets in Unix ms; resets null when unknown).
// A missing or failed source is 'off'/'error' with a note, never 0%. Tokens and CSRF values stay in memory for one request.
import { spawn, execFile } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import https from 'node:https';

const TIMEOUT = 30e3;
const item = (id, name, extra) => ({ id, name, plan: '', status: 'off', note: '', source: '', at: Date.now(), bars: [], ...extra });
const ms = v => { const t = typeof v === 'number' ? v : Date.parse(v); return Number.isFinite(t) ? t : null; };
const cap = s => s ? s[0].toUpperCase() + s.slice(1) : '';
const clampPct = n => Math.max(0, Math.min(100, Math.round(Number(n) || 0)));
export const windowLabel = mins => mins === 300 ? '5-hour' : mins === 10080 ? 'Weekly' : mins % 1440 === 0 ? `${mins / 1440}-day` : `${Math.round(mins / 60)}-hour`;

/** First executable on PATH (Windows: .exe/.cmd), or null. */
export function which(name, extraDirs = []) {
  const exts = process.platform === 'win32' ? ['.exe', '.cmd', ''] : [''];
  for (const dir of [...(process.env.PATH || '').split(path.delimiter), ...extraDirs]) {
    for (const e of exts) { const p = path.join(dir, name + e); try { if (fs.statSync(p).isFile()) return p; } catch {} }
  }
  return null;
}

// ---------- Claude: Claude Code sign-in, plan limits through the Agent SDK (as in Tiro) ----------
export function claudeItem(u) {
  if (!u || u.rate_limits_available === false) {
    return item('claude', 'Claude', { status: 'off', source: 'Claude Code', note: 'Signed in with an API key or limits not offered: no plan limits to read.' });
  }
  const r = u.rate_limits || {};
  const bar = (label, w) => w && typeof w.utilization === 'number' ? { label, pct: clampPct(w.utilization), resets: ms(w.resets_at) } : null;
  const bars = [bar('5-hour', r.five_hour), bar('Weekly', r.seven_day)].filter(Boolean);
  return item('claude', 'Claude', { plan: cap(u.subscription_type), status: bars.length ? 'ok' : 'error', source: 'Claude Code', bars,
    note: bars.length ? '' : 'Claude Code answered without limits.' });
}

export async function readClaude() {
  const exe = which('claude', [path.join(os.homedir(), '.local', 'bin')]);
  if (!exe) return item('claude', 'Claude', { note: 'Claude Code is not installed.' });
  let sdk;
  try { sdk = await import('@anthropic-ai/claude-agent-sdk'); }
  catch { return item('claude', 'Claude', { status: 'error', source: 'Claude Code', note: 'Agent SDK missing: run npm install in agents.' }); }
  const idle = { [Symbol.asyncIterator]: () => ({ next: () => new Promise(() => {}) }) };
  const q = sdk.query({ prompt: idle, options: { pathToClaudeCodeExecutable: exe, settingSources: [], strictMcpConfig: true } });
  try {
    // experimental SDK call (same endpoint as /usage): a failure means "unknown", never 0%
    const u = await Promise.race([q.usage_EXPERIMENTAL_MAY_CHANGE_DO_NOT_RELY_ON_THIS_API_YET({ skipBehaviors: true }),
      new Promise((_, no) => setTimeout(() => no(new Error('timed out')), TIMEOUT))]);
    return claudeItem(u);
  } catch (e) {
    const signedOut = /log ?in|auth|credential/i.test(e.message);
    return item('claude', 'Claude', { status: signedOut ? 'off' : 'error', source: 'Claude Code',
      note: signedOut ? 'Not signed in. Run "claude" and sign in.' : `Could not read limits (${e.message}).` });
  } finally { try { q.close(); } catch {} }
}

// ---------- Codex (ChatGPT): codex app-server JSON-RPC over stdio ----------
export function codexItem(account, limits) {
  const rl = limits?.rateLimits;
  const bar = w => w && typeof w.usedPercent === 'number'
    ? { label: windowLabel(w.windowDurationMins), pct: clampPct(w.usedPercent), resets: w.resetsAt ? w.resetsAt * 1000 : null } : null;
  const bars = [bar(rl?.primary), bar(rl?.secondary)].filter(Boolean);
  const plan = cap(rl?.planType || account?.account?.planType);
  if (account?.account?.type && account.account.type !== 'chatgpt') {
    return item('codex', 'Codex', { status: 'off', source: 'Codex', note: 'Signed in with an API key: no ChatGPT plan limits.' });
  }
  return item('codex', 'Codex', { plan, status: bars.length ? 'ok' : 'error', source: 'Codex app-server', bars,
    note: bars.length ? '' : 'Codex answered without limits.' });
}

export async function readCodex() {
  const exe = which('codex');
  if (!exe) return item('codex', 'Codex', { note: 'Codex is not installed.' });
  const p = spawn(exe, ['-s', 'read-only', '-a', 'never', 'app-server'], { stdio: ['pipe', 'pipe', 'ignore'], windowsHide: true });
  const waiting = new Map();
  let buf = '';
  p.stdout.on('data', d => {
    buf += d;
    for (let i; (i = buf.indexOf('\n')) >= 0;) {
      const line = buf.slice(0, i); buf = buf.slice(i + 1);
      try { const m = JSON.parse(line); if (m.id != null && waiting.has(m.id)) waiting.get(m.id)(m); } catch {}
    }
  });
  const exited = new Promise((_, no) => { p.on('error', no); p.on('exit', () => no(new Error('codex exited'))); });
  const timer = new Promise((_, no) => setTimeout(() => no(new Error('timed out')), TIMEOUT));
  let n = 0;
  const call = (method, params = {}) => Promise.race([exited, timer, new Promise((ok, no) => {
    const id = ++n;
    waiting.set(id, m => m.error ? no(new Error(m.error.message || 'error')) : ok(m.result));
    p.stdin.write(JSON.stringify({ jsonrpc: '2.0', id, method, params }) + '\n');
  })]);
  try {
    await call('initialize', { clientInfo: { name: 'kaito', version: '0.1.0' } });
    p.stdin.write(JSON.stringify({ jsonrpc: '2.0', method: 'initialized' }) + '\n');
    const account = await call('account/read');
    if (!account?.account) return item('codex', 'Codex', { source: 'Codex', note: 'Not signed in. Open Codex and sign in.' });
    return codexItem(account, await call('account/rateLimits/read'));
  } catch (e) {
    return item('codex', 'Codex', { status: 'error', source: 'Codex app-server', note: `Could not read limits (${e.message}).` });
  } finally { p.kill(); }
}

// ---------- Antigravity (Gemini): the agy CLI's own /usage slash command (no model turn, no tokens) ----------
/** Bars from `agy -p /usage --output-format json`; null if the reply is not a usage command (or spent tokens). */
export function agyUsageBars(reply) {
  if (!reply || reply.command?.name !== 'usage' || reply.num_turns > 0 || reply.usage?.total_tokens > 0) return null;
  const groups = reply.command.data?.groups || [];
  const bars = groups.flatMap(g => (g.buckets || []).filter(b => typeof b.remaining_fraction === 'number').map(b => ({
    label: groups.length > 1 ? `${g.name.replace(/ Models$/, '')} ${b.window || ''}`.trim() : cap(b.window || g.name),
    pct: clampPct((1 - b.remaining_fraction) * 100), resets: ms(b.reset_time),
  })));
  return bars.sort((a, b) => b.pct - a.pct).slice(0, 2);
}

function readAgyCli(exe) {
  // args as an array, no shell: a shell (Git Bash) would rewrite "/usage" into a path and agy would run a real prompt
  return new Promise(ok => execFile(exe, ['-p', '/usage', '--output-format', 'json', '--print-timeout', '20s'],
    { windowsHide: true, timeout: TIMEOUT, maxBuffer: 1 << 20 }, (e, out) => { try { ok(agyUsageBars(JSON.parse(out))); } catch { ok(null); } }));
}

// ---------- Antigravity desktop app: its running language server, local RPC (unofficial; fallback without the CLI) ----------
/** Every { label, remainingFraction, resetTime } in a reply, wherever it sits. All at 100% remaining = unknown. */
export function antigravityBars(reply) {
  const out = [];
  const walk = (o, label) => {
    if (!o || typeof o !== 'object') return;
    const name = o.label || o.displayName || o.modelName || label;
    const q = o.quotaInfo || (typeof o.remainingFraction === 'number' ? o : null);
    if (q && typeof q.remainingFraction === 'number' && name) {
      out.push({ label: String(name), pct: clampPct((1 - q.remainingFraction) * 100), resets: ms(q.resetTime) });
      return;
    }
    for (const v of Object.values(o)) walk(v, name);
  };
  walk(reply, null);
  if (!out.length || out.every(b => b.pct === 0)) return [];
  return out.sort((a, b) => b.pct - a.pct).slice(0, 2); // the two closest to their limit
}

export function parseLanguageServer(cmd) {
  const tok = /--csrf_token[ =]("?)([^\s"]+)\1/.exec(cmd || '');
  return { antigravity: /antigravity/i.test(cmd || ''), csrf: tok ? tok[2] : null };
}

const ps = script => new Promise(ok => execFile('powershell', ['-NoProfile', '-NonInteractive', '-Command', script],
  { windowsHide: true, timeout: 15e3, maxBuffer: 1 << 20 }, (e, out) => ok(e ? '' : out)));

function post(port, method, csrf) {
  return new Promise((ok, no) => {
    const body = '{}';
    const rq = https.request({ host: '127.0.0.1', port, method: 'POST', path: `/exa.language_server_pb.LanguageServerService/${method}`,
      rejectUnauthorized: false, // self-signed certificate on loopback only
      timeout: 5e3, headers: { 'Content-Type': 'application/json', 'Connect-Protocol-Version': '1', 'X-Codeium-Csrf-Token': csrf, 'Content-Length': body.length } },
    res => { let d = ''; res.on('data', c => d += c); res.on('end', () => res.statusCode === 200 ? (() => { try { ok(JSON.parse(d)); } catch (e) { no(e); } })() : no(new Error(`HTTP ${res.statusCode}`))); });
    rq.on('timeout', () => rq.destroy(new Error('timeout')));
    rq.on('error', no);
    rq.end(body);
  });
}

export async function readAntigravity() {
  const name = 'Antigravity';
  const agy = which('agy', [path.join(process.env.LOCALAPPDATA || '', 'agy', 'bin')]);
  if (agy) {
    const bars = await readAgyCli(agy);
    if (bars?.length) return item('antigravity', name, { plan: 'Gemini', status: 'ok', source: 'agy CLI', bars });
    if (bars) return item('antigravity', name, { plan: 'Gemini', status: 'error', source: 'agy CLI', note: 'agy answered without limits.' });
  }
  if (process.platform !== 'win32') return item('antigravity', name, { note: 'Windows only for now.' });
  const raw = await ps("Get-CimInstance Win32_Process -Filter \"Name like 'language_server%'\" | Select-Object ProcessId,CommandLine | ConvertTo-Json -Compress");
  let procs = [];
  try { procs = [].concat(JSON.parse(raw || '[]')); } catch {}
  const lsp = procs.map(p => ({ pid: p.ProcessId, ...parseLanguageServer(p.CommandLine) })).find(p => p.antigravity && p.csrf);
  if (!lsp) return item('antigravity', name, { plan: 'Gemini', status: agy ? 'error' : 'off', source: agy ? 'agy CLI' : '',
    note: agy ? 'agy could not report usage. Run "agy" once to sign in.' : 'Not installed. Install the agy CLI or open Antigravity.' });
  const ports = (await ps(`Get-NetTCPConnection -OwningProcess ${Number(lsp.pid)} -State Listen | Select-Object -ExpandProperty LocalPort`))
    .split(/\s+/).map(Number).filter(Boolean);
  for (const port of ports) {
    for (const method of ['RetrieveUserQuotaSummary', 'GetUserStatus']) {
      try {
        const bars = antigravityBars(await post(port, method, lsp.csrf));
        if (bars.length) return item('antigravity', name, { plan: 'Gemini', status: 'ok', source: 'Antigravity app', bars });
      } catch {}
    }
  }
  return item('antigravity', name, { plan: 'Gemini', status: 'error', source: 'Antigravity app', note: 'Running, but its limits could not be read.' });
}

// ---------- OpenCode: uses the user's own API keys, so there is no plan to read ----------
export async function readOpenCode() {
  return which('opencode')
    ? item('opencode', 'OpenCode', { note: 'Installed. It uses your own API keys, so there are no plan limits to show.' })
    : item('opencode', 'OpenCode', { note: 'Not installed.' });
}

export const READERS = { claude: readClaude, codex: readCodex, antigravity: readAntigravity, opencode: readOpenCode };
