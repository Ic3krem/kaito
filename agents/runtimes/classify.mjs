// Approval classes shared by the runtimes: edit, command, install, git, outside, network.
import path from 'node:path';

export const READ_TOOLS = ['Read', 'Grep', 'Glob'];
export const SHELLS = ['Bash', 'PowerShell'];
const INSTALL = /\b(npm|pnpm|yarn|pip|pip3|cargo|dotnet|winget|choco|brew)\s+(i|install|add)\b/;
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
  if (SHELLS.includes(name)) {
    return commandClass(String(input?.command ?? ''));
  }
  return 'command';
}

/**
 * Class of a shell command line: install, git or command. Only a label for the question: a command line can hide any
 * kind of action, so the runtimes ask before every command as soon as one kind is ticked.
 */
export function commandClass(cmd) {
  return INSTALL.test(cmd) ? 'install' : GIT.test(cmd) ? 'git' : 'command';
}
