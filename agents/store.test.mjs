import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { openStore, CAP } from './store.mjs';
import { handle, RpcError } from './rpc.mjs';

const tmp = () => fs.mkdtempSync(path.join(os.tmpdir(), 'kaito-ai-'));
const code = async p => { try { await p; } catch (e) { assert.ok(e instanceof RpcError, e); return e.code; } assert.fail('no error'); };

test('seeds_three_default_agents_once', () => {
  const dir = tmp();
  const s = openStore(dir);
  assert.deepEqual(s.agents.list().map(a => [a.name, a.runtime, a.mode ?? null]),
    [['Planner', 'claude', 'readonly'], ['Coder', 'codex', null], ['Reviewer', 'claude', 'readonly']]);
  for (const a of s.agents.list()) s.agents.remove(a.id);
  assert.equal(openStore(dir).agents.list().length, 0); // deleting all must not bring them back
});

test('project_requires_existing_folder', async () => {
  const s = openStore(tmp());
  assert.equal(await code(handle('projects.save', { name: 'x', folder: path.join(tmp(), 'nope'), mode: 'approvals' }, { store: s })), 'folder_missing');
  assert.equal(await code(handle('projects.save', { name: 'x', folder: tmp(), mode: 'yolo' }, { store: s })), 'bad_request');
  const { project } = await handle('projects.save', { name: 'x', folder: tmp(), mode: 'approvals', approve: ['command', 'git'] }, { store: s });
  assert.deepEqual(project.approve, ['command', 'git']);
  assert.deepEqual(project.brain, { runtime: 'claude', model: '' });
  assert.equal((await handle('projects.list', {}, { store: s })).projects.length, 1);
});

test('chat_open_on_missing_folder_is_readonly', async () => {
  const s = openStore(tmp());
  const folder = tmp();
  const { project } = await handle('projects.save', { name: 'p', folder, mode: 'autonomous' }, { store: s });
  const { chatId } = await handle('chat.create', { projectId: project.id }, { store: s });
  assert.equal((await handle('chat.open', { chatId }, { store: s })).readonly, false);
  fs.rmSync(folder, { recursive: true });
  const open = await handle('chat.open', { chatId }, { store: s });
  assert.equal(open.readonly, true); assert.equal(open.reason, 'folder_missing');
  assert.equal((await handle('chat.list', { projectId: project.id }, { store: s })).chats[0].id, chatId);
});

test('jsonl_survives_truncated_last_line', () => {
  const dir = tmp();
  const s = openStore(dir);
  const p = s.projects.save({ name: 'p', folder: tmp(), mode: 'approvals' });
  const id = s.chats.create(p.id);
  s.chats.append(id, { kind: 'user', text: 'hi' });
  fs.appendFileSync(path.join(dir, 'chats', `${id}.jsonl`), '{"kind":"delta","te');
  assert.deepEqual(s.chats.read(id).map(e => e.kind), ['user']);
  s.chats.append(id, { kind: 'user', text: 'again' }); // the next append starts on its own line
  assert.deepEqual(s.chats.read(id).map(e => e.text), ['hi', 'again']);
});

test('long_event_is_cut_to_64kb', () => {
  const dir = tmp();
  const s = openStore(dir);
  const id = s.chats.create(s.projects.save({ name: 'p', folder: tmp(), mode: 'approvals' }).id);
  s.chats.append(id, { kind: 'step', text: 'a'.repeat(200e3) + 'END' });
  const [ev] = s.chats.read(id);
  assert.ok(ev.text.startsWith('…(cut)')); assert.ok(ev.text.endsWith('END'));
  assert.ok(Buffer.byteLength(JSON.stringify(ev)) <= CAP + 200);
});

test('slug_is_unique', () => {
  const s = openStore(tmp());
  const a = s.agents.save({ name: 'My Coder!', runtime: 'codex' });
  const b = s.agents.save({ name: 'my coder?', runtime: 'claude' });
  assert.equal(a.slug, 'my_coder_'); assert.equal(b.slug, 'my_coder__2');
  assert.equal(s.agents.save({ ...a, goodAt: 'tests' }).slug, a.slug); // editing keeps it
});

