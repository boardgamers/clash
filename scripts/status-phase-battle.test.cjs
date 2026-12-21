// Build the Node WASM package first; optionally point CLASH_WASM at a local build.
// Run: CLASH_WASM=/tmp/clash-status-wasm/server.js node --test scripts/status-phase-battle.test.cjs
const assert = require('node:assert/strict');
const { test } = require('node:test');
const { readFileSync } = require('node:fs');
const { resolve } = require('node:path');
const engine = require(process.env.CLASH_WASM || '../server/pkg/server.js');

function fixture() {
  const game = JSON.parse(readFileSync(resolve(__dirname,
    '../server/tests/test_games/incidents/barbarians_attack.json')));
  game.incidents_left = [3]; // Famine, including barbarian movement.
  game.players[0].units.forEach(unit => { unit.unit_type = 'Infantry'; });
  game.dice_roll_outcomes = Array(40).fill(10);
  return game;
}

// Each call crosses the actual serialized production WASM API boundary.
function move(game, action, player) {
  return JSON.parse(engine.move(JSON.stringify(game), JSON.stringify(action), player));
}

const hasBattle = unit => (unit.movement_restrictions || []).includes('Battle');
const infantryMove = { Movement: { Move: { units: [7], destination: 'B1', payment: {} } } };
const active = game => engine.currentPlayer(JSON.stringify(game));
const pending = game => game.events?.at(-1)?.handler?.request;

// The public incident fixture is already suspended at a status-phase choice.
// Famine moves the mixed Barbarian army from B2 into the Roman city at C2,
// nesting combat inside the incident inside the status phase.
function tacticsIncident(card, die = 10, pirate = false) {
  const game = fixture();
  game.players[0].units = [
    { id: 4, position: 'C2', unit_type: 'Infantry' },
    { id: 5, position: 'C2', unit_type: 'Cavalry' },
    { id: 6, position: 'C2', unit_type: 'Infantry' },
  ];
  game.players[0].action_cards = [card];
  game.players[2].units = [
    { id: 1, position: 'B2', unit_type: 'Elephant' },
    { id: 3, position: 'B2', unit_type: 'Infantry' },
    { id: 4, position: 'B2', unit_type: pirate ? 'Cavalry' : 'Infantry', ...(pirate ? { pirate: true } : {}) },
  ];
  if (pirate) {
    // Pirate casualties require a Pirates seat to return the piece to its supply.
    const pirates = JSON.parse(readFileSync(resolve(__dirname,
      '../server/tests/test_games/tactics_cards/martyr.json'))).players[2];
    pirates.id = 3;
    game.players.push(pirates);
  }
  game.dice_roll_outcomes = Array(40).fill(die);
  return game;
}

function playIncidentTactics(game, card) {
  game = move(game, { Response: { SelectAdvance: 'Storage' } }, 0);
  assert.equal(game.events.length, 3, 'combat is nested inside incident and status phase');
  assert.equal(game.events[0].event_type.StatusPhase, 'FreeAdvance');
  assert.ok(game.events[1].event_type.Incident);
  assert.ok(pending(game).SelectHandCards);
  return move(game, { Response: { SelectHandCards: [{ ActionCard: card }] } }, 0);
}

function completeStatus(game) {
  game = move(game, { Response: { SelectAdvance: 'Storage' } }, 1);
  for (const player of [0, 1]) {
    assert.equal(active(game), player);
    game = move(game, { Response: { SelectPositions: [] } }, player);
  }
  assert.equal(active(game), 0);
  assert.ok(pending(game).SelectPlayer);
  return move(game, { Response: { SelectPlayer: 0 } }, 0);
}

test('status-phase Famine defense allows movement next age', () => {
  let game = move(fixture(), { Response: { SelectAdvance: 'Storage' } }, 0);
  assert.equal(game.players[0].units.length, 1);
  assert.equal(hasBattle(game.players[0].units[0]), false);
  game = move(game, { Response: { SelectAdvance: 'Storage' } }, 1);
  game = move(game, { Response: { SelectPositions: [] } }, 0);
  game = move(game, { Response: { SelectPositions: [] } }, 1);
  game = move(game, { Response: { SelectPlayer: 0 } }, 0);
  assert.equal(game.age, 2);
  game = move(game, infantryMove, 0);
  assert.equal(game.players[0].units[0].position, 'B1');
});

test('nested Famine Archers hit auto-selects the Barbarian casualty and reload resumes human status', () => {
  let game = playIncidentTactics(tacticsIncident(26), 26);
  assert.equal(active(game), 0, 'NPC must not own an unanswerable SelectUnits');
  assert.equal(game.events.length, 3, 'combat remains nested while the human removes a casualty');
  assert.equal(pending(game).SelectUnits.player, 0);
  assert.deepEqual(pending(game).SelectUnits.choices, [4, 5, 6]);
  const archers = game.log.at(-1).rounds.at(-1).turns.at(-1).actions.at(-1);
  assert.ok(archers.items.some(item => item.Text?.includes('sacrifices an elephant for Archers')),
    'the first fighter in stable order is sacrificed');
  game = JSON.parse(JSON.stringify(game)); // reload during nested combat, before human choice
  assert.equal(active(game), 0);
  game = move(game, { Response: { SelectUnits: [6] } }, 0);
  assert.equal(game.players[0].units.some(unit => unit.id === 6), false);
  assert.equal(active(game), 1);
  assert.ok(pending(game).SelectAdvance);
  game = completeStatus(game);
  assert.equal(game.age, 2);
  assert.equal(active(game), 0);
});

