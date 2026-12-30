// Makes docs/docs.html (https://kaito.jcd.quest/docs) from README.md, so the guide is written once.
// node tools/make-docs.mjs          write it
// node tools/make-docs.mjs --check  fail when it is not what the README says (CI)
import fs from 'node:fs';
import { escape, markdown } from '../chat/render.mjs';

const at = p => new URL(`../${p}`, import.meta.url);
const read = p => fs.readFileSync(at(p), 'utf8').replaceAll('\r\n', '\n');
const slug = t => t.toLowerCase().replace(/[^\w\s-]/g, '').trim().replace(/\s/g, '-'); // as GitHub does
const readme = read('README.md');
const guide = readme.slice(readme.indexOf('\n## Install'), readme.indexOf('\n## For developers'));

const ids = [];
let body = '', part = [], code = false;
const flush = () => { body += markdown(part.join('\n')); part = []; };
for (const l of guide.split('\n')) {
  if (l.startsWith('```')) code = !code;
  const head = !code && l.match(/^(##|###) (.+)$/), pic = !code && l.match(/^!\[(.+)\]\(docs\/(img\/[\w-]+\.png)\)$/);
  if (head) {
    flush();
    const id = slug(head[2]), h = head[1].length;
    if (ids.some(x => x.id === id)) throw new Error(`two headings make #${id}`);
    ids.push({ id, h, text: head[2] });
    body += `\n<h${h} id="${id}"><a href="#${id}">${escape(head[2])}</a></h${h}>\n`;
  } else if (pic) {
    flush();
    const png = fs.readFileSync(at(`docs/${pic[2]}`)); // width and height sit at fixed places in a PNG
    body += `\n<img src="${pic[2]}" width="${png.readUInt32BE(16)}" height="${png.readUInt32BE(20)}" loading="lazy" alt="${escape(pic[1])}">\n`;
  } else part.push(l);
}
flush();
body = body.replaceAll('<div class="table">', '<div class="table" tabindex="0" role="region" aria-label="Table">').replaceAll('<pre>', '<pre tabindex="0">');
for (const [, id] of body.matchAll(/href="#([^"]+)"/g)) if (!ids.some(x => x.id === id)) throw new Error(`no heading for #${id}`);

const top = ids.filter(x => x.h === 2).map(x => `<a href="#${x.id}">${escape(x.text)}</a>`).join('');
// the bar and the footer are the community page's
const site = read('docs/community.html');
const cut = (a, b) => { const i = site.indexOf(a), j = site.indexOf(b, i); if (i < 0 || j < 0) throw new Error(`community.html has no ${a}`); return site.slice(i, j + b.length); };
const nav = cut('<nav class="top"', '</nav>').replace(' aria-current="page"', '').replace('<a href="docs">', '<a href="docs" aria-current="page">');
const about = 'How to install and use Kaito, the free notch for Windows and Mac: shortcuts, calendar, tasks, AI agents, the workflow API, updates and fixes.';

const page = `<!doctype html>
<!-- Made from README.md by tools/make-docs.mjs. Change it there. -->
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Kaito docs: install, shortcuts, AI agents and fixes</title>
<meta name="description" content="${about}">
<link rel="canonical" href="https://kaito.jcd.quest/docs">
<meta property="og:type" content="article">
<meta property="og:site_name" content="Kaito">
<meta property="og:url" content="https://kaito.jcd.quest/docs">
<meta property="og:title" content="Kaito docs: install, shortcuts, AI agents and fixes">
<meta property="og:description" content="${about}">
<meta property="og:image" content="https://kaito.jcd.quest/img/kaito-intro.jpg">
<meta name="twitter:card" content="summary_large_image">
<link rel="icon" href="kaito.png">
<link rel="stylesheet" href="site.css">
<link rel="stylesheet" href="docs.css">
</head>
<body>

<div class="sky" aria-hidden="true"><i class="far"></i><i class="near"></i></div>

${nav}

<main class="wrap">
  <h1>Docs</h1>
  <p class="lead">Install Kaito, learn the shortcuts and set up your AI agents.</p>
  <div class="guide">
    <nav class="toc" aria-label="On this page">${top}</nav>
    <article>${body}</article>
  </div>
</main>

${cut('<footer>', '</footer>')}
</body>
</html>
`;

if (!process.argv.includes('--check')) fs.writeFileSync(at('docs/docs.html'), page);
else if (read('docs/docs.html') !== page) { console.error('docs/docs.html is old: run node tools/make-docs.mjs'); process.exit(1); }
