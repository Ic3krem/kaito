// Codex runtime over `codex app-server` (JSON-RPC on stdio, codex-cli >= 0.175). One app-server process per run.
// Method names below were read from `codex app-server generate-json-schema --experimental` (codex-cli 0.175.0).
import path from 'node:path';
import { RpcError } from '../store.mjs';
import { which } from '../limits.mjs';
import { openCodexRpc } from './codex-rpc.mjs';
import { commandClass } from './classify.mjs';

export const CODEX = {
  initialize: 'initialize',
  threadStart: 'thread/start',
  threadResume: 'thread/resume',
  turnStart: 'turn/start',
  interrupt: 'turn/interrupt',
  delta: 'item/agentMessage/delta',
  itemStarted: 'item/started',
  itemCompleted: 'item/completed',
  turnCompleted: 'turn/completed',
  commandApproval: 'item/commandExecution/requestApproval',
  fileApproval: 'item/fileChange/requestApproval',
  toolCall: 'item/tool/call', // dynamic tools: experimental API, registered at thread/start only
};

const SANDBOX = { autonomous: 'danger-full-access', approvals: 'workspace-write', readonly: 'read-only' };
const outside = (p, cwd) => { const r = path.relative(cwd, path.resolve(cwd, p)); return r.startsWith('..') || path.isAbsolute(r); };

/** @returns {import('./runtime.mjs').Runtime} */
export function createCodexRuntime({ spawn, exe = which('codex'), apiKey } = {}) {
  return {
    async run({ cwd, prompt, history = [], instructions, model, mode, approve = [], tools = [], resumeId, signal, onEvent, ask }) {
      if (!exe) throw new RpcError('not_installed', 'Codex is not installed.');
      const brain = tools.length > 0;
      const effMode = brain ? 'readonly' : mode; // a brain reads and delegates; agents do the edits
      const askFor = async (cls, detail) => !approve.includes(cls) || !!(await ask?.({ cls, detail }));

      let text = '', threadId = null, turnId = null, finish;
      const files = new Set();
      const completed = new Promise(ok => { finish = ok; });
      const rpc = openCodexRpc({
        exe, spawn, timeout: 60e3,
        onExit: e => finish({ status: 'failed', error: { message: e.message } }), // a crash mid-turn never sends turn/completed
        // ponytail: CODEX_API_KEY is what `codex exec` reads; not verified live for app-server — check in the Task 12 live run.
        env: apiKey ? { ...process.env, CODEX_API_KEY: apiKey } : undefined,
        onNotify(method, p) {
          if (method === CODEX.delta) onEvent({ kind: 'delta', text: p.delta });
          else if (method === CODEX.itemStarted && p.item?.type === 'commandExecution') onEvent({ kind: 'tool', name: 'shell', args: { command: p.item.command } });
          else if (method === CODEX.itemCompleted && p.item?.type === 'agentMessage') text = p.item.text ?? text;
          else if (method === CODEX.itemCompleted && p.item?.type === 'fileChange') for (const c of p.item.changes ?? []) files.add(c.path);
          else if (method === CODEX.turnCompleted && (!threadId || p.threadId === threadId)) finish(p.turn);
        },
        async onRequest(method, p) {
          if (method === CODEX.commandApproval) {
            const cmd = String(p.command ?? '');
            const cls = p.networkApprovalContext ? 'network' : commandClass(cmd);
            return { decision: await askFor(cls, cmd || p.reason || 'command') ? 'accept' : 'decline' };
          }
          if (method === CODEX.fileApproval) {
            const cls = p.grantRoot && outside(p.grantRoot, cwd) ? 'outside' : 'edit';
            return { decision: await askFor(cls, p.grantRoot || p.reason || 'file changes') ? 'accept' : 'decline' };
          }
          if (method === CODEX.toolCall) {
            const tool = tools.find(t => t.name === p.tool);
            onEvent({ kind: 'tool', name: p.tool, args: p.arguments ?? {} });
            if (!tool) return { success: false, errorMessage: `unknown tool ${p.tool}` };
            try { return { success: true, contentItems: [{ type: 'inputText', text: String(await tool.call(p.arguments ?? {})) }] }; }
            catch (e) { return { success: false, errorMessage: e.message }; }
          }
          throw new Error(`${method} is not supported by Kaito`);
        },
      });

      const onAbort = () => { if (threadId && turnId) rpc.call(CODEX.interrupt, { threadId, turnId }, 5e3).catch(() => finish({ status: 'interrupted' })); else finish({ status: 'interrupted' }); };
      signal?.addEventListener('abort', onAbort, { once: true });
      try {
        await rpc.call(CODEX.initialize, { clientInfo: { name: 'kaito', version: '0.2.0' }, ...(brain ? { capabilities: { experimentalApi: true } } : {}) });
        rpc.notify('initialized');
        const thread = {
          cwd,
          // Codex's sandbox also confines approved commands, so "outside the folder" can only be granted by
          // dropping it, and only when every edit and command already comes to the user first.
          sandbox: effMode === 'approvals' && ['outside', 'edit', 'command'].every(c => approve.includes(c)) ? 'danger-full-access' : SANDBOX[effMode],
          // on-request asks only to leave the sandbox; untrusted asks before every edit and non-read-only command,
          // and askFor waves through the kinds the user did not tick
          approvalPolicy: effMode !== 'approvals' ? 'never' : ['edit', 'command', 'install', 'git'].some(c => approve.includes(c)) ? 'untrusted' : 'on-request',
          ...(effMode === 'approvals' ? { config: { 'sandbox_workspace_write.network_access': true } } : {}),
          ...(instructions ? { developerInstructions: instructions } : {}),
          ...(model ? { model } : {}),
        };
        const resume = resumeId && !brain; // thread/resume cannot register dynamic tools
        const t = resume
          ? await rpc.call(CODEX.threadResume, { threadId: resumeId, ...thread })
          : await rpc.call(CODEX.threadStart, { ...thread, ...(brain ? { dynamicTools: tools.map(x => ({ type: 'function', name: x.name, description: x.description, inputSchema: x.schema })) } : {}) });
        threadId = t.thread.id;
        // a fresh brain thread has no memory of the chat: send the history with the prompt
        const input = !resume && history.length
          ? `Conversation so far:\n${history.map(h => `${h.role === 'user' ? 'User' : 'Assistant'}: ${h.content}`).join('\n')}\n\n${prompt}`
          : prompt;
        const started = await rpc.call(CODEX.turnStart, { threadId, input: [{ type: 'text', text: input }] });
        turnId = started.turn.id;
        if (signal?.aborted) onAbort();
        const turn = await completed;
        if (signal?.aborted || turn.status === 'interrupted') throw new RpcError('cancelled');
        if (turn.status === 'failed') {
          const msg = turn.error?.message ?? 'turn failed';
          throw new RpcError(/401|unauthori[sz]ed|log ?in|auth/i.test(msg) ? 'needs_signin' : 'codex_error', msg);
        }
        return { text, resumeId: threadId, files: [...files] };
      } catch (e) {
        if (e instanceof RpcError) throw e;
        if (signal?.aborted) throw new RpcError('cancelled');
        if (e.code === 'ENOENT') throw new RpcError('not_installed', 'Codex is not installed.');
        throw new RpcError(/401|log ?in|auth/i.test(e.message) ? 'needs_signin' : 'codex_error', e.message);
      } finally {
        signal?.removeEventListener('abort', onAbort);
        rpc.close();
      }
    },
  };
}
