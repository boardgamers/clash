import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { chromium } from 'playwright';
const engine = createRequire(import.meta.url)('../.engine/server.js');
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
  const initial=await fixture('advances/trade_routes_with_currency');
  initial.players[1].civilization='India';
  initial.players[1].resources.food=width===1400 ? 1 : 2; // Reward: 2 food, cap: 2 (partial/full loss).
  const state=JSON.parse(engine.tryMove(JSON.stringify(initial), JSON.stringify({Playing:'EndTurn'}),0));
  const page=await browser.newPage({viewport:{width,height}}),errors=[];
  page.on('pageerror',e=>errors.push(e.message));
  await page.route('**/*',async route=>{
   const path=new URL(route.request().url()).pathname;
   if(path==='/') return route.fulfill({contentType:'text/html',body:'<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><div id="app"></div><script src="/viewer.js"></script>'});
   if(!['/viewer.js','/server_bg.wasm'].includes(path)) return route.abort();
   return route.fulfill({contentType:path.endsWith('.wasm')?'application/wasm':'text/javascript',body:await readFile(new URL('../dist'+path,import.meta.url))});
  });
  await page.goto('http://clash.test');
  await page.evaluate(state=>{window.host=clash3d.launch('#app');window.sent=[];host.on('move',a=>sent.push(a));host.emit('player',{index:1});host.emit('theme',{dark:true});host.emit('preferences',{sound:false});host.emit('state',state)},engine.stripSecret(JSON.stringify(state),1));
  const warning=page.getByRole('status').filter({hasText:'Storage limit:'});
  await warning.waitFor();
  assert.match(await warning.innerText(),new RegExp(`Storage limit:[\\s\\S]*${width===1400 ? 1 : 2}\\s*Food[\\s\\S]*will be lost`,'i'));
  const food=page.getByRole('combobox',{name:/Food amount/});
  const mood=page.getByRole('combobox',{name:/Mood.*amount/});
  const gold=page.getByRole('combobox',{name:/Gold amount/});
  await food.selectOption('2');
  assert.match(await warning.innerText(),new RegExp(`${width===1400 ? 1 : 2}\\s*food`,'i'));
  assert.equal(await mood.locator('option[value="2"]').isDisabled(),false);
  await mood.selectOption('2');
  await warning.waitFor({state:'hidden'});
  assert.equal(await food.inputValue(),'0');
  assert.equal(await mood.inputValue(),'2');
  await gold.selectOption('1');
  assert.equal(await mood.inputValue(),'1');
  await food.selectOption('2');
  assert.match(await warning.innerText(),new RegExp(`${width===1400 ? 1 : 2}\\s*food`,'i'));
  assert.equal(await mood.inputValue(),'0');
  assert.equal(await gold.inputValue(),'0');
  await mood.selectOption('2');
  assert.deepEqual(await page.evaluate(()=>sent),[]);
  await page.screenshot({path:`/tmp/clash-trade-picker-${width}.png`});
  await page.getByRole('button',{name:/^Gain 2 Mood/i}).click();
  await page.waitForFunction(()=>sent.length===1);
  const [action]=await page.evaluate(()=>sent);
  const after=JSON.parse(engine.tryMove(JSON.stringify(state),typeof action==='string'?action:JSON.stringify(action),1));
  assert.equal(after.players[1].resources.mood_tokens,state.players[1].resources.mood_tokens+2);
  assert.equal(after.players[1].resources.food,state.players[1].resources.food);
  assert.deepEqual(errors,[]);
  // The engine also presents a three-choice reward: warn on every compact
  // option immediately, not just the selected default or after submission.
  const compact=await fixture('advances/trade_routes_with_currency.outcome');
  compact.players[1].resources.gold=7;
  compact.players[1].resources.food=0;
  await page.evaluate(state=>{window.sent=[];host.emit('state',state)},engine.stripSecret(JSON.stringify(compact),1));
  const fullLoss=page.getByRole('button',{name:/^Gain 2 Gold.*2 gold will be lost/i});
  const partialLoss=page.getByRole('button',{name:/^Gain 1 food \+ 1 gold.*1 gold will be lost/i});
  await fullLoss.waitFor();
  await partialLoss.waitFor();
  const safe=page.getByRole('button',{name:/^Gain 2 food$/i});
  await safe.waitFor();
  await safe.click();
  await page.waitForFunction(()=>sent.length===1);
  const [safeAction]=await page.evaluate(()=>sent);
  const compactAfter=JSON.parse(engine.tryMove(JSON.stringify(compact),typeof safeAction==='string'?safeAction:JSON.stringify(safeAction),1));
  assert.equal(compactAfter.players[1].resources.food,2);
  assert.deepEqual(errors,[]);
  await page.close();
 }
 console.log('Trade reward desktop/mobile smoke passed');
} finally {await browser.close();}
