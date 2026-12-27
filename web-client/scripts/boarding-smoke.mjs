import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { chromium } from 'playwright';
import { engine, fixture } from './boarding-fixture.mjs';

// Existing cargo must count, even when the client forges an oversized load.
{
  const state = fixture(false, 3);
  state.players[0].units.push({ id: 9, position: 'F6', unit_type: 'Infantry', carrier_id: 10 });
  const action = {
    Movement: {
      Move: {
        units: [0, 1, 2],
        destination: 'F6',
        boarding: [
          { units: [0], destination: 'F6', embark_carrier_id: 10 },
          { units: [1, 2], destination: 'F6', embark_carrier_id: 11 },
        ],
      },
    },
  };
  const after = JSON.parse(engine.tryMove(JSON.stringify(state), JSON.stringify(action), 0));
  assert.deepEqual(
    after.players[0].units.filter(u => u.unit_type === 'Ship').map(s => after.players[0].units.filter(u => u.carrier_id === s.id).length),
    [2, 2],
  );
  action.Movement.Move.boarding[0].units = [0, 1];
  action.Movement.Move.boarding[1].units = [2];
  assert.throws(() => engine.tryMove(JSON.stringify(state), JSON.stringify(action), 0));
  state.players[0].units.push({ id: 8, position: 'F6', unit_type: 'Infantry', carrier_id: 10 });
  assert.throws(() => engine.tryMove(JSON.stringify(state), JSON.stringify(action), 0));
}

async function openViewerPage(browser, width, state) {
  const sent = [], errors = [];
  const page = await browser.newPage({ viewport: { width, height: 900 } });
  page.on('pageerror', e => {
    errors.push(e.message);
    console.error(e.message);
  });
  await page.exposeFunction('captureMove', move => sent.push(JSON.parse(move)));
  await page.route('**/*', async route => {
    const path = new URL(route.request().url()).pathname;
    if (path === '/')
      return route.fulfill({
        contentType: 'text/html',
        body: '<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><div id="app"></div><script src="/viewer.js"></script>',
      });
    if (!['/viewer.js', '/server_bg.wasm'].includes(path)) return route.abort();
    return route.fulfill({
      contentType: path.endsWith('.wasm') ? 'application/wasm' : 'text/javascript',
      body: await readFile(new URL('../dist' + path, import.meta.url)),
    });
  });
  await page.goto('http://clash.test/');
  await page.evaluate(raw => {
    window.host = clash3d.launch('#app');
    host.on('move', m => window.captureMove(m));
    host.emit('player', { index: 0 });
    host.emit('preferences', { sound: false, mapView: 'strategy', homeAtBottom: false });
    host.emit('state', raw);
  }, engine.stripSecret(JSON.stringify(state), 0));
  await page.waitForTimeout(800);
  return { page, sent, errors };
}

