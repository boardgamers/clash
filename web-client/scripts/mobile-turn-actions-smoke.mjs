// npm run build && BASELINE_DIST=/path/to/b1c857c4/web-client/dist node scripts/mobile-turn-actions-smoke.mjs
// Without BASELINE_DIST this still checks the current build; with it every fixture is measured
// against the pre-pips build at the same viewport, seat, theme, and panel state.
import assert from 'node:assert/strict';
import { readFile, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { resolve } from 'node:path';
import { chromium } from 'playwright';

const engine = createRequire(import.meta.url)('../.engine/server.js');
const move = (state, action) => engine.tryMove(state, JSON.stringify(action), engine.currentPlayer(state));
let initial = await engine.init(2, [], { civilization: 'ChooseCivilization' }, 'mobile-turn-actions', {});
for (const civ of ['Greece', 'Japan']) initial = move(initial, { ChooseCivilization: civ });
const game = JSON.parse(initial);
const owner = engine.currentPlayer(initial);
const japan = 1 - owner;
game.players[owner].civilization = 'Greece';
game.players[japan].civilization = 'Japan';
game.players[japan].advances.push('Tactics');
game.players[japan].units[0].position = game.players[owner].cities[0].position;
game.players[japan].units[0].unit_type = 'Infantry';
game.players[owner].action_cards = [25]; // Leadership: gain one action, free action.
game.players[owner].resources.culture_tokens = 5;
game.players[japan].action_cards = [9];

const prefix = process.env.SCREENSHOT_PREFIX ?? '/tmp/moon-5a556661-inline-pips';
const measurementsPath = process.env.MEASUREMENTS_PATH ?? '/tmp/moon-5a556661-inline-pips-measurements.json';
const baselineDist = process.env.BASELINE_DIST ? resolve(process.env.BASELINE_DIST) : null;
const currentDist = new URL('../dist/', import.meta.url);
const measurements = { baselineDist, currentDist: currentDist.pathname, scenarios: [] };
const browser = await chromium.launch({ headless: true, args: ['--use-gl=angle', '--use-angle=swiftshader'] });

async function openPage(width, height, dist, origin) {
  const page = await browser.newPage({ viewport: { width, height } });
  const errors = [];
  page.on('pageerror', (error) => errors.push(error.message));
  page.on('console', (message) => {
    if (message.type() === 'error') errors.push(`console: ${message.text()}`);
  });
  await page.route(`${origin}/`, (route) => route.fulfill({
    contentType: 'text/html',
    body: '<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><div id="app"></div><script src="/viewer.js"></script>',
  }));
  for (const [file, contentType] of [['viewer.js', 'text/javascript'], ['server_bg.wasm', 'application/wasm']]) {
    await page.route(`${origin}/${file}`, async (route) => route.fulfill({
      contentType,
      body: await readFile(dist instanceof URL ? new URL(file, dist) : resolve(dist, file)),
    }));
  }
  await page.goto(`${origin}/`);
  await page.evaluate(() => {
    window.host = clash3d.launch('#app');
    host.emit('preferences', { sound: false });
  });
  return { page, errors };
}

async function show(page, state, seat, dark, isBaseline = false) {
  await page.evaluate(({ state, seat, dark }) => {
    host.emit('player', seat === undefined ? {} : { index: seat });
    host.emit('theme', { dark });
    host.emit('state', state);
  }, { state: engine.stripSecret(state, seat), seat, dark });
  await page.locator('.player-card').first().waitFor();
  await page.locator('header.masthead .age-track .round-label').waitFor();
  // Svelte flushes asynchronously; don't measure the preceding fixture's header.
  const expected = JSON.parse(state);
  await page.waitForFunction(({ round, actions, age, isBaseline }) => {
    const label = document.querySelector('header.masthead .round-label');
    const active = document.querySelector('header.masthead .age-step.current');
    return label?.textContent?.includes(`Round ${round}/3`) && active?.textContent?.includes(
      ['I', 'II', 'III', 'IV', 'V', 'VI', 'VII', 'VIII'][age - 1],
    ) && (isBaseline || (document.querySelector('.mobile-turn-actions')?.getAttribute('aria-label') ?? '').includes(
      `${actions} ${actions === 1 ? 'action' : 'actions'} remaining`,
    ));
  }, { round: expected.round, actions: expected.actions_left, age: expected.age, isBaseline });
  // The baseline has no turn-budget markup to poll for same-round action updates.
  if (isBaseline) await page.evaluate(() => new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve))));
}

