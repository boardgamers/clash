// Real production viewer + WASM; synthetic hands make every trade category visible.
// All UI submissions go through the authoritative engine and back through stripSecret.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { chromium } from 'playwright';
const engine = createRequire(import.meta.url)('../.engine/server.js');
const prefix = process.env.CLASH_SCREENSHOT_PREFIX ?? '/tmp/moon-17504876-team-trading';
const browser = await chromium.launch({ headless: true, args: ['--use-gl=angle', '--use-angle=swiftshader'] });
let currentPage;
try {
  for (const mobile of [false, true]) {
    const size = mobile ? 'mobile' : 'desktop';
    const context = await browser.newContext({ viewport: { width: mobile ? 390 : 1440, height: mobile ? 844 : 1080 }, isMobile: mobile, hasTouch: mobile });
    const page = await context.newPage();
    currentPage = page;
    const errors = [], sent = [];
    page.on('pageerror', error => errors.push(error.message));
    let game = JSON.parse(await engine.init(4, [], { teams: 'adjacent', civilization: 'Random' }, 'team-trading-browser', {}));
    game.current_player_index = 0;
    for (let p = 0; p < 4; p++) game.players[p].name = ['A1 · Aurelia', 'A2 · Geode', 'B1 · Bruno', 'B2 · Daria'][p];
    for (let p = 0; p < 2; p++) {
      game.players[p].resources = { food: 3, wood: 3, ore: 3, ideas: 2, gold: 2, mood_tokens: 3, culture_tokens: 3 };
      game.players[p].resource_limit = { food: 7, wood: 7, ore: 7, ideas: 7, gold: 7 };
      game.players[p].action_cards = [p ? 3 : 1];
      game.players[p].objective_cards = [p ? 2 : 1];
      game.players[p].wonder_cards = [p ? 'GreatLibrary' : 'Pyramids'];
    }
    let raw = JSON.stringify(game), seat = 0;
    const emit = () => page.evaluate(state => window.host.emit('state', state), engine.stripSecret(raw, seat));
    const showSeat = async player => {
      seat = player;
      await page.evaluate(index => window.host.emit('player', { index }), seat);
      await emit();
      // Switching local seats can legitimately open the unseen-action recap.
      // Leave that replay before interacting with this seat's current hand.
      await page.waitForTimeout(300);
      const back = page.locator('.playback-exit');
      if (await back.isVisible()) await back.click();

    };
    await page.exposeFunction('applyMove', async action => {
      if (engine.currentPlayer(raw) !== seat)
        assert.equal(engine.canMoveOutOfTurn(raw, action, seat), true, 'host authorizes exactly this off-turn edit');
      raw = engine.tryMove(raw, action, seat);
      sent.push(JSON.parse(action));
      await emit();
      await page.evaluate(n => { window.applied = n; }, sent.length);
    });
    await page.route('**/*', async route => {
      const path = new URL(route.request().url()).pathname;
      if (path === '/') return route.fulfill({ contentType: 'text/html', body: '<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><div id="app"></div><script src="/viewer.js"></script>' });
      if (!['/viewer.js', '/server_bg.wasm'].includes(path)) return route.abort();
      return route.fulfill({ contentType: path.endsWith('.wasm') ? 'application/wasm' : 'text/javascript', body: await readFile(new URL('../dist' + path, import.meta.url)) });
    });
    await page.goto('http://clash.test/');
    await page.evaluate(() => {
      window.host = clash3d.launch('#app'); window.applied = 0;
      host.on('move', action => window.applyMove(action));
      host.emit('player', { index: 0 });
      host.emit('theme', { dark: false });
      host.emit('preferences', { sound: false, reducedMotion: true, platformChat: true });
    });
    await emit();
    await page.getByRole('button', { name: 'Trade', exact: true }).waitFor();
    await page.screenshot({ path: `${prefix}-${size}-adjacent-seating.png` });
    const clickMove = async button => {
      const count = sent.length + 1;
      await button.click();
      await page.waitForFunction(n => window.applied === n, count);
      assert.deepEqual(errors, []);
    };
    const dialog = page.locator('.team-trade-dialog');
    const openTrade = async () => {
      if (!await dialog.isVisible()) await page.getByRole('button', { name: /^Trade(?: · \d+ incoming)?$/ }).click();
      await dialog.waitFor();
    };
    const closeTrade = async () => { if (await dialog.isVisible()) await dialog.getByRole('button', { name: 'Close trade' }).click(); };
    const fillResources = async () => {
      await dialog.getByRole('spinbutton', { name: 'You give Food', exact: true }).fill('1');
      await dialog.getByRole('spinbutton', { name: 'You receive Wood', exact: true }).fill('1');
    };
    await openTrade();
    await fillResources();
    await page.screenshot({ path: `${prefix}-${size}-trade-builder.png` });
    await clickMove(dialog.getByRole('button', { name: 'Ask now', exact: true }));
    assert.equal(engine.currentPlayer(raw), 1);
    await closeTrade();
    await showSeat(1);
    await dialog.waitFor(); // Ask now opens its exact offer automatically for the responder.
    await dialog.getByRole('button', { name: 'Accept', exact: true }).waitFor();
    await page.screenshot({ path: `${prefix}-${size}-ask-now.png` });
    await clickMove(dialog.getByRole('button', { name: 'Accept', exact: true }));
    assert.equal(engine.currentPlayer(raw), 0);
    assert.equal(JSON.parse(raw).players[0].resources.wood, 4);
    await closeTrade();

    // Off-turn persistent offer; no active-player, cursor, or clock change.
    const before = { active: engine.currentPlayer(raw), cursor: engine.logLength(raw), clocks: engine.timeIncrements(raw) };
    await openTrade();
    await fillResources();
    assert.equal(await dialog.getByRole('button', { name: 'Ask now', exact: true }).isEnabled(), false);
    await clickMove(dialog.getByRole('button', { name: 'Leave open', exact: true }));
    assert.equal(engine.currentPlayer(raw), before.active);
    assert.equal(engine.logLength(raw), before.cursor);
    assert.deepEqual(engine.timeIncrements(raw), before.clocks);
    await closeTrade();
    await showSeat(0);
    const tradeButton = page.getByRole('button', { name: 'Trade · 1 incoming', exact: true });
    await tradeButton.waitFor();
    await page.screenshot({ path: `${prefix}-${size}-incoming-badge.png` });
    await openTrade();
    await page.screenshot({ path: `${prefix}-${size}-leave-open.png` });
    await clickMove(dialog.getByRole('button', { name: 'Accept', exact: true }));
    assert.equal(engine.currentPlayer(raw), 0);
    await closeTrade();

    // Off-turn marks then active-turn instant swaps in all three hand dialogs.
    for (const [kind, buttonName, selector, cardKey, handKey] of [
      ['action', /^Action cards: 1$/, '.cards-dialog', 'ActionCard', 'action_cards'],
      ['objective', /^Objectives: 1 card$/, '.objectives-dialog', 'ObjectiveCard', 'objective_cards'],
      ['wonder', /^Wonders: 1 card$/, '.wonders-dialog', 'Wonder', 'wonder_cards'],
    ]) {
      await showSeat(1);
      await page.getByRole('button', { name: buttonName }).click();
      let panel = page.locator(selector);
      const markedCard = JSON.parse(raw).players[1][handKey][0];
      await clickMove(panel.getByRole('button', { name: 'Mark tradable', exact: true }));
      await panel.getByRole('button', { name: 'Tradable ✓', exact: true }).waitFor();
      await panel.locator('[data-panel-close]').click();
      await showSeat(0);
      await page.getByRole('button', { name: buttonName }).click();
      panel = page.locator(selector);
      await panel.getByRole('button', { name: 'Choose for swap', exact: true }).click();
      const shared = panel.locator('.teammate-cards');
      await shared.locator('.trade-pill').waitFor();
      await shared.getByRole('button', { name: 'Swap', exact: true }).scrollIntoViewIfNeeded();
      await page.screenshot({ path: `${prefix}-${size}-${kind}-tradable-swap.png` });
      const length = engine.logLength(raw), count = sent.length;
      await clickMove(shared.getByRole('button', { name: 'Swap', exact: true }));
      assert.equal(sent.length, count + 1, 'one submission, no confirmation round trip');
      assert.equal(engine.logLength(raw), length + 1);
      assert.ok(JSON.parse(raw).players[0][handKey].includes(markedCard));
      assert.equal(JSON.parse(raw).trade_marks?.some(mark => mark.player === 1 && mark.card[cardKey] === markedCard) ?? false, false);
      await panel.locator('[data-panel-close]').click();
    }
    const bounds = await page.evaluate(() => ({ width: innerWidth, scroll: document.documentElement.scrollWidth }));
    assert.ok(bounds.scroll <= bounds.width, `no horizontal page overflow: ${JSON.stringify(bounds)}`);
    assert.deepEqual(errors, []);
    console.log(`${size}: adjacent seating, builder, Ask now, live Leave open, notification, and Action/Objective/Wonder marks + instant swaps passed (${sent.length} engine submissions)`);
    await context.close();
  }
  console.log(`Screenshots: ${prefix}-*.png`);
} catch (error) {
  if (currentPage && !currentPage.isClosed()) {
    await currentPage.screenshot({ path: `${prefix}-failure.png` });
    console.error(await currentPage.locator('body').innerText());
  }
  throw error;
} finally { await browser.close(); }
