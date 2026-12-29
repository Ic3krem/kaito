import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { createClaudeRuntime, classify } from './claude.mjs';

const cwd = path.resolve('proj');

// SDK double: query() records its options and yields the scripted messages
function fakeSdk(messages = [], { throws } = {}) {
  const sdk = {
    calls: [],
    query({ prompt, options }) {
      sdk.calls.push({ prompt, options });
      return (async function* () {
        if (throws) throw throws;
        for (const m of messages) yield m;
      })();
    },
    tool: (name, description, inputSchema, handler) => ({ name, description, inputSchema, handler }),
    createSdkMcpServer: o => ({ type: 'sdk', name: o.name, tools: o.tools }),
  };
  return sdk;
}
const result = (text, sid = 's-1') => ({ type: 'result', subtype: 'success', is_error: false, result: text, session_id: sid });
const textDelta = t => ({ type: 'stream_event', parent_tool_use_id: null, session_id: 's-1', event: { type: 'content_block_delta', delta: { type: 'text_delta', text: t } } });
const base = { cwd, prompt: 'go', history: [], instructions: 'Be a coder.', model: '', tools: [], onEvent() {} };
const opts = sdk => sdk.calls[0].options;

test('maps_assistant_text_to_delta', async () => {
  const sdk = fakeSdk([textDelta('Hi '), textDelta('there'), result('Hi there')]);
  const events = [];
  const r = await createClaudeRuntime({ sdk }).run({ ...base, mode: 'autonomous', onEvent: e => events.push(e) });
  assert.equal(r.text, 'Hi there');
  assert.deepEqual(events.map(e => e.text), ['Hi ', 'there']);
  assert.equal(opts(sdk).includePartialMessages, true);
  assert.deepEqual(opts(sdk).systemPrompt, { type: 'preset', preset: 'claude_code', append: 'Be a coder.' });
  assert.deepEqual(opts(sdk).settingSources, []); // a repo's .claude settings must not widen permissions
});

test('autonomous_bypasses_permissions', async () => {
  const sdk = fakeSdk([result('ok')]);
  await createClaudeRuntime({ sdk }).run({ ...base, mode: 'autonomous' });
  assert.equal(opts(sdk).permissionMode, 'bypassPermissions');
  assert.equal(opts(sdk).allowDangerouslySkipPermissions, true);
  assert.equal(opts(sdk).canUseTool, undefined);
});

test('approvals_mode_asks_for_bash_install', async () => {
  const sdk = fakeSdk([result('ok')]);
  const asked = [];
  await createClaudeRuntime({ sdk }).run({ ...base, mode: 'approvals', approve: ['install'], ask: async r => { asked.push(r); return false; } });
  const can = opts(sdk).canUseTool;
  const denied = await can('Bash', { command: 'npm install left-pad' }, { signal: new AbortController().signal });
  assert.equal(denied.behavior, 'deny');
  assert.deepEqual(asked, [{ cls: 'install', detail: 'npm install left-pad' }]);
});

test('approvals_mode_skips_unticked_class', async () => {
  const sdk = fakeSdk([result('ok')]);
  let asked = 0;
  await createClaudeRuntime({ sdk }).run({ ...base, mode: 'approvals', approve: ['install'], ask: async () => { asked++; return true; } });
  const input = { file_path: path.join(cwd, 'a.js') };
  const r = await opts(sdk).canUseTool('Edit', input, { signal: new AbortController().signal });
  assert.equal(r.behavior, 'allow'); assert.deepEqual(r.updatedInput, input);
  assert.equal(asked, 0);
});

test('any_tick_asks_before_every_shell_command', async () => {
  for (const command of ['git -C repo push', 'git clean -fdx', 'npm install && git push --force', 'echo x > ../../out.txt']) {
    const sdk = fakeSdk([result('ok')]);
    await createClaudeRuntime({ sdk }).run({ ...base, mode: 'approvals', approve: ['git'], ask: async () => false });
    for (const tool of ['Bash', 'PowerShell']) assert.equal((await opts(sdk).canUseTool(tool, { command }, {})).behavior, 'deny', command);
  }
  const none = fakeSdk([result('ok')]);
  await createClaudeRuntime({ sdk: none }).run({ ...base, mode: 'approvals', approve: [], ask: async () => false });
  assert.equal((await opts(none).canUseTool('Bash', { command: 'git push' }, {})).behavior, 'allow');
});

test('readonly_denies_edit', async () => {
  const sdk = fakeSdk([result('ok')]);
  await createClaudeRuntime({ sdk }).run({ ...base, mode: 'readonly' });
  const o = opts(sdk);
  assert.ok(o.disallowedTools.includes('Edit') && o.disallowedTools.includes('Bash'));
  assert.equal((await o.canUseTool('Write', { file_path: path.join(cwd, 'a.js') }, {})).behavior, 'deny');
  assert.equal((await o.canUseTool('Read', { file_path: path.join(cwd, 'a.js') }, {})).behavior, 'allow');
});

test('outside_path_classified_outside', () => {
  assert.equal(classify('Edit', { file_path: path.join(cwd, 'src', 'a.js') }, cwd), 'edit');
  assert.equal(classify('Edit', { file_path: path.resolve('elsewhere', 'a.js') }, cwd), 'outside');
  assert.equal(classify('Write', { file_path: path.join(cwd, '..', 'x') }, cwd), 'outside');
  assert.equal(classify('Read', { file_path: path.join(cwd, 'a') }, cwd), null);
  assert.equal(classify('Read', { file_path: path.resolve('elsewhere') }, cwd), 'outside');
  assert.equal(classify('Bash', { command: 'cd x && git push origin main' }, cwd), 'git');
  assert.equal(classify('Bash', { command: 'pip install requests' }, cwd), 'install');
  assert.equal(classify('Bash', { command: 'npm test' }, cwd), 'command');
  assert.equal(classify('WebFetch', { url: 'https://x' }, cwd), 'network');
  assert.equal(classify('mcp__kaito__delegate_coder', {}, cwd), null);
});

