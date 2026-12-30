// What went wrong and what to do about it. The notch shows the same words: kaito-notch/src/ui/thread.rs ERRORS (its test compares them).
export const ERRORS = {
  needs_key: 'This model needs an API key: add it in the menu, AI connections.',
  needs_signin: 'Sign in to this AI tool on this computer first, then try again.',
  not_installed: 'The AI tool for this chat is not installed on this computer.',
  node_missing: "Kaito's AI needs Node.js 20 or newer. Install it from nodejs.org, then switch AI off and on in the menu.",
  unreachable: "Can't reach the model. Check your connection and try again.",
  folder_missing: "This project's folder is missing. Fix it in the menu, Agents.",
  claude_error: 'Claude stopped with an error.',
  codex_error: 'Codex stopped with an error.',
  stream_error: "The model's answer broke off. Try again.",
  http_401: 'The model refused the API key. Check it in the menu, AI connections.',
  http_403: 'The model refused the API key. Check it in the menu, AI connections.',
  http_429: 'The model is over its limit. Wait a little, then try again.',
};
const HERE = { // only the chat window meets these
  ai_off: 'AI is off. Switch it on in the Kaito menu.', offline: 'Kaito is not connected. Try again in a moment.',
  project_missing: "This chat's project was removed.", cancelled: 'Stopped.',
};

/** Words for an error code. Text that is already a sentence stays; a code nobody named is kept in brackets. */
export function errorText(code) {
  const c = String(code ?? '') || 'error';
  if (Object.hasOwn(ERRORS, c)) return ERRORS[c];
  if (Object.hasOwn(HERE, c)) return HERE[c];
  if (!/^\w+$/.test(c)) return c;
  return c === 'error' ? 'Something went wrong. Try again.' : `Something went wrong (${c}). Try again.`;
}
