import assert from 'node:assert/strict';
import { createServer } from 'node:http';
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { chromium } from 'playwright';

function boxesOverlap(a, b) {
  return a.x < b.x + b.width && a.x + a.width > b.x && a.y < b.y + b.height && a.y + a.height > b.y;
}

async function tokenFixture(engine) {
  let raw = await engine.init(3, [], { civilization: 'ChooseCivilization' }, 'map-tokens-smoke', {});
  for (const civ of ['Egypt', 'Vikings', 'Celts']) {
    raw = engine.tryMove(raw, JSON.stringify({ ChooseCivilization: civ }), engine.currentPlayer(raw));
  }
  const game = JSON.parse(raw);
  const cols = ['C', 'D', 'E', 'F', 'G'];
  const terrainAt = (col, row) => {
    if (col === 'G') return 'Water';
    if (col === 'D' && row === 2) return 'Mountain';
    if ((col === 'C' && row === 5) || (col === 'E' && row === 3) || (col === 'D' && row === 6)) return 'Forest';
    if (col === 'E' && row === 6) return 'Barren';
    return 'Fertile';
  };
  game.map.tiles = [];
  for (const col of cols) {
    for (let row = 2; row <= 6; row++) {
      game.map.tiles.push([col + row, terrainAt(col, row)]);
    }
  }
  if (game.map.unexplored_blocks) game.map.unexplored_blocks = [];
  for (const player of game.players) {
    player.cities = [];
    player.units = [];
    player.custom_data = {};
  }
  const egypt = game.players.find((p) => p.civilization === 'Egypt');
  const vikings = game.players.find((p) => p.civilization === 'Vikings');
  const celts = game.players.find((p) => p.civilization === 'Celts');
  const barb = game.players.find((p) => p.civilization === 'Barbarians');
  assert.ok(egypt && vikings && celts && barb, 'All fixture civilizations exist');
  egypt.cities = [
    { position: 'D3', mood_state: 'Happy', city_pieces: { temple: egypt.id, obelisk: egypt.id } },
    {
      position: 'F4',
      mood_state: 'Neutral',
      city_pieces: { academy: vikings.id, market: egypt.id, port: egypt.id },
      port_position: 'G4',
    },
  ];
  egypt.units = [
    { id: 101, position: 'D3', unit_type: { Leader: 'Cleopatra' } },
    { id: 102, position: 'D3', unit_type: 'Infantry' },
  ];
  egypt.custom_data = {
    'Beloved:D3': { Number: 2 },
    'Beloved:F4': { Number: 1 },
  };
  vikings.units = [
    {
      id: 201,
      position: 'G3',
      unit_type: 'Ship',
      carried_units: [{ id: 202, unit_type: { Leader: 'Erik' } }],
    },
  ];
  vikings.custom_data = {
    explorer: { Positions: ['G3', 'G5'] },
  };
  barb.cities = [{ position: 'D5', mood_state: 'Neutral', city_pieces: {}, influence_marker: celts.id }];
  barb.units = [{ id: 301, position: 'D5', unit_type: 'Infantry' }];
  return { game, egyptId: egypt.id };
}

const contentType = (path) =>
  path.endsWith('.wasm')
    ? 'application/wasm'
    : path.endsWith('.json')
      ? 'application/json'
      : path.endsWith('.woff2')
        ? 'font/woff2'
        : 'text/javascript';

const engine = createRequire(import.meta.url)('../.engine/server.js');
const { game, egyptId } = await tokenFixture(engine);
const state = engine.stripSecret(JSON.stringify(game), egyptId);
const saveShots = process.env.SAVE_SCREENSHOTS === '1';

const server = createServer(async (req, res) => {
  const url = new URL(req.url, 'http://localhost');
  const path = url.pathname;
  if (path === '/') {
    const dark = url.searchParams.get('dark') === '1';
    const strategy = url.searchParams.get('strategy') === '1';
    res.setHeader('Content-Type', 'text/html');
    return res.end(`<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>Clash · Map tokens & Research preview</title><div id="app"></div><script src="/viewer.js"></script><script>
      window.host = clash3d.launch('#app');
      window.sent = [];
      window.prefs = { sound: false, mapView: ${JSON.stringify(strategy ? 'strategy' : '3d')}, colorBlind: false, locale: 'en' };
      host.on('move', (a) => sent.push(a));
      host.on('update:preference', ({ name, value }) => { prefs[name] = value; host.emit('preferences', prefs); });
      host.emit('player', { index: ${egyptId} });
      host.emit('theme', { dark: ${JSON.stringify(dark)} });
      host.emit('preferences', prefs);
      host.emit('state', ${JSON.stringify(state)});
    </script>`);
  }
  if (!/^\/(viewer\.js|server_bg\.wasm|[a-zA-Z-]+\.json|[a-zA-Z-]+\.woff2)$/.test(path)) {
    res.statusCode = 404;
    return res.end();
  }
  try {
    res.setHeader('Content-Type', contentType(path));
    res.end(await readFile(new URL('../dist' + path, import.meta.url)));
  } catch {
    res.statusCode = 404;
    res.end();
  }
});
await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));

