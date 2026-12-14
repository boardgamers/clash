// Build web-client/.engine with scripts/build-bridge.sh before running.
const assert = require('node:assert/strict');
const { test } = require('node:test');
const { battle, objectives, placeSettler, engine, move, planning, stripped } = require('./postcombat-queue-fixture.cjs');
const stop = { Movement: 'Stop' };
const response = cards => ({ Response: { SelectHandCards: cards.map(ObjectiveCard => ({ ObjectiveCard })) } });

for (const result of ['win', 'draw', 'loss']) for (const claim of [false, true]) {
  test(`${result}: private queue survives objective ${claim ? 'claim' : 'skip'} and serialized handoff`, () => {
    let game = battle(result);
    const info = planning(game);
    assert.ok(info);
    game = move(game, { QueueMoves: { key: info.key, actions: [stop], waiting: true } }, 0);
    game = objectives(game);
    if (result === 'win') {
      assert.equal(game.events.length, 2, 'new Settler battle keeps CombatEnd under defender objectives');
      assert.ok(game.events[0].event_type.CombatEnd);
      assert.ok(game.events[1].event_type.SelectObjectives);
      assert.equal(game.events[1].player, 1);
      assert.equal((game.players[1].units ?? []).some(unit => unit.position === 'B1' && unit.unit_type === 'Settler'), false);
    } else {
      assert.equal(game.events.length, 1, 'no Settler keeps the flat objective prompt');
      assert.ok(game.events[0].event_type.SelectObjectives);
    }
    const next = planning(game);
    assert.equal(next.label, 'Choosing an objective');
    assert.equal(next.key, info.key);
    assert.equal(next.waiting, true);
    assert.deepEqual(next.actions, [stop]);
    assert.equal(game.state.Movement.movement_actions_left, 2);
    assert.equal(stripped(game, 1).action_plan, undefined);
    assert.equal(planning(game, 1), null);
    const owner = stripped(game, 0);
    assert.deepEqual(owner.events.at(-1).handler.request.SelectHandCards.choices, []);
    assert.equal(owner.events.at(-1).event_type.SelectObjectives.shown_objective, null);
    assert.throws(() => move(game, { QueueMoves: { key: 'stale', actions: [], waiting: false } }, 0));
    game = move(game, response(claim ? [27] : []), 1);
    if (result === 'win') {
      assert.ok(game.events.at(-1).event_type.CombatEnd, 'objectives finish before replacement Settler');
      assert.equal(planning(game).key, info.key);
      assert.deepEqual(game.action_plan.actions, [stop]);
      assert.equal((game.players[1].units ?? []).some(unit => unit.position === 'B1' && unit.unit_type === 'Settler'), false);
      game = placeSettler(game);
      assert.equal((game.players[1].units ?? []).some(unit => unit.position === 'B1' && unit.unit_type === 'Settler'), true);
    }
    assert.equal(game.state, 'Playing');
    assert.equal(game.action_plan, undefined);
    assert.equal((game.events || []).length, 0);
    assert.equal((game.players[1].completed_objectives || []).length, Number(claim));
  });
}

test('fresh objective queue has identical public and authoritative key; no opponent reveal', () => {
  let game = objectives(battle());
  const info = planning(game);
  assert.ok(info);
  assert.equal(info.key, JSON.parse(engine.webPlanning(JSON.stringify(game), 0)).key);
  const before = JSON.stringify(game);
  const projected = JSON.parse(info.projected);
  assert.equal(projected.state.Movement.movement_actions_left, 2);
  assert.equal(JSON.stringify(game), before);
  assert.equal(projected.players[1].objective_cards.every(card => card === 0), true);
  game = move(game, { QueueMoves: { key: info.key, actions: [], waiting: true } }, 0);
  game = move(game, response([]), 1);
  assert.ok(game.events.at(-1).event_type.CombatEnd);
  assert.equal(planning(game).key, info.key);
  assert.equal(game.state.Movement.movement_actions_left, 2);
  game = placeSettler(game);
  assert.equal(game.action_plan, undefined);
});

test('all repeated objective opportunities finish before queue execution', () => {
  let game = objectives(battle('draw', true));
  const info = planning(game);
  game = move(game, { QueueMoves: { key: info.key, actions: [stop], waiting: true } }, 0);
  let prompts = 0;
  while ((game.events || []).length) {
    assert.equal(game.state.Movement.movement_actions_left, 2);
    assert.equal(planning(game).key, info.key);
    assert.equal(planning(game).waiting, true);
    game = move(game, response([]), 1);
    assert.ok(++prompts < 10);
  }
  assert.ok(prompts >= 3);
  assert.equal(game.state, 'Playing');
  assert.equal(game.action_plan, undefined);
});



