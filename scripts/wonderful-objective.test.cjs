// Real WASM engine tests for Wonderful (O32, internal "Magnificent Culture").
// Build with: bash web-client/scripts/build-bridge.sh
const assert = require('node:assert/strict');
const { test } = require('node:test');
const engine = require(process.env.CLASH_WASM || '../web-client/.engine/server.js');
const move = (game, action, player = 0) =>
  JSON.parse(engine.tryMove(JSON.stringify(game), JSON.stringify(action), player));
const view = (game, player = 0) => JSON.parse(engine.webView(JSON.stringify(game), player));
// messages() performs a full engine load/save without playing an action or stripping secrets.
const reload = (game) => JSON.parse(engine.messages(JSON.stringify(game)).data);
const research = (game, advance = 'Storage', player = 0) =>
  move(game, { Playing: { Advance: { advance, payment: { ideas: 2 } } } }, player);

const offered = (g) =>
  (g.events || []).some((e) => e.event_type?.SelectObjectives?.shown_objective === 'Magnificent Culture');

const statusObjectiveOffered = (g, player) =>
  (g.events || []).some(
    (e) =>
      e.player === player &&
      e.event_type?.SelectObjectives?.shown_objective === 'Magnificent Culture',
  );

function wonderLogAction(player, wonder = 'Pyramids') {
  return {
    action: { Playing: 'EndTurn' },
    player,
    active_events: 0,
    items: [
      {
        player,
        HandCard: {
          card: { Wonder: wonder },
          from: { Hand: player },
          to: 'PlayToKeep',
        },
        origin: { Ability: 'Build Wonder' },
        modifiers: [],
      },
    ],
    log: [],
    undo: [],
  };
}

async function baseGame(seed) {
  const game = JSON.parse(await engine.init(2, [], {}, seed, null));
  game.current_player_index = 0;
  game.starting_player_index = 0;
  // init chooses the starting player from the seed; keep the synthetic turn in sync.
  game.log.at(-1).rounds.at(-1).turns.at(-1).turn_type = { Player: 0 };
  game.players[0].objective_cards = [32];
  game.players[1].objective_cards = [32];
  game.players[0].advances = ['Farming', 'Mining', 'Engineering', 'Myths', 'Rituals', 'Monuments', 'Arts', 'Sports'];
  game.players[0].resources = { food: 10, wood: 10, ore: 10, ideas: 10, gold: 10, mood_tokens: 10, culture_tokens: 10 };
  game.players[1].resources = { food: 10, wood: 10, ore: 10, ideas: 10, gold: 10, mood_tokens: 10, culture_tokens: 10 };
  return game;
}

async function drawGame(seed) {
  const game = await baseGame(seed);
  // Card 32 is exclusively in the draw pile, not already listening from either hand.
  game.players[0].objective_cards = [];
  game.players[1].objective_cards = [];
  game.objective_cards_left = [32];
  return game;
}

async function buildWonder(game, wonder = 'Pyramids') {
  game.players[0].wonder_cards = [wonder];
  // A size-1 city needs a second owned city to construct a Wonder.
  const secondPos = game.map.tiles.find(
    ([pos, terrain]) =>
      terrain !== 'Water' &&
      !game.players.some((p) => (p.cities || []).some((c) => c.position === pos)),
  )[0];
  game.players[0].cities.push({ mood_state: 'Neutral', position: secondPos });
  game.players[0].cities[0].mood_state = 'Happy';
  let next = move(game, { Playing: { WonderCard: wonder } }, 0);
  const view = JSON.parse(engine.webView(JSON.stringify(next), 0));
  const payment = view.decision?.fields?.[0]?.choices?.[0] ?? view.decision?.fields?.[0]?.initial;
  assert.ok(payment, 'expected Wonder payment choice');
  return move(next, { Response: { Payment: [payment] } }, 0);
}

