// npm run build && node scripts/spectator-toolbar-smoke.mjs
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { readFileSync } from 'node:fs';
import { chromium } from 'playwright';
import { startPreview } from './raiders-preview.mjs';
import { raidersFixture } from './raiders-fixture.mjs';

const engine = createRequire(import.meta.url)('../.engine/server.js');
const server = await startPreview(0);
const browser = await chromium.launch({ headless: true, args: ['--use-gl=angle', '--use-angle=swiftshader'] });
const labels = ['Collect resources', 'Advances', 'Manage cities', 'Recruit units', 'Increase happiness',
  'Move units and found cities', 'Cultural influence', 'Abilities', 'Undo last action', 'End turn'];
const inspections = [['Collect resources','Collect'], ['Advances', 'Advances'], ['Manage cities', 'Cities'],
  ['Recruit units','Recruit'], ['Increase happiness','Happiness'], ['Move units and found cities','Move'],
  ['Cultural influence','Influence'], ['Abilities','Abilities']];
try {
  for (const width of [1400, 390]) {
    const page = await browser.newPage({ viewport: { width, height: width === 390 ? 740 : 900 } });
    const errors = [];
    page.on('pageerror', e => errors.push(e.message));
    await page.goto(`http://127.0.0.1:${server.address().port}/?seat=spectator`);
    const toolbar = page.locator('.spectator-actions');
    await toolbar.waitFor();
    const game = await raidersFixture(engine);
    // Deliberately populated private hands must never become toolbar data.
    game.players[0].action_cards = [122, 122];
    game.players[0].objective_cards = [16, 16, 16];
    game.players[0].wonder_cards = ['GreatLibrary'];
    game.players[1].action_cards = [];
    game.players[1].objective_cards = [16];
    game.players[1].wonder_cards = [];
    game.players[1].advances.push('Bartering');
    game.players[0].cities[0].city_pieces = { market: 0 };
    game.players[0].cities[1].city_pieces = { market: 0 };
    for (const [index, player] of game.players.slice(0, 2).entries()) {
      player.resources = { food: index + 1, wood: 2, ore: 3, ideas: 4, gold: 5, mood_tokens: 6, culture_tokens: 7 };
      player.resource_limit = { food: 7, wood: 7, ore: 7, ideas: 7, gold: 7 };
    }
    async function checkHeader(waiting = false) {
      assert.equal(await page.locator('.turn-copy strong').textContent(),
        `Spectating ${await page.locator('.spectated-player').textContent()}`, 'identity has a word separator');
      const layout = await page.locator('.turn-copy').evaluate(node => {
        const title = node.querySelector('strong');
        const identity = node.querySelector('.spectated-player');
        const action = node.querySelector('.waiting-action');
        return {
          titleWhiteSpace: getComputedStyle(title).whiteSpace,
          actionWhiteSpace: action && getComputedStyle(action).whiteSpace,
          titleHeight: title.getBoundingClientRect().height,
          lineHeight: parseFloat(getComputedStyle(title).lineHeight),
          sameLine: title.querySelector('span').getBoundingClientRect().y === identity.getBoundingClientRect().y,
          children: node.children.length,
          actionHeight: action?.getBoundingClientRect().height,
          actionLineHeight: action && parseFloat(getComputedStyle(action).lineHeight),
        };
      });
      assert(layout.sameLine, 'Spectating and civilization share first line');
      assert.equal(layout.titleWhiteSpace, 'nowrap');
      if (waiting) assert.equal(layout.actionWhiteSpace, 'nowrap');
      assert.equal(layout.children, waiting ? 2 : 1, 'at most two header lines');
      assert(layout.titleHeight <= layout.lineHeight + 1, 'title does not wrap');
      if (waiting) assert(layout.actionHeight <= layout.actionLineHeight + 1, 'waiting text does not wrap');
    }
    async function update() {
      await page.evaluate(raw => host.emit('state', raw), engine.stripSecret(JSON.stringify(game), undefined));
    }
    for (const active of [0, 1]) {
      game.current_player_index = active;
      await update();
      await page.waitForFunction(civ => document.querySelector('.spectated-player')?.textContent === civ, game.players[active].civilization);
      assert.match(await page.locator('.turn-banner').innerText(), /Spectating/);
      await checkHeader();
      const resourceBar = page.locator('.resource-bar');
      assert(await resourceBar.isVisible(), 'public resources visible on desktop and mobile');
      assert.equal(await resourceBar.getAttribute('aria-label'), game.players[active].civilization);
      assert.deepEqual((await resourceBar.locator('.resource strong').allTextContents()).map(s => s.replace(/\s/g, '')),
        [String(active + 1) + '/7', '2/7', '3/7', '4/7', '5/7', '6', '7']);
      assert.deepEqual(await page.locator('.public-hand-count .card-count').allTextContents(), active ? ['0', '0', '1'] : ['2', '1', '3']);
      for (const resource of await resourceBar.locator('.resource').all()) {
        const box = await resource.boundingBox();
        assert(box.x >= 0 && box.x + box.width <= width + 1, 'resource fits viewport');
      }
      assert.equal(await toolbar.locator('button').count(), 10);
      assert.deepEqual(await toolbar.locator('button').evaluateAll(nodes => nodes.map(n => n.getAttribute('aria-label'))), labels);
      assert.deepEqual(await toolbar.locator('button:enabled').evaluateAll(nodes => nodes.map(n => n.getAttribute('aria-label'))), inspections.map(([name]) => name));
      for (const label of labels) {
        const button = toolbar.getByRole('button', { name: label, exact: true, includeHidden: true });
        const mobileHidden = width === 390 && ['Recruit units', 'Increase happiness'].includes(label);
        assert.equal(await button.isVisible(), !mobileHidden, label);
        if (!mobileHidden) {
          const box = await button.boundingBox();
          assert(box.x >= 0 && box.y >= 0 && box.x + box.width <= width + 1, label);
        }
      }
      const panels = {
        Collect: '.board-collection', Advances: '.research-dialog', Cities: '.city-dialog',
        Recruit: '.city-dialog', Happiness: '.happiness-panel', Move: '.settler-panel',
        Influence: '.abilities-panel.influence-mode', Abilities: '.abilities-panel',
      };
      for (const [name, tab] of inspections) {
        const button = toolbar.getByRole('button', { name, exact: true });
        if (await button.isVisible()) await button.click();
        else {
          await toolbar.getByRole('button', { name: 'Manage cities', exact: true }).click();
          await page.locator('.city-tabs').getByRole('button', { name: tab, exact: true }).click();
        }
        const panel = page.locator(panels[tab]);
        await panel.waitFor();
        assert.equal(await page.locator('.public-inspection, .inspection-tabs').count(), 0);
        assert.doesNotMatch(await panel.innerText(), /Public information only|Private requirements are not evaluated/);
        if (tab === 'Recruit') {
          await panel.getByRole('button', {name:'Add Settler', exact:true}).click();
          assert.equal(await panel.getByLabel('Settler selected', {exact:true}).textContent(), '1');
          assert.equal(await panel.locator('.recruit-confirm button.primary').isDisabled(), true);
          assert.match(await panel.locator('.recruit-pay-total').innerText(), /2/);
          assert.doesNotMatch(await panel.innerText(), /City cannot activate again/);
        }
        if (tab === 'Cities') {
          await panel.locator('.building-option:not(.owned)').first().click();
          assert.equal(await panel.locator('.city-confirm button.primary').isDisabled(), true);
        }
        if (tab === 'Collect') {
          await panel.locator('.collection-tile-list summary').click();
          await panel.locator('.collection-choices button').first().click();
          assert.equal(await panel.locator('.collect-submit').isDisabled(), true);
          assert.match(await panel.locator('.collect-submit').getAttribute('aria-label'), /Collect resources:/);
        }
        if (tab === 'Happiness' && active === 1) {
          const hex = page.locator('.map-hit-target[data-position="D8"]');
          await hex.focus(); await page.keyboard.press('Enter');
          assert(await panel.locator('.happiness-selected button').count() > 0);
          assert.equal(await panel.locator('.happiness-map-footer button').isDisabled(), true);
        }
        if (tab === 'Move') {
          const unit = panel.locator('.unit-choice').first();
          if (await unit.count()) await unit.click();
        }
        if (tab === 'Abilities') assert.equal(await panel.locator('button.primary:enabled').count(), 0);
        if (tab === 'Influence' && active === 1) {
          const hex = page.locator('.map-hit-target[data-position="D9"]');
          await hex.waitFor({state:'attached'});
          await hex.focus();
          await page.keyboard.press('Enter');
          const choose = panel.getByRole('button', {name:'Choose payment'});
          await choose.waitFor();
          await choose.click();
          const methods = panel.locator('.influence-methods button');
          assert(await methods.count() > 0);
          assert.equal(await panel.locator('.influence-methods button:enabled').count(), 0);
          await methods.evaluateAll(nodes => nodes.forEach(n => n.click()));
        }
        if (active === 1 && ['Influence','Abilities','Recruit'].includes(tab))
          await page.screenshot({path:`/tmp/clash-spectator-regular-${tab.toLowerCase()}-${width}.png`});
        await panel.locator('[data-panel-close]').first().click();
        await panel.waitFor({state:'detached'});
      }
      assert.equal(await page.locator('button.cards-button').count(), 1);
      assert.equal(await page.locator('button.wonders-button, button.objectives-button').count(), 0);
      await page.locator('button.cards-button').click();
      const cards = page.locator('.cards-dialog');
      await cards.waitFor();
      assert.equal(await cards.getByRole('button', { name: /^Hand\b/ }).count(), 0);
      for (const pile of ['actions', 'events', 'objectives', 'wonders']) {
        assert(await cards.getByRole('button', { name: new RegExp(`^Discarded ${pile} `) }).isVisible());
      }
      await cards.getByRole('button', { name: 'Close action cards', exact: true }).click();
      await cards.waitFor({ state: 'detached' });
      assert.equal(await page.locator('.public-hand-count').count(), 3);
      await page.locator('.public-hand-count').evaluateAll(nodes => nodes.forEach(n => n.click()));
      assert.equal(await page.locator('.cards-dialog, .objectives-dialog, .wonders-dialog').count(), 0);
      // Native disabled activation must not open a gameplay panel or emit any move.
      await toolbar.locator('button:disabled').evaluateAll(nodes => nodes.forEach(n => n.click()));
      assert.equal(await page.locator('.research-dialog, .city-dialog, .decision-panel').count(), 0);
      assert.deepEqual(await page.evaluate(() => sent), []);
      assert.doesNotMatch(await page.locator('.player-list').textContent(), /You/);
      if (active === 0) await page.screenshot({ path: `/tmp/clash-spectator-resources-${width}.png` });
    }
    // Public waiting context must not replace the spectator identity or expose a decision.
    game.actions_left = 0;
    await update();
    await page.waitForFunction(() => document.querySelector('.waiting-action')?.textContent === 'End their turn');
    assert.match(await page.locator('.turn-banner').innerText(), /Spectating/);
    assert(await toolbar.isVisible());
    await checkHeader(true);
    // Real public advance-choice event, with no borrowing of the choosing seat's view.
    game.events = JSON.parse(readFileSync(new URL('../../server/tests/test_games/status_phase/illegal_free_advance.json', import.meta.url), 'utf8')).events;
    game.events[0].player = 1;
    await update();
    await page.waitForFunction(() => document.querySelector('.waiting-action')?.textContent?.includes('advance'));
    await checkHeader(true);
    assert.equal(await page.locator('.research-dialog, .decision-panel').count(), 0);
    for (const dark of [true, false]) {
      await page.evaluate(dark => host.emit('theme', { dark }), dark);
      await page.waitForFunction(dark => document.querySelector('.game-shell').classList.contains('dark') === dark, dark);
      await page.screenshot({ path: `/tmp/clash-spectator-waiting-${width}-${dark ? 'dark' : 'light'}.png` });
    }
    game.events = [];
    game.actions_left = 3;
    await update();
    await page.waitForFunction(() => !document.querySelector('.waiting-action'));
    // A public choosing-player change closes any stale inspector.
    await toolbar.getByRole('button', { name: 'Manage cities', exact: true }).click();
    game.current_player_index = 0;
    await update();
    await page.locator('.city-dialog').waitFor({state:'detached'});
    for (const dark of [true, false]) {
      await page.evaluate(dark => host.emit('theme', { dark }), dark);
      await page.waitForFunction(dark => document.querySelector('.game-shell').classList.contains('dark') === dark, dark);
      await page.screenshot({ path: `/tmp/clash-spectator-toolbar-${width}-${dark ? 'dark' : 'light'}.png` });
    }
    assert.deepEqual(await page.evaluate(() => sent), []);
    assert.deepEqual(errors, []);
    const spectatorLayout = await toolbar.locator('button:visible').evaluateAll(nodes => nodes.map(n => ({
      label: n.getAttribute('aria-label'), width: Math.round(n.getBoundingClientRect().width),
    })));
    // Switching back to a real seat retains the same action order and responsive layout.
    await page.goto(`http://127.0.0.1:${server.address().port}/?seat=1`);
    await page.locator('.board-actions').waitFor();
    assert.equal(await page.locator('.spectator-actions').count(), 0);
    assert(await page.locator('.resource-bar[aria-label="Your resources"]').isVisible());
    assert.equal(await page.locator('.public-hand-count').count(), 0);
    assert.deepEqual(await page.locator('.board-actions button:visible').evaluateAll(nodes => nodes.map(n => ({
      label: n.getAttribute('aria-label'), width: Math.round(n.getBoundingClientRect().width),
    }))), spectatorLayout);
    game.current_player_index = 0;
    await page.evaluate(raw => host.emit('state',raw),engine.stripSecret(JSON.stringify(game),1));
    await page.evaluate(() => host.emit('preferences',{sound:false,availableOnly:true}));
    for (const [name, tab, selector] of [
      ['Recruit units','Recruit','.city-dialog'], ['Abilities','Abilities','.abilities-panel'],
      ['Cultural influence','Influence','.abilities-panel.influence-mode'],
    ]) {
      const button = page.locator('.board-actions').getByRole('button',{name,exact:true});
      if(await button.isVisible()) await button.click();
      else {
        await page.locator('.board-actions').getByRole('button',{name:'Manage cities',exact:true}).click();
        await page.locator('.city-tabs').getByRole('button',{name:tab,exact:true}).click();
      }
      const panel=page.locator(selector);
      await panel.waitFor();
      if(tab === 'Influence') {
        const hex=page.locator('.map-hit-target[data-position="D9"]');
        await hex.focus(); await page.keyboard.press('Enter');
        await panel.getByRole('button',{name:'Choose payment'}).click();
        assert.equal(await panel.locator('.influence-methods button:enabled').count(),0);
      }
      await page.screenshot({path:`/tmp/clash-waiting-regular-${tab.toLowerCase()}-${width}.png`});
      await panel.locator('[data-panel-close]').first().click();
    }
    assert.deepEqual(await page.evaluate(()=>sent),[]);
    assert.deepEqual(errors,[]);
    game.current_player_index = 1;
    await page.evaluate(raw => host.emit('state',raw),engine.stripSecret(JSON.stringify(game),1));
    const influenceLaunch = page.locator('.board-actions').getByRole('button',{name:'Cultural influence',exact:true});
    await influenceLaunch.click();
    const activePanel = page.locator('.abilities-panel.influence-mode');
    await activePanel.waitFor();
    const activeHex = page.locator('.map-hit-target[data-position="D9"]');
    await activeHex.focus(); await page.keyboard.press('Enter');
    await activePanel.getByRole('button',{name:'Choose payment'}).click();
    assert(await activePanel.locator('.influence-methods button:enabled').count() > 0);
    assert.deepEqual(await activePanel.locator('.influence-steps li').allTextContents(), ['Hex','Destination','Source','Payment']);
    await page.screenshot({path:`/tmp/clash-active-regular-influence-${width}.png`});
    await activePanel.locator('[data-panel-close]').first().click();
    assert.deepEqual(await page.evaluate(()=>sent),[]);
    await page.screenshot({ path: `/tmp/clash-player-toolbar-${width}.png` });
    await page.close();
  }
  console.log('Regular spectator/player panels: all toolbar launchers, local public selections, disabled execution, active/spectator Influence parity, no private hands or moves; desktop/mobile screenshots in /tmp.');
} finally { await browser.close(); await new Promise(resolve => server.close(resolve)); }