test('replay revalidates and keeps only the failed private suffix', () => {
  let game = objectives(battle());
  const info = planning(game);
  const collect = { Playing: { Collect: { city_position: 'A1', collections: [{ position: 'A1', pile: { food: 1 }, times: 1 }], action_type: 'Collect' } } };
  const end = { Playing: 'EndTurn' };
  game = move(game, { QueueMoves: { key: info.key, actions: [stop, collect, end], waiting: false } }, 0);
  // Authoritative changes are revalidated, never trusted from a projection.
  game.actions_left = 0;
  game = move(game, response([]), 1);
  assert.ok(game.events.at(-1).event_type.CombatEnd);
  assert.deepEqual(game.action_plan.actions, [stop, collect, end]);
  game = placeSettler(game);
  assert.equal(game.state, 'Playing');
  assert.equal(game.current_player_index, 0);
  assert.deepEqual(game.action_plan.actions, [collect, end]);
  assert.ok(game.action_plan.error);
  assert.equal(stripped(game, 1).action_plan, undefined);
});

test('legacy/unproven, status-phase, mandatory and arbitrary nested objective prompts fail closed', () => {
  // Use a no-Settler battle: a legitimate checkpoint is intentionally nested.
  const game = objectives(battle('draw'));
  for (const change of [
    g => { delete g.events[0].event_type.SelectObjectives.combat_turn_owner; },
    g => { g.round = 4; },
    g => { g.events[0].handler.request.SelectHandCards.needed.start = 1; },
    g => { g.events.push(structuredClone(g.events[0])); },
  ]) {
    const changed = structuredClone(game);
    change(changed);
    assert.equal(planning(changed), null);
  }
});

test('own postcombat objectives require an actual choice, never an inferred claim', () => {
  let game = battle('draw', true, g => { g.players[0].objective_cards = [6]; });
  assert.equal(game.events[0].player, 0);
  assert.equal(planning(game), null);
  assert.equal((game.players[0].completed_objectives || []).length, 0);
  game = move(game, response([6]), 0);
  assert.equal(game.players[0].completed_objectives[0].card, 6);
  assert.ok(planning(game));
  assert.equal((game.players[1].completed_objectives || []).length, 0);
});

test('unfinished combat tactics do not offer a continuation queue', () => {
  const game = battle('win', false, g => { g.players[1].action_cards = [7]; });
  assert.equal(planning(game), null);
  assert.ok(game.events.some(e => e.event_type.CombatRoundStart));
});

test('attacker Warlord resolves before replacement Settler; queued Stop waits for defender objective and placement', () => {
  const base = JSON.parse(require('node:fs').readFileSync(require('node:path').resolve(__dirname, '../server/tests/test_games/tactics_cards/heavy_resistance.json')));
  for (const p of base.players) { p.objective_cards = []; p.action_cards = []; p.advances = ['Farming', 'Mining', 'Tactics']; }
  base.players[0].objective_cards = [5]; // General (Warlord)
  base.players[1].objective_cards = [27]; // Resistance (Defiance)
  base.players[0].units = Array.from({ length: 4 }, (_, id) => ({ id, position: 'C2', unit_type: 'Infantry' }));
  base.players[0].units.push({ id: 30, position: 'C2', unit_type: 'Settler' });
  base.players[0].next_unit_id = 31;
  base.players[1].units = Array.from({ length: 3 }, (_, id) => ({ id, position: 'C1', unit_type: 'Infantry' }));
  base.players[1].next_unit_id = 10;
  for (const position of ['B1', 'B3']) base.players[1].cities.push({ position, mood_state: 'Neutral' });
  base.dice_roll_outcomes = [5, 5, 5, 11, 11, 11];
  base.battle_objectives_from = 0;
  let game = move(base, { Movement: { Move: { units: [0, 1, 2, 3], destination: 'C1', payment: {} } } }, 0);

  // Seat 0 answers its own first opportunity before the defender's nested
  // objective; no off-turn queue is offered while the attacker must choose.
  assert.equal(game.events.length, 2);
  assert.equal(game.events[0].event_type.CombatEnd.objectives_before_settler, true);
  assert.equal(game.events.at(-1).event_type.SelectObjectives.shown_objective, 'General');
  assert.equal(planning(game), null);
  assert.equal((game.players[1].units ?? []).some(unit => unit.position === 'B1' && unit.unit_type === 'Settler'), false);
  game = move(game, response([5]), 0);
  assert.equal(game.players[0].completed_objectives[0].name, 'General');
  assert.equal(game.events.at(-1).event_type.SelectObjectives.shown_objective, 'Resistance');

  const info = planning(game);
  assert.ok(info);
  assert.equal(info.label, 'Choosing an objective');
  const view = JSON.parse(engine.webView(info.projected, 0));
  assert.equal(view.objectiveDecision?.name, undefined);
  game = move(game, { QueueMoves: { key: info.key, actions: [stop], waiting: false } }, 0);
  game = move(game, response([27]), 1);
  assert.equal(game.players[1].completed_objectives[0].name, 'Resistance');
  assert.ok(game.events.at(-1).event_type.CombatEnd);
  assert.equal(planning(game).key, info.key);
  assert.deepEqual(game.action_plan.actions, [stop]);
  assert.equal((game.players[1].units ?? []).some(unit => unit.position === 'B1' && unit.unit_type === 'Settler'), false);
  game = placeSettler(game);
  assert.equal(game.state, 'Playing');
  assert.equal(game.action_plan, undefined);
  assert.equal((game.players[1].units ?? []).some(unit => unit.position === 'B1' && unit.unit_type === 'Settler'), true);
});
