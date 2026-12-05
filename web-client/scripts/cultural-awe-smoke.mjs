// Real compiled viewer + WASM: authoritative Cultural Awe continuation and guards.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { chromium } from 'playwright';
const engine = createRequire(import.meta.url)('../.engine/server.js');
const base = JSON.parse(await readFile(new URL('../../server/tests/test_games/action_cards/cultural_takeover.json', import.meta.url), 'utf8'));
for (const npc of JSON.parse(await engine.init(2, [], {}, 'cultural-awe-ui', {})).players.slice(2))
  if (!base.players.some(p => p.civilization === npc.civilization)) base.players.push({ ...npc, id: base.players.length });
function fixture(card, japan = false) {
  const game = structuredClone(base);
  for (const p of game.players) { p.action_cards = []; p.objective_cards = []; }
  game.players[0].action_cards = [card];
  game.players[1].civilization = japan ? 'Japan' : 'Egypt';
  if (japan) { game.players[1].advances.push('Tactics'); game.players[1].action_cards = [1]; }
  game.dice_roll_outcomes = [10];
  return JSON.stringify(game);
}
const browser = await chromium.launch({ headless: true, args: ['--use-gl=angle', '--use-angle=swiftshader'] });
async function open(width, raw, seat = 0) {
  const page = await browser.newPage({ viewport: { width, height: 850 } });
  const errors = [];
  page.on('pageerror', e => errors.push(e.message));
  await page.route('**/*', async route => {
    const path = new URL(route.request().url()).pathname;
    if (path === '/') return route.fulfill({ contentType: 'text/html', body: '<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><div id="app"></div><script src="/viewer.js"></script>' });
    if (!['/viewer.js', '/server_bg.wasm'].includes(path)) return route.abort();
    return route.fulfill({ contentType: path.endsWith('.wasm') ? 'application/wasm' : 'text/javascript', body: await readFile(new URL('../dist' + path, import.meta.url)) });
  });
  await page.goto('http://clash.test/');
  await page.evaluate(({ raw, seat }) => {
    window.sent = [];
    window.host = clash3d.launch('#app');
    host.on('move', move => sent.push(move));
    host.emit('player', seat === null ? {} : { index: seat });
    host.emit('preferences', { sound: false, replayAutoplay: false });
    host.emit('state', raw);
  }, { raw: engine.stripSecret(raw, seat ?? undefined), seat });
  await page.locator('.resource-bar').waitFor();
  return { page, errors };
}
async function load(page, raw, seat = 0) {
  await page.evaluate(raw => host.emit('state', raw), engine.stripSecret(raw, seat ?? undefined));
  await page.waitForTimeout(100);
}
const sent = page => page.evaluate(() => sent.map(m => JSON.parse(m)));
async function play(page, card) {
  await page.getByRole('button', { name: /^Action cards: / }).click();
  await page.getByRole('button', { name: 'Play Cultural Awe', exact: true }).click();
  await page.waitForFunction(() => sent.length === 1);
  assert.deepEqual(await sent(page), [{ Playing: { ActionCard: card } }]);
  assert.equal(await page.locator('.influence-picker').count(), 0, 'prediction must not open the picker');
}
try {
  for (const width of [1400, 390]) {
    for (const card of [15, 16]) {
      let raw = fixture(card);
      const { page, errors } = await open(width, raw);
      await play(page, card);
      raw = engine.tryMove(raw, JSON.stringify({ Playing: { ActionCard: card } }), 0);
      await load(page, raw);
      const picker = page.locator('.influence-picker');
      await picker.waitFor();
      assert.match(await picker.innerText(), /Choose a highlighted hex/);
      const target = page.locator('.map-hit-target[data-position="B3"]');
      await target.waitFor();
      await target.press('Enter');
      await picker.locator('.influence-preview').waitFor();
      assert.match(await picker.locator('.influence-route').innerText(), /City center at B3/);
      await picker.getByRole('button', { name: 'Choose payment', exact: true }).click();
      await page.getByLabel('Influence payment method').waitFor();
      assert.deepEqual(await sent(page), [{ Playing: { ActionCard: card } }], 'selection/payment preview do not submit or roll');
      assert.equal(JSON.parse(raw).actions_left, 3);
      assert.equal(JSON.parse(raw).players[0].resources.culture_tokens, 7);
      assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
      await page.screenshot({ path: `/tmp/clash-cultural-awe-${width}-${card}.png` });
      await page.getByRole('button', { name: 'Close abilities', exact: true }).click();
      await load(page, raw);
      await load(page, JSON.stringify({ ...JSON.parse(raw), messages: ['A refreshed state'] }));
      assert.equal(await picker.count(), 0, 'refresh does not reopen a dismissed continuation');
      await page.evaluate(() => host.emit('replay:start'));
      await load(page, JSON.stringify({ ...JSON.parse(raw), messages: ['Replay refresh'] }));
      assert.equal(await picker.count(), 0, 'playback does not resume a live continuation');
      assert.deepEqual(errors, []);
      await page.close();
    }
    for (const cancel of [true, false]) {
      let raw = fixture(16, true);
      const { page, errors } = await open(width, raw);
      await play(page, 16);
      raw = engine.tryMove(raw, JSON.stringify({ Playing: { ActionCard: 16 } }), 0);
      assert.equal(engine.currentPlayer(raw), 1);
      await load(page, raw);
      assert.equal(await page.locator('.influence-picker').count(), 0, 'await Japan, not an already-resolved effect');
      raw = engine.tryMove(raw, JSON.stringify({ Response: { SelectHandCards: cancel ? [{ ActionCard: 1 }] : [] } }), 1);
      await load(page, raw);
      if (cancel) assert.equal(await page.locator('.influence-picker').count(), 0, 'Subterfuge cancelled the card');
      else await page.locator('.influence-picker').waitFor();
      assert.deepEqual(await sent(page), [{ Playing: { ActionCard: 16 } }]);
      assert.deepEqual(errors, []);
      await page.close();
    }
    const resolved = engine.tryMove(fixture(15), JSON.stringify({ Playing: { ActionCard: 15 } }), 0);
    for (const seat of [null, 1]) {
      const { page, errors } = await open(width, resolved, seat);
      assert.equal(await page.locator('.influence-picker').count(), 0, 'not the owner');
      assert.deepEqual(await sent(page), []);
      assert.deepEqual(errors, []);
      await page.close();
    }
    console.log(`${width}px: both cards open actual B3/source/payment selection only after authority; duplicate, replay, spectator/opponent and Subterfuge guards passed.`);
  }
} finally { await browser.close(); }
