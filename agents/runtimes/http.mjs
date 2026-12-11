// OpenAI-compatible chat runtime (OpenAI, Gemini's OpenAI endpoint, OpenRouter, Ollama). Text only: no file or shell
// tools of its own. As a brain it runs a function-calling loop over the BrainTools it is given.
import { RpcError } from '../store.mjs';

const BASE = {
  openai: 'https://api.openai.com/v1',
  gemini: 'https://generativelanguage.googleapis.com/v1beta/openai',
  openrouter: 'https://openrouter.ai/api/v1',
  ollama: 'http://127.0.0.1:11434/v1',
};
const MAX_TURNS = 50; // tool round trips per run; a model stuck calling tools stops here

/** Base URL for a provider; Ollama's comes from the `ollama-url` key when set. */
export function baseUrlFor(provider, keys) {
  if (provider === 'ollama' && keys['ollama-url']) return keys['ollama-url'].replace(/\/+$/, '');
  return BASE[provider] ?? (() => { throw new RpcError('bad_request', `unknown provider ${provider}`); })();
}

/** @returns {import('./runtime.mjs').Runtime} */
export function createHttpRuntime({ baseUrl, key, fetch = globalThis.fetch }) {
  async function turn(body, signal, onEvent) {
    let res;
    try {
      res = await fetch(`${baseUrl}/chat/completions`, {
        method: 'POST', signal, body: JSON.stringify(body),
        headers: { 'content-type': 'application/json', ...(key ? { authorization: `Bearer ${key}` } : {}) },
      });
    } catch (e) { throw abortOr(e, 'unreachable'); }
    if (res.status === 401 || res.status === 403) throw new RpcError('needs_key', `${res.status} from ${baseUrl}`);
    if (!res.ok) throw new RpcError(`http_${res.status}`, (await res.text().catch(() => '')).slice(0, 500));

    let text = '', buf = '';
    const calls = [];
    const decoder = new TextDecoder();
    const reader = res.body.getReader();
    const line = l => {
      if (!l.startsWith('data:')) return;
      const data = l.slice(5).trim();
      if (!data || data === '[DONE]') return;
      let chunk; try { chunk = JSON.parse(data); } catch { return; }
      const d = chunk.choices?.[0]?.delta ?? {};
      if (d.content) { text += d.content; onEvent({ kind: 'delta', text: d.content }); }
      for (const tc of d.tool_calls ?? []) {
        const c = calls[tc.index ?? 0] ??= { id: '', type: 'function', function: { name: '', arguments: '' } };
        if (tc.id) c.id = tc.id;
        if (tc.function?.name) c.function.name += tc.function.name;
        if (tc.function?.arguments) c.function.arguments += tc.function.arguments;
      }
    };
    try {
      for (;;) {
        const { done, value } = await reader.read();
        if (done) break;
        buf += decoder.decode(value, { stream: true });
        const lines = buf.split('\n');
        buf = lines.pop();
        lines.forEach(line);
      }
      line(buf);
    } catch (e) { throw abortOr(e, 'stream_error'); }
    return { text, calls: calls.filter(Boolean) };
  }

  return {
    async run({ prompt, history = [], instructions, model, tools = [], signal, onEvent }) {
      const messages = [
        ...(instructions ? [{ role: 'system', content: instructions }] : []),
        ...history.map(m => ({ role: m.role, content: m.content })),
        { role: 'user', content: prompt },
      ];
      const fnTools = tools.length
        ? tools.map(t => ({ type: 'function', function: { name: t.name, description: t.description, parameters: t.schema } }))
        : undefined;
      for (let i = 0; i < MAX_TURNS; i++) {
        const { text, calls } = await turn({ model, messages, stream: true, tools: fnTools }, signal, onEvent);
        if (!calls.length) return { text, resumeId: null };
        messages.push({ role: 'assistant', content: text || null, tool_calls: calls });
        for (const c of calls) {
          let args = {};
          try { args = JSON.parse(c.function.arguments || '{}'); } catch { /* model sent bad JSON: the tool sees {} */ }
          onEvent({ kind: 'tool', name: c.function.name, args });
          const tool = tools.find(t => t.name === c.function.name);
          let out;
          try { out = tool ? await tool.call(args) : `Error: unknown tool ${c.function.name}`; }
          catch (e) { if (signal?.aborted) throw new RpcError('cancelled'); out = `Error: ${e.message}`; }
          messages.push({ role: 'tool', tool_call_id: c.id, content: String(out) });
        }
      }
      throw new RpcError('too_many_turns', `stopped after ${MAX_TURNS} tool rounds`);
    },
  };
}

function abortOr(e, code) {
  return e?.name === 'AbortError' ? new RpcError('cancelled') : new RpcError(code, e?.message ?? String(e));
}
