import assert from 'node:assert/strict';
import { test } from 'node:test';
import { showActionMarkers } from './action-markers.ts';
import type { Game, View } from './types.ts';

const game = (overrides: Partial<Game> = {}) =>
  ({
    state: 'Playing',
    round: 1,
    current_player_index: 0,
    actions_left: 2,
    events: [],
    ...overrides,
  }) as Game;
const view = (overrides: Partial<View> = {}) => ({ activePlayer: 0, ...overrides }) as View;

test('main action markers remain visible for active, waiting and spectator movement views', () => {
  for (const actions_left of [0, 1, 2, 3, 4]) {
    for (const movement_actions_left of [0, 1, 2, 3]) {
      const moving = game({ actions_left, state: { Movement: { movement_actions_left } } });
      for (const stopMovement of [null, { Movement: 'Stop' }]) {
        assert.equal(
          showActionMarkers(
            moving,
            view({
              stopMovement,
              waitingFor: { player: 0, action: 'Finish moving', source: null },
            }),
            false,
          ),
          true,
        );
      }
    }
  }
  assert.equal(showActionMarkers(game(), view(), false), true);
  assert.equal(
    showActionMarkers(
      game({ actions_left: 0 }),
      view({
        waitingFor: { player: 0, action: 'End their turn', source: null },
      }),
      false,
    ),
    true,
  );
});

test('non-turn phases, replay and private responses never display main-turn actions', () => {
  for (const state of ['Finished', 'ChooseCivilization', { StatusPhase: {} }])
    assert.equal(showActionMarkers(game({ state }), view(), false), false);
  assert.equal(showActionMarkers(game({ round: 4 }), view(), false), false);
  assert.equal(showActionMarkers(game(), view(), true), false);
  assert.equal(showActionMarkers(null, view(), false), false);
  assert.equal(showActionMarkers(game(), null, false), false);
  assert.equal(showActionMarkers(game(), view({ activePlayer: 1 }), false), false);
  for (const state of ['Playing', { Movement: { movement_actions_left: 2 } }]) {
    // Public spectator/waiting views omit the private decision but retain the event stack.
    assert.equal(
      showActionMarkers(game({ state, events: [{ event_type: 'SelectObjectives' }] }), view(), false),
      false,
    );
    for (const field of [
      'civilizationDraft',
      'decision',
      'choiceDecision',
      'objectiveDecision',
      'explorationDecision',
    ])
      assert.equal(showActionMarkers(game({ state }), view({ [field]: {} }), false), false, field);
  }
});
