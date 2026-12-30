import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { EventEmitter } from 'node:events';
import { PassThrough } from 'node:stream';
import { suggest, readyTools } from './team.mjs';
import { openStore, RpcError } from './store.mjs';
import { openBrain } from './brain.mjs';
import { openBoard } from './board.mjs';
import { openSkills } from './skills.mjs';
import { createApprovals } from './approvals.mjs';
import { createOrchestrator, newerFiles } from './orchestrator.mjs';
import { createAgyRuntime } from './runtimes/agy.mjs';

const tmp = () => fs.mkdtempSync(path.join(os.tmpdir(), 'kaito-team-'));
const ALL = { claude: true, codex: true, agy: true };
const models = r => suggest(r).map(a => a.model);

test('suggested team, and who steps in without a sign-in', () => {
  assert.deepEqual(models(ALL), ['claude-opus-5-6', 'gpt-6.3-astra', 'gemini-4-neon-high', 'gemini-4-hydrogen-low']);
  assert.deepEqual(models({ claude: true }), ['claude-opus-5-6', 'claude-fable-5-2', 'claude-opus-5-6', 'claude-opus-5-6']);
  assert.deepEqual(models({ codex: true }), Array(4).fill('gpt-6.3-astra'));
  const [main, planner, , helper] = suggest({ claude: true });
  assert.equal(main.note, 'Claude is signed in');
  assert.equal(planner.note, 'ChatGPT is not signed in, so Claude Fable 5.2 steps in for GPT-6.3 Astra');
  assert.equal(helper.standin, true);
  assert.equal(suggest({})[0].note, 'Sign in to Claude to start');
  assert.deepEqual(suggest(ALL).map(a => a.mode ?? ''), ['', 'readonly', 'readonly', 'readonly']);
});

test('ready = installed and not known to be signed out', () => {
  const find = { claude: () => 'c', codex: () => 'x', agy: () => null };
  assert.deepEqual(readyTools(find, new Map([['codex', { note: 'Not signed in. Open Codex and sign in.' }]])), { claude: true, codex: false, agy: false });
});

test('simple for new owners, advanced for a changed team, own team kept', () => {
  const fresh = openStore(tmp());
  assert.equal(fresh.team.mode(), 'simple');
  fresh.agents.list();
  assert.equal(fresh.team.mode(), 'simple', 'the old standard team counts as unchanged');
  fresh.team.setMode('advanced', suggest(ALL));
  assert.deepEqual(fresh.agents.list().map(a => [a.name, a.runtime, a.model]).at(3), ['Quick helper', 'agy', 'gemini-4-hydrogen-low']);
  fresh.agents.save({ name: 'Mine', runtime: 'claude' });
  fresh.team.setMode('simple');
  fresh.team.setMode('advanced', suggest(ALL));
  assert.equal(fresh.agents.list().at(-1).name, 'Mine');
  assert.throws(() => fresh.team.setMode('x'), e => e.code === 'bad_request');
  const own = openStore(tmp());
  own.agents.save({ name: 'Mine', runtime: 'claude' });
  assert.equal(own.team.mode(), 'advanced');
});

test('board: cards follow the run, only you check, a restart ends open ones', () => {
  const f = path.join(tmp(), 'board.json');
  const b = openBoard(f);
  b.add({ id: 'a', projectId: 'p', agent: 'Main', title: 'one\ntwo', state: 'working' });
  assert.throws(() => b.check('a'), e => e.code === 'bad_request');
  b.update('a', { state: 'done', files: 2 });
  b.check('a');
  b.add({ id: 'b', projectId: 'p', agent: 'Main', title: 'next', state: 'needs' });
  assert.equal(b.text('p'), '- [needs] next (Main)\n- [checked] one (Main)');
  assert.deepEqual(openBoard(f).list().map(c => [c.id, c.state]).sort(), [['a', 'checked'], ['b', 'failed']]);
  b.clear();
  assert.deepEqual(b.list().map(c => c.id), ['b']);
});

