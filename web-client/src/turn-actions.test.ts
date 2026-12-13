import assert from 'node:assert/strict';
import { test } from 'node:test';
import { turnActions } from './turn-actions.ts';
import type { Game, View } from './types.ts';

const game = (overrides: Partial<Game> = {}) => ({
  state: 'Playing', round: 1, current_player_index: 0, actions_left: 3, ...overrides,
}) as Game;
const view = (overrides: Partial<View> = {}) => ({
  activePlayer: 0,
  players: [{ index: 0, civilization: 'Greece' }, { index: 1, civilization: 'Japan' }],
  ...overrides,
}) as View;

test('mobile budget follows the turn owner through opponent reactions, including zero and extra actions', () => {
  for (const remaining of [0, 1, 2, 3, 4, 7]) {
    for (const activePlayer of [0, 1]) {
      for (const state of ['Playing', { Movement: { movement_actions_left: 2 } }]) {
        assert.deepEqual(turnActions(game({ state, actions_left: remaining }), view({ activePlayer }), false),
          { civilization: 'Greece', remaining });
        assert.deepEqual(turnActions(game({ state, actions_left: remaining, events: [{ event_type: 'PlayActionCard' }] }),
          view({ activePlayer, decision: {} as View['decision'] }), false),
          { civilization: 'Greece', remaining });
      }
    }
  }
  assert.deepEqual(turnActions(game({ current_player_index: 1 }), view(), false),
    { civilization: 'Japan', remaining: 3 });
});

test('round three still exposes the current owner’s budget, including an exhausted final turn', () => {
  for (const remaining of [0, 3, 4]) {
    assert.deepEqual(
      turnActions(game({ round: 3, actions_left: remaining }), view({ activePlayer: 1 }), false),
      { civilization: 'Greece', remaining },
    );
  }
});

test('mobile budget never presents live actions as replay, setup, status phase or finished actions', () => {
  assert.equal(turnActions(null, view(), false), null);
  assert.equal(turnActions(game(), null, false), null);
  assert.equal(turnActions(game(), view(), true), null);
  assert.equal(turnActions(game(), view({ civilizationDraft: {} as View['civilizationDraft'] }), false), null);
  assert.equal(turnActions(game({ current_player_index: 9 }), view(), false), null);
  for (const state of ['Finished', 'ChooseCivilization', { StatusPhase: {} }])
    assert.equal(turnActions(game({ state }), view(), false), null);
  for (const round of [0, 4]) assert.equal(turnActions(game({ round }), view(), false), null);
});
