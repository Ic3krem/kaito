// Release, star and activity numbers for the page. Vercel keeps the answer 10 minutes for everyone, so visitors do
// not run into GitHub's 60 requests an hour, and shows the last good one for a day when GitHub does not answer.
const api = 'https://api.github.com/repos/Ic3krem/kaito';
const get = async path => {
  const r = await fetch(api + path, { headers: { accept: 'application/vnd.github+json', 'user-agent': 'kaito-site' }, signal: AbortSignal.timeout(8000) });
  if (!r.ok) throw new Error('GitHub ' + r.status);
  return r.json();
};

export async function GET() {
  try {
    const [releases, repo, changes] = await Promise.all([get('/releases?per_page=100'), get(''), get('/pulls?state=closed&sort=updated&direction=desc&per_page=20')]);
    return Response.json({
      at: Date.now(),
      releases: releases.filter(x => !x.draft).map(x => ({ tag_name: x.tag_name, prerelease: x.prerelease, assets: x.assets.map(a => ({ name: a.name, download_count: a.download_count, browser_download_url: a.browser_download_url })) })),
      repo: { stargazers_count: repo.stargazers_count, forks_count: repo.forks_count },
      changes: changes.filter(x => x.merged_at).map(x => ({ html_url: x.html_url, title: x.title, user: { login: x.user.login }, merged_at: x.merged_at })),
    }, { headers: { 'cache-control': 'public, max-age=0, s-maxage=600, stale-while-revalidate=86400, stale-if-error=86400' } });
  } catch (e) {
    return Response.json({ error: String(e.message) }, { status: 502, headers: { 'cache-control': 'no-store' } });
  }
}
