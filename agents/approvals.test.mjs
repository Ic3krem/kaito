import test from 'node:test';
import assert from 'node:assert/strict';
import { createApprovals } from './approvals.mjs';

const setup = () => { const events = []; return { events, a: createApprovals((name, data) => events.push([name, data])) }; };

test('ask_resolves_on_answer', async () => {
  const { a, events } = setup();
  const p = a.ask({ chatId: 'c1', agent: 'Coder', cls: 'command', detail: 'npm test' });
  const [name, req] = events[0];
  assert.equal(name, 'approval.request');
  assert.deepEqual({ ...req, id: undefined }, { id: undefined, chatId: 'c1', agent: 'Coder', cls: 'command', detail: 'npm test' });
  a.answer(req.id, true);
  assert.equal(await p, true);
  assert.deepEqual(events[1], ['approval.cleared', { id: req.id, allow: true }]);
  assert.equal(a.list().length, 0);
});

test('unknown_id_is_not_found', () => {
  const { a } = setup();
  assert.throws(() => a.answer('nope', true), e => e.code === 'not_found');
});

test('denyAll_resolves_pending_false_and_clears', async () => {
  const { a, events } = setup();
  const p1 = a.ask({ chatId: 'c1', agent: 'A', cls: 'git', detail: 'git push' });
  const p2 = a.ask({ chatId: 'c2', agent: 'B', cls: 'edit', detail: 'x.js' });
  a.denyAll();
  assert.deepEqual(await Promise.all([p1, p2]), [false, false]);
  assert.equal(events.filter(e => e[0] === 'approval.cleared').length, 2);
  assert.equal(a.list().length, 0);
});

test('denyChat_only_touches_that_chat', async () => {
  const { a } = setup();
  const p1 = a.ask({ chatId: 'c1', agent: 'A', cls: 'git', detail: 'git push' });
  a.ask({ chatId: 'c2', agent: 'B', cls: 'edit', detail: 'x.js' });
  a.denyChat('c1');
  assert.equal(await p1, false);
  assert.deepEqual(a.list().map(r => r.chatId), ['c2']);
});

test('list_returns_pending_in_order', () => {
  const { a } = setup();
  a.ask({ chatId: 'c1', agent: 'A', cls: 'git', detail: '1' });
  a.ask({ chatId: 'c1', agent: 'A', cls: 'git', detail: '2' });
  assert.deepEqual(a.list().map(r => r.detail), ['1', '2']);
});
