import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { chromium } from 'playwright';

const engine = createRequire(import.meta.url)('../.engine/server.js');
const game = JSON.parse(await readFile(new URL('../../server/tests/test_games/advances/bartering.json', import.meta.url), 'utf8'));
game.players.push(...JSON.parse(await engine.init(2, [], {}, 'discard-smoke', {})).players.slice(2));
Object.assign(game, { objective_cards_discarded: [1], wonders_discarded: ['GreatGardens'] });
Object.assign(game.players[0], { objective_cards: [2], wonder_cards: ['Pyramids'] });
const raw = engine.stripSecret(JSON.stringify(game), undefined);
const view = JSON.parse(engine.webView(raw, undefined));
const objectiveName = 'Civilization! / Draft';
const wonderName = view.wonderCatalog.find(c => c.id === 'GreatGardens').name;

const browser = await chromium.launch({ headless: true, args: ['--use-gl=angle', '--use-angle=swiftshader'] });
try {
  for (const width of [1400, 390]) {
    const page = await browser.newPage({ viewport: { width, height: 900 } });
    const errors = [], sent = [];
    page.on('pageerror', e => errors.push(e.message));
    await page.exposeFunction('captureMove', move => sent.push(move));
    await page.route('**/*', async route => {
      const path = new URL(route.request().url()).pathname;
      if (path === '/') return route.fulfill({ contentType: 'text/html', body: '<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><div id="app"></div><script src="/viewer.js"></script>' });
      if (!['/viewer.js', '/server_bg.wasm'].includes(path)) return route.abort();
      return route.fulfill({ contentType: path.endsWith('.wasm') ? 'application/wasm' : 'text/javascript', body: await readFile(new URL('../dist' + path, import.meta.url)) });
    });
    await page.goto('http://clash.test/');
    await page.evaluate(raw => {
      window.host = clash3d.launch('#app');
      host.on('move', m => window.captureMove(m));
      host.emit('preferences', { sound: false, mapView: 'strategy', homeAtBottom: false });
      host.emit('state', raw);
    }, raw);
    await page.getByRole('button', { name: 'Action cards: 0', exact: true }).click();
    const dialog = page.getByRole('dialog', { name: 'Cards', exact: true });
    await dialog.waitFor();
    assert.equal(await dialog.getByRole('button', { name: /^Hand/ }).count(), 0, 'spectator has no private-hand tab');
    await dialog.getByRole('button', { name: 'Discarded objectives 1', exact: true }).click();
    await dialog.locator('summary').filter({ hasText: objectiveName }).click();
    assert.ok((await dialog.innerText()).includes(view.objectiveCatalog.find(c => c.id === 1).objectives[0].description));
    await page.screenshot({ path: `/tmp/clash-discards-objectives-${width}.png` });
    await dialog.getByRole('button', { name: 'Discarded wonders 1', exact: true }).click();
    await dialog.locator('summary').filter({ hasText: wonderName }).click();
    assert.ok((await dialog.innerText()).includes(view.wonderCatalog.find(c => c.id === 'GreatGardens').description));
    assert.ok(!(await dialog.innerText()).includes('Great Pyramids'));
    await page.screenshot({ path: `/tmp/clash-discards-wonders-${width}.png` });
    assert.equal(await dialog.evaluate(el => el.scrollWidth <= el.clientWidth + 1), true);
    assert.deepEqual(errors, []);
    assert.deepEqual(sent, []);
    await page.close();
  }
  console.log('Public discard dialogs pass for spectators at desktop and mobile widths; screenshots in /tmp/clash-discards-*.png');
} finally { await browser.close(); }
