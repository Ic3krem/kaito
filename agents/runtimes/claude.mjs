// Claude runtime over the Claude Agent SDK: as an agent (Claude Code tools in the project folder) or as the brain
// (read tools + the kaito hand-off tools from an in-process MCP server).
import path from 'node:path';
import { z } from 'zod';
import { RpcError } from '../store.mjs';

const READ_TOOLS = ['Read', 'Grep', 'Glob'];
const WRITE_TOOLS = ['Edit', 'Write', 'MultiEdit', 'NotebookEdit', 'Bash'];
const INSTALL = /\b(npm|pnpm|yarn|pip|pip3|cargo|dotnet|winget|choco)\s+(i|install|add)\b/;
const GIT = /\bgit\s+(push|commit|reset|rebase)\b/;

const outside = (p, cwd) => {
  if (typeof p !== 'string' || !p) return false;
  const rel = path.relative(cwd, path.resolve(cwd, p));
  return rel.startsWith('..') || path.isAbsolute(rel);
};

/** Approval class of one tool call, or null when it never needs asking. */
export function classify(name, input, cwd) {
  if (name.startsWith('mcp__kaito__')) return null;
  const p = input?.file_path ?? input?.notebook_path ?? input?.path;
  if (['Edit', 'Write', 'MultiEdit', 'NotebookEdit'].includes(name)) return outside(p, cwd) ? 'outside' : 'edit';
  if (READ_TOOLS.includes(name)) return outside(p, cwd) ? 'outside' : null;
  if (name === 'WebFetch' || name === 'WebSearch') return 'network';
  if (name === 'Bash') {
    const cmd = String(input?.command ?? '');
    return INSTALL.test(cmd) ? 'install' : GIT.test(cmd) ? 'git' : 'command';
  }
  return 'command';
}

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
export function createClaudeRuntime({ sdk, claudePath, apiKey } = {}) {
  return {
    async run({ cwd, prompt, instructions, model, mode, approve = [], tools = [], agentTools = [], resumeId, signal, onEvent, ask }) {
      const api = sdk ?? await import('@anthropic-ai/claude-agent-sdk');
      const env = { ...process.env };
      if (apiKey) env.ANTHROPIC_API_KEY = apiKey; else delete env.ANTHROPIC_API_KEY;
      const abortController = new AbortController();
      signal?.addEventListener('abort', () => abortController.abort(), { once: true });

      const options = {
        cwd, env, abortController,
        pathToClaudeCodeExecutable: claudePath,
        settingSources: [],
        includePartialMessages: true,
        systemPrompt: { type: 'preset', preset: 'claude_code', ...(instructions ? { append: instructions } : {}) },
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
          if (!cls || !approve.includes(cls)) return { behavior: 'allow', updatedInput: input };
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
        for await (const m of api.query({ prompt, options })) {
          if (m.session_id) sessionId = m.session_id;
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
