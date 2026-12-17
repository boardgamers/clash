// Production viewer/controller and rebuilt WASM with a synthetic local transport.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { chromium } from 'playwright';
const require = createRequire(import.meta.url);
const engine = require(process.env.CLASH_WASM || '../.engine/server.js');
const fixture = require('../../server/tests/test_games/incidents/pirates_spawn.outcome3.json');
const move = (game, action, player) => JSON.parse(engine.tryMove(JSON.stringify(game), JSON.stringify(action), player));
const browser = await chromium.launch({ headless: true, args: ['--use-gl=angle', '--use-angle=swiftshader'] });
try {
  for (const width of [1400, 390]) {
    const page = await browser.newPage({ viewport: { width, height: 900 } });
    const errors = [], sent = [];
    page.on('pageerror', error => errors.push(error.message));
    let state = structuredClone(fixture);
    state.events.shift(); // Normal round, not the fixture's nested status prompt.
    state.players[0].resources = { food: 1 }; // Paying the last resource serializes as no resources field.
    state.players[1].resources = { food: 2 };
    // The incident fixture omits the other NPC; the full viewer queries both.
    state.players.push({ id: 3, civilization: 'Barbarians', next_unit_id: 0 });
    state = move(state, { Response: { Payment: [{ food: 1 }] } }, 0);
    const planning = JSON.parse(engine.webPlanning(engine.stripSecret(JSON.stringify(state), 0), 0));
    assert.equal(planning.label, 'Pirate raid');
    const collect = { Playing: { Collect: { city_position: 'A1', collections: [{ position: 'A1', pile: { food: 1 }, times: 1 }], action_type: 'Collect' } } };
    assert.equal(state.players[0].resources, undefined, 'engine omits the empty live pile');
    const initialFood = state.players[0].resources?.food ?? 0;
    const emit = () => page.evaluate(raw => host.emit('state', raw), engine.stripSecret(JSON.stringify(state), 0));
    await page.exposeFunction('applyMove', async action => {
      sent.push(JSON.parse(action));
      state = move(state, JSON.parse(action), 0);
      await emit();
    });
    await page.route('**/*', async route => {
      const url = new URL(route.request().url());
      if (url.hostname !== 'clash.test') return route.abort();
      if (url.pathname === '/') return route.fulfill({ contentType: 'text/html', body: '<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><div id="app"></div><script src="/viewer.js"></script>' });
      if (!['/viewer.js', '/server_bg.wasm'].includes(url.pathname)) return route.abort();
      const hosted = process.env.CLASH_VIEWER_URL;
      const body = hosted ? Buffer.from(await (await fetch(new URL(url.pathname.slice(1), hosted))).arrayBuffer()) : await readFile(new URL('../dist' + url.pathname, import.meta.url));
      return route.fulfill({ contentType: url.pathname.endsWith('.wasm') ? 'application/wasm' : 'text/javascript', body });
    });
    await page.goto('http://clash.test/');
    await page.evaluate(() => {
      window.host = clash3d.launch('#app');
      host.on('move', action => window.applyMove(action));
      host.emit('player', { index: 0 });
      host.emit('preferences', { sound: false, reducedMotion: true });
    });
    await emit();
    await page.getByText('Pirate raid', { exact: true }).waitFor();
    const resourceBar = page.locator('.resource-bar');
    assert.equal(await resourceBar.locator('[aria-label*="Unavailable"]').count(), 0);
    assert.equal(await resourceBar.locator('.resource strong').count(), 7);
    assert.deepEqual(await resourceBar.locator('.resource strong').evaluateAll(elements => elements.map(el => el.childNodes[0].textContent)), Array(7).fill('0'), 'empty live balances show zero during pirates');
    state = move(state, { QueueMoves: { key: planning.key, actions: [collect], waiting: false } }, 0);
    await emit();
    await page.waitForFunction(() => document.querySelector('.concurrent-choice-row')?.textContent?.includes('1 queued'));
    assert.match(await page.locator('.concurrent-choice-row').innerText(), /1 queued/);
    await page.getByRole('button', { name: 'Wait for choice', exact: true }).click();
    assert.deepEqual(sent, [{ QueueMoves: { key: planning.key, actions: [collect], waiting: true } }]);
    assert.equal(state.players[0].resources?.food ?? 0, initialFood);
    state = move(state, { Response: { Payment: [{ food: 1 }] } }, 1);
    await emit();
    assert.equal(state.action_plan, undefined);
    assert.equal(state.players[0].resources.food, initialFood + 1);
    assert.deepEqual(errors, []);
    await page.close();
    console.log(`${width}px pirate Wait and replay verified`);
  }
} finally {
  await browser.close();
}
