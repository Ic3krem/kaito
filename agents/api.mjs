// Local HTTP API for workflows: ask one project's agents and listen, with a per-project key.
// Loopback only. It holds a port only while at least one key exists; the port is remembered and reused when still free.
// A key can ask and listen in its project and nothing else. API runs are in auto mode (see orchestrator.send).
import crypto from 'node:crypto';
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';
import { RpcError, readJson, writeJson } from './store.mjs';

const MAX_BODY = 1024 * 1024;
const REPLAYED = ['user', 'step', 'assistant', 'error', 'done']; // what a late listener gets from the chat log
const STATUS = { bad_request: 400, not_found: 404, folder_missing: 409 };
const hash = key => crypto.createHash('sha256').update(key).digest('hex');
const pub = ({ hash: _, ...k }) => k;

/** dir = %APPDATA%\Kaito (api.json: {port, active} for scripts); keys live beside the projects, hashed. */
export function openApi({ dir, store, orchestrator }) {
  const keysFile = path.join(store.dir, 'apikeys.json'), infoFile = path.join(dir, 'api.json');
  const listeners = new Set(); // fn(kind, data) per waiting request
  let server = null;

  const all = () => readJson(keysFile, []);
  const status = () => ({ active: !!server, port: server ? server.address().port : 0 });

  const listen = port => new Promise((ok, fail) => {
    const s = http.createServer((req, res) => serve(req, res).catch(e => { console.error(e); res.destroy(); }));
    s.once('error', fail);
    s.listen(port, '127.0.0.1', () => ok(s));
  });

  /** Start when the first key exists, stop (and free the port) when the last one is gone. */
  async function sync() {
    const want = all().length > 0;
    if (want && !server) {
      const last = readJson(infoFile, {}).port;
      try { server = await listen(Number.isInteger(last) ? last : 0); }
      catch (e) { if (e.code !== 'EADDRINUSE' && e.code !== 'EACCES') throw e; server = await listen(0); }
      writeJson(infoFile, { port: server.address().port, active: true });
    } else if (!want && server) stop();
    return status();
  }

  function stop() {
    if (!server) return;
    const port = server.address().port;
    server.close(); server.closeAllConnections(); server = null;
    try { writeJson(infoFile, { port, active: false }); } catch { /* exiting: the port is free either way */ }
  }

  const keys = {
    list: () => all().map(pub),
    create({ projectId, name }) {
      store.projects.get(projectId);
      if (typeof name !== 'string' || !name.trim()) throw new RpcError('bad_request', 'name required');
      const key = 'kaito_' + crypto.randomBytes(24).toString('base64url');
      const k = { id: crypto.randomBytes(6).toString('hex'), name: name.trim().slice(0, 60), projectId, hash: hash(key), created: Date.now() };
      writeJson(keysFile, [...all(), k]);
      return { ...pub(k), key }; // the only time the key itself leaves this process
    },
    revoke(id) {
      const list = all();
      if (!list.some(k => k.id === id)) throw new RpcError('not_found');
      writeJson(keysFile, list.filter(k => k.id !== id));
    },
    removeProject(projectId) {
      const list = all();
      if (list.some(k => k.projectId === projectId)) writeJson(keysFile, list.filter(k => k.projectId !== projectId));
    },
  };

  function chatOf(key, chatId) { // the chat, only if it is in the key's project
    let meta = null;
    try { meta = store.chats.meta(chatId); } catch { /* bad id or no such file */ }
    if (meta?.projectId !== key.projectId) throw new RpcError('not_found');
    return meta;
  }

  function body(req) {
    return new Promise((ok, fail) => {
      const parts = []; let size = 0;
      // too big: answer 413 and let the rest drain unread (destroying the socket here would lose the reply)
      req.on('data', c => { size += c.length; if (size > MAX_BODY) { parts.length = 0; fail(new RpcError('too_big')); } else parts.push(c); });
      req.on('end', () => { try { ok(JSON.parse(Buffer.concat(parts).toString('utf8') || '{}')); } catch { fail(new RpcError('bad_request', 'body must be JSON')); } });
      req.on('error', fail);
    });
  }

  async function serve(req, res) {
    const json = (code, value) => { res.writeHead(code, { 'content-type': 'application/json' }); res.end(JSON.stringify(value)); };
    try {
      if (req.headers.origin) return json(403, { error: 'forbidden' }); // browsers always send Origin: no web page may call this
      const url = new URL(req.url, 'http://kaito');
      if (req.method === 'GET' && url.pathname === '/v1/health') return json(200, { ok: true });
      const m = /^Bearer (kaito_[\w-]+)$/.exec(req.headers.authorization ?? '');
      const key = m && all().find(k => k.hash === hash(m[1]));
      if (!key) return json(401, { error: 'bad_key' });

      if (req.method === 'POST' && url.pathname === '/v1/ask') return await ask(key, await body(req), res, json);
      const ev = /^\/v1\/chats\/([a-f0-9]{12})\/events$/.exec(url.pathname);
      if (req.method === 'GET' && ev) return events(key, ev[1], res);
      json(404, { error: 'not_found' });
    } catch (e) {
      if (!(e instanceof RpcError)) { console.error(e); return json(500, { error: 'error' }); }
      if (e.code === 'too_big') { res.writeHead(413, { 'content-type': 'application/json', connection: 'close' }); return res.end('{"error":"too_big"}'); }
      json(STATUS[e.code] ?? 500, { error: e.code });
    }
  }

  async function ask(key, d, res, json) {
    if (d === null || typeof d !== 'object') throw new RpcError('bad_request');
    const chatId = d.chatId ? chatOf(key, d.chatId).id : store.chats.create(key.projectId);
    // listen from before the send: a fast run can finish before send() returns its runId
    const seen = []; let wake = () => {};
    const on = (kind, data) => { if (data?.chatId === chatId) { seen.push([kind, data]); wake(); } };
    listeners.add(on);
    res.on('close', () => wake());
    try {
      const { runId, queued } = await orchestrator.send(chatId, d.text, { auto: true });
      if (d.wait === false) return json(202, { chatId, runId, queued });
      const of = kind => seen.find(([k, e]) => k === kind && e.runId === runId)?.[1];
      while (!of('done') && !res.destroyed) await new Promise(r => { wake = r; });
      if (res.destroyed) return; // the caller left; the run goes on and stays in the chat log
      const done = of('done');
      json(200, { chatId, runId, ok: done.ok, text: of('assistant')?.text ?? '', ...(done.ok ? {} : { error: done.error ?? 'error', message: of('error')?.text ?? '' }) });
    } finally { listeners.delete(on); }
  }

  function events(key, chatId, res) {
    chatOf(key, chatId);
    res.writeHead(200, { 'content-type': 'text/event-stream', 'cache-control': 'no-store' });
    const write = (kind, data) => res.write(`event: ${kind}\ndata: ${JSON.stringify(data)}\n\n`);
    for (const e of store.chats.read(chatId)) if (REPLAYED.includes(e.kind)) write(e.kind, e);
    const on = (kind, data) => { if (data?.chatId === chatId) write(kind, data); };
    listeners.add(on);
    res.on('close', () => listeners.delete(on));
  }

  return {
    keys, sync, stop, status,
    /** Every event kaito-agents emits passes here; chat.user arrives as kind "user", like in the chat log. */
    publish(name, data) { const kind = name.replace(/^chat\./, ''); for (const fn of [...listeners]) fn(kind, data); },
  };
}
