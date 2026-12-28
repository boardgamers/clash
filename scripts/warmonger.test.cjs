// Printed O3/O4 Warmonger: real serialized WASM combat and claims.
// Build the bridge first; this suite deliberately never builds it itself.
const assert = require('node:assert/strict');
const { test } = require('node:test');
const { readFileSync } = require('node:fs');
const { resolve } = require('node:path');
const engine = require(process.env.CLASH_WASM || '../web-client/.engine/server.js');
const move = (game, action, player = 0) => JSON.parse(engine.tryMove(JSON.stringify(game), JSON.stringify(action), player));
const offered = g => (g.events || []).some(e => e.event_type?.SelectObjectives?.shown_objective === 'Warmonger');
const response = card => ({ Response: { SelectHandCards: [{ ObjectiveCard: card }] } });
const movement = (units, destination) => ({ Movement: { Move: { units, destination, payment: {} } } });
const units = (count, position) => Array.from({ length: count }, (_, id) => ({ id, position, unit_type: 'Infantry' }));
const actions = g => g.log.at(-1).rounds.at(-1).turns.at(-1).actions;
const reload = (g, player = 0) => JSON.parse(engine.stripSecret(JSON.stringify(g), player));

function base(card, civilization = 'Japan', sameOpponent = false, first = 'win', second = 'loss') {
  const game = JSON.parse(readFileSync(resolve(__dirname, '../server/tests/test_games/objective_cards/instant/warmonger.json')));
  game.players.push(structuredClone(game.players[1]));
  game.players.forEach((p, index) => {
    p.id = index;
    p.civilization = ['Rome', civilization, 'Greece'][index];
    p.objective_cards = index === 0 ? [card] : index === 1 ? [card === 3 ? 4 : 3] : [];
    p.action_cards = [];
    p.available_leaders = [];
    p.recruited_leaders = [];
    p.cities = index === 0 ? [{ position: 'A1', mood_state: 'Happy' }] : index === 1 ? [{ position: 'B3', mood_state: 'Happy' }] : [];
    p.units = index === 0 ? units(4, 'C2') : index === 1 ? units(2, 'B1') : [];
    p.next_unit_id = p.units.length;
  });
  const defender = game.players[sameOpponent ? 1 : 2];
  defender.cities.push({ position: 'C1', mood_state: 'Neutral' });
  defender.units.push(...units(2, 'C1').map(u => ({ ...u, id: u.id + defender.next_unit_id })));
  defender.next_unit_id += 2;
  // Rolls are popped from the end: attackers first, then defenders.
  const dice = result => result === 'win' ? [0, 0, 11, 11] : result === 'loss' ? [11, 11, 0, 0] : [11, 11, 11, 11];
  game.dice_roll_outcomes = [...dice(second), ...dice(first)];
  return game;
}

function battles(card, civilization, sameOpponent, first, second) {
  let game = move(base(card, civilization, sameOpponent, first, second), movement([0, 1], 'C1'));
  assert.ok(!offered(game), 'one battle cannot qualify');
  game = move(game, movement([2, 3], 'B1'));
  return game;
}

for (const card of [3, 4]) {
  for (const civilization of ['Japan', 'Egypt']) {
    for (const sameOpponent of [false, true]) {
      for (const [first, second] of [['win', 'loss'], ['loss', 'win'], ['win', 'win'], ['win', 'draw']]) {
        test(`O${card} vs ${civilization}, ${sameOpponent ? 'same' : 'different'} opponent, ${first}/${second}: only turn owner claims 2VP`, () => {
          let game = battles(card, civilization, sameOpponent, first, second);
          assert.ok(offered(game));
          assert.equal(game.events.at(-1).player, 0);
          assert.deepEqual(actions(game).filter(a => a.combat_stats).map(a => a.combat_stats.result),
            [first, second].map(r => ({ win: 'AttackerWins', loss: 'DefenderWins', draw: 'Draw' })[r]));
          const before = engine.scores(JSON.stringify(game))[0];
          // Every tryMove deserializes the save: a valid pending choice must survive.
          game = move(JSON.parse(JSON.stringify(game)), response(card));
          assert.equal(engine.scores(JSON.stringify(game))[0], before + 2);
          assert.deepEqual(game.players[0].completed_objectives, [{ card, name: 'Warmonger' }]);
          assert.ok(!offered(game), 'defender must not receive the old bogus follow-up');
          assert.equal((game.players[1].completed_objectives || []).length, 0);
          assert.throws(() => move(game, response(card === 3 ? 4 : 3), 1));
        });
      }
    }
  }
  test(`O${card}: two losses never offer Warmonger`, () => {
    const game = battles(card, 'Japan', false, 'loss', 'loss');
    assert.ok(!offered(game));
    assert.equal((game.players[0].completed_objectives || []).length, 0);
    assert.equal((game.players[1].completed_objectives || []).length, 0);
  });
}

test('already-secrets-stripped pending choice survives a second deserialize unchanged', () => {
  const stripped = reload(battles(3, 'Egypt', false, 'win', 'loss'));
  assert.equal(stripped.secrets_stripped, true);
  assert.ok(offered(stripped));
  assert.deepEqual(reload(stripped), stripped);
});
