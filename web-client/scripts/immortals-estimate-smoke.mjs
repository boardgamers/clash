// Run after npm run build. Exercises real WASM estimates and payment confirmation.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { createServer } from 'node:http';
import { createRequire } from 'node:module';
import { chromium } from 'playwright';

const engine = createRequire(import.meta.url)('../.engine/server.js');
const npcs = JSON.parse(await engine.init(2, [], {}, 'immortals-estimate-ui', {})).players.slice(2);
async function pendingBattle(seat, culture) {
  const game = JSON.parse(
    await readFile(
      new URL('../../server/tests/test_games/civilizations/china/fast_war.json', import.meta.url),
      'utf8',
    ),
  );
  game.players = [...game.players.slice(0, 2), ...npcs];
  for (const [index, player] of game.players.slice(0, 2).entries()) {
    player.civilization = index === seat ? 'Persia' : 'Rome';
    player.advances = ['Farming', 'Mining', 'Tactics', ...(index === seat ? ['Draft'] : [])];
    player.units[0].unit_type = 'Infantry';
    player.action_cards = [];
    player.objective_cards = [];
  }
  game.players[seat].resources.culture_tokens = culture;
  return engine.stripSecret(
    engine.tryMove(
      JSON.stringify(game),
      JSON.stringify({
        Movement: { Move: { units: [0], destination: 'D8', payment: {} } },
      }),
      0,
    ),
    seat,
  );
}
const server = createServer(async (req, res) => {
  if (req.url === '/')
    return res.end(
      '<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><div id="app"></div><script src="/viewer.js"></script>',
    );
  if (!/^\/(?:assets\/)?[\w.-]+\.(?:js|wasm|json|woff2)$/.test(req.url)) return res.writeHead(404).end();
  try {
    res.setHeader(
      'Content-Type',
      req.url.endsWith('.wasm')
        ? 'application/wasm'
        : req.url.endsWith('.js')
          ? 'text/javascript'
          : 'application/octet-stream',
    );
    res.end(await readFile(new URL('../dist' + req.url, import.meta.url)));
  } catch {
    res.writeHead(404).end();
  }
});
await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
const browser = await chromium.launch({
  headless: true,
  args: ['--use-gl=angle', '--use-angle=swiftshader'],
});
try {
  for (const width of [1400, 390]) {
    for (const seat of [0, 1]) {
      const culture = seat === 0 ? 4 : 1;
      const page = await browser.newPage({ viewport: { width, height: 900 } });
      const errors = [];
      page.on('pageerror', (error) => errors.push(error.message));
      await page.goto('http://127.0.0.1:' + server.address().port);
      await page.evaluate(
        ({ state, seat }) => {
          window.sent = [];
          window.host = clash3d.launch('#app');
          host.on('move', (a) => window.sent.push(a));
          host.emit('player', { index: seat });
          host.emit('theme', { dark: true });
          host.emit('preferences', { sound: false });
          host.emit('state', state);
        },
        { state: await pendingBattle(seat, culture), seat },
      );
      const panel = page.getByRole('region', { name: 'Immortals', exact: true });
      await panel.waitFor();
      await panel.locator('.estimate-options .estimate-option strong').last().waitFor({ timeout: 60000 });
      assert.equal(await panel.locator('.estimate-option').count(), culture + 1);
      assert.equal(await panel.locator('.estimate-option strong').count(), culture + 1);
      assert.match(await panel.innerText(), /Win ≈\d+%/);
      assert.match(await panel.innerText(), /this round only/);
      // Comparisons are visible without expanding Details, and payments are shown before results.
      assert.equal(await panel.getByTitle('Assumptions & options').getAttribute('aria-expanded'), 'false');
      assert.match(await panel.locator('.estimate-option').first().innerText(), /Free/);
      assert.equal(await page.evaluate(() => window.sent.length), 0);
      await panel.getByTitle('Assumptions & options').click();
      await panel.getByText('2048 simulations', { exact: true }).waitFor({ timeout: 60000 });
      const freeWin = (await panel.locator('.estimate-option').first().locator('strong').innerText()).match(
        /≈\d+%/,
      )[0];
      const paidWin = (await panel.locator('.estimate-option').last().locator('strong').innerText()).match(
        /≈\d+%/,
      )[0];
      // Switch to decline and then the highest offered culture amount without submitting.
      const decline = panel.getByRole('button', { name: 'Decline', exact: true });
      if (await decline.count()) await decline.click();
      assert.match(await panel.locator('.estimate-summary').innerText(), new RegExp(freeWin));
      if (culture > 3) {
        await panel.getByRole('button', { name: 'Choose payment', exact: true }).click();
        await panel.getByRole('combobox').selectOption(String(culture));
      } else {
        await panel.locator('.payment-choices button').filter({ hasNotText: 'Decline' }).click();
      }
      assert.match(await panel.locator('.estimate-summary').innerText(), new RegExp(paidWin));
      assert.equal(await panel.locator('.estimate-option.selected').count(), 1);
      assert.equal(await page.evaluate(() => window.sent.length), 0);
      assert.ok(await panel.evaluate((el) => el.scrollWidth <= el.clientWidth + 1));
      assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
      assert.deepEqual(errors, []);
      if (process.env.CLASH_SCREENSHOT_PREFIX) {
        await panel.getByTitle('Assumptions & options').click();
        await panel.locator('.estimate-options').scrollIntoViewIfNeeded();
        await page.screenshot({ path: `${process.env.CLASH_SCREENSHOT_PREFIX}-${seat}-${width}.png` });
      }
      await panel.getByRole('button', { name: 'Confirm', exact: true }).click();
      assert.deepEqual(await page.evaluate(() => window.sent.map((action) => JSON.parse(action))), [
        { Response: { Payment: [{ culture_tokens: culture }] } },
      ]);
      await page.close();
    }
  }
  console.log(
    'Immortals estimates: desktop/mobile, both seats, culture comparisons and confirmation passed.',
  );
} finally {
  await browser.close();
  await new Promise((resolve, reject) => server.close((error) => (error ? reject(error) : resolve())));
}
