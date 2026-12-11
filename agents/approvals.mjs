// Pending approvals from every runtime. The notch and chat window show them; answers come back as approval.answer.
import crypto from 'node:crypto';
import { RpcError } from './store.mjs';

export function createApprovals(emit) {
  const pending = new Map(); // id -> {req, resolve}; Map keeps insertion order

  const settle = (id, allow) => {
    const p = pending.get(id);
    if (!p) throw new RpcError('not_found');
    pending.delete(id);
    emit('approval.cleared', { id, allow });
    p.resolve(allow);
  };

  return {
    ask({ chatId, agent, cls, detail }) {
      const req = { id: crypto.randomBytes(6).toString('hex'), chatId, agent, cls, detail };
      return new Promise(resolve => {
        pending.set(req.id, { req, resolve });
        emit('approval.request', req);
      });
    },
    answer: (id, allow) => settle(id, !!allow),
    list: () => [...pending.values()].map(p => p.req),
    denyChat(chatId) { for (const p of [...pending.values()]) if (p.req.chatId === chatId) settle(p.req.id, false); },
    denyAll() { for (const id of [...pending.keys()]) settle(id, false); },
  };
}
