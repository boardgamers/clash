import assert from 'node:assert/strict';
import { test } from 'node:test';
import { headerResources } from './header-resources.ts';
import type { BoardFrame, Game, Player, Session, View } from './types.ts';

const player = (id: number, food: number): Player => ({
  id,
  civilization: id ? 'Babylonia' : 'Rome',
  resources: { food, ideas: 5, gold: 3 },
  resource_limit: { food: 7, wood: 7, ore: 7, ideas: 7, gold: 7 },
  action_cards: [123],
  objective_cards: [24],
  wonder_cards: ['Pyramids'],
});
function fixture() {
  const game: Game = {
    state: 'Playing',
    players: [player(0, 7), player(1, 5)],
    map: { tiles: [] },
    current_player_index: 1,
    actions_left: 3,
    age: 6,
    round: 3,
    log_index: 0,
  };
  const frame: BoardFrame = {
    cursor: 0,
    actor: 0,
    ended_turn: false,
    title: 'Collect',
    age: 6,
    round: 2,
    tiles: [],
    players: [player(0, 2), player(1, 1)],
  };
  const view = { players: [{ index: 0 }, { index: 1 }], activePlayer: 1 } as View;
  const playback: NonNullable<Session['playback']> = {
    frame,
    index: 0,
    start: 0,
    end: 1,
    total: 2,
    range: 'last-turn',
    playing: false,
    animate: false,
    automatic: false,
  };
  return { game, view, frame, playback };
}

test('live own, nonacting and public inspection resources use the displayed subject without hands', () => {
  const { game, view } = fixture();
  for (const seat of [0, 1]) {
    const shown = headerResources({ game, view, seat });
    assert.deepEqual(shown, {
      id: seat,
      civilization: game.players[seat].civilization,
      resources: game.players[seat].resources,
      resource_limit: game.players[seat].resource_limit,
    });
    assert.equal('action_cards' in shown!, false);
  }
  assert.equal(
    headerResources({ game, view, seat: 0, inspection: { subject: 1, section: 'collect' } })?.id,
    1,
  );
  assert.equal(headerResources({ game, view, seat: undefined })?.id, 1);
  assert.equal(
    headerResources({ game, view: { ...view, civilizationDraft: {} } as View, seat: undefined }),
    undefined,
  );
});

test('omitted empty live piles show zero for seated players, inspection and spectators', () => {
  const { game, view } = fixture();
  for (const player of game.players) delete player.resources;
  const before = JSON.stringify(game);
  for (const context of [
    { seat: 0 },
    { seat: 1 },
    { seat: 0, inspection: { subject: 1, section: 'cities' as const } },
    { seat: undefined },
  ]) {
    const shown = headerResources({ game, view, ...context })!;
    assert.deepEqual(shown.resources, {});
    assert.deepEqual(shown.resource_limit, game.players[shown.id].resource_limit);
  }
  assert.equal(JSON.stringify(game), before, 'display normalization does not mutate live state');
});

test('seated replay reads exact historical piles and caps, not live values or the acting opponent', () => {
  const { game, view, playback, frame } = fixture();
  frame.actor = 1;
  frame.players[0].resource_limit = { food: 2, ideas: 2 };
  const shown = headerResources({ game, view, seat: 0, playback })!;
  assert.equal(shown.id, 0);
  assert.deepEqual(shown.resources, frame.players[0].resources);
  assert.deepEqual(shown.resource_limit, { food: 2, ideas: 2 });
  assert.notDeepEqual(shown.resources, game.players[0].resources);
  assert.equal('action_cards' in shown, false);
  frame.players[0].resources = {};
  assert.deepEqual(
    headerResources({ game, view, seat: 0, playback })?.resources,
    {},
    'known empty snapshot is different from unavailable',
  );
});

test('seatless BGS replay follows the frame actor, with a stable human fallback for setup/NPC frames', () => {
  const { game, view, frame, playback } = fixture();
  assert.equal(view.activePlayer, 1);
  assert.equal(headerResources({ game, view, seat: undefined, playback })?.id, 0);
  assert.equal(headerResources({ game, view, seat: undefined, playback })?.resources?.food, 2);
  frame.actor = 1;
  assert.equal(headerResources({ game, view, seat: undefined, playback })?.resources?.food, 1);
  frame.players.unshift({ id: 2, civilization: 'Barbarians', resources: { food: 99 } });
  for (const actor of [null, 2]) {
    frame.actor = actor;
    assert.equal(headerResources({ game, view, seat: undefined, playback })?.id, 0);
  }
});

test('incoming live updates and public inspection never overwrite historical resources', () => {
  const { game, view, frame, playback } = fixture();
  const before = JSON.stringify(frame);
  game.players[0].resources = { food: 6, captives: 2 };
  game.players[0].resource_limit = { food: 7, ideas: 7 };
  view.activePlayer = 0;
  const shown = headerResources({
    game,
    view,
    seat: 0,
    playback,
    inspection: { subject: 1, section: 'cities' },
  });
  assert.equal(shown?.resources?.food, 2);
  assert.equal(JSON.stringify(frame), before);
});

test('legacy frames remain explicitly unavailable even with a public ledger or the latest cursor', () => {
  const { game, view, frame, playback } = fixture();
  frame.players = frame.players.map(({ id, civilization }) => ({ id, civilization }));
  game.log_index = 1;
  game.log = [
    {
      age: 6,
      rounds: [
        {
          round: 3,
          turns: [
            {
              turn_type: 'Normal',
              actions: [
                {
                  items: [{ player: 0, Resources: { balance: 'Gain', resources: { ideas: 1 } } }],
                },
              ],
            },
          ],
        },
      ],
    },
  ];
  for (const cursor of [0, 1]) {
    frame.cursor = cursor;
    const shown = headerResources({ game, view, seat: 0, playback })!;
    assert.equal(shown.resources, undefined, 'overflow cannot be reconstructed from full public gains');
    assert.equal(shown.resource_limit, undefined, 'do not guess historical caps from advances');
  }
});

test('no historical frame or public human context never borrows a live budget', () => {
  const { game, view, frame, playback } = fixture();
  assert.equal(headerResources({ game, view, seat: 0, playback: { ...playback, frame: null } }), undefined);
  frame.players = [{ id: 2, civilization: 'Barbarians' }];
  assert.equal(headerResources({ game, view, seat: undefined, playback }), undefined);
});
