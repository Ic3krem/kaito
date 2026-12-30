// Requests relayed by kaito-core from the notch / chat window. Returns the reply body or throws RpcError(code).
import fs from 'node:fs';
import { RpcError, CLASSES } from './store.mjs';

export { RpcError };

const folderOk = p => { try { return fs.statSync(p).isDirectory(); } catch { return false; } };

// ---- the notch's chat: it shows the tail of the last-used chat and asks without picking a project first
const TAIL = 12, SHORT = 4000; // messages and characters the notch gets; the chat window has the rest

function tail(events) {
  return events.filter(e => ['user', 'assistant', 'error', 'step'].includes(e.kind)).slice(-TAIL).map(e => ({
    kind: e.kind, text: e.kind === 'step' ? '' : String(e.text ?? '').slice(0, SHORT),
    ...(e.error ? { error: e.error } : {}),
    ...(e.kind === 'step' ? { stepId: e.stepId, agent: e.agent, status: e.status, files: (e.files ?? []).slice(0, 50) } : {}),
  }));
}

// A core message holds 1 MB (CoreServer.MaxMessage), so a long chat goes out in parts, newest first.
const PART = 700 * 1024;

/** The newest events before index `end` that fit one message (at least one), and where they start. */
function part(events, end = events.length) {
  let from = end;
  for (let size = 0; from > 0; from--) if ((size += Buffer.byteLength(JSON.stringify(events[from - 1]))) > PART && from < end) break;
  return { events: events.slice(from, end), from };
}

function latest({ store, orchestrator }) {
  const chat = store.chats.latest();
  if (!chat) return { chatId: null, project: '', events: [], runId: null };
  return {
    chatId: chat.id, project: store.projects.get(chat.projectId).name, events: tail(store.chats.read(chat.id)),
    runId: orchestrator.running().find(r => r.chatId === chat.id)?.runId ?? null,
  };
}

/** Send from the notch: to `chatId`, else the last-used chat. `fresh` starts a new chat in that chat's project. */
async function ask({ chatId, text, fresh }, { store, orchestrator }) {
  if (typeof text !== 'string' || !text.trim()) throw new RpcError('bad_request', 'empty message');
  const from = chatId ? store.chats.meta(chatId) : store.chats.latest();
  let projectId = from?.projectId;
  if (!projectId) {
    // first message ever: use the first project, or make one that asks before every kind of step
    const project = store.projects.list().find(p => folderOk(p.folder)) ?? store.projects.save({ name: 'General', mode: 'approvals', approve: CLASSES });
    projectId = project.id;
  }
  const id = from && !fresh ? from.id : store.chats.create(projectId);
  return { chatId: id, project: store.projects.get(projectId).name, ...await orchestrator.send(id, text) };
}

export async function handle(type, data = {}, { store, approvals, orchestrator, api, sessions, team, skills, board }) {
  switch (type) {
    case 'agents.sessions': return { aiSessions: sessions.read() };
    case 'projects.list': return { projects: store.projects.list() };
    case 'projects.save': return { project: store.projects.save(data) };
    case 'projects.remove': store.projects.remove(data.id); if (api) { api.keys.removeProject(data.id); await api.sync(); } return {};
    // HTTP API keys (api.mjs): the key itself is returned once, by create
    case 'projects.keys.list': return { apiKeys: api.keys.list(), api: api.status() };
    case 'projects.keys.create': { const created = api.keys.create(data); return { created, api: await api.sync() }; }
    case 'projects.keys.revoke': api.keys.revoke(data.id); return { api: await api.sync() };
    case 'agents.list': return team.reply();
    case 'agents.setTeam': store.team.setMode(data.mode, team.suggested()); return team.reply();
    case 'agents.skills': if (data.id) skills.set(data.id, data.on); return { skills: skills.list() };
    case 'agents.board': return { board: board.list() };
    case 'agents.board.check': board.check(data.id, data.on ?? true); return {};
    case 'agents.board.clear': board.clear(); return {};
    case 'agents.save': return { agent: store.agents.save(data) };
    case 'agents.remove': store.agents.remove(data.id); return {};
    case 'chat.list': return { chats: store.chats.list(data.projectId) };
    case 'chat.create': return { chatId: store.chats.create(data.projectId) };
    case 'chat.open': {
      const chat = store.chats.meta(data.chatId);
      if (!chat) throw new RpcError('not_found');
      const project = store.projects.list().find(p => p.id === chat.projectId);
      const reason = !project ? 'project_missing' : !folderOk(project.folder) ? 'folder_missing' : null;
      const all = store.chats.read(data.chatId);
      const before = Number.isInteger(data.before) ? Math.min(Math.max(data.before, 0), all.length) : all.length;
      return { chat, project: project ?? null, ...part(all, before), brain: all.findLast(e => e.kind === 'brain')?.brain ?? null, ...(project && orchestrator ? { lead: orchestrator.brainOf(data.chatId, project) } : {}), readonly: !!reason, ...(reason ? { reason } : {}) };
    }
    case 'chat.latest': return latest({ store, orchestrator });
    case 'chat.ask': return await ask(data, { store, orchestrator });
    case 'chat.send': return await orchestrator.send(data.chatId, data.text);
    case 'chat.cancel': orchestrator.cancel(data.chatId); return {};
    case 'chat.setBrain': return { brain: orchestrator.setBrain(data.chatId, data.brain) };
    case 'chat.running': return { running: orchestrator.running() };
    case 'approval.list': return { approvals: approvals.list() };
    case 'approval.answer':
      if (typeof data.allow !== 'boolean') throw new RpcError('bad_request');
      approvals.answer(data.id, data.allow); return {};
    default: throw new RpcError('unknown_type');
  }
}