test('nested Famine Archers hit prefers a pirate casualty before earlier fighters', () => {
  const game = playIncidentTactics(tacticsIncident(26, 10, true), 26);
  assert.equal(active(game), 0);
  assert.equal(pending(game).SelectUnits.player, 0);
  const archers = game.log.at(-1).rounds.at(-1).turns.at(-1).actions.at(-1);
  assert.ok(archers.items.some(item => item.Text?.includes('sacrifices a cavalry for Archers')),
    'pirate Cavalry takes the automatic hit ahead of the earlier Elephant and Infantry');
});

test('nested Famine Archers miss does not request an NPC casualty', () => {
  let game = playIncidentTactics(tacticsIncident(26, 1), 26);
  assert.equal(active(game), 1);
  assert.ok(pending(game).SelectAdvance);
  assert.equal(game.events.length, 1);
  const archers = game.log.at(-1).rounds.at(-1).turns.at(-1).actions.at(-1);
  assert.ok(archers.items.some(item => item.Text?.includes('did not score a hit')));
  game = completeStatus(JSON.parse(JSON.stringify(game)));
  assert.equal(game.age, 2);
  assert.equal(active(game), 0);
});

test('nested Famine Martyr auto-selects NPC sacrifice but leaves human sacrifice open after reload', () => {
  let game = playIncidentTactics(tacticsIncident(24), 24);
  assert.equal(active(game), 0);
  assert.equal(game.events.length, 3);
  assert.deepEqual(pending(game).SelectUnits.choices, [4, 5, 6]);
  assert.equal(pending(game).SelectUnits.player, 0);
  game = JSON.parse(JSON.stringify(game));
  game = move(game, { Response: { SelectUnits: [5] } }, 0);
  assert.equal(game.players[0].units.some(unit => unit.id === 5), false,
    'the human may choose the Cavalry instead of the first Infantry');
  assert.equal(active(game), 1);
  assert.ok(pending(game).SelectAdvance);
});

test('Loyalty-controlled Barbarian Archers casualty remains a human choice', () => {
  const game = tacticsIncident(26);
  // Viriatus is within two spaces of the battle. The Celts' real Loyalty
  // choice plays a card for the Barbarians before Rome reveals Archers.
  game.players[1].civilization = 'Celts';
  game.players[1].units.push({ id: 2, position: 'C1', unit_type: { Leader: 'Viriatus' } });
  game.players[1].next_unit_id = 3;
  game.players[1].action_cards = [4];
  let controlled = move(game, { Response: { SelectAdvance: 'Storage' } }, 0);
  assert.equal(active(controlled), 1);
  assert.ok(pending(controlled).SelectHandCards);
  controlled = move(controlled, { Response: { SelectHandCards: [{ ActionCard: 4 }] } }, 1);
  assert.deepEqual(controlled.players[2].custom_data['Loyalty controller'], { Number: 1 });
  assert.equal(active(controlled), 0);
  controlled = move(controlled, { Response: { SelectHandCards: [{ ActionCard: 26 }] } }, 0);
  assert.equal(active(controlled), 1, 'controller, not the NPC fighter, answers');
  assert.equal(controlled.events.at(-1).player, 2, 'casualty still belongs to the Barbarians');
  assert.equal(pending(controlled).SelectUnits.player, 2);
  assert.deepEqual(pending(controlled).SelectUnits.choices, [1, 3, 4]);
  controlled = JSON.parse(JSON.stringify(controlled));
  controlled = move(controlled, { Response: { SelectUnits: [3] } }, 1);
  const choice = controlled.log.at(-1).rounds.at(-1).turns.at(-1).actions.at(-1);
  assert.ok(choice.items.some(item => item.Text?.includes('sacrifices an infantry for Archers')),
    'controller can choose infantry rather than the first fighter (elephant)');
  assert.notEqual(active(controlled), 2);
});

test('human Archers defender retains the full SelectUnits choice across serialization', () => {
  let game = JSON.parse(readFileSync(resolve(__dirname,
    '../server/tests/test_games/tactics_cards/archers.json')));
  game.dice_roll_outcomes = Array(40).fill(10);
  game = move(game, { Movement: { Move: { units: [0, 1, 2, 3], destination: 'C1', payment: {} } } }, 0);
  assert.ok(pending(game).SelectHandCards);
  game = move(game, { Response: { SelectHandCards: [{ ActionCard: 26 }] } }, 0);
  assert.equal(active(game), 1);
  assert.deepEqual(pending(game).SelectUnits.choices, [0, 1]);
  game = JSON.parse(JSON.stringify(game));
  game = move(game, { Response: { SelectUnits: [1] } }, 1);
  assert.deepEqual(game.players[1].units.map(unit => unit.id), [0],
    'the human can sacrifice the second unit instead of the first');
  assert.notEqual(active(game), 2);
});

test('paid-advance Famine defense still stops the fighters for this turn', () => {
  let game = fixture();
  game.events = [];
  game = move(game, { Playing: { Advance: { advance: 'Storage', payment: { ideas: 2 } } } }, 0);
  assert.equal(hasBattle(game.players[0].units[0]), true);
  assert.throws(
    () => engine.tryMove(JSON.stringify(game), JSON.stringify(infantryMove), 0),
    error => /battle movement restriction/.test(String(error)),
  );
});
