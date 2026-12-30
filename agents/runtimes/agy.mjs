// Gemini through the Antigravity CLI (agy) and its own sign-in. Look only: plan mode refuses edits, and print mode refuses
// commands by itself. The prompt goes over stdin, so its length and characters are safe on every system.
import { spawn as nodeSpawn } from 'node:child_process';
import path from 'node:path';
import { RpcError } from '../store.mjs';
import { which } from '../limits.mjs';
import { withHistory } from './runtime.mjs';

export const findAgy = (find = which) => find('agy', [path.join(process.env.LOCALAPPDATA || '', 'agy', 'bin')]);
const LOOK_ONLY = 'You can look only: read files and search the web. Never run commands or change files; say what should change instead.';

/** @returns {import('./runtime.mjs').Runtime} */
export function createAgyRuntime({ exe = findAgy(), spawn = nodeSpawn } = {}) {
  return {
    run({ cwd, prompt, history = [], instructions, model, tools = [], resumeId, signal, onEvent }) {
      if (!exe) throw new RpcError('not_installed', 'The Antigravity app (agy) is not installed.');
      if (tools.length) throw new RpcError('bad_request', 'Gemini by sign-in cannot lead the team yet.');
      return new Promise((ok, no) => {
        const child = spawn(exe, ['--input-format', 'stream-json', '--output-format', 'stream-json', '--mode', 'plan',
          ...(model ? ['--model', model] : []), ...(resumeId ? ['--conversation', resumeId] : []), '-p', ''], { cwd, windowsHide: true });
        let rest = '', err = '', result = null, settled = false;
        const end = (fn, v) => { if (!settled) { settled = true; signal?.removeEventListener('abort', stop); fn(v); } };
        const stop = () => { child.kill(); end(no, new RpcError('cancelled')); };
        signal?.addEventListener('abort', stop, { once: true });
        if (signal?.aborted) return stop();
        const take = line => {
          let m; try { m = JSON.parse(line); } catch { return; }
          const s = m.step_update;
          if (s?.step_type === 'tool' && s.state === 'ACTIVE') onEvent({ kind: 'tool', name: s.tool_name ?? 'tool', args: s.tool_info?.parameters ?? {} });
          else if (s?.step_type === 'agent_response' && s.text_delta) onEvent({ kind: 'delta', text: s.text_delta });
          else if (m.event === 'result') result = m.result;
        };
        child.stdout.setEncoding('utf8').on('data', d => { const l = (rest + d).split('\n'); rest = l.pop(); l.forEach(take); });
        child.stderr.setEncoding('utf8').on('data', d => { err = (err + d).slice(-4000); });
        child.stdin.on('error', () => {}); // it ended before reading: 'close' says why
        child.on('error', e => end(no, new RpcError(e.code === 'ENOENT' ? 'not_installed' : 'agy_error', e.message)));
        child.on('close', () => {
          take(rest);
          const text = result?.response?.trim();
          // an answer cut short by a refused command still reports SUCCESS, with no text
          if (result?.status === 'SUCCESS' && text) return end(ok, { text, resumeId: result.conversation_id ?? null, files: [] });
          const denied = result?.denied_actions?.map(a => a.display_name ?? a.action).join(', ');
          const why = denied ? `Gemini stopped because it may not use: ${denied}.` : result?.error || err.trim() || 'Gemini gave no answer.';
          end(no, new RpcError(/sign.?in|log ?in|authenticat|401/i.test(why) ? 'needs_signin' : 'agy_error', why));
        });
        const text = [instructions, LOOK_ONLY, `Your task:\n${resumeId ? prompt : withHistory(history, prompt)}`].filter(Boolean).join('\n\n');
        child.stdin.end(`${JSON.stringify({ event: 'user', message: { role: 'user', content: [{ type: 'text', text }] } })}\n`);
      });
    },
  };
}
