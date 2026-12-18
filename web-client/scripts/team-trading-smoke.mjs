// Real production viewer + WASM; synthetic hands make every trade category visible.
// All UI submissions go through the authoritative engine and back through stripSecret.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { chromium } from 'playwright';
const engine = createRequire(import.meta.url)('../.engine/server.js');
const prefix = process.env.CLASH_SCREENSHOT_PREFIX ?? '/tmp/clash-team-trading';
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
    const initial = JSON.stringify(game);
    let raw = initial, seat = 0;
    const emit = () => page.evaluate(state => window.host.emit('state', state), engine.stripSecret(raw, seat));
    const setDark = dark => page.evaluate(value => window.host.emit('theme', { dark: value }), dark);
    const snap = async (name, withDark = false) => {
      await page.screenshot({ path: `${prefix}-${size}-${name}.png` });
      if (withDark) {
        await setDark(true);
        await page.waitForTimeout(80);
        await page.screenshot({ path: `${prefix}-${size}-dark-${name}.png` });
        await setDark(false);
        await page.waitForTimeout(80);
      }
    };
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
      const active = engine.currentPlayer(raw);
      const isActive = Array.isArray(active) ? active.includes(seat) : active === seat;
      if (!isActive)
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
    await snap('adjacent-seating');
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
    const pickResources = async () => {
      await dialog.getByRole('button', { name: 'You give: add Food', exact: true }).click();
      await dialog.getByRole('button', { name: 'You receive: add Wood', exact: true }).click();
    };
    await openTrade();
    assert.equal(await dialog.getByRole('heading', { name: 'New offer', exact: true }).count(), 0, 'no redundant New offer heading when no pending offers');
    assert.equal(await dialog.locator('.trade-error').count(), 0, 'no error hint before selecting items');
    // Check Tokens and Cards tabs work cleanly and reset draft on tab switch.
    await dialog.getByRole('button', { name: 'Tokens', exact: true }).click();
    await dialog.getByRole('button', { name: 'You give: add Mood', exact: true }).waitFor();
    await snap('trade-builder-tokens');
    await dialog.getByRole('button', { name: 'Cards', exact: true }).click();
    await snap('trade-builder-cards');
    await dialog.getByRole('button', { name: 'Resources', exact: true }).click();
    await pickResources();
    // Verify dialog fits cleanly without horizontal overflow and without vertical scroll on Resources tab.
    const dialogFit = await dialog.evaluate(el => ({
      overflowX: el.scrollWidth > el.clientWidth,
      overflowY: el.scrollHeight > el.clientHeight,
    }));
    assert.equal(dialogFit.overflowX, false, 'no horizontal dialog overflow');
    assert.equal(dialogFit.overflowY, false, 'Resources tab fits without vertical scroll');
    await snap('trade-builder', true);
    const askLogBefore = engine.logLength(raw);
    await clickMove(dialog.getByRole('button', { name: 'Ask now', exact: true }));
    assert.deepEqual(engine.currentPlayer(raw), [0, 1], 'Ask now keeps both proposer and teammate active');
    assert.equal(engine.isLiveUpdate(raw), true);
    assert.equal(engine.logLength(raw), askLogBefore, 'Ask now post does not bloat log');
    await dialog.getByText(/Waiting for Vikings/).waitFor();
    await dialog.getByRole('button', { name: 'Cancel', exact: true }).waitFor();
    await closeTrade();
    await page.getByRole('button', { name: 'Cancel trade', exact: true }).waitFor();
    await showSeat(1);
    await dialog.waitFor(); // Ask now opens its exact offer automatically for the responder.
    await dialog.getByRole('button', { name: 'Accept', exact: true }).waitFor();
    assert.equal(await dialog.locator('.trade-builder').count(), 0, 'blocking Ask now hides New offer builder');
    await snap('ask-now', true);
    await clickMove(dialog.getByRole('button', { name: 'Accept', exact: true }));
    assert.equal(engine.currentPlayer(raw), 0);
    assert.equal(engine.isLiveUpdate(raw), true);
    assert.equal(engine.logLength(raw), askLogBefore + 1, 'Accepted Ask now records exactly one Commit');
    assert.equal(JSON.parse(raw).players[0].resources.wood, 4);
    await closeTrade();

    // Off-turn persistent offer; no active-player, cursor, or clock change.
    const before = { active: engine.currentPlayer(raw), cursor: engine.logLength(raw), clocks: engine.timeIncrements(raw) };
    await openTrade();
    await pickResources();
    assert.equal(await dialog.getByRole('button', { name: 'Ask now', exact: true }).isEnabled(), false);
    await clickMove(dialog.getByRole('button', { name: 'Leave open', exact: true }));
    assert.equal(engine.currentPlayer(raw), before.active);
    assert.equal(engine.logLength(raw), before.cursor);
    assert.deepEqual(engine.timeIncrements(raw), before.clocks);
    await closeTrade();
    await showSeat(0);
    const tradeButton = page.getByRole('button', { name: 'Trade · 1 incoming', exact: true });
    await tradeButton.waitFor();
    await snap('incoming-badge');
    await openTrade();
    await snap('leave-open', true);
    await clickMove(dialog.getByRole('button', { name: 'Accept', exact: true }));
    assert.equal(engine.currentPlayer(raw), 0);
    await closeTrade();

    // Off-turn marks then active-turn inline-picker instant swaps in all three hand dialogs.
    for (const [kind, buttonName, selector, cardKey, handKey] of [
      ['action', /^Action cards: 1$/, '.cards-dialog', 'ActionCard', 'action_cards'],
      ['objective', /^Objectives: 1 card$/, '.objectives-dialog', 'ObjectiveCard', 'objective_cards'],
      ['wonder', /^Wonders: 1 card$/, '.wonders-dialog', 'Wonder', 'wonder_cards'],
    ]) {
      await showSeat(1);
      await page.getByRole('button', { name: buttonName }).click();
      let panel = page.locator(selector);
      assert.equal(await panel.getByRole('button', { name: 'Choose for swap', exact: true }).count(), 0, 'no permanent Choose for swap button on own cards');
      const markedCard = JSON.parse(raw).players[1][handKey][0];
      await clickMove(panel.getByRole('button', { name: 'Mark tradable', exact: true }));
      await panel.getByRole('button', { name: 'Tradable', exact: true }).waitFor();
      await panel.locator('[data-panel-close]').click();
      await showSeat(0);
      await page.getByRole('button', { name: buttonName }).click();
      panel = page.locator(selector);
      const shared = panel.locator('.teammate-cards');
      await shared.locator('.trade-pill').waitFor();
      assert.equal(await shared.locator('.teammate-note').filter({ hasText: 'Marked cards can be swapped on your turn' }).count(), 1);
      const swapBtn = shared.getByRole('button', { name: 'Swap', exact: true });
      await swapBtn.scrollIntoViewIfNeeded();
      await swapBtn.click();
      const choice = shared.locator('.swap-choice').first();
      await choice.waitFor();
      await snap(`${kind}-tradable-swap`, kind === 'action');
      const length = engine.logLength(raw), count = sent.length;
      await clickMove(choice);
      assert.equal(sent.length, count + 1, 'one submission, no confirmation round trip');
      assert.equal(engine.logLength(raw), length + 1);
      assert.ok(JSON.parse(raw).players[0][handKey].includes(markedCard));
      assert.equal(JSON.parse(raw).trade_marks?.some(mark => mark.player === 1 && mark.card[cardKey] === markedCard) ?? false, false);
      await panel.locator('[data-panel-close]').click();
    }
    // The existing trade builder shows live marks and settles preapproved cards
    // as one exchange, even when the immediate-request quota is exhausted.
    game = JSON.parse(initial);
    game.trade_asks_this_turn = 3;
    raw = JSON.stringify(game);
    await emit();
    await openTrade();
    await dialog.getByRole('button', { name: 'Cards', exact: true }).click();
    assert.equal(await dialog.locator('.trade-pill').count(), 0);
    for (const chip of await dialog.locator('.trade-card-chip').all()) await chip.click();
    assert.equal(await dialog.getByRole('button', { name: 'Ask now', exact: true }).isEnabled(), false);
    for (const card of [{ ActionCard: 3 }, { ObjectiveCard: 2 }, { Wonder: 'GreatLibrary' }]) {
      raw = engine.tryMove(raw, JSON.stringify({ Trade: { Mark: { card, marked: true } } }), 1);
    }
    await emit();
    await page.waitForFunction(() => document.querySelectorAll('.team-trade-dialog .trade-pill').length === 3);
    assert.equal(await dialog.locator('.trade-card-list:nth-child(1) .trade-pill').count(), 0, 'only recipient marks shown');
    assert.equal(await dialog.getByRole('button', { name: 'Swap now', exact: true }).isEnabled(), true, 'preapproved trades do not need a request');
    raw = engine.tryMove(raw, JSON.stringify({ Trade: { Mark: { card: { ActionCard: 3 }, marked: false } } }), 1);
    await emit();
    await page.waitForFunction(() => document.querySelectorAll('.team-trade-dialog .trade-pill').length === 2);
    assert.equal(await dialog.getByRole('button', { name: 'Ask now', exact: true }).isEnabled(), false, 'revoked consent updates selected draft');
    raw = engine.tryMove(raw, JSON.stringify({ Trade: { Mark: { card: { ActionCard: 3 }, marked: true } } }), 1);
    await emit();
    await page.waitForFunction(() => document.querySelectorAll('.team-trade-dialog .trade-pill').length === 3);
    assert.equal(await dialog.evaluate(el => el.scrollWidth > el.clientWidth), false, 'marked card chips fit on mobile');
    await snap('builder-tradable-cards', true);
    const markedLog = engine.logLength(raw);
    await clickMove(dialog.getByRole('button', { name: 'Swap now', exact: true }));
    assert.equal(engine.logLength(raw), markedLog + 1, 'multiple card kinds record one exchange');
    assert.equal(engine.currentPlayer(raw), 0, 'no teammate confirmation');
    assert.equal(JSON.parse(raw).trade_offers?.length ?? 0, 0);
    assert.equal(JSON.parse(raw).trade_asks_this_turn, 3, 'no request consumed');
    assert.deepEqual(JSON.parse(raw).players[0].action_cards, [3]);
    assert.deepEqual(JSON.parse(raw).players[0].objective_cards, [2]);
    assert.deepEqual(JSON.parse(raw).players[0].wonder_cards, ['GreatLibrary']);
    assert.equal(await dialog.locator('.trade-pill').count(), 0, 'transferred marks disappear');
    await closeTrade();
    await clickMove(page.getByRole('button', { name: 'Undo last action', exact: true }));
    for (const hand of ['action_cards', 'objective_cards', 'wonder_cards']) {
      for (const player of [0, 1]) assert.deepEqual(JSON.parse(raw).players[player][hand], game.players[player][hand], 'Undo restores both hands');
    }
    await page.getByRole('button', { name: 'Undo options', exact: true }).click();
    await clickMove(page.getByRole('button', { name: 'Redo last undone action', exact: true }));
    assert.deepEqual(JSON.parse(raw).players[0].action_cards, [3]);
    assert.deepEqual(JSON.parse(raw).players[0].objective_cards, [2]);
    assert.deepEqual(JSON.parse(raw).players[0].wonder_cards, ['GreatLibrary']);

    // A partially marked selection still needs confirmation; Leave open stays open.
    for (const mode of ['Ask now', 'Leave open']) {
      raw = engine.tryMove(initial, JSON.stringify({ Trade: { Mark: { card: { ActionCard: 3 }, marked: true } } }), 1);
      await emit();
      await openTrade();
      await dialog.getByRole('button', { name: 'Cards', exact: true }).click();
      const groups = dialog.locator('.trade-card-group');
      for (const chip of await groups.nth(0).locator('.trade-card-chip').all()) await chip.click();
      if (mode === 'Ask now') {
        for (const chip of await groups.nth(1).locator('.trade-card-chip').all()) await chip.click();
      }
      await clickMove(dialog.getByRole('button', { name: mode, exact: true }));
      assert.equal(JSON.parse(raw).trade_offers.length, 1);
      assert.deepEqual(JSON.parse(raw).players[0].action_cards, [1]);
      await clickMove(dialog.getByRole('button', { name: 'Cancel', exact: true }));
      await closeTrade();
    }

    // Verify recipient can accept a Leave open offer during their teammate's turn.
    raw = initial;
    await showSeat(0);
    await openTrade();
    await pickResources();
    await clickMove(dialog.getByRole('button', { name: 'Leave open', exact: true }));
    await closeTrade();
    await showSeat(1);
    await openTrade();
    await clickMove(dialog.getByRole('button', { name: 'Accept', exact: true }));
    assert.equal(engine.currentPlayer(raw), 0, 'accepting teammate LeaveOpen keeps teammate turn');
    await closeTrade();
    await showSeat(0);

    // Fresh fixture avoids the five-completed-trades limit from the flows above.
    // Both recipients see the same storage forecast in drafts and pending offers.
    game = JSON.parse(initial);
    game.players[0].resources.food = 7;
    game.players[0].resources.wood = 6;
    game.players[1].resources.food = 5;
    game.players[1].resource_limit.food = 5;
    raw = JSON.stringify(game);
    await emit();
    await openTrade();
    const warnings = dialog.locator('.trade-storage-warning');
    assert.equal(await warnings.count(), 0, 'empty draft has no warning');
    await pickResources();
    await dialog.locator('.trade-builder .trade-storage-warning[data-player="1"]').waitFor();
    assert.equal(await warnings.count(), 1, 'only teammate wastes when own gain fits exactly');
    await pickResources();
    const checkWaste = async (container, ownLoss, teammateLoss) => {
      for (const [id, loss] of [[0, ownLoss], [1, teammateLoss]]) {
        const warning = container.locator(`.trade-storage-warning[data-player="${id}"]`);
        if (!loss) {
          assert.equal(await warning.count(), 0);
          continue;
        }
        await warning.waitFor();
        const text = await warning.innerText();
        assert.ok(text.includes(game.players[id].civilization), 'warning identifies its recipient');
        assert.match(text, new RegExp(`${loss}.*will be lost to the storage limit`, 's'));
        assert.equal(await warning.locator('..').getAttribute('role'), 'status', 'live accessible warning');
      }
    };
    await checkWaste(dialog, 1, 2);
    assert.equal(await dialog.getByRole('button', { name: 'Ask now', exact: true }).isEnabled(), true, 'waste does not block a legal offer');
    await snap('storage-warnings', true);
    assert.equal(await dialog.evaluate(el => el.scrollWidth > el.clientWidth), false, 'warnings wrap on mobile');
    // Draft persists across tabs so categories can be combined; Clear resets it.
    await dialog.getByRole('button', { name: 'Tokens', exact: true }).click();
    assert.equal(await warnings.count(), 2, 'switching category preserves combined draft and storage warnings');
    await dialog.getByRole('button', { name: 'Clear', exact: true }).click();
    assert.equal(await warnings.count(), 0, 'Clear resets draft and storage warnings');
    await dialog.getByRole('button', { name: 'Cards', exact: true }).click();
    assert.equal(await warnings.count(), 0, 'card-only draft has no storage warning');
    await dialog.getByRole('button', { name: 'Resources', exact: true }).click();
    await pickResources();
    await pickResources();
    await clickMove(dialog.getByRole('button', { name: 'Ask now', exact: true }));
    await checkWaste(dialog.locator('.trade-offer'), 1, 2);
    await closeTrade();
    await showSeat(1);
    await openTrade();
    await checkWaste(dialog.locator('.trade-offer'), 1, 2);
    await clickMove(dialog.getByRole('button', { name: 'Accept', exact: true }));
    assert.equal(JSON.parse(raw).players[0].resources.wood, 7);
    assert.equal(JSON.parse(raw).players[1].resources.food, 5);
    await closeTrade();

    // Leave-open forecasts follow live stocks rather than the stocks at posting.
    await showSeat(0);
    await openTrade();
    await pickResources();
    await clickMove(dialog.getByRole('button', { name: 'Leave open', exact: true }));
    await checkWaste(dialog.locator('.trade-offer'), 1, 1);
    await closeTrade();
    await showSeat(1);
    await openTrade();
    await checkWaste(dialog.locator('.trade-offer'), 1, 1);
    game = JSON.parse(raw);
    game.players[0].resources.wood = 6;
    raw = JSON.stringify(game);
    await emit();
    await page.waitForFunction(() => !document.querySelector('.trade-offer .trade-storage-warning[data-player="0"]'));
    await checkWaste(dialog.locator('.trade-offer'), 0, 1);
    await clickMove(dialog.getByRole('button', { name: 'Decline', exact: true }));
    await closeTrade();
    // An unrelated team's off-turn offer must not disable or erase our Undo.
    raw = initial;
    await showSeat(0);
    raw = engine.tryMove(raw, JSON.stringify({ Playing: { Advance: { advance: 'Storage', payment: { food: 2 } } } }), 0);
    await emit();
    const undo = page.getByRole('button', { name: 'Undo last action', exact: true });
    await page.waitForFunction(() => !document.querySelector('[aria-label="Undo last action"]')?.disabled);
    const beforeOffer = JSON.parse(raw);
    const opponentOffer = { Trade: { Post: { to: 3, mode: 'LeaveOpen',
      give: { resources: {}, cards: [{ ActionCard: beforeOffer.players[2].action_cards[0] }] },
      take: { resources: {}, cards: [{ ActionCard: beforeOffer.players[3].action_cards[0] }] },
    } } };
    assert.equal(engine.canMoveOutOfTurn(raw, JSON.stringify(opponentOffer), 2), true);
    raw = engine.tryMove(raw, JSON.stringify(opponentOffer), 2);
    const liveOffers = JSON.parse(raw).trade_offers;
    await emit();
    assert.equal(await undo.isEnabled(), true, 'unexecuted off-turn offer leaves Undo enabled');
    await clickMove(undo);
    assert.equal(JSON.parse(raw).players[0].advances.includes('Storage'), false);
    assert.deepEqual(JSON.parse(raw).trade_offers, liveOffers, 'Undo retains the other team’s live offer');
    await page.getByRole('button', { name: 'Undo options', exact: true }).click();
    await clickMove(page.getByRole('button', { name: 'Redo last undone action', exact: true }));
    assert.equal(JSON.parse(raw).players[0].advances.includes('Storage'), true);
    assert.deepEqual(JSON.parse(raw).trade_offers, liveOffers);

    // Private next-age plans stay editable during the other team's Ask now.
    game = JSON.parse(initial);
    game.starting_player_index = 0;
    game.current_player_index = 3;
    game.round = 3;
    raw = engine.move(JSON.stringify(game), JSON.stringify({ Trade: { Post: {
      to: 2, mode: 'AskNow',
      give: { resources: {}, cards: [{ ActionCard: game.players[3].action_cards[0] }] },
      take: { resources: {}, cards: [{ ActionCard: game.players[2].action_cards[0] }] },
    } } }), 3);
    const pendingOffers = JSON.parse(raw).trade_offers;
    await showSeat(1);
    const advanceOffer = JSON.parse(engine.webView(engine.stripSecret(raw, 1), 1)).earlyChoices
      .find(offer => offer.key.endsWith('status/advance'));
    const research = page.locator('.research-dialog');
    await page.getByRole('button', { name: 'Advances', exact: true }).click();
    for (const option of advanceOffer.options.slice(0, 2)) {
      const advance = option.response.SelectAdvance;
      await research.locator(`#research-${advance} .research-pick`).click();
      await clickMove(research.getByRole('button', { name: /^Queue .*advance/ }));
      await research.waitFor({ state: 'detached' });
      assert.deepEqual(JSON.parse(raw).early_choices.find(choice => choice.player === 1).response, option.response);
      assert.deepEqual(JSON.parse(raw).trade_offers, pendingOffers);
      await page.getByRole('button', { name: 'Advances', exact: true }).click();
    }
    await clickMove(research.getByRole('button', { name: 'Cancel queued choice', exact: true }));
    assert.equal((JSON.parse(raw).early_choices ?? []).some(choice => choice.player === 1), false);
    assert.deepEqual(JSON.parse(raw).trade_offers, pendingOffers);
    const bounds = await page.evaluate(() => ({ width: innerWidth, scroll: document.documentElement.scrollWidth }));
    assert.ok(bounds.scroll <= bounds.width, `no horizontal page overflow: ${JSON.stringify(bounds)}`);
    assert.deepEqual(errors, []);
    console.log(`${size}: adjacent seating, tabbed builder, Ask now, live Leave open, notification, Action/Objective/Wonder marks + inline swaps, and live storage-waste warnings passed (${sent.length} engine submissions)`);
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
