// The agent board: one card per hand-off, moved by what really happens in a run, never by what an agent writes.
// States: todo (waiting its turn), working, needs (your answer), failed, done (the agent says so), checked (you say so).
import { readJson, writeJson, RpcError } from './store.mjs';

const KEEP = 100;
const OPEN = ['todo', 'working', 'needs'];

export function openBoard(file, notify = () => {}, now = Date.now) {
  // what was running when Kaito last closed did not finish
  let cards = readJson(file, []).filter(c => c.state !== 'todo').map(c => OPEN.includes(c.state) ? { ...c, state: 'failed', note: 'Kaito closed before it finished' } : c);
  const save = () => {
    cards = [...cards.filter(c => OPEN.includes(c.state)), ...cards.filter(c => !OPEN.includes(c.state)).sort((a, b) => b.at - a.at).slice(0, KEEP)];
    writeJson(file, cards);
    notify(cards);
  };
  return {
    list: () => cards,
    add(card) { cards.push({ files: 0, tests: false, note: '', ...card, title: String(card.title ?? '').split('\n', 1)[0].slice(0, 120), at: now() }); save(); },
    update(id, change) {
      const c = cards.find(x => x.id === id);
      if (!c || Object.keys(change).every(k => c[k] === change[k])) return;
      Object.assign(c, change, { at: now() });
      save();
    },
    drop(id) { cards = cards.filter(c => c.id !== id); save(); },
    /** Only the person at the PC marks a card as checked, and can take that back. */
    check(id, on = true) {
      const c = cards.find(x => x.id === id);
      if (!c) throw new RpcError('not_found');
      if (c.state !== (on ? 'done' : 'checked')) throw new RpcError('bad_request', 'only finished cards can be checked');
      c.state = on ? 'checked' : 'done';
      save();
    },
    clear() { cards = cards.filter(c => OPEN.includes(c.state)); save(); },
    /** For the lead: what is open or went wrong in this project, and the last finished cards. */
    text(projectId) {
      const mine = cards.filter(c => c.projectId === projectId);
      return [...mine.filter(c => OPEN.includes(c.state)), ...mine.filter(c => !OPEN.includes(c.state)).slice(0, 8)]
        .map(c => `- [${c.state === 'done' ? 'says done' : c.state}] ${c.title} (${c.agent || 'waiting'})${c.note ? `: ${c.note}` : ''}`).join('\n');
    },
  };
}
