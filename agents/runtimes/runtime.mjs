// The contract every runtime (claude, codex, http) implements. Types only; nothing runs here.

/**
 * @typedef {{name: string, description: string, schema: object, call: (args: object) => Promise<string>}} BrainTool
 *   A tool offered to a brain (read files, delegate_<agent>). `call` returns the text the model sees.
 *
 * @typedef {{kind: 'delta', text: string} | {kind: 'tool', name: string, args: object} | {kind: 'status', text: string}} RunEvent
 *
 * @typedef {object} RunOptions
 * @property {string} cwd            project folder
 * @property {string} prompt         this turn's user text
 * @property {{role: 'user'|'assistant', content: string}[]} history   earlier turns (runtimes with resumeId may ignore it)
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
export {};
