import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { chromium } from 'playwright';
const engine = createRequire(import.meta.url)('../.engine/server.js');
const screenshotPrefix = process.env.RESEARCH_CARD_SCREENSHOTS ?? '/tmp/clash';
const npcs = JSON.parse(await engine.init(2, [], {}, 'abilities-ui', {})).players.slice(2);
async function fixture(name) {
  const game = JSON.parse(
    await readFile(new URL(`../../server/tests/test_games/${name}.json`, import.meta.url), 'utf8'),
  );
  for (const npc of npcs)
    if (!game.players.some((p) => p.civilization === npc.civilization))
      game.players.push({ ...npc, id: game.players.length });
  return game;
}
const browser = await chromium.launch({
  headless: true,
  args: ['--use-gl=angle', '--use-angle=swiftshader'],
});
try {
 for (const [width,height] of [[1400,900],[390,740]]) {
  const state=await fixture('action_cards/synergies');
  state.players[0].action_cards=[33];
  const page=await browser.newPage({viewport:{width,height}}),errors=[];
  page.on('pageerror',e=>errors.push(e.message));
  await page.route('**/*',async route=>{
   const path=new URL(route.request().url()).pathname;
   if(path==='/') return route.fulfill({contentType:'text/html',body:'<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><div id="app"></div><script src="/viewer.js"></script>'});
   if(!['/viewer.js','/server_bg.wasm'].includes(path)) return route.abort();
   return route.fulfill({contentType:path.endsWith('.wasm')?'application/wasm':'text/javascript',body:await readFile(new URL('../dist'+path,import.meta.url))});
  });
  await page.goto('http://clash.test');
  await page.evaluate(state=>{window.host=clash3d.launch('#app');window.sent=[];host.on('move',a=>sent.push(a));host.emit('player',{index:0});host.emit('theme',{dark:true});host.emit('preferences',{sound:false});host.emit('state',state)},engine.stripSecret(JSON.stringify(state),0));
  const advanceToolbar = page.getByRole('button',{name:'Advances',exact:true});
  assert.equal((await advanceToolbar.textContent()).trim(), 'Advance');
  assert.equal(await advanceToolbar.getAttribute('title'), 'Advances');
  assert.equal(await page.getByRole('button', {name: 'Manage cities', exact: true}).getAttribute('title'), 'Construct, recruit and improve happiness');
  await advanceToolbar.click();
  await page.getByRole('heading', {name: /^Advances/, level: 2}).waitFor();
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
  const hint=page.getByRole('button',{name:'Use Tech Synergy · 2 advances · normal resource costs'}).first();
  await hint.waitFor();
  await hint.scrollIntoViewIfNeeded();
  await page.screenshot({path:`${screenshotPrefix}-research-cards-${width}.png`});
  await page.getByRole('button',{name:'Details of Tech Synergy',exact:true}).first().click();
  await page.getByRole('dialog',{name:'Tech Synergy rules',exact:true}).waitFor();
  await page.getByRole('button',{name:'Close card rules',exact:true}).click();
  await hint.click();
  await page.waitForFunction(() => sent.length === 1);
  // Fishing unlocks free Navigation, so the existing research shortcut must
  // work with only two resources, including through both actual engine moves.
  const vikings = await fixture('action_cards/synergies');
  Object.assign(vikings.players[0], {
    civilization: 'Vikings', advances: ['Farming', 'Mining'],
    resources: { food: 2 }, action_cards: [33], incident_tokens: 3,
  });
  let raw = JSON.stringify(vikings);
  await page.reload();
  await page.evaluate(state => {
    window.host=clash3d.launch('#app'); window.sent=[];
    host.on('move',a=>sent.push(a)); host.emit('player',{index:0});
    host.emit('theme',{dark:true}); host.emit('preferences',{sound:false}); host.emit('state',state);
  }, engine.stripSecret(raw, 0));
  await page.getByRole('button',{name:'Advances',exact:true}).click();
  const vikingHint = page.getByRole('button',{name:'Use Tech Synergy · 2 advances · normal resource costs'});
  await vikingHint.first().waitFor();
  assert.equal(await vikingHint.count(), 1, 'only Fishing unlocks the affordable pair');
  await vikingHint.click();
  await page.waitForFunction(() => sent.length === 1);
  const cardAction = await page.evaluate(() => sent[0]);
  assert.deepEqual(JSON.parse(cardAction), { Playing: { ActionCard: 33 } });
  raw = engine.tryMove(raw, cardAction, 0);
  await page.evaluate(state => host.emit('state',state), engine.stripSecret(raw, 0));
  await page.getByRole('button',{name:/^Pay 2 food$/i}).click();
  await page.waitForFunction(() => sent.length === 2);
  const payment = await page.evaluate(() => sent[1]);
  assert.deepEqual(JSON.parse(payment), { Response: { Payment: [{ food: 2 }] } });
  raw = engine.tryMove(raw, payment, 0);
  const after = JSON.parse(raw);
  assert.ok(after.players[0].advances.includes('Fishing'));
  assert.ok(after.players[0].advances.includes('Navigation'));
  assert.equal(after.actions_left, vikings.actions_left - 1);
  assert.equal(after.players[0].incident_tokens, 3);
  await page.evaluate(state => host.emit('state',state), engine.stripSecret(raw, 0));
  await page.screenshot({path:`${screenshotPrefix}-viking-synergy-${width}.png`});
  const rome = await fixture('civilizations/rome/aqueduct_free_action');
  rome.actions_left = 0;
  await page.reload();
  await page.evaluate(state => {
    window.host=clash3d.launch('#app'); window.sent=[];
    host.on('move',a=>sent.push(a)); host.emit('player',{index:0});
    host.emit('theme',{dark:true}); host.emit('preferences',{sound:false}); host.emit('state',state);
  },engine.stripSecret(JSON.stringify(rome),0));
  await page.getByRole('button',{name:'Advances',exact:true}).click();
  await page.locator('#research-Sanitation .research-pick').click();
  const free = page.getByRole('button',{name:/Advance · Sanitation · free action/});
  assert.equal(await free.isEnabled(),true);
  assert.ok(await free.evaluate(el => el.scrollWidth <= el.clientWidth + 1));
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
  await page.screenshot({path:`${screenshotPrefix}-advance-action-${width}.png`});
  await free.click();
  await page.waitForFunction(() => sent.length === 1);
  assert.deepEqual(errors,[]);
  await page.close();
 }
 console.log('Research card desktop/mobile smoke passed');
} finally {await browser.close();}
