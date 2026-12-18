import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { chromium } from 'playwright';
const engine = createRequire(import.meta.url)('../.engine/server.js');
let state = await engine.init(2, [], { civilization: 'Random' }, 'recap-browser', {});
const seat = engine.currentPlayer(state);
state = engine.tryMove(state, JSON.stringify({ Playing: 'EndTurn' }), seat);
const opponent = engine.currentPlayer(state),
  g = JSON.parse(state);
g.players[opponent].resources = { food: 7, ideas: 7, gold: 7, wood: 7, ore: 7 };
state = JSON.stringify(g);
const view = JSON.parse(engine.webView(engine.stripSecret(state, opponent), opponent));
state = engine.tryMove(state, JSON.stringify(view.advances.find((a) => a.id === 'Writing').action), opponent);
const recruitment = JSON.parse(
  engine.webQuery(
    state,
    opponent,
    JSON.stringify({
      kind: 'recruit',
      city: g.players[opponent].cities[0].position,
      units: { infantry: 2 },
      replaced: [],
    }),
  ),
);
state = engine.tryMove(state, JSON.stringify(recruitment.action), opponent);
state = engine.tryMove(state, JSON.stringify({ Playing: 'EndTurn' }), opponent);
const publicState = engine.stripSecret(state, seat),
  history = JSON.parse(publicState).board_history;