test('brain_gets_only_read_and_kaito_tools', async () => {
  const sdk = fakeSdk([result('ok')]);
  const got = [];
  const tools = [{ name: 'delegate_coder', description: 'Coder: implements code.',
    schema: { type: 'object', properties: { task: { type: 'string', description: 'what to do' }, files: { type: 'array', items: { type: 'string' } } }, required: ['task'] },
    call: async a => { got.push(a); return 'done: 2 files'; } }];
  await createClaudeRuntime({ sdk }).run({ ...base, mode: 'readonly', tools });
  const o = opts(sdk);
  assert.deepEqual(o.tools, ['Read', 'Grep', 'Glob']);
  assert.deepEqual(o.allowedTools, ['Read', 'Grep', 'Glob', 'mcp__kaito__delegate_coder']);
  const server = o.mcpServers.kaito;
  const t = server.tools[0];
  assert.equal(t.name, 'delegate_coder');
  assert.equal(t.inputSchema.task.safeParse('x').success, true);
  assert.equal(t.inputSchema.files.safeParse(undefined).success, true); // optional
  const out = await t.handler({ task: 'add sum' });
  assert.deepEqual(out, { content: [{ type: 'text', text: 'done: 2 files' }] });
  assert.deepEqual(got, [{ task: 'add sum' }]);
});

test('returns_session_id_as_resumeId_and_resumes', async () => {
  const sdk = fakeSdk([result('ok', 'sess-9')]);
  const r = await createClaudeRuntime({ sdk }).run({ ...base, mode: 'autonomous', resumeId: 'sess-8' });
  assert.equal(r.resumeId, 'sess-9');
  assert.equal(opts(sdk).resume, 'sess-8');
});

test('auth: key sets ANTHROPIC_API_KEY, signin strips it', async () => {
  process.env.ANTHROPIC_API_KEY = 'from-env';
  try {
    const a = fakeSdk([result('ok')]);
    await createClaudeRuntime({ sdk: a, apiKey: 'sk-ant-1' }).run({ ...base, mode: 'autonomous' });
    assert.equal(opts(a).env.ANTHROPIC_API_KEY, 'sk-ant-1');
    const b = fakeSdk([result('ok')]);
    await createClaudeRuntime({ sdk: b }).run({ ...base, mode: 'autonomous' });
    assert.equal(opts(b).env.ANTHROPIC_API_KEY, undefined); // sign-in: never bill a stray env key
  } finally { delete process.env.ANTHROPIC_API_KEY; }
});

test('errors map to codes', async () => {
  await assert.rejects(createClaudeRuntime({ sdk: fakeSdk([], { throws: new Error('Invalid API key · Please run /login') }) }).run({ ...base, mode: 'autonomous' }),
    e => e.code === 'needs_signin');
  await assert.rejects(createClaudeRuntime({ sdk: fakeSdk([{ type: 'result', subtype: 'error_max_turns', is_error: true, session_id: 's' }]) }).run({ ...base, mode: 'autonomous' }),
    e => e.code === 'claude_error');
  const ac = new AbortController(); ac.abort();
  await assert.rejects(createClaudeRuntime({ sdk: fakeSdk([], { throws: Object.assign(new Error('aborted'), { name: 'AbortError' }) }) }).run({ ...base, mode: 'autonomous', signal: ac.signal }),
    e => e.code === 'cancelled');
});

test('adds_the_users_global_claude_md_before_agent_instructions', async () => {
  const home = fs.mkdtempSync(path.join(os.tmpdir(), 'kaito-home-'));
  try {
    const sdk = fakeSdk([result('ok')]);
    await createClaudeRuntime({ sdk, home }).run({ ...base, mode: 'autonomous' });
    assert.equal(opts(sdk).systemPrompt.append, 'Be a coder.'); // no file: agent instructions only
    fs.mkdirSync(path.join(home, '.claude'));
    fs.writeFileSync(path.join(home, '.claude', 'CLAUDE.md'), '# Follow the shared protocol\n');
    const sdk2 = fakeSdk([result('ok')]);
    await createClaudeRuntime({ sdk: sdk2, home }).run({ ...base, mode: 'autonomous' });
    assert.equal(opts(sdk2).systemPrompt.append, '# Follow the shared protocol\n\nBe a coder.');
    assert.deepEqual(opts(sdk2).settingSources, []); // text only: no user hooks or allow-rules
  } finally { fs.rmSync(home, { recursive: true, force: true }); }
});

test('a_run_without_a_session_gets_the_chat_so_far', async () => {
  const history = [{ role: 'user', content: 'give me a code' }, { role: 'assistant', content: 'ZEBRA42' }];
  const sdk = fakeSdk([result('ok')]);
  await createClaudeRuntime({ sdk }).run({ ...base, mode: 'readonly', history });
  assert.match(sdk.calls[0].prompt, /User: give me a code\nAssistant: ZEBRA42\n\ngo$/);
  const resumed = fakeSdk([result('ok')]);
  await createClaudeRuntime({ sdk: resumed }).run({ ...base, mode: 'readonly', history, resumeId: 's-0' });
  assert.equal(resumed.calls[0].prompt, 'go'); // the session has it already
});