async function geometry(page) {
  return page.evaluate(() => {
    const rect = (selector) => {
      const node = document.querySelector(selector);
      if (!node) throw new Error(`Missing ${selector}`);
      const r = node.getBoundingClientRect();
      return { x: r.x, y: r.y, width: r.width, height: r.height, bottom: r.bottom };
    };
    return {
      header: rect('header.masthead'),
      ageTrack: rect('header.masthead .age-track'),
      roundLabel: rect('header.masthead .round-label'),
      scrollWidth: document.documentElement.scrollWidth,
      viewportWidth: innerWidth,
    };
  });
}

async function checkInline(page, { width, remaining, civilization, round, hint, panel }) {
  const mobile = width <= 760;
  const title = `${civilization}’s turn · ${remaining} ${remaining === 1 ? 'action' : 'actions'} remaining`;
  const label = page.locator('header.masthead .round-label');
  const pips = label.locator(':scope > .mobile-turn-actions');
  assert.equal(await page.locator('.mobile-turn-actions').count(), 1, 'one inline budget, not a second row');
  assert.equal(await page.locator('.age-track > .mobile-turn-actions').count(), 0, 'no extra age-track row');
  assert.equal(await label.locator(':scope > .round-text').count(), 1);
  assert.equal(await pips.getAttribute('role'), 'img');
  assert.equal(await pips.getAttribute('title'), title);
  assert.equal(await pips.getAttribute('aria-label'), title);
  assert.equal(await pips.locator('.action-markers .action-marker').count(), Math.max(3, remaining));
  assert.equal(await pips.locator('.action-markers .action-marker.spent').count(), Math.max(3, remaining) - remaining);
  assert.equal(await pips.locator('.action-markers .action-marker:not(.spent)').count(), remaining);
  assert.equal(await pips.isVisible(), mobile, `${width}px visibility`);
  const cardPips = page.locator('.player-card .player-turn-actions');
  assert.equal(await cardPips.count(), 1, 'turn owner has one card budget');
  const panelsMinimized = await page.locator('.game-shell[data-panels-minimized]').count() > 0;
  assert.equal(await cardPips.isVisible(), !panelsMinimized, `${width}px card budget visibility`);
  if (!panelsMinimized) {
    const { cardRight, pipsRight } = await cardPips.evaluate((node) => ({
      cardRight: node.closest('.player-card').getBoundingClientRect().right,
      pipsRight: node.querySelector('.action-markers').getBoundingClientRect().right,
    }));
    assert.ok(pipsRight <= cardRight - 1, `${width}px card dots must not be clipped`);
  }
  assert.equal(await cardPips.locator('.action-marker').count(), Math.max(3, remaining));
  assert.equal(await cardPips.locator('.action-marker.spent').count(), Math.max(3, remaining) - remaining);
  assert.match(await cardPips.locator('xpath=ancestor::button').getAttribute('aria-label'),
    new RegExp(`${remaining} ${remaining === 1 ? 'action' : 'actions'} remaining`));
  if (remaining < 3) {
    const hollow = cardPips.locator('.action-marker.spent').first();
    assert.equal(await hollow.evaluate((node) => getComputedStyle(node).backgroundColor), 'rgba(0, 0, 0, 0)',
      'spent card actions are hollow');
  }
  const compact = page.locator('.player-card .player-turn.compact-actions');
  if (await compact.count())
    assert.equal(await compact.locator('.player-turn-label').isVisible(), false,
      'turn copy is hidden when card dots are visible');
  assert.match(await label.locator('.round-text').textContent(), new RegExp(`Round ${round}/3`));
  if (hint) {
    assert.match(await label.locator('.round-hint').textContent(), new RegExp(hint));
    assert.equal(await label.locator('.round-text').getAttribute('title'), hint, 'personal hint remains in round tooltip');
    const hintStyle = await label.locator('.round-hint').evaluate((node) => {
      const css = getComputedStyle(node);
      return { position: css.position, clipPath: css.clipPath, width: node.getBoundingClientRect().width };
    });
    if (mobile) {
      assert.equal(hintStyle.position, 'absolute', 'personal hint is visually clipped on mobile, not removed');
      assert.notEqual(hintStyle.clipPath, 'none');
      assert.ok(hintStyle.width <= 1);
    } else assert.notEqual(hintStyle.position, 'absolute', 'personal hint shown on desktop');
  }
  const layout = await page.evaluate(() => {
    const label = document.querySelector('header.masthead .round-label');
    const text = label.querySelector('.round-text');
    const pips = label.querySelector('.mobile-turn-actions');
    const dots = pips.querySelector('.action-markers');
    const round = label.getBoundingClientRect();
    const copy = text.getBoundingClientRect();
    const budget = pips.getBoundingClientRect();
    const markers = dots.getBoundingClientRect();
    const hit = document.elementFromPoint(markers.x + markers.width / 2, markers.y + markers.height / 2);
    return {
      round: { x: round.x, right: round.right, height: round.height },
      copy: { x: copy.x, right: copy.right, y: copy.y, bottom: copy.bottom },
      budget: { x: budget.x, right: budget.right, y: budget.y, bottom: budget.bottom },
      markers: { x: markers.x, right: markers.right, y: markers.y, bottom: markers.bottom },
      unobstructed: !!hit && (pips.contains(hit) || hit === pips),
      overflow: document.documentElement.scrollWidth > innerWidth,
      headerOverflow: document.querySelector('header.masthead').scrollWidth > document.querySelector('header.masthead').clientWidth,
      separator: [...pips.childNodes].some((node) => node.textContent?.trim() === '·'),
      flexWrap: getComputedStyle(label).flexWrap,
      phaseSameLine: [...label.querySelectorAll('.age-phase')].every((phase) => {
        const box = phase.getBoundingClientRect();
        return copy.y < box.bottom && box.y < copy.bottom;
      }),
    };
  });
  assert.equal(layout.overflow, false, `${width}px horizontal overflow`);
  assert.equal(layout.headerOverflow, false, `${width}px masthead overflow`);
  if (mobile) {
    assert.equal(layout.separator, true, 'middle-dot separator');
    assert.equal(layout.flexWrap, 'nowrap', 'round label must never wrap on mobile');
    assert.equal(layout.phaseSameLine, true, 'variable-length rule indicator stays on the round line');
    assert.ok(layout.round.x >= -0.5 && layout.round.right <= width + 0.5, 'round label fits viewport');
    assert.ok(layout.copy.right <= layout.budget.x + 0.5, 'text precedes pips without overlap');
    assert.ok(layout.markers.x >= 0 && layout.markers.right <= width, 'dots fit viewport');
    assert.ok(layout.copy.y < layout.budget.bottom && layout.budget.y < layout.copy.bottom,
      'round label and dots occupy the SAME line');
    assert.equal(layout.unobstructed, true, 'dots remain unobstructed');
    if (panel) {
      const box = await panel.boundingBox();
      assert.ok(layout.budget.bottom < box.y, 'reaction panel stays below the pips');
    }
  }
}

