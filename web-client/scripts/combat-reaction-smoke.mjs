import assert from 'node:assert/strict';
import { readFile, mkdir } from 'node:fs/promises';
import { chromium } from 'playwright';
import { engine, fireworksFixture } from './combat-reaction-fixture.mjs';

const output = process.env.COMBAT_REACTION_SCREENSHOTS ?? '/tmp/clash-combat-reaction';
await mkdir(output, { recursive: true });
const browser = await chromium.launch({
  headless: true,
  args: ['--use-gl=angle', '--use-angle=swiftshader'],
});
try {
  for (const width of [390, 1400]) {
    for (const scenario of ['attacker', 'defender', 'paid-tactician', 'overkill']) {
      const crowdedDefender = scenario !== 'attacker';
      const paidTactician = scenario === 'paid-tactician' || scenario === 'overkill';
      let raw = await fireworksFixture({
        crowdedDefender,
        tactician: paidTactician ? 'pending' : 'declined',
        overkill: scenario === 'overkill',
      });
      const seat = crowdedDefender ? 1 : 0;
      const page = await browser.newPage({ viewport: { width, height: 900 } });
      const errors = [],
        sent = [];
      page.on('pageerror', (e) => errors.push(e.message));
      await page.exposeFunction('captureMove', (move) => sent.push(JSON.parse(move)));
      await page.route('**/*', async (route) => {
        const path = new URL(route.request().url()).pathname;
        if (path === '/')
          return route.fulfill({
            contentType: 'text/html',
            body: '<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><div id="app"></div><script src="/viewer.js"></script>',
          });
        if (
          !/^\/(?:viewer\.js|server_bg\.wasm|[a-zA-Z-]+\.(?:json|woff2)|[a-zA-Z0-9_-]+\.(?:webp|png))$/.test(
            path,
          )
        )
          return route.abort();
        try {
          return await route.fulfill({
            body: await readFile(new URL('../dist' + path, import.meta.url)),
            contentType: path.endsWith('.wasm')
              ? 'application/wasm'
              : path.endsWith('.js')
                ? 'text/javascript'
                : undefined,
          });
        } catch {
          return route.abort();
        }
      });
      await page.goto('http://clash-combat.test/');
      await page.evaluate(
        ({ visible, seat }) => {
          window.host = clash3d.launch('#app');
          host.on('move', (m) => window.captureMove(m));
          host.emit('player', { index: seat });
          host.emit('preferences', { sound: false, mapView: 'strategy', homeAtBottom: false });
          host.emit('state', visible);
        },
        { visible: engine.stripSecret(raw, seat), seat },
      );
      const forces = page.locator('.combat-forces');
      await forces.waitFor();
      await page.waitForTimeout(300);
      const row = (label) =>
        forces.getByRole('row').filter({ has: page.getByRole('rowheader', { name: label, exact: true }) });
      if (paidTactician) {
        assert.match(await page.locator('.decision-panel').innerText(), /Tactician/);
        assert.deepEqual(await row('Hits dealt').locator('td').allTextContents(),
          scenario === 'overkill' ? ['4', '4'] : ['3', '3']);
        await page.getByRole('button', { name: 'Pay 2 culture', exact: true }).click();
        await page.waitForTimeout(100);
        assert.deepEqual(sent, [{ Response: { Payment: [{ culture_tokens: 2 }] } }]);
        raw = engine.tryMove(raw, JSON.stringify(sent[0]), seat);
        await page.evaluate((visible) => host.emit('state', visible), engine.stripSecret(raw, seat));
        await page.getByRole('heading', { name: 'Fireworks', exact: true }).waitFor();
        await page.waitForTimeout(100);
        const dismiss = page.getByRole('button', { name: 'Dismiss battle summary', exact: true });
        if (await dismiss.isVisible()) await dismiss.click();
      }
      const expected = JSON.parse(engine.webView(engine.stripSecret(raw, seat), seat)).combatRoundStatus;
      assert.deepEqual(await row('Value').locator('td').allTextContents(), [
        String(expected.attacker.value),
        String(expected.defender.value),
      ]);
      assert.deepEqual(await row('Hits dealt').locator('td').allTextContents(), [
        String(expected.attacker.hits),
        String(expected.defender.hits),
      ]);
      assert.match(await page.locator('.decision-panel').innerText(), /Fireworks/);
      assert.equal(
        sent.length,
        paidTactician ? 1 : 0,
        'seeing the roll must not make or preview a choice',
      );
      assert.deepEqual(errors, []);
      assert(
        await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth),
        'no page horizontal overflow',
      );
      const geometry = await forces.evaluate((node) => {
        const rect = node.getBoundingClientRect();
        return {
          width: rect.width,
          x: rect.x,
          right: rect.right,
          scroll: node.scrollWidth,
          client: node.clientWidth,
        };
      });
      assert(geometry.x >= 0 && geometry.right <= width, 'combat card stays inside viewport');
      assert(geometry.scroll <= geometry.client, 'no combat card horizontal overflow');
      await forces.scrollIntoViewIfNeeded();
      await page.screenshot({ path: `${output}/${width}-${scenario}.png` });
      await page.evaluate(() => host.emit('theme', { dark: true }));
      await page.waitForTimeout(100);
      assert(await row('Hits dealt').isVisible(), 'hits stay visible in the dark theme');
      assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
      await page.screenshot({ path: `${output}/${width}-${scenario}-dark.png` });
      if (scenario === 'overkill') {
        // With no ore, the two affordable allocations use direct payment buttons.
        await page.getByRole('button', { name: /^Pay 2 gold$/i }).click();
        await page.waitForTimeout(100);
        assert.deepEqual(sent[1], { Response: { Payment: [{ gold: 2 }] } });
        raw = engine.tryMove(raw, JSON.stringify(sent[1]), seat);
        await page.evaluate((visible) => host.emit('state', visible), engine.stripSecret(raw, seat));
        await page.waitForTimeout(100);
        assert.deepEqual(await row('Hits dealt').locator('td').allTextContents(), ['3', '4']);
        assert.deepEqual(errors, []);
      } else {
        // Selecting an allocation is not paying and must not preview fewer hits.
        await page.getByRole('combobox', { name: /Gold amount/ }).selectOption('2');
        assert.deepEqual(await row('Hits dealt').locator('td').allTextContents(), [
          String(expected.attacker.hits),
          String(expected.defender.hits),
        ]);
        assert.equal(sent.length, paidTactician ? 1 : 0);
      }
      console.log('Pending Fireworks browser/WASM passed', { width, seat, scenario, expected, geometry });
      await page.close();
    }
  }
} finally {
  await browser.close();
}
console.log(`Screenshots: ${output}`);