test('Immediate: sole Wonder builder qualifies on 1st and 2nd Wonder, but not after opponent builds', async () => {
  // 1st Wonder by player 0 -> offered.
  const g1 = await buildWonder(await baseGame('wonderful-imm-1'), 'Pyramids');
  assert.ok(offered(g1), '1st Wonder should offer Wonderful immediately');

  // 2nd Wonder by player 0 -> still qualifies. Draw the card on this build so
  // the existing Wonder cannot correctly offer a current-condition prompt on load first.
  const g2Base = await drawGame('wonderful-imm-2');
  const g2Turn = g2Base.log.at(-1).rounds.at(-1).turns.at(-1);
  g2Turn.actions = [...(g2Turn.actions || []), wonderLogAction(0, 'Colosseum')];
  g2Base.log_index = g2Turn.actions.length;
  const g2 = await buildWonder(g2Base, 'GreatStatue');
  assert.ok(offered(g2), '2nd Wonder by sole builder should offer Wonderful immediately');

  // Opponent built earlier -> NOT offered.
  const g3Base = await baseGame('wonderful-imm-3');
  const g3Turn = g3Base.log.at(-1).rounds.at(-1).turns.at(-1);
  g3Turn.actions = [...(g3Turn.actions || []), wonderLogAction(1, 'Colosseum')];
  g3Base.log_index = g3Turn.actions.length;
  const g3 = await buildWonder(g3Base, 'Pyramids');
  assert.ok(!offered(g3), 'should not offer Wonderful once another player built a Wonder');
});

test('Current condition: Great Statue draws Wonderful from the deck and offers a claim immediately', async () => {
  const game = await drawGame('wonderful-statue-draw-claim');
  assert.deepEqual(game.players[0].objective_cards, []);
  assert.deepEqual(game.objective_cards_left, [32]);

  const after = await buildWonder(game, 'GreatStatue');
  assert.ok(after.players[0].wonders_built.includes('GreatStatue'));
  assert.deepEqual(after.players[0].objective_cards, [32]);
  assert.deepEqual(after.objective_cards_left ?? [], []);
  assert.ok(statusObjectiveOffered(after, 0), 'the newly drawn card must offer Wonderful');
  const projected = view(after);
  assert.equal(projected.objectiveDecision?.name, 'Magnificent Culture');
  assert.deepEqual(projected.objectiveDecision.cards.map((card) => card.id), [32]);
  assert.equal(
    projected.objectiveCards.find((card) => card.id === 32).objectives
      .find((objective) => objective.name === 'Magnificent Culture').timing,
    'Instant or Status phase',
  );

  const claimed = move(after, projected.objectiveDecision.cards[0].action);
  assert.deepEqual(claimed.players[0].completed_objectives, [{ card: 32, name: 'Magnificent Culture' }]);
  assert.ok(!(claimed.players[0].objective_cards ?? []).includes(32));
  assert.equal(claimed.actions_left, after.actions_left, 'claiming must not spend an action');
  assert.ok(!offered(reload(claimed)), 'a completed objective must not be offered again on load');
});

test('Current condition: skipping the Great Statue draw survives reloads, queries and another action this turn', async () => {
  const after = await buildWonder(await drawGame('wonderful-statue-draw-skip'), 'GreatStatue');
  assert.ok(statusObjectiveOffered(after, 0));
  const skip = view(after).objectiveDecision?.skip;
  assert.ok(skip, 'Wonderful must be skippable');
  let skipped = move(after, skip);
  assert.deepEqual(skipped.players[0].objective_cards, [32]);
  assert.deepEqual(skipped.players[0].completed_objectives ?? [], []);
  assert.equal(skipped.actions_left, after.actions_left);

  for (let i = 0; i < 3; i++) {
    skipped = reload(JSON.parse(JSON.stringify(skipped)));
    assert.ok(!offered(skipped), 'save/reload must not reset a same-turn skip');
    assert.equal(view(skipped).objectiveDecision, null, 'query must not resurrect the prompt');
    const projected = JSON.parse(engine.stripSecret(JSON.stringify(skipped), 0));
    assert.ok(!offered(projected), 'private view projection must preserve the skip');
    assert.equal(view(projected).objectiveDecision, null);
  }

  const actionsLeft = skipped.actions_left;
  skipped = research(skipped);
  assert.equal(skipped.current_player_index, 0);
  assert.equal(skipped.actions_left, actionsLeft - 1, 'an ordinary action must still be playable');
  assert.ok(skipped.players[0].advances.includes('Storage'));
  assert.deepEqual(skipped.players[0].objective_cards, [32]);
  assert.deepEqual(skipped.players[0].completed_objectives ?? [], []);
  assert.ok(!offered(reload(skipped)), 'another action in the same turn must not reoffer Wonderful');
  assert.equal(view(skipped).objectiveDecision, null);
});

