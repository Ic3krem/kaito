import test from 'node:test';
import assert from 'node:assert/strict';
import { EventEmitter } from 'node:events';
import path from 'node:path';
import { createCodexRuntime, CODEX } from './codex.mjs';

const cwd = path.resolve('proj');

// Scripted `codex app-server`: `script(msg, srv)` runs for every line the client writes.
function fakeSpawn(script) {
  const sent = [];
  const spawn = (exe, args, opts) => {
    const p = new EventEmitter();
    p.stdout = new EventEmitter();
    const out = m => setImmediate(() => p.stdout.emit('data', JSON.stringify(m) + '\n'));
    const srv = {
      reply: (id, result) => out({ id, result }),
      notify: (method, params) => out({ method, params }),
      request: (id, method, params) => out({ id, method, params }),
      answers: [],
    };
    p.stdin = { write: line => { const m = JSON.parse(line); sent.push(m); if (m.method || m.result !== undefined || m.error) script(m, srv); } };
    p.kill = () => { p.killed = true; };
    spawn.last = { exe, args, opts, p, srv };
    return p;
  };
  spawn.sent = sent;
  return spawn;
}

// a normal server: thread start/resume, turn start, then the turn's own steps
function server({ turn = () => {}, threadId = 't1' } = {}) {
  return (m, srv) => {
    if (m.method === CODEX.initialize) srv.reply(m.id, {});
    else if (m.method === CODEX.threadStart || m.method === CODEX.threadResume) srv.reply(m.id, { thread: { id: m.params.threadId ?? threadId } });
    else if (m.method === CODEX.turnStart) { srv.thread = m.params.threadId; srv.reply(m.id, { turn: { id: 'u1', status: 'inProgress' } }); turn(m, srv); }
    else if (m.id != null && m.method === undefined) srv.answers.push(m); // our answers to server requests
  };
}
const done = (srv, status = 'completed', error = null) => srv.notify(CODEX.turnCompleted, { threadId: srv.thread ?? 't1', turn: { id: 'u1', status, error, items: [] } });
const base = { cwd, prompt: 'go', history: [], instructions: 'Be a coder.', model: '', approve: [], tools: [], onEvent() {} };
const sentOf = (spawn, method) => spawn.sent.find(m => m.method === method);

test('streams_agent_message_deltas', async () => {
  const spawn = fakeSpawn(server({ turn: (m, srv) => {
    srv.notify(CODEX.delta, { threadId: 't1', turnId: 'u1', itemId: 'i1', delta: 'Hel' });
    srv.notify(CODEX.delta, { threadId: 't1', turnId: 'u1', itemId: 'i1', delta: 'lo' });
    srv.notify(CODEX.itemCompleted, { threadId: 't1', turnId: 'u1', item: { type: 'agentMessage', id: 'i1', text: 'Hello' } });
    srv.notify(CODEX.itemCompleted, { threadId: 't1', turnId: 'u1', item: { type: 'fileChange', id: 'i2', changes: [{ path: path.join(cwd, 'sum.js'), kind: 'add', diff: '' }] } });
    done(srv);
  } }));
  const events = [];
  const r = await createCodexRuntime({ spawn, exe: 'codex' }).run({ ...base, mode: 'approvals', onEvent: e => events.push(e) });
  assert.equal(r.text, 'Hello'); assert.equal(r.resumeId, 't1');
  assert.deepEqual(r.files, [path.join(cwd, 'sum.js')]);
  assert.deepEqual(events.filter(e => e.kind === 'delta').map(e => e.text), ['Hel', 'lo']);
  const start = sentOf(spawn, CODEX.threadStart).params;
  assert.equal(start.cwd, cwd); assert.equal(start.developerInstructions, 'Be a coder.');
  assert.equal(start.sandbox, 'workspace-write'); assert.equal(start.approvalPolicy, 'on-request');
  assert.deepEqual(start.config, { 'sandbox_workspace_write.network_access': true });
  assert.deepEqual(sentOf(spawn, CODEX.turnStart).params.input, [{ type: 'text', text: 'go' }]);
  assert.ok(spawn.last.p.killed);
});

