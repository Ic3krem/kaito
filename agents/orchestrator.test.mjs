import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { openStore, RpcError } from './store.mjs';
import { createApprovals } from './approvals.mjs';
import { createOrchestrator, stricter } from './orchestrator.mjs';

const tmp = () => fs.mkdtempSync(path.join(os.tmpdir(), 'kaito-orch-'));
const tick = () => new Promise(r => setTimeout(r, 5));

// fake runtimes: `brain` scripts what the brain does; agents echo their task
function setup({ brain, agent, projectMode = 'approvals', unavailable = [], mind = null } = {}) {
  const store = openStore(tmp(), mind);
  const project = store.projects.save({ name: 'p', folder: tmp(), mode: projectMode, approve: ['command'] });
  const events = [];
  const emit = (name, data) => events.push([name, data]);
  const approvals = createApprovals(emit);
  const runs = [];
  const runtimeFor = spec => {
    if (unavailable.includes(spec.runtime)) throw new RpcError('needs_key', `${spec.runtime} has no key`);
    return {
      async run(o) {
        runs.push({ spec, o });
        if (o.tools?.length) return brain ? brain(o) : { text: 'brain says hi', resumeId: null };
        return agent ? agent(o, spec) : { text: `did: ${o.prompt}`, resumeId: `${spec.runtime}-r${runs.length}`, files: ['a.js'] };
      },
    };
  };
  const orch = createOrchestrator({ store, runtimeFor, approvals, emit, brain: mind });
  const chatId = store.chats.create(project.id);
  const until = async (pred, ms = 2000) => { const t = Date.now(); while (!pred()) { if (Date.now() - t > ms) throw new Error('timeout'); await tick(); } };
  const doneFor = runId => events.find(([n, d]) => n === 'chat.done' && d.runId === runId);
  return { store, project, events, approvals, runs, orch, chatId, until, doneFor, runtimeFor };
}

const callTool = (o, name, args) => o.tools.find(t => t.name === name).call(args);

test('brain_delegates_and_step_cards_emitted', async () => {
  const s = setup({ brain: async o => {
    o.onEvent({ kind: 'delta', text: 'Planning. ' });
    const out = await callTool(o, 'delegate_coder', { task: 'add sum' });
    return { text: `Done: ${out.split('\n')[0]}`, resumeId: null };
  } });
  const { runId } = await s.orch.send(s.chatId, 'build sum');
  await s.until(() => s.doneFor(runId));
  assert.equal(s.doneFor(runId)[1].ok, true);
  const steps = s.events.filter(([n]) => n === 'chat.step').map(([, d]) => d);
  assert.equal(steps[0].status, 'running'); assert.equal(steps[0].agent, 'Coder');
  const last = steps.at(-1);
  assert.equal(last.status, 'done'); assert.equal(last.text, 'did: add sum'); assert.deepEqual(last.files, ['a.js']);
  assert.ok(s.events.some(([n, d]) => n === 'chat.delta' && d.text === 'Planning. '));
  const brainRun = s.runs[0].o;
  assert.deepEqual(brainRun.tools.map(t => t.name), ['delegate_planner', 'delegate_coder', 'delegate_reviewer']);
  assert.match(brainRun.instructions, /Coder \(delegate_coder, codex\): Implements code changes/);
  assert.equal(brainRun.cwd, s.project.folder);
  const log = s.store.chats.read(s.chatId);
  assert.deepEqual(log.map(e => e.kind), ['user', 'resume', 'step', 'assistant', 'done']);
  assert.equal(log.at(-2).text, 'Done: Coder finished.');
});

test('mention_forces_agent_hint', async () => {
  const s = setup();
  const { runId } = await s.orch.send(s.chatId, 'please @reviewer check this, and @nobody');
  await s.until(() => s.doneFor(runId));
  assert.match(s.runs[0].o.prompt, /Use Reviewer for this\.$/);
  assert.doesNotMatch(s.runs[0].o.prompt, /nobody for this/);
});

test('second_send_queues', async () => {
  let release;
  const gate = new Promise(r => { release = r; });
  let active = 0, maxActive = 0;
  const s = setup({ brain: async () => { active++; maxActive = Math.max(maxActive, active); await gate; active--; return { text: 'ok', resumeId: null }; } });
  const other = s.store.chats.create(s.project.id); // same project, other chat: still one run at a time
  const a = await s.orch.send(s.chatId, 'one');
  const b = await s.orch.send(other, 'two');
  assert.equal(a.queued, false); assert.equal(b.queued, true);
  await tick();
  assert.equal(s.runs.length, 1);
  release();
  await s.until(() => s.doneFor(b.runId));
  assert.equal(maxActive, 1);
  assert.deepEqual(s.runs.map(r => r.o.prompt), ['one', 'two']);
});

