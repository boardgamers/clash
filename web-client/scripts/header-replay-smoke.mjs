import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { chromium } from 'playwright';
import { hydrateBoardFrames } from '../src/board-history.ts';

const engine = createRequire(import.meta.url)('../.engine/server.js');
let raw = await engine.init(2, [], { civilization: 'Random' }, 'header-replay-resources', {});
const initial = JSON.parse(raw);
initial.age = 6;
initial.round = 2;
for (const player of initial.players.slice(0, 2))
  player.resources = { food: 2, wood: 7, ore: 7, ideas: 7, gold: 7, mood_tokens: 3, culture_tokens: 3 };
raw = JSON.stringify(initial);
const seat = engine.currentPlayer(raw);
const snapshots = new Map();
const remember = () => {
  const game = JSON.parse(raw);
  snapshots.set(game.board_history?.deltas?.at(-1)?.cursor, game);
};
const move = (action, player) => {
  raw = engine.tryMove(raw, JSON.stringify(action), player);
  remember();
};
const advance = (player, name) => {
  const view = JSON.parse(engine.webView(engine.stripSecret(raw, player), player));
  const action = view.advances.find((a) => a.id === name)?.action;
  assert.ok(action, `${name} must be a real legal engine move`);
  move(action, player);
};
move({ Playing: 'EndTurn' }, seat);
const opponent = engine.currentPlayer(raw);
advance(opponent, 'Writing');
move({ Playing: 'EndTurn' }, opponent);
advance(seat, 'Writing');
const currentRaw = raw;
const current = JSON.parse(currentRaw);
assert.equal(current.round, 3);
const history = hydrateBoardFrames(current.board_history);
advance(seat, 'Storage');
const updatedRaw = raw;
const updated = JSON.parse(updatedRaw);
const publicRaw = (state) => engine.stripSecret(state, undefined);
const waiting = structuredClone(current);
waiting.events = JSON.parse(
  await readFile(
    new URL('../../server/tests/test_games/status_phase/illegal_free_advance.json', import.meta.url),
    'utf8',
  ),
).events;
waiting.events[0].player = opponent;

// Source mode permits isolated checks without rebuilding shared bridge/dist.
const source = process.env.CLASH_HEADER_SOURCE === '1';
let vite;
if (source) {
  const { createServer } = await import('vite');
  vite = await createServer({
    server: { host: '127.0.0.1', port: 0, strictPort: false },
    root: new URL('../', import.meta.url).pathname,
  });
  await vite.listen();
}
const origin = source ? `http://127.0.0.1:${vite.httpServer.address().port}` : 'http://clash.test';
const browser = await chromium.launch({
  headless: true,
  args: ['--use-gl=angle', '--use-angle=swiftshader'],
});
const names = {
  food: 'Food',
  wood: 'Wood',
  ore: 'Ore',
  ideas: 'Ideas',
  gold: 'Gold',
  mood_tokens: 'Mood',
  culture_tokens: 'Culture',
};

async function checkResources(page, expected, cursor) {
  const bar = page.locator('.resource-bar');
  await bar.waitFor({ state: 'visible' });
  await page.waitForFunction(
    ({ id, cursor, resources }) => {
      const bar = document.querySelector('.resource-bar');
      if (!bar || bar.dataset.player !== String(id)) return false;
      if (cursor !== undefined && bar.dataset.replayCursor !== String(cursor)) return false;
      return [...bar.querySelectorAll('.resource strong')].every(
        (el, i) => Number(el.childNodes[0].textContent) === (Object.values(resources)[i] ?? 0),
      );
    },
    {
      id: expected.id,
      cursor,
      resources: Object.fromEntries(Object.keys(names).map((key) => [key, expected.resources[key] ?? 0])),
    },
  );
  assert.equal(await bar.getAttribute('data-player'), String(expected.id));
  for (const [resource, name] of Object.entries(names)) {
    const amount = expected.resources[resource] ?? 0;
    const limit = ['food', 'wood', 'ore', 'ideas', 'gold'].includes(resource)
      ? expected.resource_limit?.[resource]
      : undefined;
    const label = `${name}: ${amount}${limit === undefined ? '' : `, storage limit ${limit}`}`;
    assert.equal(await bar.getByRole('img', { name: label, exact: true }).count(), 1, label);
  }
  assert.equal(await bar.locator('button, input, [role="button"]').count(), 0, 'resources are display only');
  const width = page.viewportSize().width;
  for (const part of await page
    .locator('.brand, .age-track, .header-actions, .resource-bar, .resource')
    .all()) {
    const box = await part.boundingBox();
    assert.ok(box && box.x >= 0 && box.x + box.width <= width + 1, `header fits ${width}px`);
  }
  assert.equal(await page.locator('.masthead').evaluate((el) => el.scrollWidth <= el.clientWidth), true);
}

