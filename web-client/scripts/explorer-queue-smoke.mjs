// Synthetic off-turn Explorer fixture; real viewer, controller and WASM bridge.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { chromium } from 'playwright';
const require = createRequire(import.meta.url);
const engine = require('../.engine/server.js');
const explorer = require('../../server/tests/test_games/action_cards/explorer.json');
const interruption = require('./async-preview-fixture.json');
const action = (state, move, player) => JSON.parse(engine.tryMove(JSON.stringify(state), JSON.stringify(move), player));
const browser = await chromium.launch({ headless: true, args: ['--use-gl=angle', '--use-angle=swiftshader'] });
try {
  for (const width of [1400, 390]) for (const [card, defer] of [[21, true], [22, false]]) {
    let state = structuredClone(explorer);
    state.board_history = {id:`explorer-smoke-${card}`,frames:[]};
    state.players.push({id:2,civilization:'Barbarians',next_unit_id:0}, {id:3,civilization:'Pirates',next_unit_id:0});
    state.players[1].action_cards = [card];
    state.events = structuredClone(interruption.events);
    state.events[0].player = 0;
    state.events[0].handler.request.SelectPositions.choices = ['D1'];
    const plan = JSON.parse(engine.webPlanning(engine.stripSecret(JSON.stringify(state), 1), 1));
    const prefix = [{Playing:{ActionCard:card}}, {Response:{Payment:[{culture_tokens:1}]}}];
    state = action(state, {QueueMoves:{key:plan.key,actions:prefix,waiting:false}}, 1);
    const page = await browser.newPage({viewport:{width,height:900}});
    const sent = [], errors = [];
    page.on('pageerror', e => errors.push(e.message));
    const emit = () => page.evaluate(raw => host.emit('state', raw), engine.stripSecret(JSON.stringify(state), 1));
    await page.exposeFunction('applyMove', async raw => {
      sent.push(JSON.parse(raw));
      state = action(state, JSON.parse(raw), 1);
      await emit();
    });
    await page.route('**/*', async route => {
      const path = new URL(route.request().url()).pathname;
      if (path === '/') return route.fulfill({contentType:'text/html',body:'<!doctype html><meta charset="utf-8"><div id="app"></div><script src="/viewer.js"></script>'});
      if (!['/viewer.js','/server_bg.wasm'].includes(path)) return route.abort();
      return route.fulfill({contentType:path.endsWith('.wasm')?'application/wasm':'text/javascript',body:await readFile(new URL('../dist'+path,import.meta.url))});
    });
    await page.goto('http://clash.test/');
    await page.evaluate(() => {
      window.host = clash3d.launch('#app');
      host.on('move', raw => window.applyMove(raw));
      host.emit('player',{index:1});
      host.emit('preferences',{sound:false,reducedMotion:true,mapView:'strategy'});
    });
    await emit();
    const panel = page.locator('.decision-panel').filter({hasText:'Choose a region to explore'});
    await panel.waitFor();
    assert.equal(await panel.getByRole('button',{name:'Skip exploration'}).count(),1);
    assert.equal(sent.length,0,'skip is not automatic');
    const region = JSON.parse(engine.webView(JSON.parse(engine.webPlanning(engine.stripSecret(JSON.stringify(state),1),1)).projected,1)).decision.options[0].position;
    await page.locator(`.map-hit-target[data-position="${region}"]`).press('Enter');
    await panel.getByRole('alert').getByText(/hidden region cannot be queued safely/).waitFor();
    assert.equal(await panel.getByRole('button',{name:'Confirm'}).isDisabled(),true);
    assert.equal(sent.length,0,'selected region not submitted');
    assert.equal(await panel.getByRole('button',{name:'Skip exploration'}).count(),0,'selected region is never silently skipped');
    await panel.getByRole('button',{name:defer?'Explore after choice':'Wait for choice'}).click();
    assert.deepEqual(sent[0], {QueueMoves:{key:plan.key,actions:prefix,waiting:true}});
    assert.equal(state.events[0].player,0,'off-turn event remains authoritative');
    if (defer) {
      state = action(state,{Response:{SelectPositions:['D1']}},0);
      await emit();
      await panel.waitFor();
      assert.equal(await panel.getByRole('button',{name:'Confirm'}).isEnabled(),true,'intent offered for manual confirmation');
      assert.equal(sent.length,1,'deferred region never auto-confirmed');
      assert.equal(state.map.unexplored_blocks.length,explorer.map.unexplored_blocks.length);
    } else {
      // A separate explicit Skip click, with no selection, must queue [] then Settler.
      state = action(state,{QueueMoves:{key:plan.key,actions:prefix,waiting:false}},1);
      await emit();
      await panel.waitFor();
      await panel.getByRole('button',{name:'Skip exploration'}).click();
      assert.deepEqual(sent.at(-1).QueueMoves.actions.at(-1),{Response:{SelectPositions:[]}});
      await page.getByText('Gain a free settler',{exact:true}).waitFor();
    }
    assert.deepEqual(errors,[]);
    await page.close();
    console.log(`Explorer ${card} at ${width}px: explicit ${defer?'defer and reselect':'wait and skip'} passed`);
  }
} finally { await browser.close(); }