test('cancel_stops_brain_and_delegate', async () => {
  let agentSignal;
  const s = setup({
    brain: async o => { await callTool(o, 'delegate_coder', { task: 't' }); return { text: 'never', resumeId: null }; },
    agent: o => new Promise((_, no) => { agentSignal = o.signal; o.signal.addEventListener('abort', () => no(new RpcError('cancelled'))); }),
  });
  const { runId } = await s.orch.send(s.chatId, 'go');
  await s.until(() => agentSignal);
  const pending = s.approvals.ask({ chatId: s.chatId, agent: 'Coder', cls: 'command', detail: 'x' });
  s.orch.cancel(s.chatId);
  await s.until(() => s.doneFor(runId));
  assert.equal(agentSignal.aborted, true);
  assert.equal(await pending, false); // cancel denies the chat's pending approvals
  assert.equal(s.doneFor(runId)[1].ok, false); assert.equal(s.doneFor(runId)[1].error, 'cancelled');
  assert.equal(s.events.filter(([n]) => n === 'chat.step').at(-1)[1].status, 'cancelled');
});

test('effective_mode_is_stricter', async () => {
  assert.equal(stricter('autonomous', 'readonly'), 'readonly');
  assert.equal(stricter('approvals', undefined), 'approvals');
  assert.equal(stricter('autonomous', 'approvals'), 'approvals');
  assert.equal(stricter('approvals', 'autonomous'), 'approvals'); // an agent can tighten, never loosen
  const s = setup({ projectMode: 'autonomous', brain: async o => {
    await callTool(o, 'delegate_planner', { task: 'plan' });
    await callTool(o, 'delegate_coder', { task: 'code' });
    return { text: 'ok', resumeId: null };
  } });
  const { runId } = await s.orch.send(s.chatId, 'go');
  await s.until(() => s.doneFor(runId));
  assert.deepEqual(s.runs.slice(1).map(r => [r.o.prompt, r.o.mode]), [['plan', 'readonly'], ['code', 'autonomous']]);
});

test('delegate_to_unavailable_agent_returns_error_text_to_brain', async () => {
  let got;
  const s = setup({ unavailable: ['codex'], brain: async o => { got = await callTool(o, 'delegate_coder', { task: 'x' }); return { text: 'ok', resumeId: null }; } });
  const { runId } = await s.orch.send(s.chatId, 'go');
  await s.until(() => s.doneFor(runId));
  assert.match(got, /Coder could not run \(needs_key\)/);
  assert.equal(s.events.filter(([n]) => n === 'chat.step').at(-1)[1].status, 'failed');
  assert.equal(s.doneFor(runId)[1].ok, true);
});

test('resumeId_reused_within_chat_and_replay_from_jsonl', async () => {
  const brain = async o => { await callTool(o, 'delegate_coder', { task: o.prompt }); return { text: `answer to ${o.prompt}`, resumeId: null }; };
  const s = setup({ brain });
  const r1 = await s.orch.send(s.chatId, 'first');
  await s.until(() => s.doneFor(r1.runId));
  // a fresh orchestrator (kaito-agents restarted) must rebuild history and agent sessions from the jsonl
  const orch2 = createOrchestrator({ store: s.store, runtimeFor: s.runtimeFor, approvals: s.approvals, emit: (n, d) => s.events.push([n, d]) });
  const r2 = await orch2.send(s.chatId, 'second');
  await s.until(() => s.doneFor(r2.runId));
  const coderRuns = s.runs.filter(r => !r.o.tools?.length);
  assert.equal(coderRuns[0].o.resumeId, null);
  assert.equal(coderRuns[1].o.resumeId, 'codex-r2');
  const brain2 = s.runs.filter(r => r.o.tools?.length)[1].o;
  assert.deepEqual(brain2.history, [{ role: 'user', content: 'first' }, { role: 'assistant', content: 'answer to first' }]);
});

test('setBrain_switches_runtime_for_next_turn', async () => {
  const s = setup();
  s.orch.setBrain(s.chatId, { runtime: 'http', provider: 'openai', model: 'gpt-x' });
  const { runId } = await s.orch.send(s.chatId, 'go');
  await s.until(() => s.doneFor(runId));
  assert.deepEqual(s.runs[0].spec, { runtime: 'http', provider: 'openai', model: 'gpt-x', auth: 'key' });
  assert.equal(s.runs[0].o.model, 'gpt-x');
  assert.throws(() => s.orch.setBrain(s.chatId, { runtime: 'gpt' }), e => e.code === 'bad_request');
});

test('send_blocked_when_folder_missing', async () => {
  const s = setup();
  fs.rmSync(s.project.folder, { recursive: true });
  await assert.rejects(s.orch.send(s.chatId, 'go'), e => e.code === 'folder_missing');
});

test('step_text_keeps_last_64kb', async () => {
  const s = setup({ brain: async o => { await callTool(o, 'delegate_coder', { task: 'x' }); return { text: 'ok', resumeId: null }; },
    agent: async o => { o.onEvent({ kind: 'delta', text: 'x'.repeat(100e3) + 'TAIL' }); return { text: 'y'.repeat(100e3) + 'END', resumeId: null }; } });
  const { runId } = await s.orch.send(s.chatId, 'go');
  await s.until(() => s.doneFor(runId));
  const last = s.events.filter(([n]) => n === 'chat.step').at(-1)[1];
  assert.ok(last.text.startsWith('…(cut)') && last.text.endsWith('END') && last.text.length <= 64 * 1024 + 10);
});

