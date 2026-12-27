import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
const engine = createRequire(import.meta.url)(process.env.CLASH_WASM ?? '../.engine/server.js');
const npcs = JSON.parse(await engine.init(2, [], {}, 'roads-retreat-npcs', {})).players.slice(2);

function attack(sea = false, adjacent = false, middle = 'Mountain') {
  const game = JSON.parse(readFileSync(new URL('../../server/tests/test_games/combat/retreat.json', import.meta.url), 'utf8'));
  const destination = adjacent ? 'B1' : 'C1';
  game.map.tiles = [['A1', sea ? 'Water' : 'Fertile'], ['B1', sea ? 'Water' : middle], ['C1', sea ? 'Water' : 'Barren'], ['A2', 'Fertile'], ['C2', 'Fertile']];
  for (const [player, position] of [[0, 'A1'], [1, destination]] as const) {
    game.players[player].units = [{ id: 0, position, unit_type: sea ? 'Ship' : 'Infantry' }];
    game.players[player].next_unit_id = 1;
    game.players[player].cities = [{ position: sea ? player === 0 ? 'A2' : 'C2' : position, mood_state: 'Happy' }];
  }
  game.players[0].advances = ['Farming', 'Mining', 'Tactics', 'Roads'];
  if (sea) {
    game.players[0].advances.push('Fishing');
    game.players[0].units.push({ id: 1, position: 'A1', unit_type: 'Infantry', carrier_id: 0 });
    game.players[0].next_unit_id = 2;
  }
  game.players.push(...structuredClone(npcs));
  game.asynchronous_combat_from = 0;
  game.finalized_combat_from = 0;
  game.roads_retreat_from = 0;
  game.dice_roll_outcomes = [0, 0];
  return JSON.parse(engine.tryMove(JSON.stringify(game), JSON.stringify({ Movement: { Move: {
    units: [0], destination, payment: sea ? {} : { food: 1, ore: 1 },
  } } }), 0));
}
const retreat = (game: unknown) => JSON.parse(engine.tryMove(JSON.stringify(game), JSON.stringify({ Response: { Bool: true } }), 0));

for (const terrain of ['Mountain', 'Forest']) {
  test(`Roads retreat stops at the last ${terrain} space in authoritative and private prediction`, () => {
    const pending = attack(false, false, terrain);
    assert.equal(pending.events.at(-1).event_type.CombatRoundEnd.combat.roads_retreat_position, 'B1');
    const predicted = retreat(JSON.parse(engine.stripSecret(JSON.stringify(pending), 0)));
    const ended = retreat(pending);
    for (const game of [predicted, ended]) {
      assert.equal(game.players[0].units[0].position, 'B1');
      assert.deepEqual(game.players[0].units[0].movement_restrictions, ['Battle']);
      assert.equal(game.events?.length ?? 0, 0);
      assert.equal(game.roads_retreat_from, 0);
    }
    assert.deepEqual(ended.players[0].resources, pending.players[0].resources);
    assert.deepEqual(ended.state, pending.state);
  });
}

test('adjacent paid Roads attacks still retreat to their origin', () => {
  const pending = attack(false, true);
  assert.equal(pending.events.at(-1).event_type.CombatRoundEnd.combat.roads_retreat_position, undefined);
  assert.equal(retreat(pending).players[0].units[0].position, 'A1');
});

test('multi-space ship attacks retreat all the way with their cargo, despite owning Roads', () => {
  const pending = attack(true);
  assert.equal(pending.events.at(-1).event_type.CombatRoundEnd.combat.roads_retreat_position, undefined);
  const ended = retreat(pending);
  assert(ended.players[0].units.every((u: { position: string }) => u.position === 'A1'));
  assert.deepEqual(
    ended.players[0].units.filter((u: { carrier_id?: number }) => u.carrier_id === 0),
    [{ id: 1, position: 'A1', unit_type: 'Infantry', carrier_id: 0 }],
  );
});

test('an already-pending legacy Roads battle retains its saved origin on retreat', () => {
  const pending = attack();
  delete pending.events.at(-1).event_type.CombatRoundEnd.combat.roads_retreat_position;
  delete pending.roads_retreat_from;
  assert.equal(retreat(pending).players[0].units[0].position, 'A1');
});