test('Current condition: drawing Wonderful later in the owner turn qualifies after an earlier Wonder', async () => {
  const built = await buildWonder(await drawGame('wonderful-later-own-draw'), 'Pyramids');
  assert.ok(!offered(built));
  assert.deepEqual(built.players[0].objective_cards ?? [], []);
  assert.deepEqual(built.objective_cards_left, [32]);

  // Writing draws the objective, but does not construct another Wonder.
  const after = research(built, 'Writing');
  assert.deepEqual(after.players[0].wonders_built, ['Pyramids']);
  assert.deepEqual(after.players[0].objective_cards, [32]);
  assert.ok(statusObjectiveOffered(after, 0), 'eligibility is a current condition, not a build trigger');
  assert.equal(view(after).objectiveDecision?.name, 'Magnificent Culture');
});

test('Current condition: Wonderful obtained off turn waits until the next owner turn', async () => {
  let game = await buildWonder(await drawGame('wonderful-offturn-draw'), 'Pyramids');
  game = move(game, { Playing: 'EndTurn' });
  assert.equal(game.current_player_index, 1);

  // Synthetic off-turn acquisition: the prior construction is real, while the
  // arrival of the card is represented directly so no unrelated event is needed.
  game.players[0].objective_cards = [game.objective_cards_left.shift()];
  game = reload(game);
  assert.deepEqual(game.players[0].objective_cards, [32]);
  assert.ok(!offered(game), 'an opponent turn must never offer the owner Wonderful');
  assert.equal(view(game, 0).objectiveDecision, null);
  game = research(game, 'Storage', 1);
  assert.ok(!offered(reload(game)), 'opponent actions must not trigger the owner prompt');

  game = move(game, { Playing: 'EndTurn' }, 1);
  assert.equal(game.current_player_index, 0);
  assert.ok(statusObjectiveOffered(game, 0), 'the next owner turn must offer without another Wonder');
  assert.equal(view(game).objectiveDecision?.name, 'Magnificent Culture');
});

test('Current condition: drawing Wonderful with no constructed Wonder does not offer it', async () => {
  const after = research(await drawGame('wonderful-no-construction'), 'Writing');
  assert.deepEqual(after.players[0].objective_cards, [32]);
  assert.deepEqual(after.players[0].wonders_built ?? [], []);
  assert.ok(!offered(after));
  assert.ok(!offered(reload(after)), 'merely holding the card must not qualify on load');
  assert.equal(view(after).objectiveDecision, null);
});

test('Current condition: an opponent construction in a previous Age blocks the instant draw offer', async () => {
  const game = await drawGame('wonderful-instant-previous-age-opponent');
  game.age = 2;
  game.log = [
    {
      age: 1,
      rounds: [{ round: 1, turns: [{ turn_type: { Player: 1 }, actions: [wonderLogAction(1, 'Colosseum')] }] }],
    },
    { age: 2, rounds: [{ round: 1, turns: [{ turn_type: { Player: 0 }, actions: [] }] }] },
  ];
  game.log_index = 0;
  // No opponent Wonder is on the map: historical construction, not current
  // ownership, disqualifies the instant condition across the whole game.
  assert.deepEqual(game.players[1].wonders_built ?? [], []);
  const after = await buildWonder(game, 'GreatStatue');
  assert.deepEqual(after.players[0].objective_cards, [32]);
  assert.ok(!offered(after), 'the current Age being uncontested is not enough for an instant claim');
  assert.ok(!offered(reload(after)));
  assert.equal(view(after).objectiveDecision, null);
});

