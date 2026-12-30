// Starter skills: short ways of working added to every agent's instructions. The texts are in skills\*.md.
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { readJson, writeJson, RpcError } from './store.mjs';

const DIR = path.join(path.dirname(fileURLToPath(import.meta.url)), 'skills');
const SKILLS = [
  { id: 'plan-first', name: 'Plan first', about: 'Agrees on what you want before building it.', from: 'Superpowers', on: true },
  { id: 'find-the-cause', name: 'Find the real cause', about: 'Looks for why something broke before fixing it.', from: 'Superpowers', on: true },
  { id: 'check-first', name: 'Check before saying done', about: 'Runs a check and shows the result.', from: 'Superpowers', on: true },
  { id: 'keep-it-simple', name: 'Keep it simple', about: 'Does the whole job with as little new code as possible.', from: 'Ponytail', on: true },
  { id: 'short-answers', name: 'Short answers', about: 'Drops filler words and keeps every fact.', from: 'Caveman', on: false },
];
const LINKS = [{ id: 'rea', name: 'Look inside apps', about: 'Studies how finished programs work. Needs its own install.', from: 'REA', url: 'https://github.com/morluto/rea' }];

export function openSkills(file) {
  const set = () => readJson(file, {});
  const list = () => { const s = set(); return [...SKILLS.map(k => ({ ...k, on: s[k.id] ?? k.on })), ...LINKS]; };
  return {
    list,
    set(id, on) {
      if (!SKILLS.some(k => k.id === id) || typeof on !== 'boolean') throw new RpcError('bad_request', 'skill');
      writeJson(file, { ...set(), [id]: on });
    },
    text: () => list().filter(k => k.on).map(k => fs.readFileSync(path.join(DIR, `${k.id}.md`), 'utf8').trim()).join('\n\n'),
  };
}
