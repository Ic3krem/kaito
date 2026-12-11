// JSON-RPC over the stdio of `codex app-server` (one JSON object per line). Used by limits and the Codex runtime.
import { spawn as nodeSpawn } from 'node:child_process';

/**
 * @param {{exe: string, args?: string[], env?: object, spawn?: Function, timeout?: number,
 *          onNotify?: (method: string, params: object) => void,
 *          onRequest?: (method: string, params: object) => Promise<object>}} o
 * onExit(error) fires once when the process dies or fails to start.
 * onRequest answers server requests (approvals, dynamic tool calls); a throw becomes a JSON-RPC error.
 */
export function openCodexRpc({ exe, args = ['app-server'], env, spawn = nodeSpawn, timeout = 30e3, onNotify = () => {}, onRequest, onExit = () => {} }) {
  const p = spawn(exe, args, { stdio: ['pipe', 'pipe', 'ignore'], windowsHide: true, ...(env ? { env } : {}) });
  const waiting = new Map();
  let buf = '', n = 0, dead = null;
  const write = m => { if (!dead) p.stdin.write(JSON.stringify({ jsonrpc: '2.0', ...m }) + '\n'); };
  const fail = e => { const first = !dead; dead ??= e; for (const w of waiting.values()) w.no(dead); waiting.clear(); if (first) onExit(dead); };
  p.on('error', e => fail(e.code === 'ENOENT' ? Object.assign(new Error('codex is not installed'), { code: 'ENOENT' }) : e));
  p.on('exit', () => fail(new Error('codex exited')));
  p.stdout.on('data', d => {
    buf += d;
    for (let i; (i = buf.indexOf('\n')) >= 0;) {
      const line = buf.slice(0, i); buf = buf.slice(i + 1);
      let m; try { m = JSON.parse(line); } catch { continue; }
      if (m.method && m.id != null) { // server -> client request
        Promise.resolve().then(() => onRequest ? onRequest(m.method, m.params ?? {}) : Promise.reject(new Error('unsupported')))
          .then(result => write({ id: m.id, result }), e => write({ id: m.id, error: { code: -32000, message: e.message } }));
      } else if (m.method) onNotify(m.method, m.params ?? {});
      else if (waiting.has(m.id)) {
        const w = waiting.get(m.id); waiting.delete(m.id);
        m.error ? w.no(Object.assign(new Error(m.error.message || 'error'), { rpc: m.error })) : w.ok(m.result);
      }
    }
  });
  return {
    call(method, params = {}, ms = timeout) {
      if (dead) return Promise.reject(dead);
      return new Promise((ok, no) => {
        const id = ++n;
        const t = ms ? setTimeout(() => { waiting.delete(id); no(new Error(`${method} timed out`)); }, ms) : null;
        waiting.set(id, { ok: v => { clearTimeout(t); ok(v); }, no: e => { clearTimeout(t); no(e); } });
        write({ id, method, params });
      });
    },
    notify: (method, params) => write({ method, ...(params ? { params } : {}) }),
    close() { try { p.kill(); } catch {} },
  };
}