assert.ok(history.frames.some((f) => f.effects?.some((e) => e.kind === 'action')));
const updated = engine.stripSecret(engine.tryMove(state, JSON.stringify({ Playing: 'EndTurn' }), seat), seat);
const browser = await chromium.launch({
  headless: true,
  args: ['--use-gl=angle', '--use-angle=swiftshader'],
});
async function setup(page) {
  await page.route('**/*', async (route) => {
    const path = new URL(route.request().url()).pathname;
    if (path === '/')
      return route.fulfill({
        contentType: 'text/html',
        body: '<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><div id="app"></div><script src="/viewer.js"></script>',
      });
    if (!['/viewer.js', '/server_bg.wasm'].includes(path)) return route.abort();
    return route.fulfill({
      contentType: path.endsWith('.wasm') ? 'application/wasm' : 'text/javascript',
      body: await readFile(new URL('../dist' + path, import.meta.url)),
    });
  });
  await page.goto('http://clash.test/');
}
async function launch(page, unseen = false) {
  await page.evaluate(
    ({ raw, seat, unseen }) => {
      if (unseen)
        for (const key of Object.keys(localStorage))
          if (key.startsWith('clash:board-seen:')) localStorage.removeItem(key);
      window.sent = [];
      window.replayInfo = [];
      window.host = clash3d.launch('#app');
      host.on('move', (m) => sent.push(m));
      host.on('replay:info', (info) => replayInfo.push(info));
      let prefs = JSON.parse(localStorage.getItem('test-preferences') ?? '{"sound":false}');
      host.on('update:preference', ({ name, value }) => {
        prefs = { ...prefs, [name]: value };
        localStorage.setItem('test-preferences', JSON.stringify(prefs));
        host.emit('preferences', prefs);
      });
      host.emit('player', { index: seat });
      host.emit('theme', { dark: true });
      host.emit('preferences', prefs);
      host.emit('state', raw);
    },
    { raw: publicState, seat, unseen },
  );
}
try {
  for (const [width, height] of [
    [1400, 850],
    [390, 850],
    [320, 640],
    [844, 390],
  ]) {
    const page = await browser.newPage({ viewport: { width, height } }),
      errors = [];
    page.on('pageerror', (e) => errors.push(e.message));
    await setup(page);
    await launch(page);
    const bar = page.getByRole('region', { name: 'Board replay' });
    const next = bar.getByRole('button', { name: 'Next action', exact: true });
    const back = bar.getByRole('button', { name: 'Previous action', exact: true });
    await bar.waitFor();
    assert.match(await bar.innerText(), /Since your last turn/);
    // Replay keeps reference tools available, but cannot submit live actions.
    const toolbar = page.locator('.board-toolbar');
    assert(await toolbar.isVisible());
    assert.match(await toolbar.innerText(), /Replay · Browse game details/);
    assert(await toolbar.getByRole('button', { name: 'Undo last action', exact: true }).isDisabled());
    assert(await toolbar.getByRole('button', { name: 'End turn', exact: true }).isDisabled());
    await bar.getByRole('button', { name: 'Pause replay', exact: true }).click();
    assert(await next.isVisible());
    assert(await back.isVisible());
    assert.equal(await bar.getByRole('checkbox', { name: 'Autoplay on return' }).isChecked(), false);
    await next.click();
    await page.getByText('Action card drawn', { exact: true }).waitFor();
    assert.equal(await page.locator('.public-effect .card-detail').count(), 0);
    await next.click();
    await page.getByText(/recruited 2 infantry/).waitFor();
    const caption = await bar.locator('.playback-description').innerText();
    await page.waitForTimeout(2700);
    assert.equal(
      await bar.locator('.playback-description').innerText(),
      caption,
      'manual step remains paused',
    );
    assert.match(caption, /Action 2 of 3/);
    const bounds = await bar.boundingBox();
    assert(bounds.x >= 0 && bounds.x + bounds.width <= width + 1);
    assert(bounds.y >= 0 && bounds.y + bounds.height <= height + 1);
    // The current recap is a narrow desktop dock, or a bottom panel on phones.
    if (width >= 1100 || (width >= 760 && height <= 550)) {
      assert(bounds.x <= 30 && bounds.width <= 380);
      assert(bounds.x + bounds.width < width / 2, 'recap leaves the map center clear');
    } else {
      assert(bounds.y + bounds.height >= height - 150, 'phone recap stays near the bottom');
    }
    for (const control of await bar.locator('.playback-controls button, .playback-controls input').all()) {
      const box = await control.boundingBox();
      assert(box && box.x >= bounds.x && box.x + box.width <= bounds.x + bounds.width + 1);
      assert(box.y >= bounds.y && box.y + box.height <= bounds.y + bounds.height + 1);
    }
    assert.equal(await bar.evaluate((el) => el.scrollWidth <= el.clientWidth), true);
    await page.screenshot({ path: `${process.env.PLAYBACK_SCREENSHOTS ?? '/tmp/clash-replay'}-${width}.png` });
    await next.click();
    await bar.getByRole('button', { name: 'Back to game', exact: true }).waitFor();
    assert(await next.isDisabled());
    await bar.getByRole('button', { name: 'Replay these actions', exact: true }).click();
    assert(await back.isDisabled());
    assert.match(await bar.innerText(), /Start/);
    await bar.getByRole('button', { name: 'Skip', exact: true }).click();
    // A compact journal-row control reuses this transport from the chosen action.
    await page.getByRole('button', { name: 'Open journal', exact: true }).click();
    const journal = page.getByRole('tabpanel', { name: 'Journal', exact: true });
    const writing = journal.locator(':scope > article').filter({ hasText: /Writing/ }).first();
    const fromHere = writing.getByRole('button', { name: 'Replay from here', exact: true });
    const replayInfoBefore = await page.evaluate(() => replayInfo);
    const preferencesBefore = await page.evaluate(() => localStorage.getItem('test-preferences'));
    await fromHere.focus();
    await page.keyboard.press('Enter');
    await bar.getByRole('button', { name: 'Play replay', exact: true }).waitFor();
    assert(await journal.isVisible(), 'journal selection remains available');
    assert.equal(await fromHere.getAttribute('aria-pressed'), 'true');
    assert.match(await writing.getAttribute('class'), /journal-selected/);
    assert.doesNotMatch(await bar.innerText(), /Since your last turn/);
    assert(await back.isDisabled());
    await fromHere.scrollIntoViewIfNeeded();
    await page.screenshot({ path: `${process.env.PLAYBACK_SCREENSHOTS ?? '/tmp/clash-replay'}-journal-${width}.png` });
    await next.click();
    assert.match(await bar.locator('.playback-description').innerText(), /Writing/, 'chosen action is included');
    await back.click();
    assert(await back.isDisabled());
    await bar.getByRole('button', { name: 'Play replay', exact: true }).click();
    await bar.getByRole('button', { name: 'Pause replay', exact: true }).click();
    assert.deepEqual(await page.evaluate(() => replayInfo), replayInfoBefore, 'journal replay stays local');
    assert.equal(await bar.getByRole('checkbox', { name: 'Autoplay on return' }).count(), 0);
    assert.equal(await page.evaluate(() => localStorage.getItem('test-preferences')), preferencesBefore);
    await bar.getByRole('button', { name: 'Skip', exact: true }).click();
    assert.equal(await fromHere.getAttribute('aria-pressed'), 'false');
    await page.getByRole('button', { name: 'Close table activity', exact: true }).click();
    const shortcut = page.getByRole('button', { name: 'Replay since your last turn', exact: true });
    await shortcut.waitFor();
    if (width <= 760) assert(await shortcut.getByText('Since my turn', { exact: true }).isVisible());
    await shortcut.click();
    await bar.getByRole('button', { name: 'Play replay', exact: true }).waitFor();
    assert.match(await bar.innerText(), /Since your last turn/);
    assert(await back.isDisabled());
    await page.evaluate((raw) => host.emit('state', raw), updated);
    await next.click();
    assert.match(await bar.innerText(), /Action 1 of 3/, 'new live actions do not extend the selected turn');
    await bar.getByRole('button', { name: 'Skip', exact: true }).click();
    assert.deepEqual(await page.evaluate(() => sent), []);
    // Reopening with new activity uses the same saved manual preference.
    await page.reload();
    await launch(page, true);
    await bar.getByRole('button', { name: 'Play replay', exact: true }).waitFor();
    assert.equal(await bar.getByRole('checkbox', { name: 'Autoplay on return' }).isChecked(), false);
    await bar.getByRole('button', { name: 'Play replay', exact: true }).click();
    await bar.getByRole('button', { name: 'Back to game', exact: true }).waitFor({ timeout: 15000 });
    assert(await bar.isVisible(), 'autoplay finishes without dismissing the recap');
    await bar.getByRole('button', { name: 'Back to game', exact: true }).click();
    // Full replay uses the host's transport, not the since-last-turn recap panel.
    await page.evaluate(() => host.emit('replay:start'));
    await page.locator('.game-shell.full-replay').waitFor();
    assert.equal(await bar.count(), 0, 'host replay does not render recap controls');
    await page.waitForFunction(
      ({ start, end }) => replayInfo.at(-1)?.start === start && replayInfo.at(-1)?.end === end,
      { start: history.frames[0].cursor, end: history.frames.at(-1).cursor },
    );
    await page.evaluate((cursor) => host.emit('replay:to', cursor), history.frames.at(-1).cursor);
    await page.waitForFunction(
      (cursor) => replayInfo.at(-1)?.current === cursor,
      history.frames.at(-1).cursor,
    );
    assert.equal(await page.locator('.public-effect').count(), 0, 'host replay has no recap notifications');
    await page.evaluate(() => host.emit('replay:end'));
    await page.locator('.game-shell.playing-back').waitFor({ state: 'hidden' });
    await shortcut.waitFor();
    await page.evaluate(() => host.emit('preferences', { analysis: true, sound: false }));
    await page.getByText('Analysis · Simulation', { exact: true }).waitFor();
    await page.evaluate(() => host.emit('replay:start'));
    assert.equal(await page.locator('.game-shell.playing-back').count(), 0);
    assert.equal(await bar.count(), 0);
    assert.equal(await shortcut.count(), 0);
    assert.deepEqual(await page.evaluate(() => sent), [], 'recaps and host replay never submit moves');
    assert.deepEqual(errors, []);
    console.log(
      `${width}x${height}: manual/automatic recap, visible stepping, bounded last-turn replay, remembered preference, live updates, native replay and analysis isolation verified.`,
    );
    await page.close();
  }
} finally {
  await browser.close();
}