test('Current condition: a legacy save holding eligible Wonderful prompts immediately on load', async () => {
  const legacy = await baseGame('wonderful-legacy-load');
  legacy.age = 2;
  legacy.log = [
    {
      age: 1,
      rounds: [{ round: 1, turns: [{ turn_type: { Player: 0 }, actions: [wonderLogAction(0)] }] }],
    },
    { age: 2, rounds: [{ round: 1, turns: [{ turn_type: { Player: 0 }, actions: [] }] }] },
  ];
  legacy.log_index = 0;
  delete legacy.wonderful_instant_from;
  delete legacy.wonderful_eligibility_from;
  assert.ok(!offered(legacy), 'the saved data has no pending objective event');
  assert.deepEqual(legacy.players[0].wonders_built ?? [], [], 'construction need not still be owned');

  assert.equal(view(legacy).objectiveDecision?.name, 'Magnificent Culture', 'query must expose the migrated prompt');
  const loaded = reload(legacy);
  assert.ok(statusObjectiveOffered(loaded, 0), 'load must offer without requiring a new action');
  assert.ok(Number.isInteger(loaded.wonderful_instant_from), 'live migration records its replay boundary');
  assert.equal(loaded.actions_left, legacy.actions_left);
  const projected = JSON.parse(engine.stripSecret(JSON.stringify(legacy), 0));
  assert.ok(statusObjectiveOffered(projected, 0), 'the owner projection must include the migrated prompt');
  assert.equal(view(projected).objectiveDecision?.name, 'Magnificent Culture');
  const claimed = move(loaded, { Response: { SelectHandCards: [{ ObjectiveCard: 32 }] } });
  assert.deepEqual(claimed.players[0].completed_objectives, [{ card: 32, name: 'Magnificent Culture' }]);
});

async function runStatusPhase(seed, configureLog) {
  const game = await baseGame(seed);
  // Position at the final turn of Round 3 so EndTurn enters Status Phase directly.
  game.round = 3;
  game.current_player_index = 1;
  game.actions_left = 0;
  configureLog(game);
  return move(game, { Playing: 'EndTurn' }, 1);
}

test('Status Phase: cross-round same-Age Wonder by opponent disqualifies both players', async () => {
  const after = await runStatusPhase('wonderful-status-cross', (game) => {
    game.log = [
      {
        age: 1,
        rounds: [
          { round: 1, turns: [{ turn_type: { Player: 1 }, actions: [wonderLogAction(1, 'Colosseum')] }] },
          { round: 3, turns: [{ turn_type: { Player: 0 }, actions: [wonderLogAction(0, 'Pyramids')] }, { turn_type: { Player: 1 }, actions: [] }] },
        ],
      },
    ];
    game.log_index = 0;
  });
  assert.ok(!statusObjectiveOffered(after, 0), 'P0 must not qualify when P1 built in R1 of same Age');
  assert.ok(!statusObjectiveOffered(after, 1), 'P1 must not qualify when P0 built in R3 of same Age');
});

test('Status Phase: earlier-round sole Wonder builder qualifies even when no Wonder is built in R3', async () => {
  const after = await runStatusPhase('wonderful-status-earlier', (game) => {
    game.log = [
      {
        age: 1,
        rounds: [
          { round: 1, turns: [{ turn_type: { Player: 0 }, actions: [wonderLogAction(0, 'Pyramids')] }] },
          { round: 3, turns: [{ turn_type: { Player: 1 }, actions: [] }] },
        ],
      },
    ];
    game.log_index = 0;
  });
  assert.ok(statusObjectiveOffered(after, 0), 'P0 should qualify in Status Phase for R1 sole Wonder');
  const claimed = move(after, { Response: { SelectHandCards: [{ ObjectiveCard: 32 }] } }, 0);
  assert.deepEqual(claimed.players[0].completed_objectives, [{ card: 32, name: 'Magnificent Culture' }]);
});

