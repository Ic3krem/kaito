import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { openBrain, capText, safeName } from './brain.mjs';
import { RpcError } from './store.mjs';

const tmp = () => path.join(fs.mkdtempSync(path.join(os.tmpdir(), 'kaito-brain-')), 'brain');
const bad = fn => assert.throws(fn, e => e instanceof RpcError && e.code === 'bad_request');

test('init_creates_layout', () => {
  const b = openBrain(tmp());
  b.init();
  for (const f of ['memory.md', 'skills/README.md']) assert.ok(fs.existsSync(path.join(b.root, f)), f);
  assert.ok(fs.statSync(path.join(b.root, 'logs')).isDirectory());
  const app = JSON.parse(fs.readFileSync(path.join(b.root, '.obsidian', 'app.json'), 'utf8'));
  assert.deepEqual(app.userIgnoreFilters, ['projects/*/work/']);
  fs.writeFileSync(path.join(b.root, 'memory.md'), 'mine');
  b.init();
  assert.equal(fs.readFileSync(path.join(b.root, 'memory.md'), 'utf8'), 'mine');
});

test('cap_keeps_head_and_tail', () => {
  const text = 'H'.repeat(2048) + 'm'.repeat(16000) + 'TAIL';
  const c = capText(text, 8192);
  assert.ok(c.startsWith('H'.repeat(2048)));
  assert.ok(c.includes('…(cut)…'));
  assert.ok(c.endsWith('TAIL'));
  assert.ok(c.length <= 8192 + 20);
  assert.equal(capText('short', 8192), 'short');
});

test('read_refuses_escape', () => {
  const b = openBrain(tmp());
  b.init();
  assert.match(b.read('memory.md'), /memory/i);
  bad(() => b.read('../x'));
  bad(() => b.read('..\\x'));
  bad(() => b.read(path.resolve(os.tmpdir(), 'x')));
  bad(() => b.read('C:x'));
});

test('search_skips_work', () => {
  const b = openBrain(tmp());
  b.init();
  b.ensureProject('a');
  fs.appendFileSync(path.join(b.root, 'projects/a/notes.md'), '\nthe Zebra rule\n');
  fs.writeFileSync(path.join(b.projectDir('a'), 'work', 'README.md'), 'zebra in code\n');
  const hits = b.search('zebra');
  assert.equal(hits.length, 1);
  assert.equal(hits[0].file, 'projects/a/notes.md');
  assert.match(hits[0].text, /Zebra rule/);
});

test('remember_appends', () => {
  const b = openBrain(tmp());
  b.init();
  const before = fs.readFileSync(path.join(b.root, 'memory.md'), 'utf8');
  b.remember('memory', 'likes tabs');
  b.remember('memory', 'uses Windows');
  const after = fs.readFileSync(path.join(b.root, 'memory.md'), 'utf8');
  assert.ok(after.startsWith(before));
  assert.match(after, /\d{4}-\d{2}-\d{2}.*likes tabs/);
  assert.match(after, /uses Windows/);
  b.remember('skill:git tips', 'rebase often');
  assert.match(fs.readFileSync(path.join(b.root, 'skills', 'git tips.md'), 'utf8'), /rebase often/);
  bad(() => b.remember('notes', 'x'));
  bad(() => b.remember('skill:../evil', 'x'));
  bad(() => b.remember('memory', ''));
});

test('context_includes_parts', () => {
  const b = openBrain(tmp());
  b.init();
  b.ensureProject('a');
  b.ensureProject('other');
  b.remember('memory', 'owner fact');
  fs.appendFileSync(path.join(b.root, 'projects/a/spec.md'), '\nBuild a todo app\n');
  b.remember('notes', 'used vitest', 'a');
  fs.writeFileSync(path.join(b.root, 'skills', 'deploy.md'), 'How to deploy to Vercel\nsteps…');
  b.writeLog('aaaaaaaaaaaa', 'First chat', [{ kind: 'user', text: 'hi', at: Date.parse('2026-12-01') }], 'a');
  b.writeLog('bbbbbbbbbbbb', 'Other chat', [{ kind: 'user', text: 'yo', at: Date.parse('2026-12-02') }], 'other');
  const c = b.context('a');
  for (const s of ['owner fact', 'Build a todo app', 'used vitest', 'deploy: How to deploy to Vercel', 'First chat']) assert.ok(c.includes(s), s);
  assert.ok(!c.includes('Other chat'));
});

test('missing_files_are_empty', () => {
  const b = openBrain(tmp());
  b.init();
  fs.rmSync(b.root, { recursive: true });
  assert.equal(typeof b.context('a'), 'string');
  assert.deepEqual(b.search('x'), []);
});

test('log_name_safe', () => {
  const b = openBrain(tmp());
  b.init();
  const title = 'a:b?"c' + 'x'.repeat(200);
  const ev = [{ kind: 'user', text: 'question', at: Date.parse('2026-12-03T10:00:00Z') }, { kind: 'assistant', text: 'answer' }];
  b.writeLog('cccccccccccc', title, ev, 'a');
  b.writeLog('cccccccccccc', title, [...ev, { kind: 'user', text: 'more' }], 'a');
  const files = fs.readdirSync(path.join(b.root, 'logs'));
  assert.equal(files.length, 1);
  assert.ok(!/[:?"<>|*\\/]/.test(files[0]));
  assert.ok(files[0].length <= 80 + 11 + 3);
  const body = fs.readFileSync(path.join(b.root, 'logs', files[0]), 'utf8');
  assert.match(body, /question/); assert.match(body, /answer/); assert.match(body, /more/);
  assert.equal(safeName('CON'), 'CON_');
});

test('read_refuses_links_out', t => {
  const b = openBrain(tmp());
  b.init();
  const outside = fs.mkdtempSync(path.join(os.tmpdir(), 'kaito-out-'));
  fs.writeFileSync(path.join(outside, 'secret.txt'), 'nope');
  try { fs.symlinkSync(outside, path.join(b.root, 'x'), 'junction'); } catch { return t.skip('no junctions here'); }
  bad(() => b.read('x/secret.txt'));
});

test('remember_marks_agent_and_refuses_secrets', () => {
  const b = openBrain(tmp());
  b.init();
  b.remember('memory', 'likes tabs');
  assert.match(fs.readFileSync(path.join(b.root, 'memory.md'), 'utf8'), /\(agent\): likes tabs/);
  bad(() => b.remember('memory', 'key is sk-ant-abcdefghijklmnopqrstuv'));
  bad(() => b.remember('memory', '-----BEGIN OPENSSH PRIVATE KEY-----'));
});
