// Chat window: talks to kaito-core over its WebSocket (port + token from the URL hash, put there by kaito.exe).
import { errorText } from './errors.mjs';
import { escape, markdown, renderMessage, renderStep, mentionMatches } from './render.mjs';

const hash = new URLSearchParams(location.hash.slice(1));
const $ = id => document.getElementById(id);
const BRAINS = {
  claude: { runtime: 'claude' }, codex: { runtime: 'codex' },
  openai: { runtime: 'http', provider: 'openai' }, gemini: { runtime: 'http', provider: 'gemini' },
  openrouter: { runtime: 'http', provider: 'openrouter' }, ollama: { runtime: 'http', provider: 'ollama' },
};

let ws, seq = 0, agents = [], projects = [], chatId = null, running = false, readonly = false, pick = 0, sent = null, fresh = false; // fresh: no project yet
const pending = new Map();
const live = { text: '', el: null }; // the streaming brain answer of the current run

function call(type, data = {}) {
  return new Promise((ok, fail) => {
    if (ws?.readyState !== 1) return fail(new Error('offline'));
    const id = `c${++seq}`;
    pending.set(id, { ok, fail });
    ws.send(JSON.stringify({ v: 1, id, type, token: hash.get('token'), data }));
  });
}

function status(text) { $('status').textContent = text ?? ''; $('status').hidden = !text; }
const why = e => errorText(e?.message ?? e);

function connect() {
  ws = new WebSocket(`ws://127.0.0.1:${Number(hash.get('port'))}/`);
  ws.onopen = async () => {
    status();
    try { await call('hello', { role: 'ui' }); await load(); } catch (e) { status(why(e)); }
  };
  ws.onmessage = m => {
    const msg = JSON.parse(m.data);
    if (msg.type === 'reply') {
      const p = pending.get(msg.id); pending.delete(msg.id);
      if (p) msg.ok ? p.ok(msg.data ?? {}) : p.fail(new Error(msg.error?.code ?? msg.error ?? 'error'));
    } else if (msg.type === 'event') onEvent(msg.name, msg.data ?? {});
  };
  ws.onclose = () => {
    for (const p of pending.values()) p.fail(new Error('offline'));
    pending.clear();
    status('Kaito is not running. Reconnecting…');
    setTimeout(connect, 2000);
  };
}

async function load() {
  [{ projects }, { agents }] = await Promise.all([call('projects.list'), call('agents.list')]);
  const sel = $('project');
  sel.innerHTML = projects.map(p => `<option value="${escape(p.id)}">${escape(p.name)}</option>`).join('');
  fresh = !projects.length;
  if (fresh) { chatId = null; status('Type to start: Kaito makes a project called General and asks before it acts. Or add your own under Team → Projects.'); setRunning(false); return; }
  const last = localStorage.getItem('project');
  sel.value = projects.some(p => p.id === last) ? last : projects[0].id;
  const want = hash.get('chat'); // the chat the notch was showing
  if (!want || !await showChat(want)) await openProject(sel.value);
  const ask = hash.get('ask');
  if (ask) { history.replaceState(null, '', location.pathname + '#port=' + hash.get('port') + '&token=' + hash.get('token')); hash.delete('ask'); $('text').value = ask; send(); }
}

function setProject(id) {
  localStorage.setItem('project', id);
  const p = projects.find(x => x.id === id);
  $('project').value = id;
  $('mode').textContent = { readonly: 'Look only', autonomous: 'Go ahead — not confined' }[p.mode] ?? 'Ask me first';
  $('mode').className = p.mode;
}

/** Show one chat by id (from the notch). False when it or its project is gone. */
async function showChat(id) {
  try {
    const { chat } = await call('chat.open', { chatId: id });
    if (!projects.some(p => p.id === chat.projectId)) return false;
    setProject(chat.projectId);
    chatId = id;
    await openChat();
    return true;
  } catch { return false; }
}

async function openProject(id) {
  setProject(id);
  const { chats } = await call('chat.list', { projectId: id });
  chatId = chats[0]?.id ?? (await call('chat.create', { projectId: id })).chatId;
  await openChat();
}

