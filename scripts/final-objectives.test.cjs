// Exercise the exact Node/WASM artifact built for BGS, not just the native engine.
const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');
const { test } = require('node:test');
const { join } = require('node:path');
const engine = require(process.env.CLASH_WASM || '../web-client/.engine/server.js');
const fixture = () => JSON.parse(readFileSync(join(__dirname, '../server/tests/test_games/status_phase/end_game.json'), 'utf8'));
const finish = (game) => JSON.parse(engine.tryMove(JSON.stringify(game), JSON.stringify({ Playing: 'EndTurn' }), 0));
const names = (game, player = 0) => (game.players[player].completed_objectives || []).map((o) => o.name);

for (const [length, age] of [['Shorter', 4], ['Standard', 6], ['Epic', 8], ['RollToEnd', 7], ['WonderfulEnding', 7]]) {
  test(`${length}: final objectives complete for every player without responses`, () => {
    const game = fixture();
    game.options = { ...game.options, length };
    game.age = age;
    game.players[0].objective_cards = [13, 7];
    game.players[1].objective_cards = [14];
    game.players[1].resources.food = 5;
    const result = finish(game);
    assert.equal(result.state, 'Finished');
    assert.equal((result.events || []).length, 0);
    assert.deepEqual(names(result), ['Fortifications']);
    assert.deepEqual(names(result, 1), ['Food Supplies']);
    assert.deepEqual(result.players[0].objective_cards, [7]);
    assert.equal(result.players[0].resources.wood, 5);
    assert.equal(result.players[1].resources.food, 3);
    assert.equal(typeof result.final_objectives_from, 'number');
    const restored = JSON.parse(engine.messages(JSON.stringify(result)).data);
    assert.deepEqual(restored.players[0].completed_objectives, result.players[0].completed_objectives);
    assert.deepEqual(restored.players[1].completed_objectives, result.players[1].completed_objectives);
  });
}

test('earlier status keeps the manual objective choice', () => {
  const game = fixture();
  game.age = 5;
  game.players[0].objective_cards = [13];
  const result = finish(game);
  assert.notEqual(result.state, 'Finished');
  assert(result.events.some((event) => event.event_type?.SelectObjectives));
  assert.deepEqual(names(result), []);
});

test('optimal combination uses Food Supplies rather than incompatible Standing Army', () => {
  const game = fixture();
  game.players[0].objective_cards = [14, 26];
  const cities = game.players[0].cities;
  game.players[0].units = Array.from({ length: 12 }, (_, id) => ({
    id, unit_type: 'Infantry', position: cities[id % 4].position,
  }));
  const result = finish(game);
  assert.equal(result.state, 'Finished');
  assert.deepEqual(names(result), ['Military Might', 'Food Supplies']);
  assert.equal(result.players[0].resources.food, 5);
});
