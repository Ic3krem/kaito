import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import { escape, markdown, renderMessage, renderStep, mentionMatches } from './render.mjs';
import { errorText } from './errors.mjs';

test('escapes_html_in_model_text', () => {
  const h = renderMessage({ kind: 'assistant', text: '<img src=x onerror=alert(1)> & "q"' });
  assert.ok(!h.includes('<img'));
  assert.ok(h.includes('&lt;img src=x onerror=alert(1)&gt; &amp; &quot;q&quot;'));
  assert.equal(escape(`<a href='x'>`), '&lt;a href=&#39;x&#39;&gt;');
});

test('renders_code_fence', () => {
  const h = markdown('Run:\n```js\nconst a = 1 < 2;\n**not bold**\n```\nafter `x<y` **b**');
  assert.match(h, /<pre><code class="lang-js">const a = 1 &lt; 2;\n\*\*not bold\*\*<\/code><\/pre>/);
  assert.match(h, /<code>x&lt;y<\/code> <strong>b<\/strong>/);
  assert.match(markdown('# Title\n- one\n- two'), /<h3>Title<\/h3><ul><li>one<\/li><li>two<\/li><\/ul>/);
});

test('renders_structured_answers', () => {
  const eq = (md, html) => assert.equal(markdown(md), html);
  // a blank line or a code block between the steps keeps the numbers
  eq('1. a\n\n2. b', '<ol><li>a</li><li>b</li></ol>');
  eq('1. a\n```sh\nx\n```\n2. b', '<ol><li>a</li></ol><pre><code class="lang-sh">x</code></pre><ol start="2"><li>b</li></ol>');
  eq('1. a\n   ```sh\n   x\n\n     y\n   ```\n2. b', '<ol><li>a<pre><code class="lang-sh">x\n\n  y</code></pre></li><li>b</li></ol>');
  eq('- a\n  - b\n\t- c\n- [x] d\n- [ ] e\nend', '<ul><li>a<ul><li>b</li><li>c</li></ul></li><li>☑ d</li><li>☐ e</li></ul><p>end</p>');
  eq('- a\n\n  more\n\nend', '<ul><li>a<p>more</p></li></ul><p>end</p>');
  eq('| A | B |\n|---|--:|\n| **x** | 1<br>2 |\n| `a\\|b` |\nend', '<div class="table"><table><thead><tr><th>A</th><th class="end">B</th></tr></thead><tbody>'
    + '<tr><td><strong>x</strong></td><td class="end">1<br>2</td></tr><tr><td><code>a|b</code></td><td class="end"></td></tr></tbody></table></div><p>end</p>');
  eq('> a\n> - b\n\n---\n### T', '<blockquote><p>a</p><ul><li>b</li></ul></blockquote><hr><h4>T</h4>');
  eq('a | b\nc', '<p>a | b<br>c</p>'); // a pipe alone is not a table
  eq('**a *b* c** 2 * 3', '<p><strong>a <em>b</em> c</strong> 2 * 3</p>');
  // half-streamed and hostile input
  for (const t of ['| A | B |\n|--', '```', '1.', '- ', '>', '\u00000\u0000 `\u00000\u0000`', '> '.repeat(20000), '- '.repeat(20000), '**'.repeat(30000), '| a |\n|---|\n| <script> |']) assert.ok(!markdown(t).includes('<script'));
});

test('rejects_javascript_links', () => {
  assert.ok(!markdown('[x](javascript:alert(1))').includes('<a'));
  assert.ok(!markdown('[x](http://plain.example)').includes('<a'));
  assert.match(markdown('[docs](https://example.com/a?b=1&c=2)'), /<a href="https:\/\/example.com\/a\?b=1&amp;c=2" target="_blank" rel="noopener noreferrer">docs<\/a>/);
  assert.ok(!markdown('[x](https://e.com" onclick="y)').includes('onclick="'));
});

test('step_card_shows_cut_notice', () => {
  const h = renderStep({ stepId: 's1', agent: 'Coder', model: 'codex', status: 'done', task: 'fix <it>', text: '…(cut)tail', files: ['src/a.js', 'b <c>.txt'] });
  assert.match(h, /Earlier output was cut/);
  assert.ok(h.includes('tail') && !h.includes('…(cut)tail'));
  assert.ok(h.includes('fix &lt;it&gt;') && h.includes('b &lt;c&gt;.txt'));
  assert.match(h, /data-step="s1"/);
  assert.match(renderStep({ stepId: 's2', agent: 'Coder', status: 'running', task: 'x' }), /<details class="step running" data-step="s2" open>/);
});

test('mention_autocomplete_matches_prefix', () => {
  const agents = [{ name: 'Coder', slug: 'coder' }, { name: 'Code Reviewer', slug: 'code_reviewer' }, { name: 'Planner', slug: 'planner' }];
  assert.deepEqual(mentionMatches('ask @cod', agents).map(a => a.slug), ['coder', 'code_reviewer']);
  assert.deepEqual(mentionMatches('@P', agents).map(a => a.slug), ['planner']);
  assert.deepEqual(mentionMatches('@', agents).length, 3);
  assert.deepEqual(mentionMatches('mail me@cod', agents), []); // an @ inside a word is not a mention
  assert.deepEqual(mentionMatches('@coder done', agents), []); // only the word being typed
});

test('recorded_transcript_renders_without_throwing', () => {
  const lines = fs.readFileSync(new URL('./fixtures/transcript.jsonl', import.meta.url), 'utf8').split('\n').filter(Boolean).map(l => JSON.parse(l));
  const html = lines.map(renderMessage).join('');
  for (const s of ['Add a sum function', 'Coder', 'src/sum.js', 'needs an API key', '<pre><code']) assert.ok(html.includes(s), s);
  assert.ok(!html.includes('<script'));
});

test('errors_are_words_not_codes', () => {
  assert.ok(renderMessage({ kind: 'error', error: 'claude_error', text: '<b>' }).includes('<b>Claude stopped with an error.</b> &lt;b&gt;'));
  assert.ok(renderStep({ stepId: 's', agent: 'Coder', status: 'failed', error: 'needs_signin' }).includes('Sign in to this AI tool'));
  assert.equal(errorText('no_such_code'), 'Something went wrong (no_such_code). Try again.');
  assert.equal(errorText('constructor'), 'Something went wrong (constructor). Try again.');
  assert.equal(errorText("Can't do that."), "Can't do that."); // already a sentence
});
