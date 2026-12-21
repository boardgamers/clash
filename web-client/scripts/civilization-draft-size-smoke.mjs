import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { chromium } from 'playwright';

const engine = createRequire(import.meta.url)('../.engine/server.js');
const browser = await chromium.launch({
  headless: true,
  args: ['--use-gl=angle', '--use-angle=swiftshader'],
});
try {
  for (const [count, size, civilization, teams, width, height] of [
    [3, 4, 'DraftFour', 'none', 1400, 900],
    [3, 4, 'DraftFour', 'none', 390, 740],
    [4, 3, 'DraftThree', 'none', 390, 740],
    [6, 2, 'DraftTwo', 'opposite', 1400, 900],
    [6, 2, 'DraftTwo', 'adjacent', 390, 740],
  ]) {
    let raw = await engine.init(count, [], { civilization, teams }, 'draft-size-ui', {});
    const offers = JSON.parse(raw).civilization_draft.offers;
    const errors = [];
    const page = await browser.newPage({ viewport: { width, height } });
    page.on('pageerror', (error) => errors.push(error.message));
    const emit = () => page.evaluate((state) => {
      host.emit('player', { index: 0 });
      host.emit('state', state);
    }, engine.stripSecret(raw, 0));
    await page.exposeFunction('applyMove', async (action) => {
      raw = engine.tryMove(raw, action, 0);
      await emit();
    });
    await page.route('**/*', async (route) => {
      const path = new URL(route.request().url()).pathname;
      if (path === '/') return route.fulfill({ contentType: 'text/html', body:
        '<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><div id="app"></div><script src="/viewer.js"></script>' });
      if (!['/viewer.js', '/server_bg.wasm'].includes(path)) return route.abort();
      return route.fulfill({
        contentType: path.endsWith('.wasm') ? 'application/wasm' : 'text/javascript',
        body: await readFile(new URL('../dist' + path, import.meta.url)),
      });
    });
    await page.goto('http://clash.test');
    await page.evaluate(() => {
      window.host = clash3d.launch('#app');
      host.on('move', (action) => window.applyMove(action));
      host.emit('preferences', { sound: false });
    });
    await emit();
    const picker = page.getByRole('dialog', { name: 'Choose your civilization' });
    await picker.waitFor();
    assert.match(await picker.locator('.draft-intro').innerText(), new RegExp(`Choose 1 of ${size}\\.`));
    const choices = picker.getByRole('group', { name: 'Available civilizations' }).getByRole('button');
    assert.equal(await choices.count(), size);
    await choices.nth(size - 1).click();
    const chosen = (await choices.nth(size - 1).innerText()).trim();
    assert.ok(offers[0].includes(chosen));
    const submit = picker.getByRole('button', { name: `Submit ${chosen}`, exact: true });
    await submit.scrollIntoViewIfNeeded();
    assert.equal(await picker.evaluate((el) => el.scrollWidth <= el.clientWidth + 1), true);
    if (process.env.CLASH_SCREENSHOT_PREFIX)
      await page.screenshot({ path: `${process.env.CLASH_SCREENSHOT_PREFIX}-${count}-${size}-${teams}-${width}.png` });
    await submit.click();
    await picker.getByRole('heading', { name: `${chosen} submitted`, exact: true }).waitFor();
    for (let seat = 1; seat < count; seat++)
      raw = engine.tryMove(raw, JSON.stringify({ ChooseCivilization: offers[seat][0] }), seat);
    await emit();
    await picker.waitFor({ state: 'detached' });
    assert.equal(JSON.parse(raw).state, 'Playing');
    await page.locator('.city-map-label').first().waitFor();
    assert.deepEqual(errors, []);
    console.log(`${count} players / ${size} choices / ${teams} / ${width}px: correct count, selection, submission and reveal passed`);
    await page.close();
  }
} finally {
  await browser.close();
}
