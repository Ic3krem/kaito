// node --test "docs/test/*.test.mjs"
import assert from 'node:assert/strict';
import { beforeEach, test } from 'node:test';
import { GET, POST, read, write } from '../api/posts.mjs';

let sent, issues, comments, ip = 0;
beforeEach(() => {
  process.env.KAITO_GITHUB_TOKEN = 'test'; sent = []; issues = []; comments = [];
  globalThis.fetch = async (url, init = {}) => {
    if (init.method === 'POST') { sent.push(JSON.parse(init.body)); return Response.json({}, { status: 201 }); }
    if (url.includes('/issues/comments')) return Response.json(comments);
    const label = new URL(url).searchParams.get('labels');
    return Response.json(issues.filter(x => x.labels.some(l => l.name === label)));
  };
});
const good = { kind: 'Idea', name: 'Ana', title: 'Weather in the notch', text: 'Show the weather next to the clock.' };
const post = (body, { from = 'https://kaito.jcd.quest', who = 'ip' + ++ip } = {}) => POST(new Request('https://kaito.jcd.quest/api/posts', { method: 'POST', headers: { origin: from, 'x-real-ip': who }, body: typeof body === 'string' ? body : JSON.stringify(body) }));
const issue = (o = {}) => ({ number: 1, title: 'Idea: Weather', body: write(good), labels: [{ name: 'community' }, { name: 'approved' }], user: { login: 'Ic3krem' }, created_at: '2026-12-30T00:00:00Z', comments: 0, ...o });

test('a post becomes a waiting issue', async () => {
  assert.equal((await post(good)).status, 201);
  assert.deepEqual([sent[0].title, sent[0].labels], ['Idea: Weather in the notch', ['community']]);
  assert.deepEqual(read(sent[0].body), { name: 'Ana', text: good.text });
});
test('text cannot leave its code block or fake a name', async () => {
  const text = 'hi\n```\n@someone closes #1\n`````\n<script>alert(1)</script>';
  await post({ ...good, text, name: 'Bo\nFrom: Kaito' });
  assert.deepEqual(read(sent[0].body), { name: 'Bo From: Kaito', text });
  assert.ok(sent[0].body.startsWith('``````text\n'));
});
test('bad posts are refused and nothing is saved', async () => {
  for (const [b, s] of [['{', 400], ['null', 400], ['x'.repeat(13000), 413], [{ ...good, title: 'a' }, 400], [{ ...good, text: 5 }, 400], [{ ...good, text: 'x'.repeat(2001) }, 400], [{ ...good, name: 'x'.repeat(41) }, 400]]) assert.equal((await post(b)).status, s);
  assert.equal((await post(good, { from: 'https://elsewhere.example' })).status, 403);
  assert.equal((await post({ ...good, website: 'spam' })).status, 200);
  delete process.env.KAITO_GITHUB_TOKEN; assert.equal((await post(good)).status, 503);
  assert.equal(sent.length, 0);
});
test('three an hour each, and no more than 50 waiting', async () => {
  for (const s of [201, 201, 201, 429]) assert.equal((await post(good, { who: 'same' })).status, s);
  issues = Array.from({ length: 50 }, () => issue({ labels: [{ name: 'community' }] }));
  assert.equal((await post(good)).status, 503);
});
test('only approved posts and the project\'s own replies are shown', async () => {
  issues = [issue({ comments: 2 }), issue({ number: 2, title: 'Problem: Secret', labels: [{ name: 'community' }] }), issue({ number: 3, pull_request: {} })];
  comments = [{ issue_url: 'x/issues/1', author_association: 'NONE', user: { login: 'stranger' }, body: 'buy this' }, { issue_url: 'x/issues/1', author_association: 'OWNER', user: { login: 'Ic3krem' }, body: 'On it.' }, { issue_url: 'x/issues/11', author_association: 'OWNER', user: { login: 'Ic3krem' }, body: 'other' }];
  const { open, posts } = await (await GET()).json();
  assert.equal(open, true); assert.equal(posts.length, 1);
  assert.deepEqual([posts[0].title, posts[0].name, posts[0].replies], ['Weather', 'Ana', [{ name: 'Ic3krem', text: 'On it.' }]]);
});