test('approval rpc', async () => {
  const { createApprovals } = await import('./approvals.mjs');
  const approvals = createApprovals(() => {});
  const p = approvals.ask({ chatId: 'c', agent: 'A', cls: 'git', detail: 'git push' });
  const ctx = { store: openStore(tmp()), approvals };
  const [req] = (await handle('approval.list', {}, ctx)).approvals;
  assert.equal(await code(handle('approval.answer', { id: req.id, allow: 'yes' }, ctx)), 'bad_request');
  await handle('approval.answer', { id: req.id, allow: true }, ctx);
  assert.equal(await p, true);
  assert.equal(await code(handle('approval.answer', { id: req.id, allow: true }, ctx)), 'not_found');
});

test('agent validation and unknown types', async () => {
  const s = openStore(tmp());
  assert.equal(await code(handle('agents.save', { name: '', runtime: 'claude' }, { store: s })), 'bad_request');
  assert.equal(await code(handle('agents.save', { name: 'x', runtime: 'gpt' }, { store: s })), 'bad_request');
  assert.equal(await code(handle('agents.remove', { id: 'nope' }, { store: s })), 'not_found');
  assert.equal(await code(handle('chat.create', { projectId: 'nope' }, { store: s })), 'not_found');
  assert.equal(await code(handle('chat.nope', {}, { store: s })), 'unknown_type');
});

import { openBrain } from './brain.mjs';
const withBrain = () => { const b = openBrain(path.join(tmp(), 'brain')); b.init(); return [openStore(tmp(), b), b]; };

test('project_without_folder_lives_in_brain', () => {
  const [s, b] = withBrain();
  const p = s.projects.save({ name: 'My App', mode: 'approvals' });
  assert.equal(p.slug, 'my-app');
  assert.equal(p.folder, path.join(b.root, 'projects', 'my-app', 'work'));
  assert.ok(fs.statSync(p.folder).isDirectory());
  for (const f of ['spec.md', 'notes.md']) assert.ok(fs.existsSync(path.join(b.root, 'projects', 'my-app', f)), f);
  assert.match(fs.readFileSync(path.join(b.root, 'projects', 'my-app', 'spec.md'), 'utf8'), /My App/);
});

test('slugs_unique_and_fixed', () => {
  const [s] = withBrain();
  const a = s.projects.save({ name: 'App', mode: 'approvals' });
  const a2 = s.projects.save({ name: 'App', mode: 'approvals' });
  assert.deepEqual([a.slug, a2.slug], ['app', 'app-2']);
  const renamed = s.projects.save({ ...a, name: 'Renamed' });
  assert.equal(renamed.slug, 'app');
  assert.equal(renamed.folder, a.folder);
  assert.equal(s.projects.save({ name: 'CON', mode: 'approvals' }).slug, 'con-project');
  assert.equal(s.projects.save({ name: 'a/b', mode: 'approvals' }).slug, 'a-b');
  assert.equal(s.projects.save({ name: '???', mode: 'approvals' }).slug, 'project');
});

test('readonly_project_mode_ok', () => {
  const [s] = withBrain();
  assert.equal(s.projects.save({ name: 'x', mode: 'readonly' }).mode, 'readonly');
  assert.throws(() => s.projects.save({ name: 'y', mode: 'yolo' }), e => e.code === 'bad_request');
});

test('existing_projects_get_slug_on_open', () => {
  const b = openBrain(path.join(tmp(), 'brain')); b.init();
  const dir = tmp(), folder = tmp();
  fs.writeFileSync(path.join(dir, 'projects.json'), JSON.stringify([{ id: 'p1', name: 'Old One', folder, mode: 'approvals', approve: [], brain: { runtime: 'claude', model: '' } }]));
  const s = openStore(dir, b);
  const [p] = s.projects.list();
  assert.equal(p.slug, 'old-one');
  assert.equal(p.folder, folder);
  assert.ok(fs.existsSync(path.join(b.root, 'projects', 'old-one', 'notes.md')));
});

test('removed_project_slug_not_reused', () => {
  const [s] = withBrain();
  const a = s.projects.save({ name: 'App', mode: 'approvals' });
  s.projects.remove(a.id);
  assert.equal(s.projects.save({ name: 'App', mode: 'approvals' }).slug, 'app-2');
});

