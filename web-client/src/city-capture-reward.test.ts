import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { readFileSync } from 'node:fs';
import { cityCaptureReward } from './map-actions.ts';
import type { Game, View } from './types.ts';

const engine = createRequire(import.meta.url)('../.engine/server.js');
const destination = { position: 'C1', attack: true };
const action = { Movement: { Move: { units: [0, 1, 2, 3], destination: 'C1', payment: {} } } };
function fixture(mood: string, barbarian = false, raze = false) {
  const game = JSON.parse(
    readFileSync(
      new URL('../../server/tests/test_games/combat/direct_capture_city_metallurgy.json', import.meta.url),
      'utf8',
    ),
  );
  game.players[0].resources.gold = 0;
  game.players[0].resource_limit.gold = 99;
  game.players[0].advances = ['Farming', 'Mining', 'Tactics'];
  // Use destroyed centers rather than fake off-map cities to exhaust the supply.
  if (raze) game.players[0].destroyed_structures = { cities: 5 };
  game.players[1].units = [];
  game.players[1].cities = [
    { position: 'C1', mood_state: mood, city_pieces: { academy: 1, temple: 1 } },
    { position: 'B1', mood_state: 'Happy' },
  ];
  if (barbarian) {
    // The viewer's map setup requires at least two human seats.
    game.players.push({ ...structuredClone(game.players[1]), id: 2, civilization: 'Barbarians' });
    game.players[1].cities = [{ position: 'A2', mood_state: 'Happy' }];
    game.players[2].cities[0].city_pieces = { academy: 2, temple: 2 };
  }
  return game;
}
function preview(game: Game) {
  const publicState = engine.stripSecret(JSON.stringify(game), 0);
  const view: View = JSON.parse(engine.webView(publicState, 0));
  return cityCaptureReward(JSON.parse(publicState), view, 0, destination)!;
}
function capture(game: Game) {
  return JSON.parse(engine.tryMove(JSON.stringify(game), JSON.stringify(action), 0));
}

for (const barbarian of [false, true])
  for (const mood of ['Happy', 'Neutral', 'Angry'])
    for (const raze of [false, true])
      test(`capture preview matches actual ${barbarian ? 'barbarian' : 'human'} ${mood} capture; raze=${raze}`, () => {
        const game = fixture(mood, barbarian, raze);
        const reward = preview(game);
        assert.equal(reward.captureGold, barbarian ? 1 : mood === 'Happy' ? 4 : mood === 'Neutral' ? 3 : 1);
        assert.equal(reward.razeGold, raze ? 3 : 0);
        assert.equal(reward.barbarianUnitGold, false);
        const after = capture(game);
        assert.equal(after.players[0].resources.gold, reward.totalGold);
        assert.equal(
          after.players[0].cities.some((c: { position: string }) => c.position === 'C1'),
          !raze,
        );
      });

for (const modifier of ['ForcedLabor', 'Enforcer'])
  test(`public engine capacity preserves ${modifier} when previewing capture`, () => {
    const game = fixture('Angry');
    if (modifier === 'ForcedLabor') {
      game.players[1].advances.push('ForcedLabor');
      game.players[1].played_once_per_turn_actions = [{ Custom: 'ForcedLabor' }];
    } else {
      game.players[1].cities[0].enforcer = true;
    }
    const reward = preview(game);
    assert.equal(reward.captureGold, modifier === 'ForcedLabor' ? 3 : 4);
    assert.equal(capture(game).players[0].resources.gold, reward.totalGold);
  });

test('capturing an occupied barbarian city includes the unit bounty in one total, including when razed', () => {
  for (const raze of [false, true])
  for (const unit_type of ['Settler', 'Infantry']) {
    const game = fixture('Neutral', true, raze);
    game.players[2].units = [{ id: 0, position: 'C1', unit_type }];
    game.dice_roll_outcomes = Array(100).fill(11);
    const reward = preview(game);
    assert.equal(reward.totalGold, raze ? 5 : 2);
    assert.equal(reward.barbarianUnitGold, true);
    let after = capture(game);
    if (unit_type === 'Infantry') {
      after = JSON.parse(
        engine.tryMove(JSON.stringify(after), JSON.stringify({ Response: { SelectUnits: [0] } }), 0),
      );
    }
    assert.equal(after.players[0].resources.gold, reward.totalGold);
  }
});

test('no reward card for non-city moves, own cities, missing public view or spectators', () => {
  const game = fixture('Happy');
  const view: View = JSON.parse(engine.webView(engine.stripSecret(JSON.stringify(game), 0), 0));
  for (const target of [
    { position: 'B2', attack: true },
    { position: 'C1', attack: false },
    { position: 'A1', attack: true },
  ])
    assert.equal(cityCaptureReward(game, view, 0, target), null);
  assert.equal(cityCaptureReward(game, view, undefined, destination), null);
  assert.equal(cityCaptureReward(game, null, 0, destination), null);
  assert.equal(cityCaptureReward(game, view, 99, destination), null);
  assert.equal(cityCaptureReward(null, view, 0, destination), null);
});

test('preview is read-only and ignores private hands and objective eligibility', () => {
  const game = fixture('Happy');
  const before = JSON.stringify(game);
  const expected = preview(game);
  assert.equal(JSON.stringify(game), before);
  game.players[0].action_cards = [1, 2, 3];
  game.players[0].objective_cards = [1, 2];
  game.players[1].action_cards = [4, 5];
  assert.deepEqual(preview(game), expected);
});

test('Attila must be lost before capture, so his collecting capacity bonus is excluded', () => {
  const game = fixture('Happy');
  game.players[1].civilization = 'Huns';
  game.players[1].cities[0].city_pieces = {};
  game.players[1].units = [{ id: 0, position: 'C1', unit_type: { Leader: 'Attila' } }];
  game.dice_roll_outcomes = Array(100).fill(11);
  const reward = preview(game);
  assert.equal(reward.captureGold, 2);
  let after = capture(game);
  if (after.events?.at(-1)?.handler?.request?.SelectUnits)
    after = JSON.parse(
      engine.tryMove(JSON.stringify(after), JSON.stringify({ Response: { SelectUnits: [0] } }), 0),
    );
  assert.equal(after.players[0].resources.gold, reward.totalGold);
});

test('base reward deliberately excludes surviving-leader bonuses and resource caps', () => {
  const game = fixture('Happy');
  game.players[0].civilization = 'Vikings';
  game.players[0].units[0].unit_type = { Leader: 'Ragnar' };
  const reward = preview(game);
  assert.equal(reward.captureGold, 4);
  assert.equal(
    capture(game).players[0].resources.gold,
    reward.totalGold + 2,
    'Prey adds a separate combat-end reward',
  );
  game.players[0].resource_limit.gold = 2;
  assert.deepEqual(preview(game), reward, 'the UI explicitly labels this as before resource limits');
  assert.equal(capture(game).players[0].resources.gold, 2);
});
