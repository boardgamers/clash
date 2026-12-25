// Production viewer/controller/WASM: cancel a saved advance during another
// player's pirate raid, without resolving either the raid or the free advance.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { chromium } from 'playwright';
const engine = createRequire(import.meta.url)('../.engine/server.js');
const npcs = JSON.parse(await engine.init(2, [], {}, 'cancel-early-choice-smoke', {})).players.slice(2);
const browser = await chromium.launch({ headless: true, args: ['--use-gl=angle', '--use-angle=swiftshader'] });
try {
  for (const width of [1400, 390]) {
    const game = JSON.parse(await readFile(new URL('../../server/tests/test_games/incidents/pirates_spawn.json', import.meta.url), 'utf8'));
    game.players = [...game.players.slice(0, 2), ...structuredClone(npcs)];
    game.incidents_left = [55];
    game.players[1].resources = { food: 2, culture_tokens: 4 };
    let raw = JSON.stringify(game);
    const apply = (action, player = engine.currentPlayer(raw)) => {
      raw = engine.tryMove(raw, JSON.stringify(action), player);
    };
    const view = (player) => JSON.parse(engine.webView(engine.stripSecret(raw, player), player));
    const early = view(1).earlyChoices.find((offer) => offer.key.endsWith('/advance'));
    apply({ QueueChoice: { key: early.key, response: { SelectAdvance: 'Math' } } }, 1);
    for (const response of [
      { SelectAdvance: 'Storage' },
      { SelectPositions: ['A2'] },
      { SelectPositions: ['D1'] },
      { Payment: [{ food: 1 }] },
      { Payment: [{}] },
    ]) apply({ Response: response }, 0);
    assert.equal(engine.currentPlayer(raw), 1);
    assert.equal(JSON.parse(raw).events.at(-1).handler.request.Payment[0].name, 'Pay 1 Resource or token to bribe the pirates');

    const page = await browser.newPage({ viewport: { width, height: 900 }, isMobile: width === 390, hasTouch: width === 390 });
    const errors = [], sent = [];
    page.on('pageerror', (error) => errors.push(error.message));
    await page.exposeFunction('applyMove', async (action) => {
      const move = JSON.parse(action);
      sent.push(move);
      apply(move, 1);
      await page.evaluate((state) => host.emit('state', state), engine.stripSecret(raw, 1));
    });
    await page.route('**/*', async (route) => {
      const path = new URL(route.request().url()).pathname;
      if (path === '/') return route.fulfill({ contentType: 'text/html', body: '<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><div id="app"></div><script src="/viewer.js"></script>' });
      if (!['/viewer.js', '/server_bg.wasm'].includes(path)) return route.abort();
      return route.fulfill({
        contentType: path.endsWith('.wasm') ? 'application/wasm' : 'text/javascript',
        body: await readFile(new URL('../dist' + path, import.meta.url)),
      });
    });
    await page.goto('http://clash.test/');
    await page.evaluate((state) => {
      window.host = clash3d.launch('#app');
      host.on('move', (action) => window.applyMove(action));
      host.emit('player', { index: 1 });
      host.emit('preferences', { sound: false, reducedMotion: true });
      host.emit('state', state);
    }, engine.stripSecret(raw, 1));
    await page.getByText('Pirate raid', { exact: true }).first().waitFor();
    const dismissEvent = page.getByRole('button', { name: 'Dismiss event explanation', exact: true });
    while (await dismissEvent.count()) await dismissEvent.first().click();
    await page.getByRole('button', { name: 'Advances', exact: true }).click();
    const dialog = page.locator('.research-dialog');
    const cancel = dialog.getByRole('button', { name: 'Cancel queued choice', exact: true });
    await cancel.waitFor();
    assert.match(await dialog.innerText(), /Queued: Math/);
    assert.equal(await dialog.getByRole('button', { name: /^Queue / }).count(), 0, 'no new queue commitment is offered');
    assert.equal(await dialog.locator('.research-node button.primary').count(), 0, 'no advance can be submitted from the cancel-only view');
    assert.equal(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), true, 'no horizontal overflow');
    await page.screenshot({ path: `/tmp/clash-cancel-early-choice-${width}.png` });
    await cancel.click();
    await dialog.getByRole('button', { name: 'Cancel queued choice', exact: true }).waitFor({ state: 'detached' });
    assert.deepEqual(sent, [{ QueueChoice: { key: early.key, response: null } }]);
    assert.equal(engine.currentPlayer(raw), 1);
    assert.equal(JSON.parse(raw).events.at(-1).handler.request.Payment[0].name, 'Pay 1 Resource or token to bribe the pirates', 'cancel leaves the pirate response pending');
    assert.equal(JSON.parse(raw).early_choices, undefined);
    assert.ok(!JSON.parse(raw).players[1].advances.includes('Math'));
    if (await dialog.count()) await dialog.getByRole('button', { name: 'Close research', exact: true }).click();

    // Answer through the real viewer payment controls, then verify that the
    // ordinary free-advance decision is still manual and offers another choice.
    const decision = page.locator('[data-tutorial="decision"]');
    const payment = decision.getByRole('group', { name: 'Pay 1 Resource or token to bribe the pirates' });
    await payment.getByRole('button', { name: /^Pay 1 food/ }).click();
    await page.waitForFunction(() => !document.querySelector('[data-tutorial="decision"]')?.textContent?.includes('Pirate raid'));
    // The following Great Person offer is passed directly through the engine to
    // isolate the assertion to the free-advance handoff after the raid.
    if (JSON.parse(raw).events.at(-1)?.handler?.request?.Payment?.[0]?.name === 'Pay to gain the Action Card') {
      apply({ Response: { Payment: [{}] } }, 1);
      await page.evaluate((state) => host.emit('state', state), engine.stripSecret(raw, 1));
    }
    await page.getByText('Free advance', { exact: false }).first().waitFor();
    assert.equal(engine.currentPlayer(raw), 1);
    assert.equal(JSON.parse(raw).events.at(-1).event_type.StatusPhase, 'FreeAdvance');
    assert.ok(!JSON.parse(raw).players[1].advances.includes('Math'), 'no automatic advance after cancellation');
    const freeAdvance = JSON.parse(raw).events.at(-1).handler.request.SelectAdvance;
    assert.ok(freeAdvance.choices.includes('Storage'));
    apply({ Response: { SelectAdvance: 'Storage' } }, 1);
    assert.ok(JSON.parse(raw).players[1].advances.includes('Storage'));
    assert.ok(!JSON.parse(raw).players[1].advances.includes('Math'));
    assert.deepEqual(errors, []);
    await page.close();
    console.log(`${width}px: active pirate response exposes cancel-only advance; cancellation leaves both decisions pending.`);
  }
} finally {
  await browser.close();
}
