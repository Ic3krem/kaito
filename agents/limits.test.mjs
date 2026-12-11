import test from 'node:test';
import assert from 'node:assert/strict';
import { agyUsageBars, claudeItem, codexItem, antigravityBars, parseLanguageServer, windowLabel } from './limits.mjs';

test('claude: both windows, plan capitalised', () => {
  const i = claudeItem({ subscription_type: 'team', rate_limits_available: true, rate_limits: { five_hour: { utilization: 20.4, resets_at: '2026-12-10T20:59:59.944561+00:00' }, seven_day: { utilization: 19 } } });
  assert.equal(i.status, 'ok'); assert.equal(i.plan, 'Team');
  assert.deepEqual(i.bars.map(b => [b.label, b.pct]), [['5-hour', 20], ['Weekly', 19]]);
  assert.equal(i.bars[0].resets, Date.parse('2026-12-10T20:59:59.944Z')); assert.equal(i.bars[1].resets, null);
});
test('claude: limits not offered is off, never 0%', () => {
  const i = claudeItem({ rate_limits_available: false });
  assert.equal(i.status, 'off'); assert.equal(i.bars.length, 0);
});
test('codex: primary/secondary windows from the app-server reply', () => {
  const i = codexItem({ account: { type: 'chatgpt', planType: 'team' } },
    { rateLimits: { planType: 'team', primary: { usedPercent: 7, windowDurationMins: 300, resetsAt: 1796940866 }, secondary: { usedPercent: 35, windowDurationMins: 10080, resetsAt: 1797527666 } } });
  assert.equal(i.status, 'ok'); assert.equal(i.plan, 'Team');
  assert.deepEqual(i.bars.map(b => [b.label, b.pct]), [['5-hour', 7], ['Weekly', 35]]);
  assert.equal(i.bars[0].resets, 1796940866000);
});
test('codex: api-key login has no plan limits', () => {
  assert.equal(codexItem({ account: { type: 'apiKey' } }, null).status, 'off');
});
test('codex: reply without windows is an error, not 0%', () => {
  const i = codexItem({ account: { type: 'chatgpt' } }, { rateLimits: {} });
  assert.equal(i.status, 'error'); assert.equal(i.bars.length, 0);
});
test('window labels', () => { assert.equal(windowLabel(300), '5-hour'); assert.equal(windowLabel(10080), 'Weekly'); assert.equal(windowLabel(1440), '1-day'); });
test('antigravity: nested quotas, two closest to the limit', () => {
  const reply = { userStatus: { cascadeModelConfigData: { clientModelConfigs: [
    { label: 'Gemini 3 Pro', quotaInfo: { remainingFraction: 0.4, resetTime: '2026-12-11T10:00:00Z' } },
    { label: 'Gemini 3 Flash', quotaInfo: { remainingFraction: 0.9 } },
    { label: 'Claude Sonnet', quotaInfo: { remainingFraction: 0.75 } }] } } };
  assert.deepEqual(antigravityBars(reply).map(b => [b.label, b.pct]), [['Gemini 3 Pro', 60], ['Claude Sonnet', 25]]);
});
test('antigravity: everything at 100% remaining counts as unknown', () => {
  assert.deepEqual(antigravityBars({ a: [{ label: 'x', quotaInfo: { remainingFraction: 1 } }] }), []);
});
test('antigravity: csrf token from the language server command line', () => {
  assert.deepEqual(parseLanguageServer('language_server_windows_x64.exe --app_data_dir antigravity --csrf_token abc-123 --x 1'), { antigravity: true, csrf: 'abc-123' });
  assert.equal(parseLanguageServer('language_server.exe --app_data_dir windsurf').antigravity, false);
});

test('agy /usage: weekly bucket as used %, reset in ms', () => {
  const r = { status: 'SUCCESS', num_turns: 0, usage: { total_tokens: 0 }, command: { name: 'usage', data: { groups: [
    { name: 'Gemini Models', buckets: [{ window: 'weekly', remaining_fraction: 0.965, reset_time: '2026-12-17T17:34:08Z' }] }] } } };
  assert.deepEqual(agyUsageBars(r), [{ label: 'Weekly', pct: 4, resets: Date.parse('2026-12-17T17:34:08Z') }]);
});
test('agy /usage: a reply that ran a model turn is rejected', () => {
  assert.equal(agyUsageBars({ num_turns: 1, usage: { total_tokens: 46485 }, response: 'It looks like...' }), null);
});