test('Status Phase: declining Wonderful does not suppress its instant offer on the next owner turn', async () => {
  let game = await runStatusPhase('wonderful-status-decline-next-turn', (game) => {
    game.log = [
      {
        age: 1,
        rounds: [
          { round: 1, turns: [{ turn_type: { Player: 0 }, actions: [wonderLogAction(0, 'Pyramids')] }] },
          { round: 3, turns: [{ turn_type: { Player: 1 }, actions: [] }] },
        ],
      },
    ];
    game.log_index = 0;
  });
  assert.ok(game.events.some((event) => event.event_type?.StatusPhase === 'CompleteObjectives'));
  assert.ok(statusObjectiveOffered(game, 0), 'the sole builder must qualify in Status Phase');
  const skip = view(game).objectiveDecision?.skip;
  assert.ok(skip, 'the Status Phase offer must be skippable');
  game = move(game, skip);
  assert.deepEqual(game.players[0].objective_cards, [32]);
  assert.deepEqual(game.players[0].completed_objectives ?? [], []);
  assert.ok(!offered(game), 'declining must continue Status Phase, not immediately repeat the offer');

  // Play the real remaining Status Phase decisions. In particular, do not reset
  // events or manufacture a new turn: that would hide a leaked instant-skip marker.
  const answerStatusDecision = (name, values) => {
    const player = engine.currentPlayer(JSON.stringify(game));
    const decision = view(game, player).decision;
    assert.equal(decision?.name, name, 'expected the next Status Phase decision');
    for (const value of values) {
      assert.ok(decision.options.some((option) => option.value === value), `${name} must offer ${value}`);
    }
    const response = JSON.parse(engine.webQuery(
      JSON.stringify(game), player, JSON.stringify({ kind: 'decision', values, payments: [] }),
    ));
    assert.ok(response.action, `${name} must produce a legal response`);
    game = move(game, response.action, player);
  };
  answerStatusDecision('Free Advance', ['Storage']);
  answerStatusDecision('Free Advance', ['Storage']);
  answerStatusDecision('Raze city', []);
  answerStatusDecision('Raze city', []);
  answerStatusDecision('Determine First Player', [0]);

  assert.equal(game.age, 2);
  assert.equal(game.round, 1);
  assert.equal(game.starting_player_index, 0);
  assert.equal(game.current_player_index, 0);
  assert.ok(game.players[0].objective_cards.includes(32), 'the declined card must still be held');
  assert.deepEqual(game.players[0].completed_objectives ?? [], []);
  assert.ok(statusObjectiveOffered(game, 0), 'a Status Phase decline must not suppress the next own-turn offer');
  const objective = view(game).objectiveDecision;
  assert.equal(objective?.name, 'Magnificent Culture');
  assert.deepEqual(objective.cards.map((card) => card.id), [32]);
});

test('Status Phase: previous-Age Wonder by opponent does not disqualify sole builder in current Age', async () => {
  const after = await runStatusPhase('wonderful-status-prev-age', (game) => {
    game.age = 2;
    game.log = [
      {
        age: 1,
        rounds: [{ round: 2, turns: [{ turn_type: { Player: 1 }, actions: [wonderLogAction(1, 'Colosseum')] }] }],
      },
      {
        age: 2,
        rounds: [
          { round: 2, turns: [{ turn_type: { Player: 0 }, actions: [wonderLogAction(0, 'Pyramids')] }] },
          { round: 3, turns: [{ turn_type: { Player: 1 }, actions: [] }] },
        ],
      },
    ];
    game.log_index = 0;
  });
  assert.ok(statusObjectiveOffered(after, 0), 'P0 should qualify in Age 2 despite P1 building in Age 1');
});
