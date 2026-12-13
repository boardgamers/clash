// Real engine Subterfuge prompts: the reacting seat must not own the HUD budget.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { chromium } from 'playwright';
const engine = createRequire(import.meta.url)('../.engine/server.js');
const move = (state, action) => engine.tryMove(state, JSON.stringify(action), engine.currentPlayer(state));
let initial = await engine.init(2, [], { civilization: 'ChooseCivilization' }, 'mobile-turn-actions', {});
for (const civ of ['Greece', 'Japan']) initial = move(initial, { ChooseCivilization: civ });
const game = JSON.parse(initial), owner = engine.currentPlayer(initial), japan = 1 - owner;
game.players[owner].civilization = 'Greece';
game.players[japan].civilization = 'Japan';
game.players[japan].advances.push('Tactics');
game.players[japan].units[0].position = game.players[owner].cities[0].position;
game.players[japan].units[0].unit_type = 'Infantry';
game.players[owner].action_cards = [25]; // Leadership: gain one action, free action.
game.players[owner].resources.culture_tokens = 5;
game.players[japan].action_cards = [9];
const prefix = process.env.SCREENSHOT_PREFIX ?? '/tmp/moon-c38baaa6-mobile-actions';
const browser = await chromium.launch({ headless: true, args: ['--use-gl=angle', '--use-angle=swiftshader'] });
try {
  for (const width of [390, 320, 1400]) {
    const page = await browser.newPage({ viewport: { width, height: 844 } });
    const errors = [];
    page.on('pageerror', (error) => errors.push(error.message));
    await page.route('**/*', async (route) => {
      const path = new URL(route.request().url()).pathname;
      if (path === '/') return route.fulfill({ contentType: 'text/html', body: '<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><div id="app"></div><script src="/viewer.js"></script>' });
      if (!['/viewer.js', '/server_bg.wasm'].includes(path)) return route.abort();
      return route.fulfill({ contentType: path.endsWith('.wasm') ? 'application/wasm' : 'text/javascript', body: await readFile(new URL('../dist' + path, import.meta.url)) });
    });
    await page.goto('http://clash.test/');
    await page.evaluate(() => { window.host = clash3d.launch('#app'); host.emit('preferences', { sound: false }); });
    async function show(state, seat, dark) {
      await page.evaluate(({ state, seat, dark }) => {
        host.emit('player', seat === undefined ? {} : { index: seat });
        host.emit('theme', { dark });
        host.emit('state', state);
      }, { state: engine.stripSecret(state, seat), seat, dark });
      await page.locator('.player-card').first().waitFor();
    }
    const hud = page.locator('.mobile-turn-actions');
    async function check(remaining) {
      await page.waitForFunction(({ remaining }) => document.querySelector('.mobile-turn-actions')?.textContent.includes(`${remaining} ${remaining === 1 ? 'action' : 'actions'} remaining`), { remaining });
      assert.match(await hud.innerText(), /Greece’s turn/);
      assert.equal(await hud.isVisible(), width <= 760);
      assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
      if (width <= 760) {
        const box = await hud.boundingBox();
        assert.ok(box.x >= 0 && box.x + box.width <= width);
        assert.ok(await hud.evaluate((el) => {
          const box = el.getBoundingClientRect();
          return el.contains(document.elementFromPoint(box.x + box.width / 2, box.y + box.height / 2));
        }), 'HUD must be unobscured, including during reactions');
      }
    }
    for (const dark of [false, true]) {
      const theme = dark ? 'dark' : 'light';
      // Own turn, opponent turn, and spectator use the same public turn owner.
      for (const seat of [owner, japan, undefined]) {
        await show(JSON.stringify(game), seat, dark);
        await check(3);
        if (width === 390 && seat === owner) {
          await page.waitForTimeout(500); // Let the initial camera settle before capturing the board.
          await page.screenshot({ path: `${prefix}-${theme}-normal.png` });
        }
      }
      for (const remaining of [3, 0]) {
        const fixture = { ...game, actions_left: remaining };
        const reaction = move(JSON.stringify(fixture), { Playing: { ActionCard: 25 } });
        assert.equal(engine.currentPlayer(reaction), japan);
        await show(reaction, japan, dark);
        const panel = page.getByRole('region', { name: 'Subterfuge', exact: true });
        await panel.waitFor();
        assert.match(await panel.innerText(), /Leadership/);
        await check(remaining);
        if (width <= 760) {
          const h = await hud.boundingBox(), p = await panel.boundingBox();
          assert.ok(h.y + h.height < p.y, 'Turn budget remains above the open reaction');
          if (width === 390) await page.screenshot({ path: `${prefix}-${theme}-reaction-${remaining}.png` });
          await panel.getByRole('button', { name: 'Minimize to see the map' }).click();
          await page.locator('.restore-mobile-panel').waitFor();
          await check(remaining);
          if (width === 390) await page.screenshot({ path: `${prefix}-${theme}-minimized-${remaining}.png` });
          await page.locator('.restore-mobile-panel').click();
        }
        // Allowing Leadership increases the owner's budget, not the reactor's.
        const accepted = move(reaction, { Response: { SelectHandCards: [] } });
        const allowed = move(accepted, { Response: { Payment: [{ culture_tokens: 1 }] } });
        assert.equal(JSON.parse(allowed).actions_left, remaining + 1);
        await show(allowed, owner, dark);
        await check(remaining + 1);
        if (width === 390 && remaining === 3)
          await page.screenshot({ path: `${prefix}-${theme}-extra-action.png` });
      }
    }
    assert.deepEqual(errors, []);
    await page.close();
    console.log(`${width}px: own/opponent/spectator turns, open/minimized Subterfuge, zero and extra actions, light/dark passed`);
  }
} finally { await browser.close(); }
