// The suggested team (Simple). A new model is one line in MODELS. Advanced uses the owner's own list (store.agents).
export const MODELS = {
  opus: { runtime: 'claude', model: 'claude-opus-5-6', label: 'Claude Opus 5.6' },
  fable: { runtime: 'claude', model: 'claude-fable-5-2', label: 'Claude Fable 5.2' },
  astra: { runtime: 'codex', model: 'gpt-6.3-astra', label: 'GPT-6.3 Astra' },
  neon: { runtime: 'agy', model: 'gemini-4-neon-high', label: 'Gemini Neon' },
  hydrogen: { runtime: 'agy', model: 'gemini-4-hydrogen-low', label: 'Gemini Hydrogen' },
};
const TOOL = { claude: 'Claude', codex: 'ChatGPT', agy: 'Gemini' };

const ROLES = [
  { slug: 'main', name: 'Main', about: 'Leads the team and builds.', goodAt: 'Builds: writes and changes files, runs commands and tests.', first: ['opus', 'astra'] },
  { slug: 'planner', name: 'Planner', about: 'Splits big jobs into steps.', goodAt: 'Breaks big jobs into clear steps and spots risks before building.', mode: 'readonly', first: ['astra', 'fable'] },
  { slug: 'researcher', name: 'Researcher', about: 'Finds and compares information.', goodAt: 'Searches the web and long documents, compares sources and names them.', mode: 'readonly', first: ['neon'] },
  { slug: 'helper', name: 'Quick helper', about: 'Small, simple tasks.', goodAt: 'Small, simple questions and look-ups that need no deep thinking.', mode: 'readonly', first: ['hydrogen'] },
];

/** The suggested team for the tools that are ready: ready = {claude, codex, agy} booleans. */
export function suggest(ready) {
  const pick = r => r.first.find(m => ready[MODELS[m].runtime]);
  const main = MODELS[pick(ROLES[0]) ?? 'opus'];
  return ROLES.map(({ first, ...r }) => {
    const want = MODELS[first[0]], got = MODELS[pick({ first })] ?? main;
    const note = got === want ? ready[want.runtime] ? `${TOOL[want.runtime]} is signed in` : `Sign in to ${TOOL[want.runtime]} to start`
      : `${TOOL[want.runtime]} is not signed in, so ${got.label} steps in for ${want.label}`;
    return { id: r.slug, ...r, ...got, auth: 'signin', instructions: '', tools: [], note, standin: got !== want || !ready[got.runtime],
      ...(got !== main ? { fallback: { ...main, auth: 'signin' } } : {}) };
  });
}

/** Which tools can be used now: installed, and the last limits reading does not say signed out. */
export function readyTools(find, items) {
  const signedIn = id => !/not signed in|not installed/i.test(items.get(id)?.note ?? '');
  return { claude: !!find.claude() && signedIn('claude'), codex: !!find.codex() && signedIn('codex'), agy: !!find.agy() && signedIn('antigravity') };
}
