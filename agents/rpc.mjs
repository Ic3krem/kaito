// Requests relayed by kaito-core from the notch / chat window. Returns the reply body or throws RpcError(code).
import fs from 'node:fs';
import { RpcError } from './store.mjs';

export { RpcError };

const folderOk = p => { try { return fs.statSync(p).isDirectory(); } catch { return false; } };

export async function handle(type, data = {}, { store, approvals, orchestrator }) {
  switch (type) {
    case 'projects.list': return { projects: store.projects.list() };
    case 'projects.save': return { project: store.projects.save(data) };
    case 'projects.remove': store.projects.remove(data.id); return {};
    case 'agents.list': return { agents: store.agents.list() };
    case 'agents.save': return { agent: store.agents.save(data) };
    case 'agents.remove': store.agents.remove(data.id); return {};
    case 'chat.list': return { chats: store.chats.list(data.projectId) };
    case 'chat.create': return { chatId: store.chats.create(data.projectId) };
    case 'chat.open': {
      const chat = store.chats.meta(data.chatId);
      if (!chat) throw new RpcError('not_found');
      const project = store.projects.list().find(p => p.id === chat.projectId);
      const reason = !project ? 'project_missing' : !folderOk(project.folder) ? 'folder_missing' : null;
      return { chat, project: project ?? null, events: store.chats.read(data.chatId), readonly: !!reason, ...(reason ? { reason } : {}) };
    }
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
