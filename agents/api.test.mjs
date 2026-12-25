import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { openStore } from './store.mjs';
import { createApprovals } from './approvals.mjs';
import { createOrchestrator } from './orchestrator.mjs';
import { openApi } from './api.mjs';
import { handle } from './rpc.mjs';

const tmp = () => fs.mkdtempSync(path.join(os.tmpdir(), 'kaito-api-'));

async function setup(mode = 'approvals') {
  const dir = tmp();
  const store = openStore(path.join(dir, 'ai'));
  const runs = [];
  let api;
  const emit = (name, data) => api?.publish(name, data);
  const approvals = createApprovals(emit);
  const orchestrator = createOrchestrator({ store, approvals, emit, files: async () => [],
    runtimeFor: () => ({ async run(o) { runs.push(o); o.onEvent({ kind: 'delta', text: 'he' }); return { text: `echo ${o.prompt}` }; } }) });
  api = openApi({ dir, store, orchestrator });
  const project = store.projects.save({ name: 'p', folder: tmp(), mode });
  const other = store.projects.save({ name: 'q', folder: tmp(), mode });
  const ctx = { store, approvals, orchestrator, api };
  const call = (path_, { key, ...init } = {}) => fetch(`http://127.0.0.1:${api.status().port}${path_}`,
    { ...init, headers: { ...(key ? { authorization: `Bearer ${key}` } : {}), ...init.headers } });
  const ask = (key, body) => call('/v1/ask', { key, method: 'POST', body: JSON.stringify(body) });
  return { dir, store, api, runs, project, other, ctx, call, ask };
}

test('no_port_until_a_key_exists_and_freed_after_the_last', async t => {
  const s = await setup();
  t.after(() => s.api.stop());
  assert.deepEqual(await s.api.sync(), { active: false, port: 0 });
  const made = await handle('projects.keys.create', { projectId: s.project.id, name: 'n8n' }, s.ctx);
  assert.match(made.created.key, /^kaito_[\w-]{32}$/);
  assert.equal(made.api.active, true);
  const port = made.api.port;
  assert.deepEqual(JSON.parse(fs.readFileSync(path.join(s.dir, 'api.json'), 'utf8')), { port, active: true });
  assert.ok(!fs.readFileSync(path.join(s.dir, 'ai', 'apikeys.json'), 'utf8').includes(made.created.key)); // only the hash is kept
  const listed = await handle('projects.keys.list', {}, s.ctx);
  assert.deepEqual(listed.apiKeys.map(k => [k.name, k.projectId, k.hash, k.key]), [['n8n', s.project.id, undefined, undefined]]);
  assert.equal((await s.call('/v1/health')).status, 200);
  assert.deepEqual(await handle('projects.keys.revoke', { id: made.created.id }, s.ctx), { api: { active: false, port: 0 } });
  await assert.rejects(fetch(`http://127.0.0.1:${port}/v1/health`));
  // active again: the same port when it is still free
  assert.equal((await handle('projects.keys.create', { projectId: s.project.id, name: 'again' }, s.ctx)).api.port, port);
});

test('ask_needs_a_key_and_stays_in_its_project', async t => {
  const s = await setup();
  t.after(() => s.api.stop());
  const { key } = s.api.keys.create({ projectId: s.project.id, name: 'k' });
  await s.api.sync();
  assert.equal((await s.ask(null, { text: 'hi' })).status, 401);
  assert.equal((await s.ask('kaito_wrong', { text: 'hi' })).status, 401);
  assert.equal((await s.call('/v1/ask', { key, method: 'POST', body: '{}', headers: { origin: 'https://evil.example' } })).status, 403);
  assert.equal((await s.ask(key, { text: '' })).status, 400);
  assert.equal((await s.call('/v1/ask', { key, method: 'POST', body: 'not json' })).status, 400);
  assert.equal((await s.call('/v1/ask', { key, method: 'POST', body: JSON.stringify({ text: 'x'.repeat(1024 * 1024) }) })).status, 413);
  const foreign = s.store.chats.create(s.other.id);
  assert.equal((await s.ask(key, { text: 'hi', chatId: foreign })).status, 404);
  assert.equal((await s.call(`/v1/chats/${foreign}/events`, { key })).status, 404);
  assert.equal((await s.call('/v1/projects', { key })).status, 404);

  const r = await s.ask(key, { text: 'hi' });
  assert.equal(r.status, 200);
  const a = await r.json();
  assert.deepEqual([a.ok, a.text], [true, 'echo hi']);
  assert.equal(s.store.chats.meta(a.chatId).projectId, s.project.id);
  const b = await (await s.ask(key, { text: 'again', chatId: a.chatId })).json(); // same chat: history goes along
  assert.equal(b.chatId, a.chatId);
  assert.deepEqual(s.runs[1].history.map(h => h.content), ['hi', 'echo hi']);
});

test('api_runs_are_auto_but_look_only_stays', async t => {
  for (const [mode, ran] of [['approvals', 'autonomous'], ['readonly', 'readonly'], ['autonomous', 'autonomous']]) {
    const s = await setup(mode);
    t.after(() => s.api.stop());
    const { key } = s.api.keys.create({ projectId: s.project.id, name: 'k' });
    await s.api.sync();
    assert.equal((await s.ask(key, { text: 'go' })).status, 200);
    assert.equal(s.runs[0].mode, ran);
    assert.equal(s.store.projects.get(s.project.id).mode, mode); // the project itself is not changed
  }
});

test('no_wait_then_listen_replays_and_streams', async t => {
  const s = await setup();
  t.after(() => s.api.stop());
  const { key } = s.api.keys.create({ projectId: s.project.id, name: 'k' });
  await s.api.sync();
  const r = await s.ask(key, { text: 'one', wait: false });
  assert.equal(r.status, 202);
  const { chatId, runId } = await r.json();
  assert.ok(runId);
  const ac = new AbortController();
  const stream = await s.call(`/v1/chats/${chatId}/events`, { key, signal: ac.signal });
  assert.equal(stream.headers.get('content-type'), 'text/event-stream');
  const reader = stream.body.getReader();
  let text = '';
  const until = async what => { while (!what()) text += new TextDecoder().decode((await reader.read()).value); };
  const kinds = () => [...text.matchAll(/^event: (\S+)$/gm)].map(m => m[1]);
  await until(() => kinds().includes('done')); // the finished run, from the log
  assert.deepEqual(kinds(), ['user', 'assistant', 'done']);
  await s.ask(key, { text: 'two', chatId });
  await until(() => kinds().filter(k => k === 'done').length === 2); // the next run, live (with deltas)
  assert.deepEqual(kinds().slice(3), ['user', 'delta', 'assistant', 'done']);
  assert.ok(text.includes('"text":"echo two"'));
  ac.abort();
});

test('removing_a_project_drops_its_keys', async t => {
  const s = await setup();
  t.after(() => s.api.stop());
  await handle('projects.keys.create', { projectId: s.project.id, name: 'k' }, s.ctx);
  await handle('projects.remove', { id: s.project.id }, s.ctx);
  assert.deepEqual(await handle('projects.keys.list', {}, s.ctx), { apiKeys: [], api: { active: false, port: 0 } });
});
