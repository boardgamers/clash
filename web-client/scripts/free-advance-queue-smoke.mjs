// Real viewer/controller/WASM, with synthetic local transport (no live-game moves).
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { chromium } from 'playwright';
const engine = createRequire(import.meta.url)('../.engine/server.js');
const browser = await chromium.launch({ headless: true, args: ['--use-gl=angle', '--use-angle=swiftshader'] });
try {
  for (const width of [1400, 390]) {
    for (const length of ['Standard', 'Epic', 'Shorter']) {
      let raw = await engine.init(2, [], { length }, 'single-advance-queue-controller', {});
      for (let turn = 0; turn < 5; turn++)
        raw = engine.tryMove(raw, JSON.stringify({ Playing: 'EndTurn' }), engine.currentPlayer(raw));
      const player = 1 - engine.currentPlayer(raw);
      const page = await browser.newPage({ viewport: { width, height: 900 }, isMobile: width === 390, hasTouch: width === 390 });
      const errors = [], sent = [];
      page.on('pageerror', error => errors.push(error.message));
      await page.exposeFunction('submitMove', async action => {
        raw = engine.tryMove(raw, action, player);
        sent.push(JSON.parse(action));
        await page.evaluate(state => host.emit('state', state), engine.stripSecret(raw, player));
      });
      await page.route('**/*', async route => {
        const path = new URL(route.request().url()).pathname;
        if (path === '/') return route.fulfill({ contentType: 'text/html', body: '<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><div id="app"></div><script src="/viewer.js"></script>' });
        if (!['/viewer.js', '/server_bg.wasm'].includes(path)) return route.abort();
        let body;
        if (process.env.CLASH_VIEWER_URL) {
          const response = await fetch(new URL(path.slice(1), process.env.CLASH_VIEWER_URL));
          assert(response.ok);
          body = Buffer.from(await response.arrayBuffer());
        } else body = await readFile(new URL('../dist' + path, import.meta.url));
        return route.fulfill({ contentType: path.endsWith('.wasm') ? 'application/wasm' : 'text/javascript', body });
      });
      await page.goto('http://clash.test/');
      await page.evaluate(({ state, player }) => {
        window.host = clash3d.launch('#app');
        host.on('move', action => window.submitMove(action));
        host.emit('player', { index: player });
        host.emit('preferences', { sound: false, reducedMotion: true });
        host.emit('state', state);
      }, { state: engine.stripSecret(raw, player), player });
      await page.getByRole('button', { name: 'Advances', exact: true }).click();
      const dialog = page.locator('.research-dialog');
      const queuedSummary = dialog.getByRole('group', { name: 'Queued free advances' });
      assert.equal(await queuedSummary.count(), 0, 'No empty queued-choice summary');
      assert.equal(await dialog.locator('.early-advance-help').count(), 0, 'No empty queue explanation');
      if (length === 'Shorter') {
        await dialog.getByRole('button', { name: 'Second free advance' }).click();
        assert.match(await dialog.locator('#research-title').innerText(), /Second free advance/i);
        await dialog.getByRole('button', { name: 'First free advance' }).click();
      }
      for (const advance of ['Math', 'Storage']) {
        await page.locator(`#research-${advance} .research-pick`).click();
        await dialog.getByRole('button', { name: /^Queue .*advance/ }).click();
        if (length === 'Shorter') {
          await dialog.getByRole('button', { name: 'Clear first free advance', exact: true }).waitFor();
          assert.equal(await dialog.count(), 1);
        } else {
          await dialog.waitFor({ state: 'detached' });
          await page.getByRole('button', { name: 'Advances', exact: true }).click();
        }
        await page.waitForFunction(() => !document.querySelector('.research-dialog .primary')?.disabled);
        assert.equal(await queuedSummary.count(), 1, 'Saved choices remain visible and editable');
        assert.equal(sent.at(-1).QueueChoice.response.SelectAdvance, advance);
      }
      assert.equal(sent.length, 2);
      if (length !== 'Shorter') {
        await dialog.getByRole('button', { name: 'Clear free advance', exact: true }).click();
        await queuedSummary.waitFor({ state: 'detached' });
        if (!await dialog.count()) await page.getByRole('button', { name: 'Advances', exact: true }).click();
        assert.equal(await queuedSummary.count(), 0);
        assert.equal(await dialog.locator('.early-advance-help').count(), 0);
        assert.equal(await dialog.locator('#research-Math .research-pick').count(), 1, 'Research remains selectable');
      }
      assert.deepEqual(errors, []);
      await page.close();
      console.log(`${length}, ${width}px: queued advance saved, editable, and dialog ${length === 'Shorter' ? 'retained for second slot' : 'dismissed after save'}.`);
    }
  }
} finally { await browser.close(); }
