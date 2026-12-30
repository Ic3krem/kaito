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
  t = t.replace(/&lt;br\s*\/?&gt;/gi, '<br>') // the one tag models write for a new line in a table cell
    .replace(/\*\*((?:[^*\n]|\*(?!\*))+)\*\*/g, '<strong>$1</strong>')
    .replace(/(^|[\s(])\*([^*\n]+)\*(?=$|[\s.,;:!?)])/g, '$1<em>$2</em>')
    // https only; the URL is escaped already, so it cannot hold a quote that ends the attribute
    .replace(/\[([^\]\n]+)\]\((https:\/\/[^\s)]+)\)/g, '<a href="$2" target="_blank" rel="noopener noreferrer">$1</a>');
  return t.replace(/\u0000(\d+)\u0000/g, (_, i) => `<code>${codes[i]}</code>`);
}

const BULLET = /^\s*([-*+•]|\d{1,9}[.)])\s+(.*)$/;
const RULE = /^\s*([-*_])(\s*\1){2,}\s*$/;
const QUOTE = /^\s*&gt; ?/; // the text is escaped already
const FENCE = /^(\s*)(`{3,}|~{3,})\s*([\w+#.-]*)[^`]*$/;
const HEAD = /^\s*(#{1,6})\s+(.*?)\s*#*$/;
const DEEP = 8; // lists and quotes nested deeper than this stay plain text

const indent = l => l.match(/^\s*/)[0].replace(/\t/g, '    ').length;
const cells = l => l.trim().replace(/^\|/, '').replace(/(^|[^\\])\|$/, '$1').split(/(?<!\\)\|/).map(c => c.trim().replace(/\\\|/g, '|'));
const isTable = (l, next) => l.includes('|') && !!next?.includes('-') && cells(next).every(c => /^:?-+:?$/.test(c)) && cells(next).length === cells(l).length;

/** A markdown subset: fences, headings, tables, quotes, nested lists with check boxes, dividers, paragraphs. */
export function markdown(src) {
  return blocks(escape(src).replace(/\u0000/g, '').split(/\r?\n/), 0);
}

function blocks(lines, depth) {
  const out = [];
  let para = [];
  const flush = () => { if (para.length) out.push(`<p>${para.map(inline).join('<br>')}</p>`); para = []; };
  for (let i = 0; i < lines.length; i++) {
    const l = lines[i];
    let m;
    if (!l.trim()) flush();
    else if (m = l.match(FENCE)) {
      flush();
      const body = [], end = new RegExp(`^\\s*${m[2][0]}{${m[2].length},}\\s*$`), pad = new RegExp(`^ {0,${m[1].length}}`);
      while (++i < lines.length && !end.test(lines[i])) body.push(lines[i].replace(pad, ''));
      out.push(`<pre><code${m[3] ? ` class="lang-${m[3]}"` : ''}>${body.join('\n')}</code></pre>`);
    } else if (m = l.match(HEAD)) {
      flush();
      const tag = m[1].length < 3 ? 'h3' : 'h4'; // two sizes are enough in a chat
      out.push(`<${tag}>${inline(m[2])}</${tag}>`);
    } else if (isTable(l, lines[i + 1])) {
      flush();
      const side = cells(lines[i + 1]).map(c => c.endsWith(':') ? (c[0] === ':' ? ' class="mid"' : ' class="end"') : '');
      const row = (r, tag) => { const c = cells(r); return `<tr>${side.map((s, n) => `<${tag}${s}>${inline(c[n] ?? '')}</${tag}>`).join('')}</tr>`; };
      const head = row(l, 'th'), body = [];
      for (i++; lines[i + 1]?.includes('|'); i++) body.push(row(lines[i + 1], 'td'));
      out.push(`<div class="table"><table><thead>${head}</thead><tbody>${body.join('')}</tbody></table></div>`);
    } else if (RULE.test(l)) { flush(); out.push('<hr>'); }
    else if (depth < DEEP && QUOTE.test(l)) {
      flush();
      const body = [l.replace(QUOTE, '')];
      while (QUOTE.test(lines[i + 1] ?? '')) body.push(lines[++i].replace(QUOTE, ''));
      out.push(`<blockquote>${blocks(body, depth + 1)}</blockquote>`);
    } else if (depth < DEEP && (m = l.match(BULLET))) { flush(); i = list(lines, i, m, depth, out) - 1; }
    else para.push(l);
  }
  flush();
  return out.join('');
}

/** One list from line `i` on; returns the line after it. A blank line between items does not end it. */
function list(lines, i, first, depth, out) {
  const numbered = m => /\d/.test(m[1]), ol = numbered(first), base = indent(lines[i]), items = [];
  const sibling = l => { const m = l.match(BULLET); return m && indent(l) < base + 2 && numbered(m) === ol && !RULE.test(l) ? m : null; };
  for (let m = first; m;) {
    const body = [m[2].replace(/^\[ \]\s/, '☐ ').replace(/^\[x\]\s/i, '☑ ')];
    const pad = new RegExp(`^(?:\\t| {0,${base + m[1].length + 1}})`);
    for (i++; i < lines.length; i++) {
      let n = i;
      while (n < lines.length && !lines[n].trim()) n++;
      if (n === lines.length || indent(lines[n]) <= base || sibling(lines[n])) { if (sibling(lines[n] ?? '')) i = n; break; }
      for (; i < n; i++) body.push('');
      body.push(lines[i].replace(pad, ''));
    }
    items.push(`<li>${blocks(body, depth + 1).replace(/^<p>(.*?)<\/p>/, '$1')}</li>`);
    m = i < lines.length ? sibling(lines[i]) : null;
  }
  const start = ol ? parseInt(first[1], 10) : 1; // a list that goes on after a code block keeps its numbers
  out.push(ol ? `<ol${start === 1 ? '' : ` start="${start}"`}>${items.join('')}</ol>` : `<ul>${items.join('')}</ul>`);
  return i;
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