const browser = await chromium.launch({
  headless: true,
  args: ['--use-gl=angle', '--use-angle=swiftshader'],
});

try {
  const baseUrl = `http://127.0.0.1:${server.address().port}`;

  // 1. 3D view: Beloved culture medallions inside thought bubbles, Explorer tokens (occupied + empty sea), Druidic Influence bubble, no overlaps.
  {
    const page = await browser.newPage({ viewport: { width: 1400, height: 900 } });
    const errors = [];
    page.on('pageerror', (e) => errors.push(e.message));
    await page.goto(`${baseUrl}/`);
    await page.locator('.city-influence-bubble[data-protection]').first().waitFor();
    await page.locator('.explorer-token-badge').first().waitFor();
    await page.waitForTimeout(450);

    assert.equal(
      await page.locator('.city-influence-bubble[data-protection] .beloved-medallion').count(),
      2,
      'D3 (2) and F4 (1) Beloved culture medallions inside thought bubbles',
    );
    assert.equal(
      await page.locator('.city-influence-bubble[data-position="D3"] .beloved-medallion .influence-count').textContent(),
      '2',
    );
    assert.equal(
      await page.locator('.city-influence-bubble[data-position="F4"] .influence-medallion').count(),
      2,
      'F4 combines Vikings influence and Beloved culture token inside one thought bubble',
    );
    assert.equal(
      await page.locator('.city-influence-bubble[data-position="F4"] .beloved-medallion .influence-count').textContent(),
      '1',
    );
    assert.equal(await page.locator('.explorer-token-badge').count(), 2, 'G3 (with ship) and G5 (empty sea) Explorer badges');
    assert.equal(await page.locator('.city-influence-bubble[data-druidic="true"]').count(), 1, 'D5 Druidic Influence bubble');
    assert.equal(
      await page.locator('.city-influence-bubble[data-druidic="true"]').getAttribute('title'),
      'Celts · Druidic Influence',
    );
    assert.equal(
      await page.locator('.city-influence-bubble[data-position="D3"]').getAttribute('aria-label'),
      'Beloved · 2 culture to attack',
    );
    assert.equal(
      await page.locator('.city-influence-bubble[data-position="F4"]').getAttribute('title'),
      'Influenced by Vikings · Beloved · 1 culture to attack',
    );
    assert.equal(
      await page.locator('.explorer-token-badge[data-position="G5"]').getAttribute('title'),
      'Vikings · Explorer Token',
    );

    // Non-overlap check on F4/D3 (mood vs thought bubble) and G3 (ship badge vs explorer token).
    const rects = await page.evaluate(() => ({
      f4Mood: document.querySelector('.city-map-label[aria-label*="F4"]')?.getBoundingClientRect().toJSON(),
      f4Bubble: document.querySelector('.city-influence-bubble[data-position="F4"]')?.getBoundingClientRect().toJSON(),
      d3Mood: document.querySelector('.city-map-label[aria-label*="D3"]')?.getBoundingClientRect().toJSON(),
      d3Bubble: document.querySelector('.city-influence-bubble[data-position="D3"]')?.getBoundingClientRect().toJSON(),
      g3Explorer: document.querySelector('.explorer-token-badge[data-position="G3"]')?.getBoundingClientRect().toJSON(),
      g3Units: document.querySelector('.unit-map-label[aria-label*="G3"]')?.getBoundingClientRect().toJSON(),
    }));
    assert.equal(boxesOverlap(rects.f4Bubble, rects.f4Mood), false, 'F4 thought bubble must not overlap mood');
    assert.equal(boxesOverlap(rects.d3Bubble, rects.d3Mood), false, 'D3 thought bubble must not overlap mood');
    assert.equal(boxesOverlap(rects.g3Explorer, rects.g3Units), false, 'G3 Explorer token must not overlap ship badge');

    if (saveShots) {
      await page.screenshot({ path: '/tmp/clash-map-tokens-3d.png' });
      await page.screenshot({ path: '/tmp/clash-map-tokens-3d-crop.png', clip: { x: 410, y: 270, width: 560, height: 430 } });
    }

    // Hover over D3 Beloved bubble -> tooltip shows Beloved details.
    await page.locator('.city-influence-bubble[data-position="D3"]').hover();
    await page.waitForTimeout(350);
    assert.match(await page.locator('.tile-hover').innerText(), /Beloved[\s\S]*2 culture to attack/);

    // Hover over G5 Explorer token -> tooltip shows Explorer Token.
    await page.locator('.explorer-token-badge[data-position="G5"]').hover();
    await page.waitForTimeout(350);
    const hoverText = await page.locator('.tile-hover').innerText();
    assert.match(hoverText, /Vikings[\s\S]*Explorer Token/);

    // Click G5 Explorer token -> TilePanel shows Explorer Token without submitting moves.
    await page.locator('.explorer-token-badge[data-position="G5"]').click();
    await page.getByRole('region', { name: /Tile G5/ }).waitFor();
    assert.match(await page.getByRole('region', { name: /Tile G5/ }).innerText(), /Vikings[\s\S]*Explorer Token/);
    assert.deepEqual(await page.evaluate(() => window.sent), []);

    // Close tile panel and open Research Tree (Light mode) -> verify yellow Mood & blue Culture badges + legend.
    await page.getByRole('button', { name: 'Close tile actions' }).click();
    await page.getByRole('button', { name: /Advances/i }).first().click();
    await page.locator('.research-dialog').waitFor();
    await page.locator('.research-status-filter').selectOption('all');
    await page.waitForTimeout(200);

    const moodCards = await page.locator('.research-token-bonus[data-token="mood"]').count();
    const cultureCards = await page.locator('.research-token-bonus[data-token="culture"]').count();
    assert.ok(moodCards >= 10, `Expected Mood Token advances, got ${moodCards}`);
    assert.ok(cultureCards >= 10, `Expected Culture Token advances, got ${cultureCards}`);

    if (saveShots) {
      await page.screenshot({ path: '/tmp/clash-research-light.png' });
    }
    assert.deepEqual(errors, []);
    await page.close();
  }

  // 2. Dark mode Research Tree screenshot & verification.
  {
    const page = await browser.newPage({ viewport: { width: 1400, height: 900 } });
    const errors = [];
    page.on('pageerror', (e) => errors.push(e.message));
    await page.goto(`${baseUrl}/?dark=1`);
    await page.getByRole('button', { name: /Advances/i }).first().click();
    await page.locator('.research-dialog').waitFor();
    await page.locator('.research-status-filter').selectOption('all');
    await page.waitForTimeout(200);
    if (saveShots) {
      await page.screenshot({ path: '/tmp/clash-research-dark.png' });
    }
    assert.deepEqual(errors, []);
    await page.close();
  }

  // 3. Strategy view: Beloved, Explorer, and Druidic Influence all render compactly.
  {
    const page = await browser.newPage({ viewport: { width: 1400, height: 900 } });
    const errors = [];
    page.on('pageerror', (e) => errors.push(e.message));
    await page.goto(`${baseUrl}/?strategy=1`);
    await page.locator('.strategy-map-tile[data-position="D3"]').waitFor();
    await page.waitForTimeout(300);

    assert.equal(
      await page.locator('.strategy-map-tile[data-position="D3"] .strategy-influence-bubble .beloved-medallion').count(),
      1,
    );
    assert.equal(
      await page.locator('.strategy-map-tile[data-position="F4"] .strategy-influence-bubble .beloved-medallion').count(),
      1,
    );
    assert.equal(
      await page.locator('.strategy-map-tile[data-position="F4"] .strategy-influence-bubble .influence-medallion').count(),
      2,
    );
    assert.equal(await page.locator('.strategy-map-tile[data-position="G3"] .strategy-explorer-badge').count(), 1);
    assert.equal(await page.locator('.strategy-map-tile[data-position="G5"] .strategy-explorer-badge').count(), 1);
    assert.equal(await page.locator('.strategy-map-tile[data-position="D5"] .strategy-influence-bubble').count(), 1);
    assert.equal(
      await page.locator('.strategy-map-tile[data-position="D5"] .strategy-influence-bubble').getAttribute('title'),
      'Celts · Druidic Influence',
    );

    if (saveShots) {
      await page.screenshot({ path: '/tmp/clash-map-tokens-strategy.png' });
    }
    assert.deepEqual(errors, []);
    await page.close();
  }

  console.log('Map tokens (Beloved, Explorer, Druidic Influence) & Research token colors smoke test passed.');
} finally {
  await browser.close();
  server.close();
}
