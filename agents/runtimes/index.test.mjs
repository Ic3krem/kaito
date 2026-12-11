import test from 'node:test';
import assert from 'node:assert/strict';
import { makeRuntimeFor } from './index.mjs';

test('runtimeFor picks runtimes and demands keys only for key auth', () => {
  const found = makeRuntimeFor({ openrouter: 'k' }, { find: n => `/bin/${n}` });
  assert.equal(typeof found({ runtime: 'claude', auth: 'signin' }).run, 'function');
  assert.equal(typeof found({ runtime: 'codex', auth: 'signin' }).run, 'function');
  assert.equal(typeof found({ runtime: 'http', provider: 'openrouter', auth: 'key' }).run, 'function');
  assert.equal(typeof found({ runtime: 'http', provider: 'ollama', auth: 'key' }).run, 'function'); // local: no key needed
  assert.throws(() => found({ runtime: 'claude', auth: 'key' }), e => e.code === 'needs_key');
  assert.throws(() => found({ runtime: 'http', provider: 'openai', auth: 'key' }), e => e.code === 'needs_key');
  assert.throws(() => makeRuntimeFor({}, { find: () => null })({ runtime: 'claude', auth: 'signin' }), e => e.code === 'not_installed');
});