test('approval_request_calls_ask_and_replies', async () => {
  const asked = [];
  let srvRef;
  const spawn = fakeSpawn(server({ turn: (m, srv) => {
    srvRef = srv;
    srv.request(90, CODEX.commandApproval, { threadId: 't1', turnId: 'u1', itemId: 'c1', command: 'npm install left-pad', startedAtMs: 1 });
    srv.request(91, CODEX.commandApproval, { threadId: 't1', turnId: 'u1', itemId: 'c2', command: 'npm test', startedAtMs: 1 });
    srv.request(92, CODEX.fileApproval, { threadId: 't1', turnId: 'u1', itemId: 'f1', startedAtMs: 1 });
    setTimeout(() => done(srv), 20);
  } }));
  await createCodexRuntime({ spawn, exe: 'codex' }).run({ ...base, mode: 'approvals', approve: ['install', 'edit'],
    ask: async r => { asked.push(r); return r.cls === 'edit'; } });
  assert.deepEqual(asked.map(a => [a.cls, a.detail]), [['install', 'npm install left-pad'], ['command', 'npm test'], ['edit', 'file changes']]);
  const ans = Object.fromEntries(srvRef.answers.map(a => [a.id, a.result.decision]));
  assert.deepEqual(ans, { 90: 'decline', 91: 'decline', 92: 'accept' });
  assert.equal(sentOf(spawn, CODEX.threadStart).params.approvalPolicy, 'untrusted'); // ticked kinds must reach Kaito
});

test('autonomous_sets_never_and_full_access', async () => {
  const spawn = fakeSpawn(server({ turn: (m, srv) => done(srv) }));
  await createCodexRuntime({ spawn, exe: 'codex' }).run({ ...base, mode: 'autonomous' });
  const p = sentOf(spawn, CODEX.threadStart).params;
  assert.equal(p.sandbox, 'danger-full-access'); assert.equal(p.approvalPolicy, 'never');
});

test('readonly_and_resume', async () => {
  const spawn = fakeSpawn(server({ turn: (m, srv) => done(srv) }));
  const r = await createCodexRuntime({ spawn, exe: 'codex' }).run({ ...base, mode: 'readonly', resumeId: 't7' });
  const p = sentOf(spawn, CODEX.threadResume).params;
  assert.equal(p.threadId, 't7'); assert.equal(p.sandbox, 'read-only'); assert.equal(p.approvalPolicy, 'never');
  assert.equal(r.resumeId, 't7');
});

test('dynamic_tool_call_invokes_brain_tool', async () => {
  let srvRef;
  const spawn = fakeSpawn(server({ turn: (m, srv) => {
    srvRef = srv;
    srv.request(50, CODEX.toolCall, { threadId: 't1', turnId: 'u1', callId: 'k1', tool: 'delegate_coder', arguments: { task: 'add sum' } });
    setTimeout(() => done(srv), 20);
  } }));
  const got = [];
  const tools = [{ name: 'delegate_coder', description: 'Coder', schema: { type: 'object', properties: { task: { type: 'string' } } }, call: async a => { got.push(a); return 'added'; } }];
  const events = [];
  await createCodexRuntime({ spawn, exe: 'codex' }).run({ ...base, mode: 'approvals', tools, resumeId: 'old', history: [{ role: 'user', content: 'earlier' }], onEvent: e => events.push(e) });
  assert.deepEqual(got, [{ task: 'add sum' }]);
  assert.deepEqual(srvRef.answers.find(a => a.id === 50).result, { success: true, contentItems: [{ type: 'inputText', text: 'added' }] });
  const start = sentOf(spawn, CODEX.threadStart).params; // brains never resume: tools are registered at thread start only
  assert.equal(start.dynamicTools[0].name, 'delegate_coder'); assert.equal(start.dynamicTools[0].type, 'function');
  assert.equal(start.sandbox, 'read-only');
  assert.equal(sentOf(spawn, CODEX.initialize).params.capabilities.experimentalApi, true);
  assert.match(sentOf(spawn, CODEX.turnStart).params.input[0].text, /earlier[\s\S]*go$/);
  assert.deepEqual(events.find(e => e.kind === 'tool'), { kind: 'tool', name: 'delegate_coder', args: { task: 'add sum' } });
});

