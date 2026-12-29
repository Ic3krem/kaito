// The contract every runtime (claude, codex, http) implements, and the prompt helper two of them share.

/**
 * @typedef {{name: string, description: string, schema: object, call: (args: object) => Promise<string>}} BrainTool
 *   A tool offered to a brain (read files, delegate_<agent>). `call` returns the text the model sees.
 *
 * @typedef {{kind: 'delta', text: string} | {kind: 'tool', name: string, args: object} | {kind: 'status', text: string}} RunEvent
 *
 * @typedef {object} RunOptions
 * @property {string} cwd            project folder
 * @property {string} prompt         this turn's user text
 * @property {{role: 'user'|'assistant', content: string}[]} history   earlier turns (ignored when resumeId continues a session that has them)
 * @property {string} instructions   system prompt / agent instructions
 * @property {string} model          '' = the runtime's default
 * @property {'autonomous'|'approvals'|'readonly'} mode   effective mode (stricter of project and agent)
 * @property {string[]} [approve]    approval classes asked for in 'approvals' mode
 * @property {BrainTool[]} [tools]   brain tools; agents get their runtime's own tools instead
 * @property {string[]} [agentTools]  agent runs: the runtime's tools to offer (claude: SDK tool names); empty = runtime default
 * @property {string|null} [resumeId] session/thread to continue
 * @property {AbortSignal} [signal]
 * @property {(e: RunEvent) => void} onEvent
 * @property {(req: {cls: string, detail: string}) => Promise<boolean>} [ask]   approvals; resolves false = denied
 *
 * @typedef {{text: string, resumeId: string|null, files?: string[]}} RunResult
 *
 * @typedef {{run: (o: RunOptions) => Promise<RunResult>}} Runtime
 *
 * Errors are RpcError (store.mjs) with a code: needs_key, needs_signin, not_installed, cancelled, http_<status>.
 */

/** The prompt for a run that starts without a session: the chat so far, then this turn. */
export const withHistory = (history, prompt) => history.length
  ? `Conversation so far:\n${history.map(h => `${h.role === 'user' ? 'User' : 'Assistant'}: ${h.content}`).join('\n')}\n\n${prompt}`
  : prompt;