test('skills: four on from the start, switchable, links have no switch', () => {
  const s = openSkills(path.join(tmp(), 'skills.json'));
  assert.equal(s.text().match(/^## Skill/gm).length, 4);
  s.set('plan-first', false); s.set('short-answers', true);
  assert.doesNotMatch(s.text(), /Plan first/);
  assert.match(s.text(), /Short answers/);
  assert.throws(() => s.set('rea', true), e => e.code === 'bad_request');
});

async function run(runtimeFor, act, { mode = 'approvals', files = async () => [] } = {}) {
  const mind = openBrain(tmp()); mind.init();
  const store = openStore(tmp(), mind), emit = () => {}, approvals = createApprovals(emit);
  const project = store.projects.save({ name: 'p', folder: tmp(), mode, approve: ['command'] });
  const board = openBoard(path.join(tmp(), 'b.json')), seen = [];
  const team = { list: () => suggest(ALL), main: () => suggest(ALL)[0] };
  const orch = createOrchestrator({ store, approvals, emit, brain: mind, team, board, skills: openSkills(path.join(tmp(), 's.json')), files,
    runtimeFor: spec => ({ async run(o) { seen.push({ spec, o }); return o.tools?.length ? { text: await act(o, { board, approvals }), resumeId: null } : runtimeFor(spec, o); } }) });
  await orch.send(store.chats.create(project.id), 'go');
  while (orch.running().length) await new Promise(r => setTimeout(r, 5));
  return { seen, board };
}
const hand = (o, slug, task) => o.tools.find(t => t.name === `delegate_${slug}`).call({ task });

test('everyone gets the rules and skills; a refused model falls back to Main and says so', async () => {
  let back;
  const { seen, board } = await run((spec, o) => { if (spec.runtime === 'agy') throw new RpcError('agy_error', 'model not found'); return { text: 'found it', resumeId: null, files: [] }; },
    async o => back = await hand(o, 'researcher', 'look this up'));
  assert.equal(seen[0].o.model, 'claude-opus-5-6', 'Main leads');
  for (const s of seen) { assert.match(s.o.instructions, /# Shared rules/); assert.match(s.o.instructions, /# How to lay out an answer/); assert.match(s.o.instructions, /Skill: Plan first/); }
  assert.match(back, /Gemini Neon could not run, so Claude Opus 5\.6 stepped in/);
  const [card] = board.list();
  assert.deepEqual([card.state, card.model], ['done', 'Claude Opus 5.6']);
});

test('an agent that already acted is not run twice', async () => {
  let runs = 0;
  const mine = (spec, o) => { runs++; o.onEvent({ kind: 'tool', name: 'Bash', args: { command: 'npm test' } }); throw new RpcError('claude_error', 'boom'); };
  const { board } = await run(mine, o => hand(o, 'main', 'build'));
  assert.equal(runs, 1);
  assert.deepEqual([board.list()[0].state, board.list()[0].tests, board.list()[0].note], ['failed', true, 'boom']);
});

test('a question moves the card to needs, the answer back', async () => {
  const states = [];
  await run(async (spec, o) => ({ text: String(await o.ask({ cls: 'command', detail: 'npm i' })), resumeId: null, files: [] }), async (o, { board, approvals }) => {
    const p = hand(o, 'main', 'build');
    while (!approvals.list().length) await new Promise(r => setTimeout(r, 5));
    states.push([board.list()[0].state, board.list()[0].note]);
    approvals.answer(approvals.list()[0].id, true);
    await p; states.push(board.list()[0].state);
    return 'ok';
  });
  assert.deepEqual(states, [['needs', 'Wants to run: npm i'], 'done']);
});

const agy = (lines, sent = {}) => createAgyRuntime({ exe: 'agy', spawn: (exe, args) => {
  const c = Object.assign(new EventEmitter(), { stdout: new PassThrough(), stderr: new PassThrough(), stdin: new PassThrough(), kill() {} });
  sent.args = args; c.stdin.on('data', d => { sent.text = JSON.parse(d).message.content[0].text; });
  setTimeout(() => { c.stdout.write(lines.map(l => JSON.stringify(l)).join('\n')); c.stdout.end(); setTimeout(() => c.emit('close', 0), 5); }, 5);
  return c;
} });
const go = (rt, o = {}) => rt.run({ cwd: '.', prompt: 'find', instructions: 'RULES', model: 'm', mode: 'readonly', onEvent: () => {}, ...o });

test('agy: look only, answer, and a refused command is a failure, not an empty success', async () => {
  const sent = {}, events = [];
  const r = await go(agy([{ step_update: { step_type: 'tool', state: 'ACTIVE', tool_name: 'search_web' } }, { step_update: { step_type: 'agent_response', text_delta: 'hi' } },
    { event: 'result', result: { status: 'SUCCESS', response: 'hi\n', conversation_id: 'c1' } }], sent), { onEvent: e => events.push(e.kind) });
  assert.deepEqual([r.text, r.resumeId, events], ['hi', 'c1', ['tool', 'delta']]);
  assert.equal(sent.args[sent.args.indexOf('--mode') + 1], 'plan');
  assert.match(sent.text, /^RULES[\s\S]*look only[\s\S]*find$/);
  await assert.rejects(go(agy([{ event: 'result', result: { status: 'SUCCESS', response: '', denied_actions: [{ display_name: 'Bash' }] } }])), /may not use: Bash/);
  await assert.rejects(go(agy([{ event: 'result', result: { status: 'ERROR', error: 'not authenticated' } }])), e => e.code === 'needs_signin');
  await assert.rejects(go(agy([])), /no answer/);
});

test('files changed: only what this step changed, also without git', async () => {
  let look = 0;
  const { board } = await run(async (spec, o) => { o.onEvent({ kind: 'tool', name: 'Write', args: { file_path: 'src/new.js' } }); return { text: 'ok', resumeId: null }; }, o => hand(o, 'main', 'build'),
    { files: async () => look++ ? ['old.js', 'made-by-command.js'] : ['old.js'] });
  assert.equal(board.list()[0].files, 2);
  const dir = tmp(), old = path.join(dir, 'old.txt');
  fs.writeFileSync(old, ''); fs.utimesSync(old, 1, 1);
  for (const d of ['src', 'node_modules', '.git']) { fs.mkdirSync(path.join(dir, d)); fs.writeFileSync(path.join(dir, d, 'a.js'), ''); }
  assert.deepEqual(newerFiles(dir, Date.now() - 60e3), ['src/a.js']);
  assert.deepEqual(newerFiles(dir, Infinity), []);
});
