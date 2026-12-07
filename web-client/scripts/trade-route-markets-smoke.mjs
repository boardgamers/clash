// npm run build && node scripts/trade-route-markets-smoke.mjs
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { chromium } from 'playwright';
import { startPreview } from './raiders-preview.mjs';

const engine = createRequire(import.meta.url)('../.engine/server.js');

async function buildPromptedState({ foodFull = false } = {}) {
  const g = JSON.parse(await engine.init(3, [], {}, 'trm-smoke-seed', {}));
  for (const tile of g.map.tiles) tile[1] = 'Fertile';
  for (let i = 0; i < 3; i++) {
    g.players[i].units = [];
    g.players[i].cities = [];
    g.players[i].resources = {};
    g.players[i].resource_limit = { food: 2, wood: 7, ore: 7, ideas: 7, gold: 7 };
  }
  g.players[0].resources = { gold: 4 };
  g.players[1].resources = { gold: 1 };
  // Rome has 2 Markets (C4, D4); Egypt has 1 Market (E5) and 1 non-Market (D6).
  // Player 2 (active) has 2 Settlers at C5 and D5 -> 1 non-Market route (D6) guaranteed,
  // plus a choice between Rome's Markets (C4/D4) and Egypt's Market (E5)!
  g.players[0].cities = [
    { position: 'C4', mood_state: 'Happy', city_pieces: { market: 0 } },
    { position: 'D4', mood_state: 'Happy', city_pieces: { market: 0 } },
  ];
  g.players[1].cities = [
    { position: 'E5', mood_state: 'Happy', city_pieces: { market: 1 } },
    { position: 'D6', mood_state: 'Happy' },
  ];
  g.players[2].cities = [{ position: 'C7', mood_state: 'Happy' }];
  g.players[2].advances = ['TradeRoutes'];
  if (foodFull) g.players[2].resources = { food: 2 };
  g.players[2].units = [
    { id: 1, position: 'C5', unit_type: 'Settler' },
    { id: 2, position: 'D5', unit_type: 'Settler' },
  ];
  g.players[2].next_unit_id = 3;
  g.current_player_index = 1;
  g.actions_left = 0;
  return engine.tryMove(JSON.stringify(g), JSON.stringify({ Playing: 'EndTurn' }), 1);
}

const server = await startPreview(0);
const browser = await chromium.launch({ headless: true, args: ['--use-gl=angle', '--use-angle=swiftshader'] });
try {
  const state = await buildPromptedState();
  const wasteState = await buildPromptedState({ foodFull: true });

  for (const [width, height] of [
    [1400, 900],
    [390, 844],
  ]) {
    const page = await browser.newPage({ viewport: { width, height } });
    const errors = [];
    page.on('pageerror', (error) => errors.push(error.message));
    await page.goto(`http://127.0.0.1:${server.address().port}/?seat=1`);
    await page.locator('.board-actions').waitFor();
    await page.evaluate((raw) => {
      host.emit('player', { index: 2 });
      host.emit('state', raw);
    }, engine.stripSecret(state, 2));
    const panel = page.locator('.decision-panel');
    await panel.waitFor();
    await page.waitForTimeout(300);

    const options = panel.locator('.decision-option');
    assert.equal(await options.count(), 2, 'two relevant opponents shown');
    const summaryText = await panel.locator('.trade-market-summary').textContent();
    assert.match(summaryText ?? '', /2 trade routes/);

    // Check panel stays within viewport with no overflow.
    const box = await panel.boundingBox();
    assert(box && box.x >= 0 && box.x + box.width <= width + 1, `panel fits viewport ${width}`);

    await page.screenshot({ path: `/tmp/trm-initial-${width}.png` });

    // Toggle off the preselected opponent and select the other opponent.
    const selectedIndex = (await options.nth(0).getAttribute('aria-pressed')) === 'true' ? 0 : 1;
    const otherIndex = 1 - selectedIndex;
    await options.nth(selectedIndex).click();
    await page.waitForTimeout(150);
    assert.match((await panel.locator('.trade-market-summary').textContent()) ?? '', /1 trade route/);
    assert.match((await panel.locator('.trade-market-summary').textContent()) ?? '', /No Market gold/);

    await options.nth(otherIndex).click();
    await page.waitForTimeout(200);
    assert.match((await panel.locator('.trade-market-summary').textContent()) ?? '', /2 trade routes/);
    if (width === 1400) {
      await page.screenshot({ path: `/tmp/trm-switched-${width}.png` });
    }

    // Check storage-limit warning when food is full.
    await page.evaluate((raw) => host.emit('state', raw), engine.stripSecret(wasteState, 2));
    await panel.locator('.decision-storage-warning').waitFor();
    await page.waitForTimeout(200);
    if (width === 1400) {
      await page.screenshot({ path: `/tmp/trm-waste-${width}.png` });
    }

    // Click Skip Markets and verify SelectPlayers: [] is sent!
    await panel.getByRole('button', { name: /Skip Markets/ }).click();
    const sent = await page.evaluate(() => sent);
    assert.deepEqual(JSON.parse(sent.at(-1)), { Response: { SelectPlayers: [] } });
    assert.deepEqual(errors, []);
    await page.close();
  }
  console.log('Trade Route Markets smoke test passed! Screenshots in /tmp/trm-*.png');
} finally {
  await browser.close();
  await new Promise((resolve) => server.close(resolve));
}
