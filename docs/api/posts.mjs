// The Community board. A post is an issue in the Kaito repo, so there is no database: the label "approved" shows it on
// the site, closing it takes it down, and the owner's comments show as replies. Needs KAITO_GITHUB_TOKEN (Issues: write).
const api = 'https://api.github.com/repos/Ic3krem/kaito';
const token = () => process.env.KAITO_GITHUB_TOKEN;
const gh = async (path, init = {}) => {
  const r = await fetch(api + path, { ...init, signal: AbortSignal.timeout(8000), headers: { accept: 'application/vnd.github+json', 'user-agent': 'kaito-site', ...(token() && { authorization: 'Bearer ' + token() }) } });
  if (!r.ok) throw new Error('GitHub ' + r.status);
  return r.json();
};
const say = (status, error) => Response.json({ error }, { status, headers: { 'cache-control': 'no-store' } });
const clean = (v, lines) => typeof v !== 'string' ? '' : v.replace(/\r\n?/g, '\n').replace(lines ? /[^\P{C}\n]/gu : /\p{C}+/gu, lines ? '' : ' ').trim();
const has = (issue, label) => issue.labels.some(l => l.name === label);

// Written inside a code block, where GitHub notifies nobody and links nothing. The fence is longer than any in the text.
export function write({ name, text }) {
  const fence = '`'.repeat(Math.max(3, ...[...text.matchAll(/`+/g)].map(m => m[0].length + 1)));
  return `${fence}text\nFrom: ${name}\n\n${text}\n${fence}\n\nPosted on kaito.jcd.quest. Add the label **approved** to show it there; close this issue to take it down.`;
}
export function read(body) {
  const m = /^(`{3,})text\nFrom: (.*)\n\n([\s\S]*?)\n\1(?:\n|$)/.exec((body || '').replace(/\r\n/g, '\n'));
  return m && { name: m[2], text: m[3] };
}

export async function GET() {
  try {
    const list = (await gh('/issues?labels=approved&state=open&per_page=30')).filter(x => !x.pull_request);
    const notes = list.some(x => x.comments) ? await gh('/issues/comments?sort=created&direction=desc&per_page=100') : [];
    const posts = list.map(x => {
      const p = read(x.body) || { name: x.user.login, text: x.body || '' };
      return {
        kind: /^Problem:/i.test(x.title) ? 'Problem' : 'Idea', title: x.title.replace(/^(Idea|Problem):\s*/i, ''), name: p.name, text: p.text, at: x.created_at,
        // only the project's own answers: anyone can comment on a public issue
        replies: notes.filter(c => c.issue_url.endsWith('/issues/' + x.number) && ['OWNER', 'MEMBER', 'COLLABORATOR'].includes(c.author_association)).reverse().map(c => ({ name: c.user.login, text: c.body })),
      };
    });
    return Response.json({ open: !!token(), posts }, { headers: { 'cache-control': 'public, max-age=0, s-maxage=60, stale-while-revalidate=3600, stale-if-error=86400' } });
  } catch (e) { return say(502, e.message); }
}

// ponytail: counted per running copy of this function, so a determined sender can pass it; WAITING below is the hard stop.
const HOUR = 3600e3, PER_HOUR = 3, WAITING = 50, seen = new Map();
function tooMany(ip, now) {
  for (const [k, t] of seen) if (t.at(-1) < now - HOUR) seen.delete(k);
  const t = (seen.get(ip) || []).filter(x => x > now - HOUR);
  if (t.length >= PER_HOUR) return true;
  seen.set(ip, [...t, now]);
  return false;
}

export async function POST(req) {
  if (!token()) return say(503, 'Posting is not open yet.');
  if (req.headers.get('origin') !== new URL(req.url).origin) return say(403, 'Please post from the Kaito website.');
  const raw = await req.text();
  if (raw.length > 12000) return say(413, 'That is too long.');
  let b; try { b = JSON.parse(raw); } catch { return say(400, 'That did not arrive in one piece. Try again.'); }
  if (!b || typeof b !== 'object') return say(400, 'That did not arrive in one piece. Try again.');
  if (b.website) return Response.json({ ok: true }); // the hidden field: only programs fill it in
  const kind = b.kind === 'Problem' ? 'Problem' : 'Idea', name = clean(b.name) || 'Someone', title = clean(b.title), text = clean(b.text, true);
  if (name.length > 40) return say(400, 'Use a name of at most 40 characters.');
  if (title.length < 4 || title.length > 100) return say(400, 'Write a title of 4 to 100 characters.');
  if (text.length < 10 || text.length > 2000) return say(400, 'Write a message of 10 to 2,000 characters.');
  if (tooMany(req.headers.get('x-real-ip') || 'unknown', Date.now())) return say(429, 'You have posted 3 times this hour. Try again later.');
  try {
    const waiting = (await gh('/issues?labels=community&state=open&per_page=100')).filter(x => !has(x, 'approved')).length;
    if (waiting >= WAITING) return say(503, 'Many posts are waiting to be read. Try again in a day or two.');
    await gh('/issues', { method: 'POST', body: JSON.stringify({ title: `${kind}: ${title}`, body: write({ name, text }), labels: ['community'] }) });
    return Response.json({ ok: true }, { status: 201 });
  } catch (e) { console.error('post failed:', e.message); return say(502, 'It could not be saved. Your text is still here: try again in a minute.'); }
}