// A real engine interruption: the responder must never inherit the turn owner's budget.
const reactions = new Map();
for (const remaining of [3, 0]) {
  const fixture = { ...game, actions_left: remaining };
  const reaction = move(JSON.stringify(fixture), { Playing: { ActionCard: 25 } });
  assert.equal(engine.currentPlayer(reaction), japan);
  const accepted = move(reaction, { Response: { SelectHandCards: [] } });
  const allowed = move(accepted, { Response: { Payment: [{ culture_tokens: 1 }] } });
  assert.equal(JSON.parse(allowed).actions_left, remaining + 1);
  reactions.set(remaining, { reaction, allowed });
}

function cases(width) {
  const scenarios = [
    { name: 'normal', state: JSON.stringify(game), seat: owner, remaining: 3, civilization: 'Greece' },
    { name: 'opponent', state: JSON.stringify(game), seat: japan, remaining: 3, civilization: 'Greece' },
    { name: 'spectator', state: JSON.stringify(game), seat: undefined, remaining: 3, civilization: 'Greece' },
    { name: 'zero', state: JSON.stringify({ ...game, actions_left: 0 }), seat: owner, remaining: 0, civilization: 'Greece' },
  ];
  for (const [remaining, { reaction, allowed }] of reactions) {
    scenarios.push(
      { name: `reaction-${remaining}`, state: reaction, seat: japan, remaining, civilization: 'Greece', panel: 'open' },
      { name: `minimized-${remaining}`, state: reaction, seat: japan, remaining, civilization: 'Greece', panel: 'minimized' },
      { name: `leadership-${remaining + 1}`, state: allowed, seat: owner, remaining: remaining + 1, civilization: 'Greece' },
    );
  }
  // Two seats suffice to exercise all three personal statuses: owner is behind,
  // currently playing, or ahead in the starting-player ring, on mobile and desktop.
  for (const [name, start, current, hint, actions] of [
    ['final-complete', owner, japan, 'Final turn complete', 3],
    ['final-complete-zero', owner, japan, 'Final turn complete', 0],
    ['final-current', owner, owner, 'Your final turn', 3],
    ['final-ahead', japan, japan, 'Final turn ahead', 3],
  ]) scenarios.push({
    name, state: JSON.stringify({ ...game, round: 3, actions_left: actions,
      starting_player_index: start, current_player_index: current }),
    seat: owner, remaining: actions, civilization: current === owner ? 'Greece' : 'Japan', round: 3, hint,
  });
  if (width <= 390) {
    for (const length of ['RollToEnd', 'WonderfulEnding']) scenarios.push({
      name: length.toLowerCase(),
      state: JSON.stringify({ ...game, age: 6, round: 3, options: { ...game.options, length } }),
      seat: owner, remaining: 3, civilization: 'Greece', round: 3,
    });
  }
  if (width === 390) scenarios.push({
    name: 'seven-actions', state: JSON.stringify({ ...game, actions_left: 7 }),
    seat: owner, remaining: 7, civilization: 'Greece',
  });
  return scenarios;
}

