// kaito-agents: runs only while AI is on. kaito-core starts it and stops it by closing stdin (also closed if kaito-core dies).
// It reads AI plan limits for the notch and answers the chat/agents/projects requests core relays to it.
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import readline from 'node:readline';
import { READERS, which } from './limits.mjs';
import { openStore } from './store.mjs';
import { openBrain } from './brain.mjs';
import { handle } from './rpc.mjs';
import { createApprovals } from './approvals.mjs';
import { createOrchestrator } from './orchestrator.mjs';
import { makeRuntimeFor } from './runtimes/index.mjs';
import { openApi } from './api.mjs';
import { createSessions } from './sessions.mjs';
import { suggest, readyTools } from './team.mjs';
import { openSkills } from './skills.mjs';
import { openBoard } from './board.mjs';
import { findAgy } from './runtimes/agy.mjs';

const KAITO = path.join(process.env.APPDATA || '', 'Kaito');
const brain = openBrain(path.join(KAITO, 'brain')); // made here: this process only runs while AI is on
brain.init();
const store = openStore(path.join(KAITO, 'ai'), brain);
store.projects.list(); // gives existing projects their brain folder
// API keys: core writes {"type":"keys","keys":{provider:value}} lines to stdin (never over the WebSocket)
export const keys = {};

readline.createInterface({ input: process.stdin }).on('line', line => {
  let m; try { m = JSON.parse(line); } catch { return; }
  if (m?.type === 'keys' && m.keys && typeof m.keys === 'object') {
    for (const k of Object.keys(keys)) delete keys[k];
    Object.assign(keys, m.keys);
  }
});
// stdin closes when AI is turned off or core dies: deny what is pending so no runtime keeps waiting, then exit
const quit = () => { api.stop(); for (const r of orchestrator.running()) orchestrator.cancel(r.chatId); approvals.denyAll(); setTimeout(() => process.exit(0), 200); };
process.stdin.on('end', quit);
process.stdin.on('close', quit);

const EVERY = 10 * 60e3;   // background refresh
const FRESH = 60e3;        // a "refresh all" (menu opened) within this of the last read is skipped
const items = new Map();   // id -> latest item, kept across reads so one Reconnect only replaces its own row
let ws = null, token = null, n = 0, lastAll = 0;
const busy = new Set();

function send(type, data) {
  if (ws?.readyState === WebSocket.OPEN) ws.send(JSON.stringify({ v: 1, id: `a${++n}`, type, token, data }));
}
let api = null; // the HTTP API for workflows; its listeners see every event
export const emit = (name, data) => { send('relay.event', { name, data }); api?.publish(name, data); };
const approvals = createApprovals(emit);
const suggested = () => suggest(readyTools({ claude: () => which('claude', [path.join(os.homedir(), '.local', 'bin')]), codex: () => which('codex'), agy: findAgy }, items));
const simple = () => store.team.mode() === 'simple';
const team = {
  suggested,
  list: () => simple() ? suggested() : store.agents.list(),
  main: () => simple() ? suggested()[0] : null,
  reply: () => ({ agents: team.list(), team: { mode: store.team.mode() } }),
};
const skills = openSkills(path.join(KAITO, 'ai', 'skills.json'));
const board = openBoard(path.join(KAITO, 'ai', 'board.json'), cards => send('relay.event', { name: 'board.changed', data: { board: cards } }));
const orchestrator = createOrchestrator({ store, runtimeFor: makeRuntimeFor(keys), approvals, emit, brain, team, skills, board });
api = openApi({ dir: KAITO, store, orchestrator });
api.sync().catch(e => console.error(e));

async function answer(m) {
  try { send('relay.reply', { to: m.id, ok: true, body: await handle(m.type, m.data ?? {}, { store, keys, emit, approvals, orchestrator, api, sessions, team, skills, board }) }); }
  catch (e) { send('relay.reply', { to: m.id, ok: false, error: e.code ?? 'error' }); if (!e.code) console.error(e); }
}

// sent straight to the notch, not with emit(): session names are not for the workflow API
const sessions = createSessions();
let shown = '';
function publishSessions() {
  let list; try { list = sessions.read(); } catch (e) { return console.error(e); }
  const text = JSON.stringify(list);
  if (text === shown || ws?.readyState !== WebSocket.OPEN) return;
  shown = text;
  send('relay.event', { name: 'sessions.changed', data: { aiSessions: list } });
}

let shownTeam = '';
const publish = () => {
  send('ai.limits.publish', { items: Object.keys(READERS).map(id => items.get(id)).filter(Boolean) });
  const now = JSON.stringify(team.reply()); // a sign-in that came or went changes the suggested team
  if (now !== shownTeam) { shownTeam = now; send('relay.event', { name: 'team.changed', data: team.reply() }); }
};

async function read(ids) {
  await Promise.all(ids.filter(id => !busy.has(id)).map(async id => {
    busy.add(id);
    try { items.set(id, await READERS[id]()); }
    catch (e) { items.set(id, { id, name: id, plan: '', status: 'error', note: `Could not read limits (${e.message}).`, source: '', at: Date.now(), bars: [] }); }
    finally { busy.delete(id); }
    publish(); // each source appears as soon as it answers
  }));
}
function readAll(force) {
  if (!force && Date.now() - lastAll < FRESH) return publish();
  lastAll = Date.now();
  return read(Object.keys(READERS));
}

function connect() {
  let info;
  try { info = JSON.parse(fs.readFileSync(path.join(KAITO, 'core.json'), 'utf8')); }
  catch { return setTimeout(connect, 3e3); }
  token = info.token;
  ws = new WebSocket(`ws://127.0.0.1:${info.port}/`);
  ws.onopen = () => { send('hello', { role: 'agents' }); shown = ''; publishSessions(); readAll(true); };
  ws.onmessage = e => {
    let m; try { m = JSON.parse(String(e.data)); } catch { return; }
    if (m.type !== 'event' && m.type !== 'reply') return void answer(m); // a relayed request
    if (m.type !== 'event' || m.name !== 'ai.limits.refreshRequested') return;
    const id = m.data?.id;
    if (id && READERS[id]) read([id]); else if (!id) readAll(false);
  };
  ws.onclose = () => { ws = null; setTimeout(connect, 3e3); };
  ws.onerror = () => {};
}

connect();
setInterval(() => readAll(true), EVERY);
setInterval(publishSessions, 4e3);