test('failed_turn_and_cancel', async () => {
  const failing = fakeSpawn(server({ turn: (m, srv) => done(srv, 'failed', { message: '401 Unauthorized: please log in' }) }));
  await assert.rejects(createCodexRuntime({ spawn: failing, exe: 'codex' }).run({ ...base, mode: 'autonomous' }), e => e.code === 'needs_signin');

  const ac = new AbortController();
  const hanging = fakeSpawn((m, srv) => {
    server({ turn: () => setImmediate(() => ac.abort()) })(m, srv);
    if (m.method === CODEX.interrupt) { srv.reply(m.id, {}); done(srv, 'interrupted'); }
  });
  await assert.rejects(createCodexRuntime({ spawn: hanging, exe: 'codex' }).run({ ...base, mode: 'autonomous', signal: ac.signal }), e => e.code === 'cancelled');
  assert.deepEqual(sentOf(hanging, CODEX.interrupt).params, { threadId: 't1', turnId: 'u1' });
});

test('codex_exit_mid_turn_fails_instead_of_hanging', async () => {
  const spawn = fakeSpawn(server({ turn: () => setImmediate(() => spawn.last.p.emit('exit', 1)) }));
  await assert.rejects(createCodexRuntime({ spawn, exe: 'codex' }).run({ ...base, mode: 'autonomous' }), e => e.code === 'codex_error' && /exited/.test(e.message));
});

test('missing_codex_binary_returns_not_installed', async () => {
  await assert.rejects(createCodexRuntime({ exe: null }).run({ ...base, mode: 'autonomous' }), e => e.code === 'not_installed');
  const enoent = (exe, args) => {
    const p = new EventEmitter(); p.stdout = new EventEmitter(); p.stdin = { write() {} }; p.kill = () => {};
    setImmediate(() => p.emit('error', Object.assign(new Error('spawn codex ENOENT'), { code: 'ENOENT' })));
    return p;
  };
  await assert.rejects(createCodexRuntime({ spawn: enoent, exe: 'codex' }).run({ ...base, mode: 'autonomous' }), e => e.code === 'not_installed');
});

test('api key goes to env only for key auth', async () => {
  const spawn = fakeSpawn(server({ turn: (m, srv) => done(srv) }));
  await createCodexRuntime({ spawn, exe: 'codex', apiKey: 'sk-o' }).run({ ...base, mode: 'autonomous' });
  assert.equal(spawn.last.opts.env.CODEX_API_KEY, 'sk-o');
  const s2 = fakeSpawn(server({ turn: (m, srv) => done(srv) }));
  await createCodexRuntime({ spawn: s2, exe: 'codex' }).run({ ...base, mode: 'autonomous' });
  assert.equal(s2.last.opts.env, undefined);
});

test('outside_with_every_edit_and_command_asked_drops_the_sandbox', async () => {
  const sandboxFor = async approve => {
    const spawn = fakeSpawn(server({ turn: (m, srv) => done(srv) }));
    await createCodexRuntime({ spawn, exe: 'codex' }).run({ ...base, mode: 'approvals', approve, ask: async () => true });
    const p = sentOf(spawn, CODEX.threadStart).params;
    return [p.sandbox, p.approvalPolicy];
  };
  assert.deepEqual(await sandboxFor(['outside', 'edit', 'command']), ['danger-full-access', 'untrusted']);
  assert.deepEqual(await sandboxFor(['outside', 'command']), ['workspace-write', 'untrusted']); // an unasked edit could leave the folder
  assert.deepEqual(await sandboxFor(['outside']), ['workspace-write', 'untrusted']);
});

test('network_only_still_asks_before_commands', async () => {
  let srvRef; const asked = [];
  const spawn = fakeSpawn(server({ turn: (m, srv) => {
    srvRef = srv;
    srv.request(90, CODEX.commandApproval, { threadId: 't1', turnId: 'u1', itemId: 'c1', command: 'curl https://x.example', startedAtMs: 1 });
    setTimeout(() => done(srv), 20);
  } }));
  await createCodexRuntime({ spawn, exe: 'codex' }).run({ ...base, mode: 'approvals', approve: ['network'], ask: async r => { asked.push(r.detail); return false; } });
  assert.equal(sentOf(spawn, CODEX.threadStart).params.approvalPolicy, 'untrusted');
  assert.deepEqual(asked, ['curl https://x.example']);
  assert.equal(srvRef.answers[0].result.decision, 'decline');
});
