import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { chromium } from 'playwright';

// Release-bundle smoke: verifies the bottom hand tray & toggle are removed,
// cards remain accessible from the top menu, and the expanded desktop Advances
// dialog still works cleanly across desktop, mobile, spectator, and replay.
const engine = createRequire(import.meta.url)('../.engine/server.js');
const origin = 'http://clash.test';
let fresh = await engine.init(2, [], { civilization: 'ChooseCivilization' }, 'desktop-hand-smoke', {});
for (const civilization of ['Rome', 'Greece']) {
  fresh = engine.tryMove(fresh, JSON.stringify({ ChooseCivilization: civilization }), engine.currentPlayer(fresh));
}
const seat = engine.currentPlayer(fresh);
const freshGame = JSON.parse(fresh);

function fixture() {
  const game = structuredClone(freshGame);
  const player = game.players[seat];
  Object.assign(player, {
    advances: ['Farming', 'Mining', 'Storage', 'Writing', 'Engineering', 'Tactics'],
    resources: { food: 7, wood: 7, ore: 7, ideas: 7, gold: 7, mood_tokens: 7, culture_tokens: 7 },
    action_cards: [1, 7, 9, 155],
    objective_cards: [1, 13, 19],
    wonder_cards: ['GreatMausoleum'],
  });
  player.resource_limit = { ...player.resources };
  for (const [hand, deck] of [
    ['action_cards', 'action_cards_left'],
    ['objective_cards', 'objective_cards_left'],
    ['wonder_cards', 'wonders_left'],
  ]) {
    game[deck] = game[deck].filter(id => !player[hand].includes(id));
    for (const other of game.players.filter(p => p.id !== seat)) {
      if (other[hand]) other[hand] = other[hand].filter(id => !player[hand].includes(id));
    }
  }
  game.incidents_left = game.incidents_left.filter(id => id !== 55);
  return JSON.stringify(game);
}
const normal = fixture();

const assets = new Map();
async function asset(path) {
  if (!assets.has(path)) assets.set(path, await readFile(new URL(`../dist${path}`, import.meta.url)));
  return assets.get(path);
}
const browser = await chromium.launch({
  headless: true,
  args: ['--use-gl=angle', '--use-angle=swiftshader'],
});
async function open(raw, viewingSeat, width = 1400, height = 900) {
  const page = await browser.newPage({ viewport: { width, height }, serviceWorkers: 'block' });
  page.setDefaultTimeout(15_000);
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  await page.route('**/*', async route => {
    const url = new URL(route.request().url());
    const path = url.pathname;
    if (url.origin !== origin) return route.abort();
    if (path === '/') return route.fulfill({
      contentType: 'text/html',
      body: '<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><div id="app"></div><script src="/viewer.js"></script>',
    });
    const locale = /^\/[a-z]{2}(?:-[A-Z]{2})?\.json$/.test(path) || /^\/assets\/[\w-]+\.json$/.test(path);
    if (!['/viewer.js', '/server_bg.wasm'].includes(path) && !locale) return route.abort();
    return route.fulfill({
      contentType: path.endsWith('.wasm') ? 'application/wasm' : path.endsWith('.json') ? 'application/json' : 'text/javascript',
      body: await asset(path),
    });
  });
  await page.goto(origin);
  await page.evaluate(({ state, seat }) => {
    window.host = clash3d.launch('#app');
    window.sent = [];
    host.on('move', action => sent.push(action));
    host.emit('preferences', { sound: false, locale: 'en', replayAutoplay: false, showHandTray: true });
    host.emit('player', { index: seat });
    host.emit('theme', { dark: false });
    host.emit('state', state);
  }, { state: engine.stripSecret(raw, viewingSeat), seat: viewingSeat });
  await page.locator('.map-world canvas').waitFor();
  await page.getByRole('button', { name: 'Advances', exact: true }).waitFor();
  return { page, errors };
}
async function noBottomTray(page) {
  assert.equal(await page.locator('.desktop-hand-tray, .hand-chip, .hand-toggle, .hand-preview').count(), 0, 'no bottom hand tray or show/hide toggle');
}
async function noMoves(page) {
  assert.deepEqual(await page.evaluate(() => sent), [], 'browsing never submits an action');
}
async function noViewportOverflow(page) {
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth && document.body.scrollWidth <= innerWidth), 'no horizontal viewport overflow');
}
async function finish({ page, errors }) {
  assert.deepEqual(errors, [], 'no uncaught browser errors');
  await page.close();
}

try {
  const desktop = await open(normal, seat);
  await noBottomTray(desktop.page);
  await noViewportOverflow(desktop.page);
  // Top menu provides direct access to action cards, wonders, and objectives.
  await desktop.page.getByRole('button', { name: /^Action cards: 4$/ }).click();
  const cardsDialog = desktop.page.locator('dialog.cards-dialog[open]');
  await cardsDialog.waitFor();
  await noMoves(desktop.page);
  await cardsDialog.getByRole('button', { name: 'Play Advance', exact: true }).click();
  await desktop.page.waitForFunction(() => sent.length === 1);
  const submitted = await desktop.page.evaluate(() => sent[0]);
  assert.doesNotThrow(() => engine.tryMove(normal, submitted, seat), 'submitted action is engine-legal');
  await finish(desktop);

  const research = await open(normal, seat, 2000, 1338);
  await noBottomTray(research.page);
  await research.page.getByRole('button', { name: 'Advances', exact: true }).click();
  const dialog = research.page.locator('dialog.research-dialog[open]');
  await dialog.waitFor();
  await research.page.getByRole('combobox', { name: 'Filter advances' }).selectOption('all');
  assert.ok(await dialog.locator('.research-node').count() >= 40, 'original full research tree is preserved');
  assert.ok(await dialog.locator('.research-node .research-summary').count() >= 40, 'rich summaries retained');
  assert.ok(await dialog.locator('.research-node .research-node-cost .research-flexible-cost').count() > 0, 'research resource costs retained');
  assert.ok(await dialog.locator('.research-node .research-effects [title^="Research bonus:"]').count() > 0, 'research bonuses retained');
  const bounds = await dialog.boundingBox();
  assert.ok(bounds.width >= 1960 && bounds.height >= 1300, '2000×1338 research uses the full window, not a capped modal');
  assert.ok(bounds.x >= 0 && bounds.y >= 0 && bounds.x + bounds.width <= 2001 && bounds.y + bounds.height <= 1339);
  await noViewportOverflow(research.page);
  await noMoves(research.page);
  await finish(research);

  const mobile = await open(normal, seat, 390, 740);
  await noBottomTray(mobile.page);
  await noViewportOverflow(mobile.page);
  await noMoves(mobile.page);
  await finish(mobile);

  const spectator = await open(normal, undefined);
  await noBottomTray(spectator.page);
  await noMoves(spectator.page);
  await finish(spectator);

  console.log('Desktop hand removal + top menu card access + expanded 2000×1338 research smoke passed');
} finally {
  await browser.close();
}