try {
  for (const width of [390, 320, 1400, 761]) {
    const height = width >= 761 ? 900 : 844;
    // Separate origins ensure that the baseline and current JS/wasm never share a cache.
    const current = await openPage(width, height, currentDist, 'http://inline-current.test');
    const baseline = baselineDist ? await openPage(width, height, baselineDist, 'http://inline-baseline.test') : null;
    try {
      for (const dark of [false, true]) {
        const theme = dark ? 'dark' : 'light';
        for (const scenario of cases(width)) {
          const { name, state, seat, remaining, civilization, panel: panelMode, hint } = scenario;
          const round = scenario.round ?? 1;
          for (const target of [baseline, current].filter(Boolean)) {
            await show(target.page, state, seat, dark, target === baseline);
            if (panelMode) {
              const panel = target.page.getByRole('region', { name: 'Subterfuge', exact: true });
              await panel.waitFor();
              assert.match(await panel.innerText(), /Leadership/);
              if (panelMode === 'minimized' && width <= 760) {
                await panel.getByRole('button', { name: 'Minimize to see the map' }).click();
                await target.page.locator('.restore-mobile-panel').waitFor();
              }
            }
          }
          if (baseline) assert.equal(await baseline.page.locator('.mobile-turn-actions').count(), 0,
            'baseline must precede mobile turn budget markup');
          const page = current.page;
          const panel = panelMode === 'open' ? page.getByRole('region', { name: 'Subterfuge', exact: true }) : null;
          await checkInline(page, { width, remaining, civilization, round, hint, panel });
          const currentGeometry = await geometry(page);
          const baselineGeometry = baseline ? await geometry(baseline.page) : null;
          const delta = baselineGeometry ? {
            headerHeight: currentGeometry.header.height - baselineGeometry.header.height,
            ageTrackHeight: currentGeometry.ageTrack.height - baselineGeometry.ageTrack.height,
          } : null;
          measurements.scenarios.push({ width, height, theme, name, seat: seat ?? 'spectator',
            current: currentGeometry, baseline: baselineGeometry, delta });
          if (baselineGeometry) {
            assert.equal(delta.headerHeight, 0, `${width}px ${theme} ${name}: header height changed`);
            assert.equal(delta.ageTrackHeight, 0, `${width}px ${theme} ${name}: age-track height changed`);
            assert.equal(currentGeometry.roundLabel.height, baselineGeometry.roundLabel.height,
              `${width}px ${theme} ${name}: round line height changed`);
            if (width > 760) {
              for (const part of ['header', 'ageTrack', 'roundLabel'])
                assert.deepEqual(currentGeometry[part], baselineGeometry[part],
                  `${width}px ${theme} ${name}: desktop ${part} layout changed`);
            }
            assert.equal(baselineGeometry.scrollWidth <= width, true, `baseline ${width}px ${name} overflow`);
          }
          if ((width === 390 && ['normal', 'zero', 'reaction-3', 'reaction-0', 'minimized-3', 'minimized-0',
            'leadership-4', 'final-complete', 'final-complete-zero', 'final-current', 'final-ahead', 'seven-actions',
            'rolltoend', 'wonderfulending'].includes(name)) ||
            (width === 320 && name.startsWith('final-'))) {
            await page.waitForTimeout(name === 'normal' ? 500 : 100);
            await page.screenshot({ path: `${prefix}-${theme}-${width}-${name}.png` });
          }
          for (const target of [baseline, current].filter(Boolean))
            assert.deepEqual(target.errors, [], `${width}px ${theme} ${name}: browser errors`);
        }
      }
      console.log(`${width}px: inline pips, real Leadership/Subterfuge, round-three labels, both themes${baseline ? ', baseline geometry' : ''} passed`);
    } finally {
      await current.page.close();
      await baseline?.page.close();
    }
  }
} finally {
  await writeFile(measurementsPath, JSON.stringify(measurements, null, 2) + '\n');
  await browser.close();
}
console.log(`Measurements: ${measurementsPath}; screenshots: ${prefix}-*.png`);