async function openChat() {
  const r = await call('chat.open', { chatId });
  readonly = r.readonly;
  const brain = r.lead ?? r.brain ?? r.project?.brain ?? { runtime: 'claude' };
  $('brain').value = Object.keys(BRAINS).find(k => BRAINS[k].runtime === brain.runtime && (BRAINS[k].provider ?? '') === (brain.provider ?? (brain.runtime === 'http' ? 'openai' : ''))) ?? 'claude';
  $('model').value = brain.model ?? '';
  $('log').innerHTML = earlier(r.from) + r.events.map(renderMessage).join('');
  live.el = null;
  const { running: runs } = await call('chat.running');
  setRunning(runs.some(x => x.chatId === chatId));
  status(readonly ? errorText(r.reason) + ' This chat is read-only.' : null);
  scroll(true);
}

// a long chat arrives in parts: this button at the top loads the one before
const earlier = from => from ? `<button id="earlier" data-before="${Number(from)}">Show earlier messages</button>` : '';
async function showEarlier(b) {
  b.disabled = true;
  const id = chatId, l = $('log');
  try {
    const r = await call('chat.open', { chatId: id, before: Number(b.dataset.before) });
    if (id !== chatId) return; // another chat was opened meanwhile
    const below = l.scrollHeight - l.scrollTop;
    b.outerHTML = earlier(r.from) + r.events.map(renderMessage).join('');
    l.scrollTop = l.scrollHeight - below; // keep the message being read in place
  } catch (e) { b.disabled = false; status(why(e)); }
}

function setRunning(on) {
  running = on;
  $('stop').hidden = !on;
  $('send').disabled = on || readonly || !(chatId || fresh);
  $('text').disabled = readonly || !(chatId || fresh);
  for (const id of ['newchat', 'brain', 'model']) $(id).disabled = fresh; // they need a project
}

function scroll(force) {
  const l = $('log');
  if (force || l.scrollHeight - l.scrollTop - l.clientHeight < 120) l.scrollTop = l.scrollHeight;
}

function append(html) { $('log').insertAdjacentHTML('beforeend', html); scroll(); }

function onEvent(name, d) {
  if (name === 'settings.changed' && d.ai === false) { status(errorText('ai_off')); setRunning(false); return; }
  if (name === 'settings.changed' && d.ai === true) { setTimeout(() => load().catch(e => status(why(e))), 1500); return; }
  if (name.startsWith('approval.')) return approvals(name, d);
  if (d.chatId !== chatId) return;
  switch (name) {
    case 'chat.user': // ours is on screen already; one typed in the notch is not
      if (sent === d.text) sent = null; else { append(renderMessage({ kind: 'user', text: d.text })); setRunning(true); }
      break;
    case 'chat.delta':
      if (!live.el) { live.text = ''; append('<div class="msg kaito live"></div>'); live.el = $('log').lastElementChild; }
      live.text += d.text; live.el.innerHTML = markdown(live.text); scroll();
      break;
    case 'chat.step': {
      const old = document.querySelector(`[data-step="${CSS.escape(d.stepId)}"]`);
      if (d.delta) { // streaming agent output: append text to the open card only
        if (old) { const b = old.querySelector('.stream') ?? old.querySelector('.body').appendChild(Object.assign(document.createElement('pre'), { className: 'stream' })); b.textContent += d.delta; scroll(); }
        break;
      }
      const prev = old?.querySelector('.stream')?.textContent;
      const html = renderStep(d);
      if (old) { old.outerHTML = html; } else append(html);
      if (prev && d.status === 'running') document.querySelector(`[data-step="${CSS.escape(d.stepId)}"] .body`).appendChild(Object.assign(document.createElement('pre'), { className: 'stream', textContent: prev }));
      break;
    }
    case 'chat.assistant':
      if (live.el) { live.el.outerHTML = renderMessage({ kind: 'assistant', text: d.text }); live.el = null; } else append(renderMessage({ kind: 'assistant', ...d }));
      break;
    case 'chat.error': append(renderMessage({ kind: 'error', ...d })); break;
    case 'chat.done': live.el = null; setRunning(false); break;
  }
}

// Approvals for this window's chat, answered here or in the notch.
function approvals(name, d) {
  if (name === 'approval.cleared') return document.querySelector(`[data-ap="${CSS.escape(d.id)}"]`)?.remove();
  if (d.chatId !== chatId) return;
  append(`<div class="ap" data-ap="${escape(d.id)}"><b>${escape(d.agent)}</b> wants to ${escape(d.cls)}: <code>${escape(d.detail)}</code>`
    + ` <button data-allow="1">Allow</button> <button data-allow="0">Deny</button></div>`);
}

