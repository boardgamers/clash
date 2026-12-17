import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { chromium } from 'playwright';

const engine = createRequire(import.meta.url)('../.engine/server.js');
const screenshotPrefix = process.env.CLASH_SCREENSHOT_PREFIX ?? '/tmp/moon-3fb949d3-team-polish';
const game = JSON.parse(await engine.init(4, [], { teams: true, civilization: 'Random' }, 'team-polish', {}));
game.players[0].name = 'Aurelia';
game.players[1].name = 'Geode';
game.players[0].action_cards = [1];
game.players[1].action_cards = [3];
game.players[0].objective_cards = [12];
game.players[1].objective_cards = [10];
game.players[0].resources = { food: 3, wood: 3, ore: 1 };
game.players[1].resources = { food: 3, wood: 3, ore: 5 };
game.players[0].wonder_cards = ['Pyramids'];
game.players[1].wonder_cards = ['GreatLibrary'];
const view = state => JSON.parse(engine.webView(JSON.stringify(state), 0));
function withScores(a, b) {
  const state = structuredClone(game);
  const teams = view(state).teams;
  for (const [index, target] of [[0, a], [2, b]]) {
    const score = teams.find(t => t.players.includes(index)).score;
    state.players[index].special_victory_points ??= [];
    state.players[index].special_victory_points.push({ points: target - score, origin: { Ability: 'Team preview' }, attribution: 'Events' });
  }
  return engine.stripSecret(JSON.stringify(state), 0);
}
const browser = await chromium.launch({ headless: true, args: ['--use-gl=angle', '--use-angle=swiftshader'] });
try {
  const page = await browser.newPage({ viewport: { width: 390, height: 844 } });
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  await page.route('**/*', async route => {
    const path = new URL(route.request().url()).pathname;
    if (path === '/') return route.fulfill({ contentType: 'text/html', body: '<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><div id="app"></div><script src="/viewer.js"></script>' });
    if (!['/viewer.js', '/server_bg.wasm'].includes(path)) return route.abort();
    return route.fulfill({ contentType: path.endsWith('.wasm') ? 'application/wasm' : 'text/javascript', body: await readFile(new URL('../dist' + path, import.meta.url)) });
  });
  await page.goto('http://clash.test');
  await page.evaluate(state => {
    window.host = clash3d.launch('#app');
    window.sent = [];
    host.on('move', action => sent.push(action));
    host.emit('player', { index: 0 });
    host.emit('theme', { dark: false });
    host.emit('preferences', { sound: false, platformChat: true });
    host.emit('state', state);
    host.emit('chat:state', { canSend: true, unread: 2, readState: { userId: 'me', lastReadAt: 0 } });
  }, withScores(8.5, 9.5));
  const teamA = page.getByRole('button', { name: 'Team A: 8.5 victory points', exact: true });
  await teamA.waitFor();
  const chat = page.getByRole('button', { name: 'Open team and table chat', exact: true });
  await chat.locator('.unread').waitFor();
  assert.equal(await chat.locator('.unread').innerText(), '2');
  await page.evaluate(() => host.emit('chat:appended', [{ _id: 'team-polish-primary', type: 'text', authorId: 'ally', playerIndex: 1, createdAt: new Date().toISOString(), text: 'Table message' }]));
  assert.equal(await chat.locator('.unread').innerText(), '2', 'host total already includes primary messages');
  await page.evaluate(() => host.emit('chat:state', { canSend: true, unread: 0 }));
  await chat.locator('.unread').waitFor({ state: 'detached' });
  await page.evaluate(() => host.emit('chat:state', { canSend: true }));
  await page.waitForFunction(() => document.querySelector('button[aria-label="Open team and table chat"] .unread')?.textContent === '1');
  await page.evaluate(() => host.emit('chat:state', { canSend: true, unread: 2 }));
  await page.waitForFunction(() => document.querySelector('button[aria-label="Open team and table chat"] .unread')?.textContent === '2');

  for (const width of [320, 390]) {
    await page.setViewportSize({ width, height: 844 });
    for (const [a, b] of [[8.5, 9.5], [19.5, 19.5], [102.5, 102.5]]) {
      await page.evaluate(state => host.emit('state', state), withScores(a, b));
      await page.getByRole('button', { name: `Team A: ${a} victory points`, exact: true }).waitFor();
      const measurements = await page.locator('.team-pill').evaluateAll(pills => pills.map(pill => {
        const label = pill.querySelector('.team-pill-label');
        const score = pill.querySelector('.team-pill-score');
        const p = pill.getBoundingClientRect(), l = label.getBoundingClientRect(), s = score.getBoundingClientRect();
        return { text: pill.innerText, overflow: pill.scrollWidth > pill.clientWidth, left: l.left >= p.left, right: s.right <= p.right, separate: l.right <= s.left, sameLine: Math.abs((l.top + l.bottom) / 2 - (s.top + s.bottom) / 2) < 1 };
      }));
      for (const m of measurements) {
        assert(!m.overflow && m.left && m.right && m.separate && m.sameLine, JSON.stringify({ width, a, b, ...m }));
        assert(!m.text.includes('Team'), 'mobile label is compact');
      }
      console.log('Unclipped mobile score pills:', width, a, b);
      if (width === 390 && a === 8.5) {
        await page.screenshot({ path: `${screenshotPrefix}-mobile.png` });
      }
      if (width === 320 && a === 102.5) {
        await page.screenshot({ path: `${screenshotPrefix}-320-large-scores.png` });
      }
    }
  }
  await page.setViewportSize({ width: 1100, height: 1100 });
  await page.evaluate(state => host.emit('state', state), withScores(8.5, 9.5));
  await teamA.waitFor();
  assert.match(await teamA.innerText(), /Team A/);
  const teammate = view(game).teammateCards[0];
  for (const [kind, button, dialog] of [
    ['action', /^Action cards: 1$/, '.cards-dialog'],
    ['objective', /^Objectives: 1 card$/, '.objectives-dialog'],
    ['wonder', /^Wonders: 1 card$/, '.wonders-dialog'],
  ]) {
    if (kind === 'wonder') await page.setViewportSize({ width: 1100, height: 1400 });
    await page.getByRole('button', { name: button }).click();
    const panel = page.locator(dialog);
    await panel.waitFor();
    const shared = panel.locator('.teammate-cards');
    await shared.waitFor();
    assert.match(await shared.innerText(), /Geode \(Teammate\)/);
    assert.match(await shared.innerText(), /Shared hand · Read-only/);
    assert.equal(await shared.locator('.card-play-button, input, select').count(), 0, 'teammate cards cannot be played or edited');
    assert.equal(await shared.locator(kind === 'action' ? '.play-card' : kind === 'objective' ? '.objective-card' : '.wonder-card').count(), 1);
    assert.equal(await page.evaluate(() => sent.length), 0);
    if (kind === 'objective') {
      const own = panel.locator(':scope > .objective-card');
      assert.equal(await own.getByRole('button', { name: 'Mark tradable', exact: true }).count(), 1);
      assert.equal(await own.locator('.objective-queue-action').count(), 0, 'teammate readiness does not let the owner claim it');
      for (const [hand, name, cappedOre] of [[shared, 'Well Stocked', '3'], [own, 'Ore!', '5']]) {
        const objective = hand.locator('.objective-condition').filter({ has: page.getByRole('heading', { name, exact: true }) });
        const yours = objective.getByRole('region', { name: 'Your progress', exact: true });
        const theirs = objective.getByRole('region', { name: "Teammate's progress", exact: true });
        assert.equal(await yours.getByRole('meter', { name: 'Ore', exact: true }).getAttribute('value'), '1');
        assert.equal(await theirs.getByRole('meter', { name: 'Ore', exact: true }).getAttribute('value'), cappedOre);
        assert.equal(await yours.locator('.objective-ready').count(), 0);
        assert.equal(await theirs.locator('.objective-ready').count(), 1);
        for (const width of [320, 1100]) {
          await page.setViewportSize({ width, height: 1100 });
          await objective.scrollIntoViewIfNeeded();
          assert(await panel.evaluate(el => el.scrollWidth <= el.clientWidth), 'Objective comparison fits the dialog');
          await page.screenshot({ path: `${screenshotPrefix}-objective-${name === 'Ore!' ? 'own' : 'shared'}-${width}.png` });
        }
      }
    }
    await shared.scrollIntoViewIfNeeded();
    await page.screenshot({ path: `${screenshotPrefix}-${kind}s.png` });
    await panel.locator('[data-panel-close]').click();
    console.log('Teammate hand dialog:', kind, teammate.civilization, teammate.playerName);
  }
  assert.deepEqual(errors, []);
  console.log('Team polish smoke passed. Screenshots:', screenshotPrefix + '-*.png');
} finally {
  await browser.close();
}
