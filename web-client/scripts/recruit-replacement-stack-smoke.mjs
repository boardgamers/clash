// Synthetic legal positions and armies; real production viewer/controller and WASM.
// Run after rebuilding the WASM bridge and `npm run build` in web-client.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium } from 'playwright';

const root = fileURLToPath(new URL('..', import.meta.url));
const engine = createRequire(import.meta.url)(process.env.CLASH_WASM || '../.engine/server.js');
const viewer = process.env.CLASH_VIEWER_DIR || path.join(root, 'dist');
let initial = await engine.init(2, [], { civilization: 'ChooseCivilization' }, 'recruit-replacement-stack-smoke', {});
for (const civilization of ['Rome', 'Greece'])
  initial = engine.tryMove(initial, JSON.stringify({ ChooseCivilization: civilization }), engine.currentPlayer(initial));
const template = JSON.parse(initial);
const seat = template.players.findIndex((player) => player.civilization === 'Rome');
const oldId = 40;
function setup(infantry) {
  const game = structuredClone(template);
  game.current_player_index = seat;
  const player = game.players[seat];
  const city = player.cities[0].position;
  player.cities[0].city_pieces = { market: seat, academy: seat };
  player.cities[0].mood_state = 'Neutral'; // Size 3, capacity 3.
  player.resources = { food: 7, wood: 7, ore: 7, mood_tokens: 7, culture_tokens: 7, gold: 7 };
  player.units = [
    { id: oldId, position: city, unit_type: { Leader: 'Caesar' } },
    ...Array.from({ length: infantry }, (_, n) => ({ id: oldId + n + 1, position: city, unit_type: 'Infantry' })),
  ];
  player.next_unit_id = oldId + infantry + 1;
  player.recruited_leaders = ['Caesar'];
  return JSON.stringify(game);
}
const browser = await chromium.launch({ headless: true, args: ['--use-gl=angle', '--use-angle=swiftshader'] });
try {
  for (const width of [1400, 390])
    for (const infantry of [2, 3]) {
      const mobile = width === 390;
      const context = await browser.newContext({
        viewport: { width, height: mobile ? 800 : 1000 }, isMobile: mobile, hasTouch: mobile,
      });
      const page = await context.newPage();
      let raw = setup(infantry);
      const city = JSON.parse(raw).players[seat].cities[0].position;
      const sent = [], errors = [];
      page.on('pageerror', (error) => errors.push(error.message));
      const emit = () => page.evaluate((state) => window.host.emit('state', state), engine.stripSecret(raw, seat));
      await page.exposeFunction('applyMove', async (action) => {
        sent.push(JSON.parse(action));
        raw = engine.move(raw, action, seat); // Reject invalid action rather than hiding it with tryMove.
        await emit();
      });
      await page.route('**/*', async (route) => {
        const name = new URL(route.request().url()).pathname;
        if (name === '/') return route.fulfill({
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
      await page.evaluate((seat) => {
        window.host = clash3d.launch('#app');
        host.on('move', (action) => window.applyMove(action));
        host.emit('player', { index: seat });
        host.emit('preferences', { sound: false, reducedMotion: true });
      }, seat);
      await emit();
      await page.getByRole('button', { name: 'Manage cities', exact: true }).click();
      await page.getByRole('button', { name: 'Recruit', exact: true }).click();
      const capacity = page.locator('.city-dialog-header');
      assert.match(await capacity.innerText(), /Capacity 3/);
      const leader = page.getByRole('button', { name: 'Select Sulla', exact: true });
      await leader.waitFor();
      assert.equal(await leader.isEnabled(), true, 'incoming leader is selectable despite the old leader in this city');
      await leader.click();
      assert.equal(await leader.getAttribute('aria-pressed'), 'true');
      assert.match(await page.locator('.leader-recruit [role=status]').innerText(), /permanently removes Gaius Julius Caesar/);
      const mixed = infantry === 2;
      if (mixed) {
        const add = page.getByRole('button', { name: 'Add Infantry', exact: true });
        assert.equal(await add.isEnabled(), true);
        await add.click();
        assert.match(await page.locator('.recruit-total strong').innerText(), /2 \/ 3 selected/);
      } else {
        assert.match(await page.locator('.recruit-total strong').innerText(), /1 \/ 3 selected/);
      }
      const confirm = page.getByRole('button', { name: `Recruit ${mixed ? 2 : 1} ${mixed ? 'units' : 'unit'}`, exact: true });
      assert.equal(await confirm.isEnabled(), true, 'real controller query enables recruitment');
      assert.ok(await page.locator('.city-dialog').evaluate((el) => el.scrollWidth <= el.clientWidth + 1));
      assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
      await confirm.click();
      await page.waitForFunction(() => !document.querySelector('.city-dialog'));
      assert.equal(sent.length, 1);
      assert.equal(sent[0].Playing.Recruit.city_position, city);
      assert.equal(sent[0].Playing.Recruit.units.leader, 'Sulla');
      assert.equal(sent[0].Playing.Recruit.units.infantry ?? 0, mixed ? 1 : 0);
      assert.deepEqual(sent[0].Playing.Recruit.replaced_units, [oldId], 'controller auto-retires exactly the old leader');
      const army = JSON.parse(raw).players[seat].units.filter((u) =>
        u.position === city && (u.unit_type === 'Infantry' || u.unit_type?.Leader));
      assert.equal(army.length, 4);
      assert.equal(army.filter((u) => u.unit_type === 'Infantry').length, 3);
      assert.equal(army.filter((u) => u.unit_type?.Leader === 'Sulla').length, 1);
      assert.ok(!army.some((u) => u.id === oldId));
      assert.deepEqual(errors, []);
      assert.doesNotMatch((await page.locator('.toast').allTextContents()).join(' '), /error|panic|invalid|failed/i);
      await context.close();
      console.log(`${width}px${mobile ? ' touch' : ''}: ${mixed ? 'leader + Infantry' : 'leader-only full-stack swap'} submitted with old leader ID; final army 4.`);
    }
} finally {
  await browser.close();
}
