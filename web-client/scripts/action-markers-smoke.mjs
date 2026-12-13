// npm run build && node scripts/action-markers-smoke.mjs
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { readFileSync } from 'node:fs';
import { chromium } from 'playwright';
import { startPreview } from './raiders-preview.mjs';
import { raidersFixture } from './raiders-fixture.mjs';

const engine = createRequire(import.meta.url)('../.engine/server.js');
const server = await startPreview(0);
const screenshotPrefix = process.env.SCREENSHOT_PREFIX ?? '/tmp/clash-action-markers';
const browser = await chromium.launch({ headless: true, args: ['--use-gl=angle', '--use-angle=swiftshader'] });
try {
  for (const width of [1400, 390]) {
    for (const seat of [1, undefined]) {
      const page = await browser.newPage({ viewport: { width, height: width === 390 ? 844 : 900 } });
      const errors = [];
      page.on('pageerror', error => errors.push(error.message));
      await page.goto(`http://127.0.0.1:${server.address().port}/?seat=${seat ?? 'spectator'}`);
      await page.locator('.board-actions').waitFor();
      const game = await raidersFixture(engine);
      game.players[0].civilization = 'Rome';
      game.players[0].special_advances = [];
      game.state = { Movement: { movement_actions_left: 1 } };
      const update = () => page.evaluate(raw => host.emit('state', raw), engine.stripSecret(JSON.stringify(game), seat));
      for (const actions of [0, 1, 3, 4, 2]) {
        game.actions_left = actions;
        await update();
        await page.waitForFunction(count => document.querySelectorAll('.turn-banner .action-marker:not(.spent)').length === count &&
          document.querySelector('.waiting-action')?.textContent === 'Finish moving', actions);
        // The age-track reuses these dots; this test targets the original turn banner.
        const markers = page.locator('.turn-banner .action-markers');
        assert(await markers.isVisible());
        assert.equal(await markers.getAttribute('aria-label'), `${actions} ${actions === 1 ? 'action' : 'actions'} remaining`);
        assert.equal(await markers.locator('.action-marker').count(), Math.max(3, actions));
        assert.equal(await page.locator('.finish-movement').count(), 0, 'observers cannot finish another seat’s move');
      }
      assert.equal(await page.locator('.turn-copy strong').textContent(), seat === undefined ? 'Spectating Rome' : 'Waiting for Rome');
      const layout = await page.locator('.turn-copy').evaluate(node => ({
        children: node.children.length,
        singleLines: [...node.children].every(child => {
          const style = getComputedStyle(child);
          const lineHeight = parseFloat(style.lineHeight) || parseFloat(style.fontSize) * 1.5;
          return child.getBoundingClientRect().height <= lineHeight + 1;
        }),
      }));
      assert.equal(layout.children, 2);
      assert.equal(layout.singleLines, true, 'title and waiting text each occupy one line');
      const box = await page.locator('.turn-banner .action-markers').boundingBox();
      assert(box.x >= 0 && box.x + box.width <= width, 'dots fit mobile viewport');
      await page.screenshot({ path: `${screenshotPrefix}-${seat === undefined ? 'spectator' : 'waiting'}-${width}.png` });
      // A private choice can interrupt movement; its responder must not inherit the owner's dots.
      game.events = JSON.parse(readFileSync(new URL('../../server/tests/test_games/status_phase/illegal_free_advance.json', import.meta.url), 'utf8')).events;
      game.events[0].player = 0;
      await update();
      await page.locator('.turn-banner .action-markers').waitFor({ state: 'detached' });
      assert.deepEqual(await page.evaluate(() => sent), []);
      assert.deepEqual(errors, []);
      await page.close();
    }
  }
  console.log(`Waiting and spectator Movement: 0–4 main-action dots (not the 1 group move), two-line desktop/mobile banners, no move controls or private-response dots. Screenshots: ${screenshotPrefix}-{waiting,spectator}-{1400,390}.png`);
} finally {
  await browser.close();
  await new Promise(resolve => server.close(resolve));
}
