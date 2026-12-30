// Picks the runtime for an agent or brain spec ({runtime, provider?, auth}) with the keys core sent over stdin.
import os from 'node:os';
import path from 'node:path';
import { RpcError } from '../store.mjs';
import { which } from '../limits.mjs';
import { createClaudeRuntime } from './claude.mjs';
import { createCodexRuntime } from './codex.mjs';
import { createAgyRuntime, findAgy } from './agy.mjs';
import { createHttpRuntime, baseUrlFor } from './http.mjs';

export function makeRuntimeFor(keys, { find = which } = {}) {
  const key = (provider, label) => keys[provider] ?? (() => { throw new RpcError('needs_key', `Add a ${label} API key in Connections.`); })();
  return spec => {
    const byKey = spec.auth === 'key';
    if (spec.runtime === 'claude') {
      const claudePath = find('claude', [path.join(os.homedir(), '.local', 'bin')]);
      if (!claudePath) throw new RpcError('not_installed', 'Claude Code is not installed.');
      return createClaudeRuntime({ claudePath, home: os.homedir(), apiKey: byKey ? key('anthropic', 'Anthropic') : undefined });
    }
    if (spec.runtime === 'codex') return createCodexRuntime({ exe: find('codex'), apiKey: byKey ? key('openai', 'OpenAI') : undefined });
    if (spec.runtime === 'agy') return createAgyRuntime({ exe: findAgy(find) });
    if (spec.runtime === 'http') {
      const provider = spec.provider || 'openai';
      return createHttpRuntime({ baseUrl: baseUrlFor(provider, keys), key: provider === 'ollama' ? keys.ollama : key(provider, provider) });
    }
    throw new RpcError('bad_request', `unknown runtime ${spec.runtime}`);
  };
}
