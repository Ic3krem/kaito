import test from 'node:test';
import assert from 'node:assert/strict';
import { createHttpRuntime, baseUrlFor } from './http.mjs';

const enc = s => new TextEncoder().encode(s);
const sse = objs => objs.map(o => `data: ${typeof o === 'string' ? o : JSON.stringify(o)}\n\n`).join('');
const delta = d => ({ choices: [{ delta: d }] });

// fetch double: answers each call with the next scripted SSE body, records requests
function fakeFetch(bodies, status = 200) {
  const calls = [];
  const fn = async (url, opts) => {
    calls.push({ url, opts, body: JSON.parse(opts.body) });
    const body = bodies[calls.length - 1];
    return new Response(typeof body === 'function' ? body(opts) : body, { status });
  };
  fn.calls = calls;
  return fn;
}

const base = { cwd: '.', history: [], instructions: 'Be brief.', model: 'm1', mode: 'readonly', tools: [] };

test('streams_deltas', async () => {
  const fetch = fakeFetch([sse([delta({ role: 'assistant' }), delta({ content: 'Hel' }), delta({ content: 'lo' }), '[DONE]'])]);
  const events = [];
  const r = await createHttpRuntime({ baseUrl: 'https://x/v1', key: 'k1', fetch })
    .run({ ...base, prompt: 'hi', history: [{ role: 'user', content: 'before' }, { role: 'assistant', content: 'ok' }], onEvent: e => events.push(e) });
  assert.equal(r.text, 'Hello');
  assert.deepEqual(events.filter(e => e.kind === 'delta').map(e => e.text), ['Hel', 'lo']);
  const { url, opts, body } = fetch.calls[0];
  assert.equal(url, 'https://x/v1/chat/completions');
  assert.equal(opts.headers.authorization, 'Bearer k1');
  assert.equal(body.model, 'm1'); assert.equal(body.stream, true); assert.equal(body.tools, undefined);
  assert.deepEqual(body.messages.map(m => [m.role, m.content]),
    [['system', 'Be brief.'], ['user', 'before'], ['assistant', 'ok'], ['user', 'hi']]);
});

test('runs_tool_calls_until_done', async () => {
  const fetch = fakeFetch([
    sse([delta({ tool_calls: [{ index: 0, id: 'call_1', type: 'function', function: { name: 'delegate_coder', arguments: '{"task":' } }] }),
      delta({ tool_calls: [{ index: 0, function: { arguments: '"add sum"}' } }] }), '[DONE]']),
    sse([delta({ content: 'Done.' }), '[DONE]']),
  ]);
  const seen = [];
  const tools = [{ name: 'delegate_coder', description: 'Coder', schema: { type: 'object', properties: { task: { type: 'string' } } }, call: async a => { seen.push(a); return 'sum added'; } }];
  const events = [];
  const r = await createHttpRuntime({ baseUrl: 'https://x/v1', fetch }).run({ ...base, prompt: 'go', tools, onEvent: e => events.push(e) });
  assert.equal(r.text, 'Done.');
  assert.deepEqual(seen, [{ task: 'add sum' }]);
  assert.deepEqual(events.find(e => e.kind === 'tool'), { kind: 'tool', name: 'delegate_coder', args: { task: 'add sum' } });
  assert.equal(fetch.calls[0].body.tools[0].function.name, 'delegate_coder');
  const second = fetch.calls[1].body.messages;
  assert.equal(second.at(-2).tool_calls[0].id, 'call_1');
  assert.deepEqual(second.at(-1), { role: 'tool', tool_call_id: 'call_1', content: 'sum added' });
  assert.equal(fetch.calls[0].opts.headers.authorization, undefined); // no key (e.g. Ollama): no header
});

test('tool_error_goes_back_to_the_model_as_text', async () => {
  const fetch = fakeFetch([
    sse([delta({ tool_calls: [{ index: 0, id: 'c', function: { name: 'nope', arguments: '{}' } }] }), '[DONE]']),
    sse([delta({ content: 'ok' }), '[DONE]']),
  ]);
  await createHttpRuntime({ baseUrl: 'https://x/v1', fetch }).run({ ...base, prompt: 'go', tools: [], onEvent() {} });
  assert.match(fetch.calls[1].body.messages.at(-1).content, /unknown tool/);
});

test('abort_signal_stops_stream', async () => {
  const ac = new AbortController();
  const fetch = fakeFetch([opts => new ReadableStream({
    start(c) {
      c.enqueue(enc(sse([delta({ content: 'part' })])));
      opts.signal.addEventListener('abort', () => c.error(new DOMException('aborted', 'AbortError')));
    },
  })]);
  const run = createHttpRuntime({ baseUrl: 'https://x/v1', fetch })
    .run({ ...base, prompt: 'go', signal: ac.signal, onEvent: e => e.kind === 'delta' && ac.abort() });
  await assert.rejects(run, e => e.code === 'cancelled');
});

test('401_maps_to_needs_key_error', async () => {
  const fetch = fakeFetch(['{"error":{"message":"bad key"}}'], 401);
  await assert.rejects(createHttpRuntime({ baseUrl: 'https://x/v1', key: 'k', fetch }).run({ ...base, prompt: 'go', onEvent() {} }),
    e => e.code === 'needs_key');
  const f500 = fakeFetch(['oops'], 500);
  await assert.rejects(createHttpRuntime({ baseUrl: 'https://x/v1', fetch: f500 }).run({ ...base, prompt: 'go', onEvent() {} }),
    e => e.code === 'http_500');
});

test('provider base urls', () => {
  assert.equal(baseUrlFor('openai', {}), 'https://api.openai.com/v1');
  assert.equal(baseUrlFor('gemini', {}), 'https://generativelanguage.googleapis.com/v1beta/openai');
  assert.equal(baseUrlFor('ollama', {}), 'http://127.0.0.1:11434/v1');
  assert.equal(baseUrlFor('ollama', { 'ollama-url': 'http://box:11434/v1/' }), 'http://box:11434/v1');
  assert.throws(() => baseUrlFor('aws', {}), e => e.code === 'bad_request');
});
