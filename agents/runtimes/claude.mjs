// Claude runtime over the Claude Agent SDK: as an agent (Claude Code tools in the project folder) or as the brain
// (read tools + the kaito hand-off tools from an in-process MCP server).
import fs from 'node:fs';
import path from 'node:path';
import { z } from 'zod';
import { RpcError } from '../store.mjs';
import { own } from '../sessions.mjs';
import { classify, READ_TOOLS, SHELLS } from './classify.mjs';
import { withHistory } from './runtime.mjs';

export { classify };

const WRITE_TOOLS = ['Edit', 'Write', 'MultiEdit', 'NotebookEdit', 'Bash'];

// ponytail: covers the flat schemas our hand-off tools use (string, number, boolean, string[]); extend if a tool needs nesting.
function zodShape(schema) {
  const req = new Set(schema?.required ?? []);
  return Object.fromEntries(Object.entries(schema?.properties ?? {}).map(([k, s]) => {
    let t = s.type === 'number' || s.type === 'integer' ? z.number() : s.type === 'boolean' ? z.boolean()
      : s.type === 'array' ? z.array(z.string()) : z.string();
    if (s.description) t = t.describe(s.description);
    return [k, req.has(k) ? t : t.optional()];
  }));
}

/** @returns {import('./runtime.mjs').Runtime} */
// The user's global ~/.claude/CLAUDE.md, read per run so edits apply to the next turn. Only the text is used:
// loading settingSources 'user' would also bring their hooks and allow-rules, which skip Kaito's approvals.
function userInstructions(home) {
  if (!home) return '';
  try { return fs.readFileSync(path.join(home, '.claude', 'CLAUDE.md'), 'utf8').trim(); } catch { return ''; }
}

export function createClaudeRuntime({ sdk, claudePath, apiKey, home } = {}) {
  return {
    async run({ cwd, prompt, history = [], instructions, model, mode, approve = [], tools = [], agentTools = [], resumeId, signal, onEvent, ask }) {
      const api = sdk ?? await import('@anthropic-ai/claude-agent-sdk');
      const env = { ...process.env };
      if (apiKey) env.ANTHROPIC_API_KEY = apiKey; else delete env.ANTHROPIC_API_KEY;
      const abortController = new AbortController();
      signal?.addEventListener('abort', () => abortController.abort(), { once: true });

      const append = [userInstructions(home), instructions].filter(Boolean).join('\n\n');
      const options = {
        cwd, env, abortController,
        pathToClaudeCodeExecutable: claudePath,
        settingSources: [],
        includePartialMessages: true,
        systemPrompt: { type: 'preset', preset: 'claude_code', ...(append ? { append } : {}) },
        ...(model ? { model } : {}),
        ...(resumeId ? { resume: resumeId } : {}),
      };
      if (tools.length) { // brain: read the project, hand off everything else
        options.mcpServers = {
          kaito: api.createSdkMcpServer({
            name: 'kaito',
            tools: tools.map(t => api.tool(t.name, t.description, zodShape(t.schema),
              async args => ({ content: [{ type: 'text', text: String(await t.call(args)) }] }))),
          }),
        };
        options.tools = READ_TOOLS;
        options.allowedTools = [...READ_TOOLS, ...tools.map(t => `mcp__kaito__${t.name}`)];
      } else if (agentTools.length) options.tools = agentTools;

      if (mode === 'autonomous' && !tools.length) {
        options.permissionMode = 'bypassPermissions';
        options.allowDangerouslySkipPermissions = true;
      } else if (mode === 'approvals' && !tools.length) {
        options.permissionMode = 'default';
        options.canUseTool = async (name, input) => {
          const cls = classify(name, input, cwd);
          if (!(SHELLS.includes(name) ? approve.length : approve.includes(cls))) return { behavior: 'allow', updatedInput: input };
          const detail = input?.command ?? input?.file_path ?? input?.url ?? name;
          return await ask?.({ cls, detail: String(detail) })
            ? { behavior: 'allow', updatedInput: input }
            : { behavior: 'deny', message: 'The user denied this step.' };
        };
      } else { // readonly agent, or any brain
        options.permissionMode = 'default';
        options.disallowedTools = WRITE_TOOLS;
        options.canUseTool = async (name, input) =>
          READ_TOOLS.includes(name) || name.startsWith('mcp__kaito__')
            ? { behavior: 'allow', updatedInput: input }
            : { behavior: 'deny', message: 'This agent is read-only.' };
      }

      let sessionId = resumeId ?? null, final = null;
      try {
        for await (const m of api.query({ prompt: resumeId ? prompt : withHistory(history, prompt), options })) {
          if (m.session_id) own.add(sessionId = m.session_id);
          if (m.type === 'stream_event' && !m.parent_tool_use_id && m.event?.type === 'content_block_delta' && m.event.delta?.type === 'text_delta')
            onEvent({ kind: 'delta', text: m.event.delta.text });
          else if (m.type === 'assistant' && !m.parent_tool_use_id) {
            for (const b of m.message?.content ?? []) if (b.type === 'tool_use') onEvent({ kind: 'tool', name: b.name, args: b.input });
          } else if (m.type === 'result') final = m;
        }
      } catch (e) {
        if (signal?.aborted || e?.name === 'AbortError') throw new RpcError('cancelled');
        if (/log ?in|auth|credential|api key/i.test(e?.message ?? '')) throw new RpcError('needs_signin', e.message);
        if (e?.code === 'ENOENT' || /not found|ENOENT/i.test(e?.message ?? '')) throw new RpcError('not_installed', e.message);
        throw new RpcError('claude_error', e?.message ?? String(e));
      }
      if (signal?.aborted) throw new RpcError('cancelled');
      if (!final || final.subtype !== 'success' || final.is_error)
        throw new RpcError('claude_error', final ? `${final.subtype}${final.result ? `: ${final.result}` : ''}` : 'no result');
      return { text: final.result, resumeId: sessionId };
    },
  };
}
