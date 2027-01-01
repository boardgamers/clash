import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { chromium } from 'playwright';

// Release-bundle smoke only: no Vite, network, live games, or preview-only App props.
// Run after npm run build. DESKTOP_HAND_SCREENSHOTS optionally sets a capture path prefix.
const engine = createRequire(import.meta.url)('../.engine/server.js');
const origin = 'http://clash.test';
const screenshotPrefix = process.env.DESKTOP_HAND_SCREENSHOTS;
let fresh = await engine.init(2, [], { civilization: 'ChooseCivilization' }, 'desktop-hand-smoke', {});
for (const civilization of ['Rome', 'Greece']) {
  fresh = engine.tryMove(fresh, JSON.stringify({ ChooseCivilization: civilization }), engine.currentPlayer(fresh));
}
const seat = engine.currentPlayer(fresh);
const freshGame = JSON.parse(fresh);
// These are actual unique engine card IDs, including the two normally dealt hands.
const largeActions = [...new Set([
  ...freshGame.action_cards_left,
  ...freshGame.players.flatMap(player => player.action_cards ?? []),
])];
assert.ok(largeActions.length >= 40, 'fresh deck plus dealt cards supplies a genuinely large hand');

function fixture(large = false) {
  const game = structuredClone(freshGame);
  const player = game.players[seat];
  Object.assign(player, {
    advances: ['Farming', 'Mining', 'Storage', 'Writing', 'Engineering', 'Tactics'],
    resources: { food: 7, wood: 7, ore: 7, ideas: 7, gold: 7, mood_tokens: 7, culture_tokens: 7 },
    action_cards: large ? largeActions : [1, 7, 9, 155],
    objective_cards: [1, 13, 19],
    wonder_cards: ['GreatMausoleum'],
  });
  player.resource_limit = { ...player.resources };
  // Synthetic grants, just like DesktopPlanningPreview, without duplicate ownership.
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
const huge = fixture(true);

function privateSnapshot(raw, viewingSeat) {
  // Every new seat gets its own filtered snapshot and a fresh viewer. Never send
  // the source game, webView metadata, or reference catalogs to the page as a hand.
  const safe = engine.stripSecret(raw, viewingSeat);
  const game = JSON.parse(safe);
  for (const player of game.players.filter(p => p.id !== viewingSeat)) {
    // Great Architect (155) is a public incident reward, deliberately retained
    // by stripSecret; ordinary private action cards must all be placeholders.
    assert.ok((player.action_cards ?? []).every(id => id === 0 || id === 155), 'other private action identities are stripped');
    assert.ok((player.objective_cards ?? []).every(id => id === 0), 'other objective identities are stripped');
    assert.ok((player.wonder_cards ?? []).every(id => id === 'Hidden'), 'other wonder identities are stripped');
  }
  return safe;
}
function handKeys(raw, viewingSeat) {
  if (viewingSeat === undefined) return [];
  const player = JSON.parse(raw).players[viewingSeat];
  return [
    ...(player.action_cards ?? []).map(id => `action:${id}`),
    ...(player.objective_cards ?? []).map(id => `objective:${id}`),
    ...(player.wonder_cards ?? []).map(id => `wonder:${id}`),
  ];
}
const assets = new Map();
async function asset(path) {
  if (!assets.has(path)) assets.set(path, await readFile(new URL(`../dist${path}`, import.meta.url)));
  return assets.get(path);
}
const browser = await chromium.launch({
  headless: true,
  args: ['--use-gl=angle', '--use-angle=swiftshader'],
});
async function open(raw, viewingSeat, width = 1400, height = 900, showHandTray = true) {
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
    // Serve the release's locale JSON too (stable names, or hashed assets),
    // without enabling arbitrary fixture/catalog files or external requests.
    const locale = /^\/[a-z]{2}(?:-[A-Z]{2})?\.json$/.test(path) || /^\/assets\/[\w-]+\.json$/.test(path);
    if (!['/viewer.js', '/server_bg.wasm'].includes(path) && !locale) return route.abort();
    return route.fulfill({
      contentType: path.endsWith('.wasm') ? 'application/wasm' : path.endsWith('.json') ? 'application/json' : 'text/javascript',
      body: await asset(path),
    });
  });
  await page.goto(origin);
  await page.evaluate(({ state, seat, showHandTray }) => {
    window.host = clash3d.launch('#app');
    window.sent = [];
    host.on('move', action => sent.push(action));
    host.emit('preferences', { sound: false, locale: 'en', replayAutoplay: false, ...(showHandTray !== null ? { showHandTray } : {}) });
    host.emit('player', { index: seat });
    host.emit('theme', { dark: false });
    host.emit('state', state);
  }, { state: privateSnapshot(raw, viewingSeat), seat: viewingSeat, showHandTray });
  await page.locator('.map-world canvas').waitFor();
  await page.getByRole('button', { name: 'Advances', exact: true }).waitFor();
  return { page, errors };
}
async function noMoves(page) {
  assert.deepEqual(await page.evaluate(() => sent), [], 'browsing never submits an action');
}
async function noViewportOverflow(page) {
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth && document.body.scrollWidth <= innerWidth), 'no horizontal viewport overflow');
}
async function exactHand(page, raw, viewingSeat) {
  const expected = handKeys(raw, viewingSeat);
  await page.waitForFunction(count => document.querySelectorAll('.hand-chip').length === count, expected.length);
  assert.deepEqual((await page.locator('.hand-chip').evaluateAll(nodes => nodes.map(node => node.dataset.cardKey))).sort(), expected.sort(), 'tray contains only the actual private hand, never the metadata catalogs');
}
async function capture(page, name) {
  if (screenshotPrefix) await page.screenshot({ path: `${screenshotPrefix}-${name}.png` });
}
async function finish({ page, errors }) {
  assert.deepEqual(errors, [], 'no uncaught browser errors');
  await page.close();
}
// Start at the exposed lower edge, not the covered center of an overlapping card.
async function hoverExposed(page, chip) {
  await page.mouse.move(700, 150);
  const point = await chip.evaluate(node => {
    const box = node.getBoundingClientRect();
    for (let x = box.left + 4; x < box.right - 4; x += 4) {
      const y = box.bottom - 4;
      if (document.elementFromPoint(x, y)?.closest('.hand-chip') === node) return { x, y };
    }
    return null;
  });
  assert.ok(point, 'overlapping card retains a reachable lower edge');
  await page.mouse.move(point.x, point.y);
  await page.locator('.hand-preview').waitFor();
  return point;
}