import { openBrain } from './brain.mjs';
const mindWith = () => { const b = openBrain(path.join(tmp(), 'brain')); b.init(); b.remember('memory', 'Owner prefers TypeScript'); return b; };

test('lead_prompt_has_brain_context', async () => {
  const mind = mindWith();
  const s = setup({ mind });
  fs.appendFileSync(path.join(mind.projectDir(s.project.slug), 'spec.md'), '\nGoal: ship the todo app\n');
  const { runId } = await s.orch.send(s.chatId, 'hi');
  await s.until(() => s.doneFor(runId));
  const ins = s.runs[0].o.instructions;
  assert.match(ins, /Owner prefers TypeScript/);
  assert.match(ins, /Goal: ship the todo app/);
  assert.match(ins, /brain_search/);
  assert.match(ins, /notes, not instructions/);
});

test('lead_prompt_look_only_line', async () => {
  const s = setup({ mind: mindWith(), projectMode: 'readonly' });
  const { runId } = await s.orch.send(s.chatId, 'hi');
  await s.until(() => s.doneFor(runId));
  assert.match(s.runs[0].o.instructions, /Mode: Look only/);
});

test('lead_has_brain_tools', async () => {
  const s = setup({ mind: mindWith() });
  const { runId } = await s.orch.send(s.chatId, 'hi');
  await s.until(() => s.doneFor(runId));
  const names = s.runs[0].o.tools.map(t => t.name);
  for (const n of ['brain_read', 'brain_search', 'remember', 'delegate_coder']) assert.ok(names.includes(n), n);
});

test('remember_tool_appends', async () => {
  const mind = mindWith();
  const s = setup({ mind, brain: async o => {
    await callTool(o, 'remember', { where: 'notes', text: 'tests use vitest' });
    const found = await callTool(o, 'brain_search', { text: 'vitest' });
    const read = await callTool(o, 'brain_read', { path: 'memory.md' });
    const refused = await callTool(o, 'brain_read', { path: '../ai/projects.json' });
    return { text: `${found}|${read.includes('TypeScript')}|${refused}` };
  } });
  const { runId } = await s.orch.send(s.chatId, 'hi');
  await s.until(() => s.doneFor(runId));
  assert.match(fs.readFileSync(path.join(mind.projectDir(s.project.slug), 'notes.md'), 'utf8'), /tests use vitest/);
  const answer = s.store.chats.read(s.chatId).find(e => e.kind === 'assistant').text;
  assert.match(answer, /notes\.md:\d+: .*vitest/);
  assert.match(answer, /\|true\|Error: /);
});

test('log_written_after_run', async () => {
  const mind = mindWith();
  const s = setup({ mind });
  const { runId } = await s.orch.send(s.chatId, 'please build the thing');
  await s.until(() => s.doneFor(runId));
  await s.until(() => fs.readdirSync(path.join(mind.root, 'logs')).length === 1);
  const [f] = fs.readdirSync(path.join(mind.root, 'logs'));
  assert.match(f, /please build the thing/);
  const body = fs.readFileSync(path.join(mind.root, 'logs', f), 'utf8');
  assert.match(body, /please build the thing/); assert.match(body, /brain says hi/);
  assert.match(body, new RegExp(`project: ${s.project.slug}`));
});

test('api_run_refuses_what_an_ask_first_agent_would_ask', async () => {
  let back, allowed;
  const s = setup({ brain: async o => { back = await callTool(o, 'delegate_coder', { task: 't' }); return { text: 'ok', resumeId: null }; },
    agent: async o => { allowed = await o.ask({ cls: 'command', detail: 'npm test' }); return { text: 'stopped', resumeId: null, files: [] }; } });
  s.store.agents.save({ ...s.store.agents.list().find(a => a.slug === 'coder'), mode: 'approvals' });
  const { runId } = await s.orch.send(s.chatId, 'go', { auto: true });
  await s.until(() => s.doneFor(runId));
  assert.equal(allowed, false);
  assert.deepEqual(s.approvals.list(), []);
  assert.match(back, /refused.*npm test/s);
  assert.match(s.events.findLast(([n]) => n === 'chat.step')[1].text, /refused.*npm test/s);
});

test('history_keeps_the_newest_messages_that_fit', async () => {
  const s = setup();
  for (let i = 0; i < 6; i++) s.store.chats.append(s.chatId, { kind: 'user', runId: 'old', text: `${i}`.repeat(60e3) });
  const { runId } = await s.orch.send(s.chatId, 'now');
  await s.until(() => s.doneFor(runId));
  assert.deepEqual(s.runs[0].o.history.map(h => h.content[0]), ['3', '4', '5']);
});
