// Pure HTML builders for the chat window (no DOM, so node --test can run them).
// Every piece of model or user text is escaped before any markdown is applied.

import { errorText } from './errors.mjs';

const CUT = '…(cut)'; // agents/store.mjs cut(): the oldest text was dropped at 64 KB

export function escape(s) {
  return String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);
}

/** Inline markdown on already-escaped text: `code`, **bold**, *italic*, [text](https://…). */
function inline(t) {
  const codes = [];
  t = t.replace(/`([^`\n]+)`/g, (_, c) => `\u0000${codes.push(c) - 1}\u0000`);
  t = t.replace(/\*\*([^*\n]+)\*\*/g, '<strong>$1</strong>')
    .replace(/(^|[\s(])\*([^*\n]+)\*(?=$|[\s.,;:!?)])/g, '$1<em>$2</em>')
    // https only; the URL is escaped already, so it cannot hold a quote that ends the attribute
    .replace(/\[([^\]\n]+)\]\((https:\/\/[^\s)]+)\)/g, '<a href="$2" target="_blank" rel="noopener noreferrer">$1</a>');
  return t.replace(/\u0000(\d+)\u0000/g, (_, i) => `<code>${codes[i]}</code>`);
}

/** A small markdown subset: fences, #-headings, - and 1. lists, paragraphs. */
export function markdown(src) {
  const out = [];
  let list = null, para = [];
  const flushPara = () => { if (para.length) out.push(`<p>${para.map(inline).join('<br>')}</p>`); para = []; };
  const flushList = () => { if (list) out.push(`<${list.tag}>${list.items.map(i => `<li>${inline(i)}</li>`).join('')}</${list.tag}>`); list = null; };
  const lines = escape(src).split('\n');
  for (let i = 0; i < lines.length; i++) {
    const l = lines[i];
    const fence = l.match(/^```\s*([\w+-]*)\s*$/);
    if (fence) {
      flushPara(); flushList();
      const body = [];
      while (++i < lines.length && !/^```\s*$/.test(lines[i])) body.push(lines[i]);
      out.push(`<pre><code${fence[1] ? ` class="lang-${fence[1]}"` : ''}>${body.join('\n')}</code></pre>`);
      continue;
    }
    const h = l.match(/^#{1,6}\s+(.*)$/);
    const li = l.match(/^\s*(?:([-*])|(\d+)\.)\s+(.*)$/);
    if (h) { flushPara(); flushList(); out.push(`<h3>${inline(h[1])}</h3>`); }
    else if (li) {
      flushPara();
      const tag = li[1] ? 'ul' : 'ol';
      if (list?.tag !== tag) { flushList(); list = { tag, items: [] }; }
      list.items.push(li[3]);
    } else if (!l.trim()) { flushPara(); flushList(); }
    else { flushList(); para.push(l); }
  }
  flushPara(); flushList();
  return out.join('');
}

const STATUS = { running: 'working…', done: 'says done', failed: 'failed', cancelled: 'stopped' };

/** A delegate step card. Running cards stay open; finished ones fold. */
export function renderStep(s) {
  let text = s.text ?? '';
  const cutNote = text.startsWith(CUT) ? '<p class="cut">Earlier output was cut (64 KB limit); this is the end of it.</p>' : '';
  if (cutNote) text = text.slice(CUT.length);
  const files = s.files?.length ? `<ul class="files">${s.files.map(f => `<li>${escape(f)}</li>`).join('')}</ul>` : '';
  const err = s.error ? `<p class="err">${escape(errorText(s.error))}</p>` : '';
  const doing = s.status === 'running' ? `<p class="doing">${escape(s.tool ? `using ${s.tool}` : '')}</p>` : '';
  return `<details class="step ${escape(s.status)}" data-step="${escape(s.stepId)}"${s.status === 'running' ? ' open' : ''}>`
    + `<summary><b>${escape(s.agent)}</b> <span class="model">${escape(s.model ?? '')}</span> <span class="st">${escape(STATUS[s.status] ?? s.status)}</span>`
    + `<span class="task">${escape(s.task ?? '')}</span></summary>`
    + `<div class="body">${doing}${cutNote}${markdown(text)}${files}${err}</div></details>`;
}

/** One logged chat event (chats/<id>.jsonl line) as HTML; bookkeeping lines render as nothing. */
export function renderMessage(ev) {
  switch (ev.kind) {
    case 'user': return `<div class="msg user">${markdown(ev.text)}</div>`;
    case 'assistant': return `<div class="msg kaito">${markdown(ev.text)}</div>`;
    case 'step': return renderStep(ev);
    case 'error': return `<div class="msg error"><b>${escape(errorText(ev.error))}</b> ${escape(ev.text ?? '')}</div>`;
    case 'brain': return `<div class="note">Brain set to ${escape(ev.brain?.runtime)}${ev.brain?.model ? ` · ${escape(ev.brain.model)}` : ''}</div>`;
    default: return ''; // meta, resume, done
  }
}

/** Agents matching the @word being typed at the end of the composer text (case-insensitive prefix of the slug). */
export function mentionMatches(text, agents) {
  const m = String(text).match(/(?:^|\s)@([a-z0-9_]*)$/i);
  if (!m) return [];
  const p = m[1].toLowerCase();
  return agents.filter(a => a.slug.startsWith(p));
}