const browser = await chromium.launch({
  headless: true,
  args: ['--use-gl=angle', '--use-angle=swiftshader'],
});
try {
  // 1. One-click multi-ship boarding (0 .boarding-assignment dropdowns) for owned & pirate ships.
  for (const width of [1400, 390])
    for (const pirates of [false, true])
      for (const count of [2, 4]) {
        const state = fixture(pirates, count);
        const { page, sent, errors } = await openViewerPage(browser, width, state);
        await page.getByRole('button', { name: 'Move units and found cities', exact: true }).click();

        async function tap(position) {
          await page.locator(`.strategy-map-tile[data-position="${position}"]`).click();
          await page.waitForTimeout(200);
        }
        await tap('F7');
        await tap('F6');
        assert.equal(await page.locator('.boarding-assignment').count(), 0, 'no per-ship dropdowns');
        assert.equal(sent.length, 1, 'one-click boarding submits atomic boarding move immediately');

        const invalid = structuredClone(sent[0]);
        invalid.Movement.Move.boarding[0].units.push(invalid.Movement.Move.boarding[0].units[0]);
        assert.throws(() => engine.tryMove(JSON.stringify(state), JSON.stringify(invalid), 0));
        const unknown = structuredClone(sent[0]);
        unknown.Movement.Move.boarding[0].embark_carrier_id = 9999;
        delete unknown.Movement.Move.boarding[0].embark_pirate;
        assert.throws(() => engine.tryMove(JSON.stringify(state), JSON.stringify(unknown), 0));
        if (pirates) {
          const ordinary = structuredClone(state);
          ordinary.players[0].civilization = 'Rome';
          assert.throws(() => engine.tryMove(JSON.stringify(ordinary), JSON.stringify(sent[0]), 0));
        }

        let after = JSON.parse(engine.tryMove(JSON.stringify(state), JSON.stringify(sent[0]), 0));
        const ships = after.players[0].units.filter(u => u.unit_type === 'Ship');
        const shipIds = new Set(ships.map(s => s.id));
        const totalBoarded = after.players[0].units.filter(u => shipIds.has(u.carrier_id)).length;
        assert.equal(totalBoarded, count);
        assert.equal(after.actions_left, 2);
        assert.equal(after.state.Movement.movement_actions_left, 2);
        assert.throws(
          () => engine.tryMove(JSON.stringify(after), JSON.stringify(sent[0]), 0),
          'no same-sea reassignment',
        );
        after = JSON.parse(
          engine.tryMove(
            JSON.stringify(after),
            JSON.stringify({ Movement: { Move: { units: ships.map(u => u.id), destination: 'G7' } } }),
            0,
          ),
        );
        assert(after.players[0].units.every(u => u.position === 'G7'));
        assert.deepEqual(errors, []);
        assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
        console.log('One-click fleet boarding browser/WASM passed', { width, pirates, count });
        await page.close();
      }

  // 2. Leader boarding onto 2 ships: 0 dropdowns, one-click tap on F6 loads [2, 2].
  {
    const state = fixture(false, 4);
    const p = state.players[0];
    p.civilization = 'Phoenicia';
    p.units = p.units.filter(u => u.unit_type === 'Ship');
    p.units.push(
      { id: 0, position: 'F7', unit_type: 'Infantry' },
      { id: 1, position: 'F7', unit_type: 'Infantry' },
      { id: 2, position: 'F7', unit_type: 'Elephant' },
      { id: 3, position: 'F7', unit_type: { Leader: 'Pygmalion' } },
    );
    const { page, sent, errors } = await openViewerPage(browser, 1400, state);
    await page.getByRole('button', { name: 'Move units and found cities', exact: true }).click();
    await page.locator('.strategy-map-tile[data-position="F7"]').click();
    await page.waitForTimeout(200);
    await page.locator('.strategy-map-tile[data-position="F6"]').click();
    await page.waitForTimeout(200);
    assert.equal(await page.locator('.boarding-assignment').count(), 0);
    assert.equal(sent.length, 1);
    const after = JSON.parse(engine.tryMove(JSON.stringify(state), JSON.stringify(sent[0]), 0));
    assert.deepEqual(
      after.players[0].units.filter(u => u.unit_type === 'Ship').map(s => after.players[0].units.filter(u => u.carrier_id === s.id).length),
      [2, 2],
    );
    assert.deepEqual(errors, []);
    console.log('Leader one-click boarding browser/WASM passed');
    await page.close();
  }

  // 3. Sea-space transport pool (E7 -> G8 relay scenario):
  // Ships #10, #14 already moved into E7 carrying 4 army units (including Pygmalion).
  // Ship #2 holds Settler #7; Ship #1 is empty. Select unmoved Ships #1, #2 + the 4 army units,
  // deselect Settler #7, and sail to G8 with transport_units: [3, 5, 12, 13].
  for (const width of [1400, 390]) {
    const state = fixture(false, 0);
    state.state = { Movement: { movement_actions_left: 2, moved_units: [10, 14] } };
    state.actions_left = 2;
    state.players[0].civilization = 'Phoenicia';
    state.players[0].units = [
      { id: 1, position: 'E7', unit_type: 'Ship' },
      { id: 2, position: 'E7', unit_type: 'Ship' },
      { id: 7, position: 'E7', unit_type: 'Settler', carrier_id: 2 },
      { id: 10, position: 'E7', unit_type: 'Ship' },
      { id: 3, position: 'E7', unit_type: 'Infantry', carrier_id: 10 },
      { id: 5, position: 'E7', unit_type: 'Infantry', carrier_id: 10 },
      { id: 14, position: 'E7', unit_type: 'Ship' },
      { id: 12, position: 'E7', unit_type: 'Infantry', carrier_id: 14 },
      { id: 13, position: 'E7', unit_type: { Leader: 'Pygmalion' }, carrier_id: 14 },
    ];
    state.map.tiles = state.map.tiles.map(([p]) => [
      p,
      ['E7', 'F7', 'F8', 'G8'].includes(p) ? 'Water' : 'Fertile',
    ]);
    for (const [pos, terrain] of [['F8', 'Water'], ['G8', 'Water'], ['H8', 'Fertile']]) {
      if (!state.map.tiles.some(([p]) => p === pos)) state.map.tiles.push([pos, terrain]);
    }
    const { page, sent, errors } = await openViewerPage(browser, width, state);
    const panel = page.getByRole('region', { name: 'Unit movement', exact: true });
    await panel.waitFor();
    assert.equal(await page.locator('.boarding-assignment').count(), 0);
    await panel.locator('.sea-transport-status').waitFor();
    assert.match(await panel.locator('.sea-transport-status').innerText(), /Cargo: 1 \/ 4/);

    // Select all 4 army units (3 Infantry + Pygmalion) while Settler #7 is still selected -> triggers over-capacity warning.
    const infantryButtons = panel.getByRole('button', { name: /^Infantry/ });
    assert.equal(await infantryButtons.count(), 3);
    for (let i = 0; i < 3; i++) await infantryButtons.nth(i).click();
    await panel.getByRole('button', { name: /^Pygmalion/ }).click();
    assert.match(
      await panel.locator('.sea-transport-status').innerText(),
      /Selected ships can carry at most 4 units/,
    );

    // Deselect Settler #7 -> Cargo: 4 / 4, warning clears, G8 becomes a legal destination.
    await panel.getByRole('button', { name: /^Settler/ }).click();
    assert.match(await panel.locator('.sea-transport-status').innerText(), /Cargo: 4 \/ 4/);
    assert.doesNotMatch(
      await panel.locator('.sea-transport-status').innerText(),
      /at most 4 units/,
    );

    // Click G8 on strategy map -> submits MoveUnits with transport_units: [3, 5, 12, 13].
    await page.locator('.strategy-map-tile[data-position="G8"]').click();
    await page.waitForTimeout(200);
    assert.equal(sent.length, 1);
    const move = sent[0].Movement.Move;
    assert.deepEqual([...move.units].sort((a, b) => a - b), [1, 2]);
    assert.equal(move.destination, 'G8');
    assert.deepEqual(move.transport_units, [3, 5, 12, 13]);

    const after = JSON.parse(engine.tryMove(JSON.stringify(state), JSON.stringify(sent[0]), 0));
    assert.deepEqual(after.state.Movement.moved_units, [10, 14, 1, 2]);
    const g8ShipIds = new Set(after.players[0].units.filter(u => u.position === 'G8' && u.unit_type === 'Ship').map(u => u.id));
    assert.deepEqual(
      after.players[0].units
        .filter(u => u.position === 'G8' && g8ShipIds.has(u.carrier_id))
        .map(c => c.id)
        .sort((a, b) => a - b),
      [3, 5, 12, 13],
    );
    const e7ShipIds = new Set(after.players[0].units.filter(u => u.position === 'E7' && u.unit_type === 'Ship').map(u => u.id));
    assert.deepEqual(
      after.players[0].units
        .filter(u => u.position === 'E7' && e7ShipIds.has(u.carrier_id))
        .map(c => c.id),
      [7],
    );
    // 3rd move: relayed army units can still disembark onto adjacent land H8.
    const landed = JSON.parse(
      engine.tryMove(
        JSON.stringify(after),
        JSON.stringify({ Movement: { Move: { units: [3, 5, 12, 13], destination: 'H8' } } }),
        0,
      ),
    );
    assert.deepEqual(
      landed.players[0].units
        .filter(u => u.position === 'H8')
        .map(u => u.id)
        .sort((a, b) => a - b),
      [3, 5, 12, 13],
    );
    assert.deepEqual(errors, []);
    assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
    console.log('Sea-space transport pool E7->G8 browser/WASM passed', { width });
    await page.close();
  }
} finally {
  await browser.close();
}