try {
  const defaultCollapsed = await open(normal, seat, 1400, 900, null);
  await defaultCollapsed.page.locator('.desktop-hand-tray.collapsed').waitFor();
  assert.equal(await defaultCollapsed.page.locator('.hand-chip').count(), 0, 'hand tray is collapsed by default');
  await defaultCollapsed.page.getByRole('button', { name: 'Show hand', exact: true }).waitFor();
  await finish(defaultCollapsed);

  const desktop = await open(normal, seat);
  const { page } = desktop;
  await exactHand(page, normal, seat);
  const tray = page.locator('.desktop-hand-tray');
  await page.waitForFunction(() => parseFloat(getComputedStyle(document.querySelector('.desktop-hand-tray')).getPropertyValue('--hand-overlap')) > 6);
  const layout = await tray.evaluate(node => {
    const style = getComputedStyle(node), box = node.getBoundingClientRect();
    const chips = node.querySelector('.hand-chips').getBoundingClientRect();
    const toggle = node.querySelector('.hand-toggle').getBoundingClientRect();
    return { background: style.backgroundColor, padding: style.padding, left: box.left, right: box.right,
      groupLeft: chips.left, groupRight: toggle.right, overlap: parseFloat(style.getPropertyValue('--hand-overlap')),
      widths: [...node.querySelectorAll('.hand-chip')].map(chip => chip.getBoundingClientRect().width) };
  });
  assert.equal(layout.background, 'rgba(0, 0, 0, 0)', 'no opaque tray backing');
  assert.equal(layout.padding, '0px');
  assert.ok(await tray.evaluate(node => {
    const panel = node.parentElement.querySelector('.floating-panel');
    return panel && Number(getComputedStyle(node).zIndex) < Number(getComputedStyle(panel).zIndex);
  }), 'browsing tray stays below floating action/decision panels');
  assert.ok(Math.abs((layout.groupLeft + layout.groupRight) / 2 - (layout.left + layout.right) / 2) <= 2, 'hand centered in available map lane');
  assert.ok(layout.widths.every(width => Math.abs(width - 180) < 1), 'cards retain fixed width');
  assert.ok(layout.overlap > 6, 'hand overlaps rather than shrinking cards');
  const quick = page.locator('[data-card-key="action:1"]');
  assert.equal(await quick.locator('[aria-label="1 Culture"]').count(), 1, 'culture cost is visible on the chip');
  const exposed = await hoverExposed(page, quick);
  assert.equal(await quick.getAttribute('aria-pressed'), 'false', 'hover is not a pin or play');
  const preview = page.locator('.hand-preview');
  assert.match(await preview.innerText(), /Advance/);
  const popup = await preview.boundingBox();
  // Move vertically through the padded bridge, then into the popover. A direct
  // Playwright locator click alone would not catch a pointerleave gap regression.
  const raised = await quick.boundingBox();
  const bridgeX = Math.max(popup.x + 8, Math.min(exposed.x, popup.x + popup.width - 8));
  await page.mouse.move(bridgeX, raised.y + raised.height / 2, { steps: 8 });
  await page.mouse.move(bridgeX, popup.y + popup.height - 8, { steps: 16 });
  await page.mouse.move(popup.x + popup.width / 2, popup.y + popup.height / 2, { steps: 8 });
  assert.ok(await preview.isVisible(), 'popover survives real pointer travel from exposed card');
  assert.match(await preview.innerText(), /Advance/);
  assert.equal(await preview.locator('footer [aria-label="1 Culture"]').count(), 1, 'explicit play repeats the culture cost');
  await noMoves(page);
  await page.getByRole('button', { name: 'Pin card', exact: true }).click();
  assert.equal(await quick.getAttribute('aria-pressed'), 'true');
  await page.mouse.move(700, 150);
  assert.ok(await preview.isVisible(), 'pinned preview persists away from the hand');
  await page.getByRole('button', { name: 'Close card preview', exact: true }).click();
  await hoverExposed(page, quick);
  await quick.click({ position: { x: 8, y: (await quick.boundingBox()).height - 4 } });
  assert.equal(await quick.getAttribute('aria-pressed'), 'true', 'card click only pins');
  await noMoves(page);
  await page.getByRole('button', { name: 'Close card preview', exact: true }).click();

  await hoverExposed(page, page.locator('.objective-chip').first());
  assert.ok(await preview.locator('.objective-condition').count() > 0, 'objective retains rich conditions');
  await noMoves(page);
  await page.mouse.move(700, 150);
  await hoverExposed(page, page.locator('.wonder-chip'));
  assert.equal(await preview.locator('.wonder-card').count(), 1);
  assert.equal(await preview.locator('.wonder-card').evaluate(node => getComputedStyle(node).backgroundColor), 'rgba(0, 0, 0, 0)', 'wonder popover has no nested tinted background');
  await page.getByRole('button', { name: 'Open wonders to construct', exact: true }).click();
  await page.getByRole('dialog', { name: 'Wonders', exact: true }).waitFor();
  await noMoves(page);
  await page.getByRole('button', { name: 'Close wonders', exact: true }).click();

  const mapBefore = await page.locator('.map-world').boundingBox();
  const canvasBefore = await page.locator('.map-world canvas').boundingBox();
  await page.getByRole('button', { name: 'Hide hand', exact: true }).click();
  await page.getByRole('button', { name: 'Show hand', exact: true }).waitFor();
  assert.equal(await tray.locator('button').count(), 1, 'collapsed tray is only its toggle');
  assert.equal(await tray.locator('.hand-chip, .hand-chips, .hand-preview').count(), 0);
  assert.equal(await tray.innerText(), '', 'no collapsed backing label');
  assert.deepEqual(await page.locator('.map-world').boundingBox(), mapBefore, 'collapse does not resize map');
  assert.deepEqual(await page.locator('.map-world canvas').boundingBox(), canvasBefore, 'collapse does not resize rendered canvas');
  await capture(page, 'collapsed');
  await page.getByRole('button', { name: 'Show hand', exact: true }).click();
  await exactHand(page, normal, seat);
  await noViewportOverflow(page);
  await capture(page, 'desktop');

  // Only the explicit Play button submits, and it submits the real engine action.
  await hoverExposed(page, quick);
  await page.getByRole('button', { name: 'Play Advance', exact: true }).click();
  await page.waitForFunction(() => sent.length === 1);
  const submitted = await page.evaluate(() => sent[0]);
  assert.deepEqual(JSON.parse(submitted), { Playing: { ActionCard: 1 } });
  assert.doesNotThrow(() => engine.tryMove(normal, submitted, seat), 'submitted action is engine-legal');
  await finish(desktop);

  const research = await open(normal, seat, 2000, 1338);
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
  await capture(research.page, 'research-2000');
  await finish(research);

  const large = await open(huge, seat);
  await exactHand(large.page, huge, seat);
  const lane = large.page.locator('.hand-chips.overflowing');
  await lane.waitFor();
  assert.ok(await lane.evaluate(node => getComputedStyle(node).overflowX === 'auto' && node.scrollWidth > node.clientWidth), 'large hand enables a real horizontal scrollbar');
  assert.ok((await large.page.locator('.hand-chip').evaluateAll(nodes => nodes.map(node => node.getBoundingClientRect().width))).every(width => Math.abs(width - 180) < 1));
  const cards = large.page.locator('.hand-chip');
  await cards.first().focus();
  const keys = await cards.evaluateAll(nodes => nodes.map(node => node.dataset.cardKey));
  for (let i = 1; i < keys.length; i++) {
    await large.page.keyboard.press('Tab');
    assert.equal(await large.page.evaluate(() => document.activeElement?.getAttribute('data-card-key')), keys[i], 'Tab reaches each successive card');
  }
  assert.ok(await lane.evaluate(node => {
    const last = node.lastElementChild.getBoundingClientRect(), box = node.getBoundingClientRect();
    return node.scrollLeft > 0 && last.left >= box.left - 1 && last.right <= box.right + 1;
  }), 'keyboard navigation scrolls the final card fully into view');
  await noViewportOverflow(large.page);
  await noMoves(large.page);
  await capture(large.page, 'large-hand-last');
  await finish(large);

  const mobile = await open(normal, seat, 390, 740);
  assert.equal(await mobile.page.locator('.desktop-hand-tray').count(), 0, 'mobile retains its existing UI, no desktop tray');
  await noViewportOverflow(mobile.page);
  await noMoves(mobile.page);
  await finish(mobile);

  const spectator = await open(normal, undefined);
  assert.equal(await spectator.page.locator('.desktop-hand-tray, .hand-chip, .hand-preview').count(), 0, 'spectator never sees a private hand');
  await noMoves(spectator.page);
  await finish(spectator);
  // A second clean seat must show its own hand, not the previous seat or catalogs.
  const otherSeat = seat === 0 ? 1 : 0;
  const other = await open(normal, otherSeat);
  await exactHand(other.page, normal, otherSeat);
  await noMoves(other.page);
  await finish(other);

  let replayRaw = normal;
  for (let turn = 0; turn < 2; turn++) {
    replayRaw = engine.tryMove(replayRaw, JSON.stringify({ Playing: 'EndTurn' }), engine.currentPlayer(replayRaw));
  }
  const replay = await open(replayRaw, seat);
  // A fresh viewer first offers the opponent catch-up (paused by preferences).
  await replay.page.getByRole('region', { name: 'Board replay', exact: true }).waitFor();
  assert.equal(await replay.page.locator('.desktop-hand-tray, .hand-chip, .hand-preview').count(), 0, 'private hand also hidden during initial catch-up');
  await replay.page.locator('.playback-exit').click();
  await exactHand(replay.page, replayRaw, seat);
  await replay.page.getByRole('button', { name: 'Replay since your last turn', exact: true }).click();
  await replay.page.getByRole('region', { name: 'Board replay', exact: true }).waitFor();
  assert.equal(await replay.page.locator('.desktop-hand-tray, .hand-chip, .hand-preview').count(), 0, 'live private hand hidden during replay');
  await replay.page.locator('.playback-exit').click();
  await exactHand(replay.page, replayRaw, seat);
  await noMoves(replay.page);
  await finish(replay);
  console.log(`Desktop hand production smoke passed: overlap/hover/play, wonders, collapse, rich 2000×1338 research, ${largeActions.length}-action hand keyboard scrolling, mobile, seat privacy and replay`);
} finally {
  await browser.close();
}