try {
  for (const [width, height] of [
    [390, 844],
    [1400, 900],
  ]) {
    const page = await browser.newPage({ viewport: { width, height } });
    const errors = [];
    page.on('pageerror', (e) => errors.push(e.message));
    await page.route(`${origin}/`, (route) =>
      route.fulfill({
        contentType: 'text/html',
        body: `<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><div id="app"></div>${source ? '<script type="module" src="/src/viewer.ts"></script>' : '<script src="/viewer.js"></script>'}`,
      }),
    );
    if (!source) {
      await page.route(`${origin}/viewer.js`, async (route) =>
        route.fulfill({
          contentType: 'text/javascript',
          body: await readFile(new URL('../dist/viewer.js', import.meta.url)),
        }),
      );
      await page.route(`${origin}/server_bg.wasm`, async (route) =>
        route.fulfill({
          contentType: 'application/wasm',
          body: await readFile(new URL('../dist/server_bg.wasm', import.meta.url)),
        }),
      );
    }
    await page.goto(`${origin}/`);
    await page.waitForFunction(() => window.clash3d);
    await page.evaluate(
      ({ raw, seat }) => {
        window.host = clash3d.launch('#app');
        window.sent = [];
        window.replayInfo = [];
        host.on('move', (move) => sent.push(move));
        host.on('replay:info', (info) => replayInfo.push(info));
        host.emit('preferences', { sound: false, replayAutoplay: false });
        host.emit('player', { index: seat });
        host.emit('state', raw);
      },
      { raw: engine.stripSecret(currentRaw, seat), seat },
    );
    await checkResources(page, current.players[seat]);
    const header = page.locator('.masthead');
    assert.match(await header.locator('.brand').innerText(), /Clash of Cultures/);
    assert.doesNotMatch(await header.locator('.brand').innerText(), /Age|Round|final turn/);
    assert.equal(
      await header.getByText('Your final turn', { exact: false }).count(),
      1,
      'personal progress appears only in AgeTrack',
    );
    assert.equal(await header.locator('.age-step.current').innerText(), 'VI');
    assert.equal(await header.getByText(/Round 3\/3/).count(), 1);
    await page.screenshot({ path: `/tmp/clash-header-live-${width}.png` });

    // Exercise the real user shortcut, not an injected playback session.
    await page.getByRole('button', { name: 'Replay since your last turn', exact: true }).click();
    const replay = page.getByRole('region', { name: 'Board replay' });
    await replay.waitFor();
    assert.match(await replay.innerText(), /Since your last turn/);
    const first = Number(await page.locator('.resource-bar').getAttribute('data-replay-cursor'));
    await checkResources(page, snapshots.get(first).players[seat], first);
    assert.notEqual(
      snapshots.get(first).players[seat].resources.ideas,
      current.players[seat].resources.ideas,
      'fixture distinguishes historical resources from live',
    );
    assert.match(await header.locator('.header-replay').innerText(), /Replay/);
    assert.equal(
      await header.getByRole('button', { name: /Action cards|Wonders:|Objectives:/ }).count(),
      0,
      'no private live hand controls during replay',
    );
    assert(await page.getByRole('button', { name: 'End turn', exact: true }).isDisabled());
    await replay.getByRole('button', { name: 'Next action', exact: true }).click();
    let cursor = Number(await page.locator('.resource-bar').getAttribute('data-replay-cursor'));
    await checkResources(page, snapshots.get(cursor).players[seat], cursor);
    await replay.getByRole('button', { name: 'Previous action', exact: true }).click();
    await checkResources(page, snapshots.get(first).players[seat], first);
    await page.evaluate((raw) => host.emit('state', raw), engine.stripSecret(updatedRaw, seat));
    await checkResources(page, snapshots.get(first).players[seat], first);
    await page.screenshot({ path: `/tmp/clash-header-replay-${width}.png` });
    await page.evaluate(() => host.emit('theme', { dark: true }));
    await page.waitForTimeout(100);
    assert(await page.locator('.resource-bar').isVisible(), 'replay resources stay visible in dark theme');
    await page.screenshot({ path: `/tmp/clash-header-replay-${width}-dark.png` });
    await page.evaluate(() => host.emit('theme', { dark: false }));
    await replay.getByRole('button', { name: 'Skip', exact: true }).click();
    await checkResources(page, updated.players[seat]);

    // Real BGS public replay sequence: no player index, then public state and
    // native replay transport. It must not borrow a seat or use live.activePlayer.
    await page.evaluate((raw) => {
      host.emit('player', {});
      host.emit('state', raw);
    }, publicRaw(currentRaw));
    await page.locator('.game-shell.spectating').waitFor();
    await checkResources(page, current.players[current.current_player_index]);
    assert.equal(
      await header.locator('button.cards-button').count(),
      1,
      'spectators retain the public discard reference',
    );
    assert.equal(
      await header.locator('button.wonders-button, button.objectives-button').count(),
      0,
      'spectator counts do not open private hands',
    );
    await page.evaluate(() => host.emit('replay:start'));
    await page.locator('.game-shell.full-replay').waitFor();
    for (const frame of [history[2], history.at(-1), history[1], history[2]]) {
      await page.evaluate((cursor) => host.emit('replay:to', cursor), frame.cursor);
      await page.waitForFunction((cursor) => replayInfo.at(-1)?.current === cursor, frame.cursor);
      await checkResources(page, snapshots.get(frame.cursor).players[frame.actor], frame.cursor);
      assert.equal(
        await page.locator('.resource-bar').getAttribute('aria-label'),
        snapshots.get(frame.cursor).players[frame.actor].civilization,
      );
      assert.equal(
        await header.getByRole('button', { name: /Action cards|Wonders:|Objectives:/ }).count(),
        0,
      );
    }
    await page.evaluate(() => host.emit('replay:end'));
    await page.locator('.game-shell.playing-back').waitFor({ state: 'hidden' });
    await checkResources(page, current.players[current.current_player_index]);

    // Old saves intentionally keep the row visible but unavailable: public gains
    // do not reliably include every storage clip, so never reverse their ledger.
    const legacy = JSON.parse(publicRaw(currentRaw));
    const legacyFrames = hydrateBoardFrames(legacy.board_history).map((frame) => ({
      ...frame,
      players: frame.players.map(({ resources: _r, resource_limit: _l, ...player }) => player),
    }));
    legacy.board_history = { id: legacy.board_history.id, frames: legacyFrames };
    await page.evaluate((raw) => host.emit('state', raw), JSON.stringify(legacy));
    await page.evaluate(() => host.emit('replay:start'));
    await page.locator('.game-shell.full-replay').waitFor();
    await page.evaluate((cursor) => host.emit('replay:to', cursor), history[2].cursor);
    await page
      .locator('.resource-bar')
      .getByRole('img', { name: 'Ideas: Unavailable', exact: true })
      .waitFor();
    assert.deepEqual(await page.locator('.resource-bar strong').allTextContents(), Array(7).fill('—'));
    assert.equal(await page.locator('.resource-bar em').count(), 0, 'legacy caps are not guessed');
    await page.evaluate(() => host.emit('replay:end'));
    await page.locator('.game-shell.playing-back').waitFor({ state: 'hidden' });
    await checkResources(page, current.players[current.current_player_index]);

    // A nonacting seated player still sees their own live budget, unlike a spectator.
    await page.evaluate(
      ({ seat, raw }) => {
        host.emit('player', { index: seat });
        host.emit('state', raw);
      },
      { seat: opponent, raw: engine.stripSecret(currentRaw, opponent) },
    );
    const recap = page.getByRole('region', { name: 'Board replay' });
    if (await recap.count()) await recap.getByRole('button', { name: 'Skip', exact: true }).click();
    await checkResources(page, current.players[opponent]);
    assert.equal(await header.getByRole('button', { name: /Action cards:/ }).count(), 1);
    await page.evaluate(
      ({ seat, raw }) => {
        host.emit('player', { index: seat });
        host.emit('state', raw);
      },
      { seat, raw: engine.stripSecret(JSON.stringify(waiting), seat) },
    );
    await checkResources(page, waiting.players[seat]);
    await page
      .locator('.board-toolbar')
      .getByText(`Waiting for ${waiting.players[opponent].civilization}`, { exact: true })
      .waitFor();
    assert.deepEqual(
      await page.evaluate(() => sent),
      [],
      'replay, reference and spectator UI never emit moves',
    );
    assert.deepEqual(errors, []);
    console.log(
      `${width}px: live/final turn, actual Since my turn, historical stepping/live updates, seatless native replay, spectator and nonacting seat passed`,
    );
    await page.close();
  }
} finally {
  await browser.close();
  await vite?.close();
}
