// Real engine, normal viewer clicks, using a fresh initialized game setup.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import path from 'node:path';
import { chromium } from 'playwright';
const engine = createRequire(import.meta.url)(process.env.CLASH_WASM || '../.engine/server.js');
const dist = process.env.CLASH_VIEWER_DIR || new URL('../dist/', import.meta.url).pathname;

async function freshArchitectState() {
  const raw = await engine.init(2, [], { civilization: 'Random' }, 'great-architect-smoke', {});
  const seat = engine.currentPlayer(raw);
  const state = JSON.parse(raw);
  const player = state.players[seat];
  player.civilization = 'Rome';
  player.advances = ['Farming', 'Mining', 'Engineering'];
  player.action_cards = [155];
  player.wonder_cards = ['Pyramids'];
  player.resources = { food: 7, wood: 7, ore: 7, ideas: 7, gold: 7, mood_tokens: 7, culture_tokens: 7 };
  player.resource_limit = { ...player.resources };
  const secondPos = state.map.tiles.find(
    ([pos, terrain]) =>
      terrain !== 'Water' &&
      !state.players.some((p) => (p.cities || []).some((c) => c.position === pos)),
  )[0];
  player.cities[0].mood_state = 'Happy';
  player.cities.push({ mood_state: 'Angry', position: secondPos });
  state.actions_left = 3;
  return { state, seat };
}

const browser = await chromium.launch({
  headless: true,
  args: ['--use-gl=angle', '--use-angle=swiftshader'],
});
try {
  for (const width of [1400, 390]) {
    let { state, seat } = await freshArchitectState();
    const page = await browser.newPage({ viewport: { width, height: 900 } });
    const errors = [],
      moves = [];
    page.on('pageerror', (error) => errors.push(error.message));
    await page.exposeFunction('applyMove', async (action) => {
      const parsed = typeof action === 'string' ? JSON.parse(action) : action;
      state = JSON.parse(engine.tryMove(JSON.stringify(state), JSON.stringify(parsed), seat));
      moves.push(parsed);
      await page.evaluate((raw) => host.emit('state', raw), engine.stripSecret(JSON.stringify(state), seat));
    });
    await page.route('**/*', async (route) => {
      const url = new URL(route.request().url());
      if (url.hostname !== 'clash.test') return route.abort();
      if (url.pathname === '/')
        return route.fulfill({
          contentType: 'text/html',
          body: '<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><div id="app"></div><script src="/viewer.js"></script>',
        });
      return route.fulfill({
        contentType: url.pathname.endsWith('.wasm') ? 'application/wasm' : 'text/javascript',
        body: await readFile(path.join(dist, url.pathname)),
      });
    });
    await page.goto('http://clash.test/');
    await page.evaluate(
      ({ raw, seat }) => {
        window.host = clash3d.launch('#app');
        host.on('move', (action) => window.applyMove(action));
        host.emit('player', { index: seat });
        host.emit('preferences', { sound: false });
        host.emit('state', raw);
      },
      { raw: engine.stripSecret(JSON.stringify(state), seat), seat },
    );
    await page.getByRole('button', { name: /^Wonders:/ }).click();
    await page.getByRole('button', { name: 'Use Great Architect', exact: true }).click();
    const pay = page.locator('.decision-panel').getByRole('button', { name: /^Pay / });
    await pay.waitFor();
    assert.equal(state.actions_left, 2);
    await pay.click();
    await page.waitForFunction(() => !document.querySelector('.decision-panel'));
    assert.equal(moves.length, 2);
    assert.equal(state.actions_left, 2);
    assert.ok(state.players[seat].wonders_built.includes('Pyramids'));
    assert.ok(!state.players[seat].action_cards.includes(155));
    assert.equal(await page.getByRole('alert').count(), 0);
    assert.deepEqual(errors, []);
    await page.screenshot({ path: `/tmp/clash-architect-new-${width}.png` });
    console.log(`${width}px new Architect costs one action: real payment and wonder verified`);
    await page.close();
  }
} finally {
  await browser.close();
}
