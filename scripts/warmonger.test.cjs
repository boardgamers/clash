// Printed O3/O4 Warmonger: real serialized WASM combat, claims, and legacy-prompt repair.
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

function injectStalePrompt(game, card, others = []) {
  game.events = [{
    event_type: { SelectObjectives: { objective_opportunities: others, shown_objective: 'Warmonger', combat_turn_owner: 0 } },
    player: 1,
    last_priority_used: 9,
    handler: {
      priority: 9,
      origin: { Ability: 'Select Objective Cards to Complete' },
      request: { SelectHandCards: { choices: [{ ObjectiveCard: card }], needed: { start: 0, end: 1 }, description: 'You may select a card to complete objective: Warmonger' } },
    },
  }];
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
  test(`O${card}: saved invalid defender prompt is removed on load and turn owner can move`, () => {
    let game = battles(card === 3 ? 4 : 3, 'Japan', false, 'win', 'loss');
    game = move(game, response(card === 3 ? 4 : 3));
    injectStalePrompt(game, card);
    game.players[1].objective_opportunities = ['Warmonger'];
    const oldPoints = engine.scores(JSON.stringify(game))[1];
    const view = reload(game, 1);
    assert.ok(!offered(view));
    assert.equal((view.events || []).length, 0);
    assert.equal((view.players[1].objective_opportunities || []).length, 0);
    // This would reject before the repair because the response actor was player 1.
    game = move(game, { Movement: 'Stop' }, 0);
    assert.equal(game.state, 'Playing');
    assert.equal(game.current_player_index, 0);
    assert.equal(engine.scores(JSON.stringify(game))[1], oldPoints);
    assert.ok((game.players[1].objective_cards || []).includes(card));
  });
  test(`O${card}: stale prompt cleanup preserves another ready objective and already awarded points`, () => {
    let game = battles(card === 3 ? 4 : 3, 'Egypt', false, 'win', 'loss');
    game = move(game, response(card === 3 ? 4 : 3));
    game.players[1].objective_cards.push(5);
    game.players[1].completed_objectives = [{ card: 6, name: 'General' }];
    injectStalePrompt(game, card, ['General']);
    const view = reload(game, 1);
    assert.equal(view.events.at(-1).event_type.SelectObjectives.shown_objective, 'General');
    assert.deepEqual(view.players[1].completed_objectives, [{ card: 6, name: 'General' }]);
    game = move(game, response(5), 1);
    assert.deepEqual(game.players[1].completed_objectives, [{ card: 6, name: 'General' }, { card: 5, name: 'General' }]);
    assert.ok((game.players[1].objective_cards || []).includes(card));
    assert.equal((game.events || []).length, 0);
  });
}

const legacy = JSON.parse(readFileSync(resolve(__dirname, '../server/tests/fixtures/warmonger_legacy_193.json')));
const historical = JSON.parse(readFileSync(resolve(__dirname, '../server/tests/fixtures/warmonger_legacy_history_193.json')));
const replay = to => JSON.parse(engine.replay(JSON.stringify(historical.history), to === undefined ? {} : { to }));
const view = (g, player = 0) => JSON.parse(engine.webView(JSON.stringify(g), player));

test('captured old wrong-turn defender award keeps its points; unclaimed old prompt is repaired', () => {
  const completed = reload(legacy.defender.completed, 1);
  assert.deepEqual(completed.players[1].completed_objectives, [{ card: 3, name: 'Warmonger' }]);
  // Round-trip without secret stripping so the original action log is comparable.
  const pending = JSON.parse(engine.setPlayerSettings(JSON.stringify(legacy.defender.pending), 1, {}));
  assert.ok(!offered(pending));
  assert.equal((pending.events || []).length, 0);
  assert.deepEqual(pending.players[1].objective_cards, [3]);
  assert.deepEqual(pending.log, legacy.defender.pending.log);
  assert.equal(pending.rng, legacy.defender.pending.rng);
  assert.throws(() => move(legacy.defender.pending, response(3), 1));
  assert.equal(move(legacy.defender.pending, { Movement: 'Stop' }, 0).state, 'Playing');
});

test('real old Army+Settler award Undo explicitly retires incompatible Redo, including old Undo saves', () => {
  const undone = move(legacy.settler.completed, 'Undo');
  for (const candidate of [undone, legacy.settler.undone]) {
    assert.equal(view(candidate).canRedo, false);
    assert.ok(!offered(reload(candidate)));
    assert.throws(() => move(candidate, 'Redo'));
    assert.equal(move(candidate, { Movement: 'Stop' }).state, 'Playing');
  }
  assert.deepEqual(reload(legacy.settler.completed).players[0].completed_objectives, [{ card: 4, name: 'Warmonger' }]);
});

test('valid owner award still supports Undo/Redo after stale defender opportunity is removed', () => {
  let game = move(legacy.defender.both, response(4));
  assert.ok(!offered(game));
  const boundary = game.warmonger_eligibility_from;
  game = move(game, 'Undo');
  assert.equal(view(game).canRedo, true);
  assert.ok(offered(game));
  assert.equal(game.warmonger_eligibility_from, boundary);
  game = move(game, 'Redo');
  assert.deepEqual(game.players[0].completed_objectives, [{ card: 4, name: 'Warmonger' }]);
  assert.equal((game.players[1].completed_objectives || []).length, 0);
});

test('published legal-from-init old history preserves completed buggy award at completed and full cursors', () => {
  for (const to of [undefined, historical.completedCursor, historical.full]) {
    const game = replay(to);
    assert.deepEqual(game.players.map(p => p.completed_objectives || []), historical.expected.completedObjectives);
    assert.deepEqual(engine.scores(JSON.stringify(game)), historical.expected.scores);
    assert.equal(game.rng, historical.expected.rng);
    assert.equal(game.warmonger_eligibility_from, (to ?? historical.full) + 1);
    assert.equal(game.action_modifier_scope_from, (to ?? historical.full) + 1);
    assert.equal(game.historical_actions, undefined);
  }
});

test('published pending replay cursor and fresh branch cannot newly claim old Settler-only Warmonger', () => {
  let game = replay(historical.pendingCursor);
  assert.ok(!offered(game));
  assert.equal((game.players[0].completed_objectives || []).length, 0);
  assert.ok(game.players[0].objective_cards.includes(3));
  assert.throws(() => move(game, response(3)));
  const resumed = move(game, { Movement: 'Stop' });
  assert.equal(resumed.state, 'Playing');
  const mixed = JSON.parse(engine.replay(JSON.stringify(resumed), {}));
  assert.equal((mixed.events || []).length, 0);
  assert.equal((mixed.players[0].completed_objectives || []).length, 0);
  assert.equal(mixed.state, resumed.state);
  game = replay(historical.before);
  const historyActions = historical.history.log.flatMap(a => a.rounds.flatMap(r => r.turns.flatMap(t => t.actions || [])));
  for (const item of historyActions.slice(historical.before, historical.pendingCursor)) {
    game = move(game, item.action, item.player);
  }
  assert.ok(!offered(game));
  assert.equal((game.players[0].completed_objectives || []).length, 0);
  const undone = move(replay(historical.completedCursor), 'Undo');
  assert.equal(view(undone).canRedo, false);
  assert.throws(() => move(undone, 'Redo'));
});

test('already-secrets-stripped pending choice survives a second deserialize unchanged', () => {
  const stripped = reload(battles(3, 'Egypt', false, 'win', 'loss'));
  assert.equal(stripped.secrets_stripped, true);
  assert.ok(offered(stripped));
  assert.deepEqual(reload(stripped), stripped);
});
