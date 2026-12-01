import assert from 'node:assert/strict';
import { createServer } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { chromium } from 'playwright';

// Both real views consume the same synthetic public journal projection.
const server = await createServer({
  configFile: false,
  appType: 'custom',
  root: new URL('..', import.meta.url).pathname,
  plugins: [svelte()],
  server: { host: '127.0.0.1', port: 0 },
});
server.middlewares.use(async (req, res, next) => {
  if (req.url !== '/hits') return next();
  res.setHeader('Content-Type', 'text/html');
  res.end(
    await server.transformIndexHtml(
      req.url,
      `<!doctype html><meta name="viewport" content="width=device-width,initial-scale=1">
    <style>:root { --muted:#777; --ink:#222; --paper2:#fff; --line:#ccc; } #journal { max-width:600px; }</style>
    <div id="journal"></div><div class="play-layout"><div class="live-battle" id="popup"></div></div>
    <script type="module">
      import { mount, unmount } from 'svelte';
      import { writable } from 'svelte/store';
      import CombatJournal from '/src/CombatJournal.svelte';
      import BattlePlayback from '/src/BattlePlayback.svelte';
      import { combatJournal } from '/src/combat-journal.ts';
      import '/src/combat.css';
      const session = writable({battles: []});
      mount(BattlePlayback, {target: document.querySelector('#popup'), props: {controller:{session, dismissBattles(){}}}});
      let journal;
      const catalog = {
        advances: [],
        players: [],
        cardCatalog: [
          {
            id: 2,
            name: 'Quick Advance',
            description: 'Gain 1 advance for free.',
            free: true,
            tactics: {
              name: 'Encircled',
              description:
                'Requires your Army in the battle. If your opponent loses the same number of units as you or more: Roll a die. On a 5 or 6, add 1 hit, which cannot be ignored',
            },
          },
        ],
      };
      window.showHits = async (fighters, cancels, late, extra = 0, value = 29) => {
        const entries = [];
        const add = (player, title, notes) => entries.push({id:'0-0-0-0-'+entries.length, age:1, round:1, kind:'combat', title, player, civilization:player ? 'China' : 'Celts', notes:[notes], tokens:[], text:''});
        add(undefined, '', 'Combat round 1');
        add(0, 'Combat', 'Attacking with 2 infantry and Vercingetorix');
        add(1, 'Combat', 'Defending with '+fighters+' infantry and 2 settlers');
        add(0, 'Combat', 'Roll 6 → combat value '+value+' → '+Math.min(fighters, Math.max(0, Math.floor(value/5)-cancels)+extra)+' hits against defending units');
        add(0, 'Combat', 'Hit report: value '+value+'; cancels '+cancels+'; extra '+extra+'; casualties '+Math.min(fighters, Math.max(0, Math.floor(value/5)-cancels)+extra));
        if(late) add(1, 'Tactician', 'Ignore the first hit');
        const combat = combatJournal(entries).find(e => e.combat).combat;
        document.querySelector('#popup').style.display = '';
        if(journal) await unmount(journal);
        journal = mount(CombatJournal, {target:document.querySelector('#journal'), props:{combat, researchCatalog: catalog}});
        session.set({battles:[{key:JSON.stringify(combat), roll:false, losses:[], combat}], battleAnimate:false, reducedMotion:true});
      };
      window.showTactics = async () => {
        const entries = [];
        const add = (player, title, notes) => entries.push({id:'0-0-0-0-'+entries.length, age:1, round:1, kind:'combat', title, player, civilization:player ? 'Greece' : 'Rome', notes:[notes], tokens:[], text:''});
        add(undefined, '', 'Combat round 1');
        add(0, 'Combat', 'Attacking with 1 infantry');
        add(1, 'Combat', 'Defending with 2 infantry');
        add(0, 'Tactics', 'Reveal Tactics Card Encircled');
        add(1, 'Tactics', 'Did not play a Tactics Card');
        add(0, 'Combat', 'Roll 6 (infantry face: +1 combat value) → combat value 7 → 1 hit against defending units');
        add(1, 'Combat', 'Roll 6 (infantry face: +1 combat value) → combat value 7 → 1 hit against attacking units');
        add(0, 'Encircled', 'rolls a 3 (no 5 or 6)');
        const combat = combatJournal(entries).find(e => e.combat).combat;
        session.set({battles:[]});
        document.querySelector('#popup').style.display = 'none';
        if(journal) await unmount(journal);
        journal = mount(CombatJournal, {target:document.querySelector('#journal'), props:{combat, researchCatalog: catalog}});
      };
    </script>`,
    ),
  );
});
await server.listen();
const browser = await chromium.launch({ headless: true });
try {
  for (const width of [1400, 390, 320]) {
    const page = await browser.newPage({ viewport: { width, height: 900 } });
    const errors = [];
    page.on('pageerror', (e) => errors.push(e.message));
    await page.goto(`http://127.0.0.1:${server.httpServer.address().port}/hits`);
    await page.waitForFunction(() => typeof window.showHits === 'function');
    for (const [fighters, cancels, late, extra, value, before, nominal, casualties] of [
      [4, 2, false, 0, 29, 5, 3, 3],
      [4, 2, true, 0, 29, 5, 2, 2],
      [3, 1, false, 0, 29, 5, 4, 3],
      [4, 1, false, 0, 29, 5, 4, 4],
      [3, 0, false, 0, 29, null, 5, 3],
      [3, 2, false, 0, 0, null, 0, 0],
      [4, 2, false, 1, 29, 6, 4, 4],
    ]) {
      await page.evaluate((args) => window.showHits(...args), [fighters, cancels, late, extra, value]);
      const cell = page.locator('#journal .combat-hits td').first();
      const popup = page.locator('.battle-hit-count strong').first();
      assert.equal(await cell.locator('b').innerText(), String(nominal));
      assert.match(await popup.innerText(), new RegExp(`${nominal} hits?$`));
      for (const view of [cell, popup]) {
        assert.equal(await view.locator('s').count(), before === null ? 0 : 1);
        if (before !== null) {
          assert.equal(await view.locator('s').innerText(), String(before));
          assert.match(
            await view.locator('s').evaluate((el) => getComputedStyle(el).textDecorationLine),
            /line-through/,
          );
        }
      }
      assert.equal(await page.locator('#journal .combat-casualties').count(), nominal !== casualties ? 1 : 0);
      assert.equal(await page.locator('.battle-casualties').count(), nominal !== casualties ? 1 : 0);
      if (nominal !== casualties) {
        assert.equal(
          await page.locator('#journal .combat-casualties td').first().innerText(),
          String(casualties),
        );
        assert.equal(await page.locator('.battle-casualties').innerText(), `Casualties: ${casualties}`);
      }
      assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
    }
    await page.evaluate(() => window.showTactics());
    const routingButton = page.locator('#journal button.combat-tactics-link');
    assert.equal(await routingButton.count(), 1);
    assert.equal(await routingButton.innerText(), 'Routing');
    assert.match(
      await page.locator('#journal .combat-tactics-effect').innerText(),
      /Separate roll: 3 \(no 5 or 6\)\. No extra hit\./,
    );
    await routingButton.click();
    const dialog = page.getByRole('dialog', { name: 'Routing rules' });
    await dialog.waitFor({ state: 'visible' });
    const dialogText = await dialog.innerText();
    assert.match(dialogText, /Routing/);
    assert.match(dialogText, /Roll a die\. On a 5 or 6, add 1 hit, which cannot be ignored/);
    assert.doesNotMatch(dialogText, /Quick Advance|Free action|Costs 1 action/);
    assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
    await page.keyboard.press('Escape');
    await dialog.waitFor({ state: 'detached' });
    await routingButton.click();
    await dialog.waitFor({ state: 'visible' });
    await dialog.getByRole('button', { name: 'Close card rules' }).click();
    await dialog.waitFor({ state: 'detached' });
    await routingButton.click();
    await dialog.waitFor({ state: 'visible' });
    await dialog.evaluate((el) => el.click());
    await dialog.waitFor({ state: 'detached' });
    assert.deepEqual(errors, []);
    await page.close();
    console.log(
      `${width}px: journal and popup show uncapped cancellations, paid changes, extras, separate casualties, and Routing tactics rules dialog.`,
    );
  }
} finally {
  await browser.close();
  await server.close();
}