// ---- the notch's chat
const { createOrchestrator } = await import('./orchestrator.mjs');
const { createApprovals } = await import('./approvals.mjs');
function notch({ projects = 0 } = {}) {
  const mind = openBrain(tmp()); mind.init();
  const store = openStore(tmp(), mind);
  for (let i = 0; i < projects; i++) store.projects.save({ name: `p${i}`, folder: tmp(), mode: 'readonly' });
  const events = [];
  const emit = (n, d) => events.push([n, d]);
  const approvals = createApprovals(emit);
  let release; const gate = new Promise(r => { release = r; });
  const orchestrator = createOrchestrator({ store, approvals, emit, runtimeFor: () => ({ async run() { await gate; return { text: 'hello back' }; } }) });
  const idle = async () => { release(); while (orchestrator.running().length) await new Promise(r => setTimeout(r, 5)); };
  return { store, events, ctx: { store, approvals, orchestrator }, idle };
}

test('ask_without_a_project_makes_one_that_asks_first', async () => {
  const s = notch();
  assert.deepEqual(await handle('chat.latest', {}, s.ctx), { chatId: null, project: '', events: [], runId: null });
  assert.equal(await code(handle('chat.ask', { text: '  ' }, s.ctx)), 'bad_request');
  assert.equal(s.store.projects.list().length, 0, 'an empty message creates nothing');
  const r = await handle('chat.ask', { text: 'hi' }, s.ctx);
  const [p] = s.store.projects.list();
  assert.deepEqual([r.project, p.mode, p.approve.length], ['General', 'approvals', 6]);
  assert.deepEqual(s.events[0], ['chat.user', { chatId: r.chatId, runId: r.runId, text: 'hi' }]);
  assert.equal((await handle('chat.latest', {}, s.ctx)).runId, r.runId, 'a run going on is reported');
  await s.idle();
  const l = await handle('chat.latest', {}, s.ctx);
  assert.deepEqual([l.chatId, l.runId, l.events.map(e => [e.kind, e.text])], [r.chatId, null, [['user', 'hi'], ['assistant', 'hello back']]]);
});

test('ask_follows_the_last_used_chat_and_fresh_starts_another', async () => {
  const s = notch({ projects: 2 });
  const [p0, p1] = s.store.projects.list();
  const a = s.store.chats.create(p0.id), b = s.store.chats.create(p1.id);
  const at = (id, sec) => fs.utimesSync(path.join(s.store.dir, 'chats', `${id}.jsonl`), sec, sec);
  at(a, 2000); at(b, 1000);
  assert.equal(s.store.chats.latest().id, a, 'last used, not last created');
  const r1 = await handle('chat.ask', { text: 'one' }, s.ctx);
  assert.equal(r1.chatId, a);
  const r2 = await handle('chat.ask', { text: 'two', chatId: b, fresh: true }, s.ctx);
  assert.ok(![a, b].includes(r2.chatId));
  assert.equal(s.store.chats.meta(r2.chatId).projectId, p1.id, 'same project as the chat it came from');
  await s.idle();
  fs.rmSync(p0.folder, { recursive: true }); fs.rmSync(p1.folder, { recursive: true });
  assert.equal(s.store.chats.latest(), null, 'chats of missing folders are skipped');
});

test('chat_open_sends_a_long_chat_in_parts_that_fit_a_core_message', async () => {
  const s = openStore(tmp());
  const p = s.projects.save({ name: 'p', folder: tmp(), mode: 'readonly' });
  const chatId = s.chats.create(p.id);
  s.chats.append(chatId, { kind: 'brain', brain: { runtime: 'codex', model: '' } });
  for (let i = 0; i < 40; i++) s.chats.append(chatId, { kind: 'step', stepId: `${i}`, text: '\u00e9"'.repeat(25e3) });
  const got = [];
  for (let before, n = 0; n < 50; n++) {
    const r = await handle('chat.open', { chatId, before }, { store: s });
    assert.ok(Buffer.byteLength(JSON.stringify(r)) < 1000 * 1024);
    assert.equal(r.brain.runtime, 'codex'); // even when its event is not in this part
    got.unshift(...r.events); before = r.from;
    if (!r.from) break;
  }
  assert.deepEqual(got.map(e => e.stepId), [undefined, ...Array.from({ length: 40 }, (_, i) => `${i}`)]);
});
