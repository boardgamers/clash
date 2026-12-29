// Offline built-viewer regression: npm run build && node scripts/card-styling-smoke.mjs
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { chromium } from 'playwright';

const engine = createRequire(import.meta.url)('../.engine/server.js');
const game = JSON.parse(await engine.init(2, [], {}, 'card-styling', {}));
const seat = engine.currentPlayer(JSON.stringify(game));
game.players[seat].action_cards = [155, 123, 1];
game.players[seat].resources.culture_tokens = 2;
const catalog = JSON.parse(engine.webView(JSON.stringify(game), seat)).eventCatalog;
const kinds = ['PiratesSpawnAndRaid', 'BarbariansSpawn', 'BarbariansMove', 'ExhaustedLand', 'GoldDeposits'];
const events = kinds.map(kind => catalog.find(event => event.baseEffectKind === kind));
assert(events.every(Boolean), 'all five event effects have catalog metadata');
game.incidents_discarded = events.map(event => event.id);
const browser = await chromium.launch({ headless: true, args: ['--use-gl=angle', '--use-angle=swiftshader'] });
try {
  for (const [width, height] of [[1400, 1000], [390, 844]]) {
    for (const dark of [false, true]) {
      const page = await browser.newPage({ viewport: { width, height } });
      const errors = [];
      page.on('pageerror', error => errors.push(error.message));
      await page.route('**/*', async route => {
        const url = new URL(route.request().url());
        if (url.hostname !== 'clash.test') return route.abort();
        if (url.pathname === '/') return route.fulfill({ contentType: 'text/html', body:
          '<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><div id="app"></div><script src="/viewer.js"></script>' });
        const path = decodeURIComponent(url.pathname.slice(1));
        assert(!path.includes('..'));
        const types = { js: 'text/javascript', json: 'application/json', wasm: 'application/wasm', woff2: 'font/woff2' };
        try { return route.fulfill({ contentType: types[path.split('.').at(-1)] ?? 'application/octet-stream', body: await readFile(new URL('../dist/' + path, import.meta.url)) }); }
        catch { return route.abort(); }
      });
      await page.goto('http://clash.test/');
      await page.evaluate(({ state, seat, dark }) => {
        window.host = clash3d.launch('#app');
        window.sent = [];
        host.on('move', action => sent.push(action));
        host.emit('player', { index: seat });
        host.emit('theme', { dark });
        host.emit('preferences', { sound: false, locale: 'en' });
        host.emit('state', state);
      }, { state: engine.stripSecret(JSON.stringify(game), seat), seat, dark });
      await page.getByRole('button', { name: /^Action cards:/ }).click();
      const dialog = page.locator('.cards-dialog');
      await dialog.getByRole('heading', { name: 'Great Architect', exact: true }).waitFor();
      assert.equal(await dialog.locator('.illustrated-card').count(), 3);
      assert.match(await dialog.locator('.illustrated-card').nth(0).innerText(), /Pirates spawn/i);
      assert.match(await dialog.locator('.illustrated-card').nth(1).innerText(), /Barbarians move/i);
      assert.equal(await dialog.locator('.illustrated-card').nth(2).locator('[data-tone="action"]').count(), 1);
      assert.equal(await dialog.locator('.illustrated-card').nth(2).locator('.card-edition').count(), 0);
      assert(await dialog.getByRole('button', { name: 'Play Great Architect', exact: true }).isDisabled());
      assert(await dialog.getByRole('button', { name: 'Play Advance', exact: true }).isEnabled());
      assert(await dialog.evaluate(el => el.scrollWidth <= el.clientWidth + 1), 'no horizontal overflow');
      if (process.env.CLASH_CARD_SCREENSHOT_PREFIX) await dialog.screenshot({ path: `${process.env.CLASH_CARD_SCREENSHOT_PREFIX}-${width}-${dark ? 'dark' : 'light'}.png` });
      await dialog.getByRole('button', { name: /Discarded events/ }).click();
      for (const row of await dialog.locator('.discard-card').all()) await row.locator('summary').click();
      assert.equal(await dialog.locator('.card-band').count(), 5);
      for (const event of events) await dialog.getByText(`E${event.id}`, { exact: true }).waitFor();
      assert.deepEqual(await page.evaluate(() => sent), [], 'viewing cards sends no game moves');
      assert.deepEqual(errors, []);
      console.log(`Card styling passed: ${width}px, ${dark ? 'dark' : 'light'}`);
      await page.close();
    }
  }
} finally { await browser.close(); }
