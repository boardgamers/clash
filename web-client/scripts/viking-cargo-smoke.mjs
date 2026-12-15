// Synthetic legal cargo only. Production viewer/controller and actual WASM;
// no production saves, forced clicks, or private state repairs.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium } from 'playwright';
const root = fileURLToPath(new URL('..', import.meta.url));
const engine = createRequire(import.meta.url)(process.env.CLASH_WASM || '../.engine/server.js');
const viewer = process.env.CLASH_VIEWER_DIR || path.join(root, 'dist');
function pending(template, twoShips = false) {
  const game = structuredClone(template);
  [game.players[0], game.players[1]] = [game.players[1], game.players[0]];
  game.players.forEach((p, i) => (p.id = i));
  game.current_player_index = game.starting_player_index = 1;
  game.log[0].rounds[0].turns[0].turn_type.Player = 1;
  game.players[1].recruited_leaders = ['Ragnar'];
  game.players[1].units = [
    { id: 3, position: 'D2', unit_type: 'Ship' },
    { id: 4, position: 'D2', unit_type: { Leader: 'Ragnar' }, carrier_id: 3 },
    { id: 5, position: 'D2', unit_type: 'Infantry', carrier_id: 3 },
    ...(twoShips ? [{ id: 6, position: 'D2', unit_type: 'Ship' }] : []),
  ];
  if (twoShips) game.players[1].next_unit_id = 7;
  return engine.move(
    JSON.stringify(game),
    JSON.stringify({ Movement: { Move: { units: twoShips ? [3, 6] : [3], destination: 'C2', payment: {} } } }),
    1,
  );
}
const template = JSON.parse(
  await readFile(
    new URL('../../server/tests/test_games/civilizations/vikings/ship_construction.json', import.meta.url),
  ),
);
const browser = await chromium.launch({
  headless: true,
  args: ['--use-gl=angle', '--use-angle=swiftshader'],
});
try {
  for (const width of [1400, 390])
    for (const scenario of [
      { name: 'single Infantry', ships: [3], settlers: [] },
      { name: 'single Settler', ships: [3], settlers: [3] },
      { name: 'two Infantry', ships: [3, 6], settlers: [] },
      { name: 'mixed Settler/Infantry', ships: [3, 6], settlers: [3] },
    ]) {
      const mobile = width === 390;
      const context = await browser.newContext({ viewport: { width, height: 900 }, isMobile: mobile, hasTouch: mobile });
      const page = await context.newPage();
      const errors = [],
        sent = [];
      let raw = pending(template, scenario.ships.length === 2);
      page.on('pageerror', (error) => errors.push(error.message));
      const emit = () => page.evaluate((state) => host.emit('state', state), engine.stripSecret(raw, 1));
      await page.exposeFunction('applyMove', async (action) => {
        sent.push(JSON.parse(action));
        raw = engine.move(raw, action, 1);
        await emit();
      });
      await page.route('**/*', async (route) => {
        const name = new URL(route.request().url()).pathname;
        if (name === '/')
          return route.fulfill({
            contentType: 'text/html',
            body: '<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><div id="app"></div><script src="/viewer.js"></script>',
          });
        if (!['/viewer.js', '/server_bg.wasm'].includes(name)) return route.abort();
        return route.fulfill({
          contentType: name.endsWith('.wasm') ? 'application/wasm' : 'text/javascript',
          body: await readFile(path.join(viewer, name)),
        });
      });
      await page.goto('http://clash.test/');
      await page.waitForFunction(() => typeof window.clash3d !== 'undefined');
      assert.equal(await page.evaluate(() => navigator.maxTouchPoints > 0), mobile);
      await page.evaluate(() => {
        window.host = clash3d.launch('#app');
        host.on('move', (action) => window.applyMove(action));
        host.emit('player', { index: 1 });
        host.emit('preferences', { sound: false, reducedMotion: true });
      });
      await emit();
      assert.deepEqual(JSON.parse(raw).events[0].handler.request.SelectUnits.choices, scenario.ships);
      const summary = page.locator('.ship-conversion-outcome');
      if (scenario.ships.length === 1) {
        await page.getByText('Choose a unit type', { exact: true }).waitFor();
        for (const type of ['Infantry', 'Settler']) {
          assert.equal(await page.getByRole('button', { name: `Convert · ${type}`, exact: true }).isEnabled(), true);
        }
        assert.equal(await summary.count(), 0);
        assert.equal(await page.getByRole('button', { name: 'Skip', exact: true }).count(), 0);
        await page.getByRole('button', { name: `Convert · ${scenario.settlers.length ? 'Settler' : 'Infantry'}`, exact: true }).click();
        await page.getByText('Choose a unit type', { exact: true }).waitFor({ state: 'detached' });
      } else {
        const checkSummary = async (settlers) => {
          const expected = `${settlers} Settler ${2 - settlers} Infantry`;
          await page.waitForFunction(
            (text) => document.querySelector('.ship-conversion-outcome')?.textContent?.replace(/\s+/g, ' ').trim() === text,
            expected,
          );
          assert.equal((await summary.textContent()).replace(/\s+/g, ' ').trim(), expected);
        };
        await checkSummary(0);
        assert.equal(await page.getByRole('button', { name: 'Skip', exact: true }).count(), 0);
        const convert = page.locator('.decision-footer button.primary');
        assert.equal((await convert.textContent()).trim(), 'Convert');
        assert.equal(await page.getByRole('button', { name: 'Convert', exact: true }).isEnabled(), true);
        if (scenario.settlers.length) {
          const firstShip = page.locator('.unit-choice').first();
          assert.equal(await firstShip.getAttribute('aria-label'), 'Ship');
          await firstShip.click();
          assert.equal(await firstShip.getAttribute('aria-pressed'), 'true');
          await checkSummary(1);
          assert.equal((await convert.textContent()).trim(), 'Convert');
          assert.equal(await page.getByRole('button', { name: 'Convert', exact: true }).isEnabled(), true);
        }
        await page.getByRole('button', { name: 'Convert', exact: true }).click();
        await summary.waitFor({ state: 'detached' });
      }
      assert.deepEqual(sent, [{ Response: { SelectUnits: scenario.settlers } }]);
      const state = JSON.parse(raw);
      assert.deepEqual(state.players[1].units.map((u) => u.id), scenario.ships.length === 2 ? [3, 4, 5, 6] : [3, 4, 5]);
      assert.equal(state.players[1].units[0].unit_type, scenario.settlers.length ? 'Settler' : 'Infantry');
      assert.deepEqual(state.players[1].units[1].unit_type, { Leader: 'Ragnar' });
      assert.equal(state.players[1].units[2].unit_type, 'Infantry');
      if (scenario.ships.length === 2) assert.equal(state.players[1].units[3].unit_type, 'Infantry');
      assert.ok(state.players[1].units.every((u) => u.position === 'C2' && u.carrier_id == null));
      assert.equal(
        JSON.stringify(state.log).split('Unloaded 1 infantry and Ragnar Lodbrok from ships').length - 1,
        1,
      );
      assert.equal(state.state.Movement.movement_actions_left, 2);
      assert.deepEqual(state.state.Movement.moved_units, [...scenario.ships, 4, 5]);
      assert.equal(state.map.tiles.find(([position]) => position === 'C2')[1], 'Forest');
      assert.equal(state.players[1].units[0].movement_restrictions?.includes('Forest') ?? false, !scenario.settlers.length);
      assert.ok(state.players[1].units[1].movement_restrictions?.includes('Forest'), 'Ragnar is an army');
      assert.ok(state.players[1].units[2].movement_restrictions?.includes('Forest'), 'infantry cargo is an army');
      if (scenario.ships.length === 2)
        assert.ok(state.players[1].units[3].movement_restrictions?.includes('Forest'));
      assert.ok(state.players[1].units.every((u) => !u.movement_restrictions?.includes('Mountain')));
      assert.ok(!(state.events || []).length);
      assert.doesNotThrow(() => engine.webView(raw, 1));
      assert.doesNotMatch(
        (await page.locator('.toast').allTextContents()).join(' '),
        /error|panic|invalid|failed/i,
      );
      assert.deepEqual(errors, []);
      assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
      await context.close();
      console.log(`${width}px${mobile ? ' touch' : ''}: Ship Construction ${scenario.name}, leader cargo unloaded once; valid resumed state, no error toast.`);
    }
} finally {
  await browser.close();
}