async function send() {
  const text = $('text').value.trim();
  if (!text || running || readonly || !(chatId || fresh)) return;
  $('text').value = ''; hideMentions();
  append(renderMessage({ kind: 'user', text }));
  setRunning(true); scroll(true);
  if (fresh) return sendFirst(text);
  sent = text;
  try { await call('chat.send', { chatId, text }); } catch (e) { sent = null; append(renderMessage({ kind: 'error', error: why(e) })); setRunning(false); }
}

// The first message ever: kaito-agents makes the project and the chat (rpc.mjs ask), as it does for the notch.
async function sendFirst(text) {
  try {
    hash.set('chat', (await call('chat.ask', { text })).chatId);
    await load(); // shows that chat, with the message and what came since
  } catch (e) { $('log').innerHTML = ''; $('text').value = text; setRunning(false); status(why(e)); } finally { hash.delete('chat'); }
}

// @ autocomplete
function showMentions() {
  const list = mentionMatches($('text').value.slice(0, $('text').selectionStart), agents);
  const m = $('mentions');
  if (!list.length) return hideMentions();
  pick = Math.min(pick, list.length - 1);
  m.innerHTML = list.map((a, i) => `<li data-slug="${escape(a.slug)}" class="${i === pick ? 'on' : ''}"><b>@${escape(a.slug)}</b> ${escape(a.goodAt ?? '')}</li>`).join('');
  m.hidden = false;
}
function hideMentions() { $('mentions').hidden = true; pick = 0; }
function takeMention(slug) {
  const t = $('text'), at = t.selectionStart, before = t.value.slice(0, at).replace(/@[a-z0-9_]*$/i, `@${slug} `);
  t.value = before + t.value.slice(at); t.selectionStart = t.selectionEnd = before.length; hideMentions(); t.focus();
}

$('project').onchange = e => openProject(e.target.value).catch(err => status(why(err)));
$('newchat').onclick = async () => { try { chatId = (await call('chat.create', { projectId: $('project').value })).chatId; await openChat(); } catch (e) { status(why(e)); } };
const setBrain = () => call('chat.setBrain', { chatId, brain: { ...BRAINS[$('brain').value], model: $('model').value.trim() } }).catch(e => status(why(e)));
$('brain').onchange = setBrain;
$('model').onchange = setBrain;
$('send').onclick = send;
$('stop').onclick = () => call('chat.cancel', { chatId }).catch(e => status(why(e)));
$('log').onclick = e => {
  if (e.target.id === 'earlier') return void showEarlier(e.target);
  const b = e.target.closest('[data-allow]'), ap = e.target.closest('[data-ap]');
  if (b && ap) call('approval.answer', { id: ap.dataset.ap, allow: b.dataset.allow === '1' }).then(() => ap.remove(), err => status(why(err)));
};
$('mentions').onmousedown = e => { const li = e.target.closest('li'); if (li) { e.preventDefault(); takeMention(li.dataset.slug); } };
$('text').oninput = showMentions;
$('text').onkeydown = e => {
  const open = !$('mentions').hidden, n = $('mentions').children.length;
  if (open && (e.key === 'ArrowDown' || e.key === 'ArrowUp')) { e.preventDefault(); pick = (pick + (e.key === 'ArrowDown' ? 1 : n - 1)) % n; showMentions(); }
  else if (open && (e.key === 'Enter' || e.key === 'Tab')) { e.preventDefault(); takeMention($('mentions').children[pick].dataset.slug); }
  else if (open && e.key === 'Escape') hideMentions();
  else if (e.key === 'Enter' && !e.shiftKey) { e.preventDefault(); send(); }
};

// While the window is open Kaito posts here (src/chat/win.rs, mac.rs): text to send, or {chat} to show
const message = m => {
  if (m?.chat) return void showChat(m.chat);
  if (typeof m === 'string' && m.trim()) { $('text').value = m; send(); }
};
window.chrome?.webview?.addEventListener('message', e => message(e.data));
window.kaitoMessage = message;

setRunning(false);
connect();
