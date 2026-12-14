// Real production controller, viewer and WASM; only the platform transport is local.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { chromium } from 'playwright';
const { battle, placeSettler, engine, move, planning } = createRequire(import.meta.url)('../../scripts/postcombat-queue-fixture.cjs');
const browser = await chromium.launch({ headless: true, args: ['--use-gl=angle', '--use-angle=swiftshader'] });
try {
  const mobile = process.env.CLASH_MOBILE === '1';
  const page = await browser.newPage({ viewport: mobile ? { width: 390, height: 844 } : { width: 1400, height: 900 }, isMobile: mobile, hasTouch: mobile });
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  let state = battle('win', false, game => {
    // The combat unit fixture omits NPCs; the full viewer expects both seats.
    game.players.push({ id: 2, civilization: 'Barbarians', next_unit_id: 0 },
      { id: 3, civilization: 'Pirates', next_unit_id: 0 });
  });
  const key = planning(state).key;
  state = move(state, { QueueMoves: { key, actions: [{ Movement: 'Stop' }], waiting: false } }, 0);
  const sent = [];
  const emit = () => page.evaluate(raw => host.emit('state', raw), engine.stripSecret(JSON.stringify(state), 0));
  await page.exposeFunction('applyMove', async action => {
    sent.push(JSON.parse(action));
    state = JSON.parse(engine.tryMove(JSON.stringify(state), action, 0));
    await emit();
  });
  await page.route('**/*', async route => {
    const path = new URL(route.request().url()).pathname;
    if (path === '/') return route.fulfill({ contentType: 'text/html', body: '<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><div id="app"></div><script src="/viewer.js"></script>' });
    if (!['/viewer.js', '/server_bg.wasm'].includes(path)) return route.abort();
    const hosted = process.env.CLASH_VIEWER_URL;
    const body = hosted
      ? Buffer.from(await (await fetch(new URL(path.slice(1), hosted))).arrayBuffer())
      : await readFile(new URL('../dist' + path, import.meta.url));
    return route.fulfill({ contentType: path.endsWith('.wasm') ? 'application/wasm' : 'text/javascript', body });
  });
  await page.goto('http://clash.test/');
  assert.deepEqual(errors, []);
  await page.evaluate(() => {
    window.host = clash3d.launch('#app');
    host.on('move', action => window.applyMove(action));
    host.emit('player', { index: 0 });
    host.emit('theme', { dark: true });
    host.emit('preferences', { sound: false, reducedMotion: true });
  });
  await emit();
  // Modern battles offer the defender's objective inside CombatEnd, *before*
  // Place Settler. The private queue and key survive both handoffs.
  assert.equal(state.events.length, 2);
  assert.ok(state.events[0].event_type.CombatEnd);
  assert.ok(state.events[1].event_type.SelectObjectives);
  await page.getByText('Choosing an objective', { exact: true }).waitFor();
  assert.match(await page.locator('.concurrent-choice-row').innerText(), /1 queued/);
  assert.equal(planning(state).key, key);
  await page.getByRole('button', { name: 'Wait for choice', exact: true }).click();
  await page.waitForFunction(() => !document.querySelector('.concurrent-choice-row'));
  assert.equal(sent.length, 1);
  assert.deepEqual(sent[0], { QueueMoves: { key, actions: [{ Movement: 'Stop' }], waiting: true } });
  assert.equal(state.state.Movement.movement_actions_left, 2);
  state = move(state, { Response: { SelectHandCards: [{ ObjectiveCard: 27 }] } }, 1);
  assert.ok(state.events.at(-1).event_type.CombatEnd);
  assert.equal(planning(state).key, key);
  assert.equal((state.players[1].units ?? []).some(unit => unit.position === 'B1' && unit.unit_type === 'Settler'), false);
  await emit();
  // Explicit Wait hides the planning row; the public waiting banner remains.
  await page.getByText('Place a settler after losing a city', { exact: true }).waitFor();
  assert.equal(await page.locator('.concurrent-choice-row').count(), 0);
  state = placeSettler(state);
  await emit();
  assert.equal(state.state, 'Playing');
  assert.equal(state.action_plan, undefined);
  await page.screenshot({ path: process.env.CLASH_SCREENSHOT ?? '/tmp/clash-postcombat-queue.png' });
  // Verify private waiting hint when viewer has earned an instant objective and waits.
  let hintState = battle('win', false, game => {
    game.players.push({ id: 2, civilization: 'Barbarians', next_unit_id: 0 },
      { id: 3, civilization: 'Pirates', next_unit_id: 0 });
  });
  // Model an additional private earned opportunity while the defender is
  // answering the nested objective (seat 0 would otherwise answer first).
  hintState.players[0].objective_cards = [2]; // Conqueror
  hintState.players[0].objective_opportunities = ['Conqueror'];
  const hintKey = planning(hintState).key;
  hintState = move(hintState, { QueueMoves: { key: hintKey, actions: [], waiting: true } }, 0);
  await page.evaluate(raw => host.emit('state', raw), engine.stripSecret(JSON.stringify(hintState), 0));
  await page.locator('.waiting-objectives').waitFor();
  assert.equal((await page.locator('.waiting-objectives').innerText()).trim(), 'Objective ready: Conqueror');
  // Opponent never sees attacker's private ready objective hint.
  await page.evaluate(raw => { host.emit('player', { index: 1 }); host.emit('state', raw); }, engine.stripSecret(JSON.stringify(hintState), 1));
  await page.waitForTimeout(150);
  assert.equal(await page.locator('.waiting-objectives').count(), 0);

  assert.deepEqual(errors, []);
  console.log('Real queue UI: objective → settler retains key/action; Wait submits private plan; defender claim and placement precede Stop replay; private Objective ready hint shown only to owner.');
} finally {
  await browser.close();
}
