// Run after web-client's bridge build; use the actual engine and raid fixture.
const assert = require('node:assert/strict');
const { test } = require('node:test');
const { readFileSync } = require('node:fs');
const { resolve } = require('node:path');
const engine = require(process.env.CLASH_WASM || '../web-client/.engine/server.js');
const move = (game, action, player) => JSON.parse(engine.tryMove(JSON.stringify(game), JSON.stringify(action), player));
const strip = (game, player) => JSON.parse(engine.stripSecret(JSON.stringify(game), player));
const planning = (game, player = 0) => JSON.parse(engine.webPlanning(JSON.stringify(strip(game, player)), player));
const bribe = (game, player) => move(game, { Response: { Payment: [{ food: 1 }] } }, player);
const collect = { Playing: { Collect: { city_position: 'A1', collections: [{ position: 'A1', pile: { food: 1 }, times: 1 }], action_type: 'Collect' } } };
const end = { Playing: 'EndTurn' };
function fixture(extra = false) {
  const game = JSON.parse(readFileSync(resolve(__dirname, '../server/tests/test_games/incidents/pirates_spawn.outcome3.json')));
  // The stock incident occurs within a status prompt. Model the already placed
  // raid on a normal turn; do not permit nested status prompts in the gate.
  game.events.shift();
  game.players[1].resources = { food: 2 };
  if (extra) {
    const payer = structuredClone(game.players[1]);
    payer.id = 2;
    payer.civilization = 'Egypt';
    payer.cities = [{ position: 'B2', mood_state: 'Happy' }];
    payer.units = [];
    payer.resources = { food: 2 };
    game.players[2].id = 3;
    game.players.splice(2, 0, payer);
  }
  return game;
}

test('pirate planning keeps private Wait and actions across two payers, reload and final replay', () => {
  let game = fixture(true);
  assert.equal(planning(game), null, 'owner payment is not off-turn planning');
  game = bribe(game, 0);
  const info = planning(game);
  assert.equal(info.label, 'Pirate raid');
  assert.equal(info.key, JSON.parse(engine.webPlanning(JSON.stringify(game), 0)).key);
  assert.equal(planning(game, 1), null);
  const food = game.players[0].resources.food ?? 0;
  game = move(game, { QueueMoves: { key: info.key, actions: [collect, end], waiting: true } }, 0);
  assert.equal(game.players[0].resources.food ?? 0, food);
  assert.equal(strip(game, 1).action_plan, undefined);
  assert.throws(() => move(game, { QueueMoves: { key: 'stale', actions: [], waiting: false } }, 0));
  game = bribe(game, 1);
  assert.equal(planning(game).key, info.key);
  assert.equal(planning(game).waiting, true);
  assert.deepEqual(game.action_plan.actions, [collect, end]);
  game = JSON.parse(JSON.stringify(game));
  assert.equal(planning(game).key, info.key);
  game = bribe(game, 2);
  assert.equal(game.action_plan, undefined);
  assert.equal(game.players[0].resources.food, food + 1);
  assert.equal(game.current_player_index, 1);
});

test('pirate plan revalidates after last payment and failed suffix remains private', () => {
  let game = bribe(fixture(), 0);
  const key = planning(game).key;
  game = move(game, { QueueMoves: { key, actions: [collect, end], waiting: true } }, 0);
  game.actions_left = 0;
  game = bribe(game, 1);
  assert.deepEqual(game.action_plan.actions, [collect, end]);
  assert.ok(game.action_plan.error);
  assert.equal(strip(game, 1).action_plan, undefined);
});

test('status, nested, owner mood and unrelated pirate prompts fail closed', () => {
  const status = JSON.parse(readFileSync(resolve(__dirname, '../server/tests/test_games/incidents/pirates_spawn.outcome3.json')));
  assert.equal(planning(status), null);
  const game = bribe(fixture(), 0);
  for (const change of [
    g => { g.events.push(structuredClone(g.events[0])); },
    g => { g.events[0].handler.priority = 101; },
    g => { g.events[0].handler.request.Payment[0].name = 'Another payment'; },
    g => { g.events[0].event_type.Incident.barbarians.must_reduce_mood = [0]; },
    g => { g.events[0].event_type.Incident.incident_id = 47; },
    g => { g.events[0].event_type.Incident.active_player = 1; },
  ]) {
    const altered = structuredClone(game);
    change(altered);
    assert.equal(planning(altered), null);
  }
});
