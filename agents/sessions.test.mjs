import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { claudeLog, codexLog, judge, createSessions, own, QUIET } from './sessions.mjs';

const T0 = Date.parse('2026-12-30T10:00:00Z'), iso = s => new Date(T0 + s * 1e3).toISOString();
const j = o => JSON.stringify(o);
const ask = (s, text = 'go') => j({ type: 'user', timestamp: iso(s), message: { content: text } });
const use = (s, id, name, input = {}) => j({ type: 'assistant', timestamp: iso(s), message: { stop_reason: 'tool_use', content: [{ type: 'tool_use', id, name, input }] } });
const result = (s, id, is_error = false) => j({ type: 'user', timestamp: iso(s), message: { content: [{ type: 'tool_result', tool_use_id: id, is_error }] } });
const end = s => j({ type: 'assistant', timestamp: iso(s), message: { stop_reason: 'end_turn', content: [{ type: 'text', text: 'All done!' }] } });
const at = s => T0 + s * 1e3;

test('done is a claim with evidence', () => {
  const log = claudeLog([ask(0), use(1, 'a', 'Edit', { file_path: 'x.js' }), result(2, 'a'), use(3, 'b', 'Edit', { file_path: 'y.js' }), result(4, 'b', true), end(60)]);
  assert.deepEqual(judge(log, 'idle', at(61)), { state: 'done', text: 'Says done · 1 file edited, no test run seen', since: at(60), took: 60e3 });
  const tested = claudeLog([ask(0), use(1, 'a', 'Bash', { command: 'cd x && npm test' }), result(2, 'a'), end(3)]);
  assert.equal(judge(tested, 'idle', at(4)).text, 'Says done · no file edits seen, tests ran');
});

test('a tool call without a result is never done, and turns quiet after 10 minutes', () => {
  const log = claudeLog([ask(0), use(5, 'a', 'Bash', { command: 'sleep' })]);
  assert.equal(judge(log, 'busy', at(6)).text, 'Running Bash');
  assert.deepEqual(judge(log, 'busy', at(5) + QUIET), { state: 'quiet', text: 'No result from Bash', since: at(5) });
  assert.equal(judge(log, 'idle', at(6)).state, 'stopped');
});

test('a finished turn with a command still running is not done', () => {
  assert.equal(judge(claudeLog([ask(0), end(3)]), 'shell', at(4)).state, 'working');
});

test('questions, interruptions, a new turn and broken lines', () => {
  assert.equal(judge(claudeLog([ask(0), use(1, 'a', 'AskUserQuestion')]), 'busy', at(2)).state, 'waiting');
  assert.equal(judge(claudeLog([ask(0), use(1, 'a', 'Bash'), ask(2, '[Request interrupted by user]')]), 'idle', at(3)).state, 'stopped');
  const next = claudeLog([ask(0), use(1, 'a', 'Edit', { file_path: 'x' }), result(2, 'a'), end(3), '{broken', ask(4), end(5)]);
  assert.equal(judge(next, 'idle', at(6)).text, 'Says done · no file edits seen');
});

const cx = (s, payload, type = 'response_item') => j({ timestamp: iso(s), type, payload });
test('a turn whose start was cut off claims nothing', () => {
  assert.match(judge(claudeLog([end(3)]), 'idle', at(4)).text, /too long to check/);
});

test('codex logs', () => {
  const head = [cx(0, { id: 'c1', cwd: '/w/site' }, 'session_meta'), cx(1, { type: 'task_started' }, 'event_msg')];
  const call = cx(2, { type: 'custom_tool_call', call_id: 'k', name: 'apply_patch', input: '*** Update File: a.js\n' });
  const open = codexLog([...head, call]);
  assert.equal(judge(open, 'busy', at(3)).text, 'Running apply_patch');
  const done = codexLog([...head, call, cx(3, { type: 'custom_tool_call_output', call_id: 'k' }), cx(4, { type: 'task_complete' }, 'event_msg')]);
  assert.equal(done.running, false);
  assert.equal(judge(done, 'idle', at(5)).text, 'Says done · 1 file edited, no test run seen');
  const blind = codexLog([...head, cx(2, { type: 'function_call', call_id: 'k', name: 'x', encrypted_content: '…' }), cx(3, { type: 'function_call_output', call_id: 'k' }), cx(4, { type: 'task_complete' }, 'event_msg')]);
  assert.match(judge(blind, 'idle', at(5)).text, /can't see/);
});

test('reads both tools, skips dead, own and unasked sessions, and reports one closed mid-work', () => {
  const home = fs.mkdtempSync(path.join(os.tmpdir(), 'kaito-ses-'));
  const put = (p, text) => { const f = path.join(home, ...p); fs.mkdirSync(path.dirname(f), { recursive: true }); fs.writeFileSync(f, text); return f; };
  const session = (pid, id, extra = {}) => put(['.claude', 'sessions', `${pid}.json`], j({ pid, sessionId: id, cwd: 'C:\\w\\my app', name: 'w-1', nameSource: 'derived', status: 'busy', ...extra }));
  const log = (id, l) => put(['.claude', 'projects', 'C--w-my-app', `${id}.jsonl`], l.join('\n'));
  session(1, 's1'); log('s1', [j({ type: 'ai-title', aiTitle: 'Fix login' }), ask(0), use(5, 'a', 'Bash')]);
  session(2, 's2'); log('s2', [ask(0), use(5, 'a', 'Bash')]);   // dead
  session(3, 's3'); log('s3', [ask(0), use(5, 'a', 'Bash')]);   // Kaito's own
  session(4, 's4', { status: 'idle' });                           // nothing asked: no log
  put(['.claude', 'sessions', '5.json'], '{half');
  const d = new Date(at(10)), day = [d.getFullYear(), d.getMonth() + 1, d.getDate()].map(n => String(n).padStart(2, '0'));
  const f = put(['.codex', 'sessions', ...day, 'r.jsonl'], [cx(0, { id: 'c1', cwd: '/w/site' }, 'session_meta'), cx(1, { type: 'task_started' }, 'event_msg'), cx(2, { type: 'task_complete' }, 'event_msg')].join('\n'));
  fs.utimesSync(f, d, d);
  own.add('s3');
  const live = new Set([1, 3, 4]);
  const s = createSessions({ home, isAlive: p => live.has(p) });
  assert.deepEqual(s.read(at(10)).map(x => [x.id, x.tool, x.name, x.state]), [['s1', 'Claude', 'Fix login', 'working'], ['c1', 'Codex', 'site', 'done']]);
  live.delete(1);
  assert.equal(s.read(at(20)).find(x => x.id === 's1').text, 'Closed before it finished');
  assert.equal(s.read(at(20) + 11 * 60e3).some(x => x.id === 's1'), false);
  own.delete('s3');
  fs.rmSync(home, { recursive: true });
});
