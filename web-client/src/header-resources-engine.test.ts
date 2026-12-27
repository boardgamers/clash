import assert from 'node:assert/strict';
import { test } from 'node:test';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { hydrateBoardFrames } from './board-history.ts';
import { headerResources } from './header-resources.ts';
import { groupPlaybackFrames, publicActions } from './replay-actions.ts';
import { resources, type Game, type Player, type View } from './types.ts';

const engine = createRequire(import.meta.url)('../.engine/server.js');
const load = (name: string): Game =>
  JSON.parse(readFileSync(new URL(`../../server/tests/test_games/${name}.json`, import.meta.url), 'utf8'));
const normalized = (pile: Player['resources']) =>
  Object.fromEntries(resources.map((resource) => [resource, pile?.[resource] ?? 0]));

/** Compare independently captured engine states, not deltas computed by the HUD.
 * Assertions use spectator-stripped public logs and grouped playback cursors too.
 */
function verify(final: Game, states: Map<number, Game>) {
  const publicGame: Game = JSON.parse(engine.stripSecret(JSON.stringify(final), undefined));
  const serialized = JSON.stringify(publicGame);
  for (const frames of [hydrateBoardFrames(publicGame.board_history), groupPlaybackFrames(publicGame)]) {
    for (const frame of frames) {
      const expected = states.get(frame.cursor);
      if (!expected) continue; // An engine response may contain multiple automatic substeps.
      for (const player of frame.players.filter((p) => p.id < 2)) {
        assert.ok(player.resources, 'new BoardPlayer snapshots contain exact public balances');
        const actual = headerResources({
          game: publicGame,
          view: { players: [{ index: 0 }, { index: 1 }] } as View,
          seat: player.id,
          playback: {
            frame,
            index: 0,
            start: 0,
            end: 1,
            total: 2,
            range: 'all',
            playing: false,
            automatic: false,
            animate: false,
          },
        })!;
        assert.ok(actual.resources, `public snapshot available at cursor ${frame.cursor}`);
        assert.deepEqual(
          Object.keys(player).sort(),
          ['cities', 'civilization', 'id', 'resource_limit', 'resources', 'units'],
          'snapshots never include private hands or legal actions',
        );
        const captured: Player = expected.players.find((p) => p.id === player.id)!;
        assert.deepEqual(
          normalized(actual.resources),
          normalized(captured.resources),
          `${player.civilization} balances at cursor ${frame.cursor}`,
        );
        for (const resource of ['food', 'wood', 'ore', 'ideas', 'gold'] as const)
          assert.equal(
            actual.resource_limit?.[resource],
            captured.resource_limit?.[resource],
            `${resource} cap at cursor ${frame.cursor}`,
          );
        assert.deepEqual(Object.keys(actual).sort(), ['civilization', 'id', 'resource_limit', 'resources']);
      }
    }
  }
  assert.equal(JSON.stringify(publicGame), serialized);
}

for (const name of [
  'base/collect.outcome', // collection includes a capped ore gain and Waste loss
  'base/increase_happiness.outcome',
  'advances/taxes.outcome2', // pay, then resource reward: combined display frame
  'advances/free_education.outcome1', // research payment and optional follow-up payment
  'advances/dogma.outcome3', // idea discard on acquisition, Anarchy removes Dogma later
]) {
  test(`public replay budget matches every captured engine state: ${name}`, () => {
    let game = load(name.replace(/\.outcome\d?$/, ''));
    const states = new Map<number, Game>([[publicActions(game).length, game]]);
    for (const action of publicActions(load(name)).slice(publicActions(game).length)) {
      game = JSON.parse(engine.tryMove(JSON.stringify(game), JSON.stringify(action.action), action.player));
      states.set(publicActions(game).length, game);
    }
    verify(game, states);
    if (name === 'base/collect.outcome')
      assert.ok(
        publicActions(game).some((action) =>
          action.items?.some(
            (item) => item.origin?.Ability === 'Waste' && item.Resources?.balance === 'Loss',
          ),
        ),
      );
    if (name === 'advances/dogma.outcome3') {
      const items = publicActions(game).flatMap((action) => action.items ?? []);
      assert.ok(items.some((item) => item.origin?.Ability === 'Waste' && item.Resources?.resources.ideas));
      assert.ok(items.some((item) => item.Advance?.advance === 'Dogma' && item.Advance.balance === 'Loss'));
    }
  });
}

test('automatic government payment records the same public resource checkpoints as manual responses', () => {
  const initial = load('status_phase/keep_government');
  const states = new Map<number, Game>([[publicActions(initial).length, initial]]);
  let manual: Game = JSON.parse(
    engine.tryMove(JSON.stringify(initial), JSON.stringify({ Response: { SelectPositions: [] } }), 1),
  );
  states.set(publicActions(manual).length, manual);
  manual = JSON.parse(
    engine.tryMove(JSON.stringify(manual), JSON.stringify({ Response: { Payment: [{}] } }), 0),
  );
  states.set(publicActions(manual).length, manual);
  initial.players[0].settings = { keepGovernment: true };
  const automatic: Game = JSON.parse(
    engine.tryMove(JSON.stringify(initial), JSON.stringify({ Response: { SelectPositions: [] } }), 1),
  );
  assert.equal(publicActions(automatic).length, publicActions(manual).length);
  assert.ok(
    publicActions(automatic).some(
      (action) => JSON.stringify(action.action) === JSON.stringify({ Response: { Payment: [{}] } }),
    ),
  );
  verify(automatic, states);
});

test('generated turn transitions, Storage gain and undo/redo retain exact historical balances and caps', async () => {
  let game: Game = JSON.parse(
    await engine.init(2, [], { civilization: 'Random' }, 'header-resource-ledger', {}),
  );
  for (const player of game.players.slice(0, 2))
    player.resources = { food: 2, wood: 7, ore: 7, ideas: 7, gold: 7, mood_tokens: 4, culture_tokens: 4 };
  const states = new Map<number, Game>([[publicActions(game).length, game]]);
  const move = (action: unknown, seat: number) => {
    game = JSON.parse(engine.tryMove(JSON.stringify(game), JSON.stringify(action), seat));
    states.set(publicActions(game).length, game);
    verify(game, states);
  };
  const first: number = engine.currentPlayer(JSON.stringify(game));
  move({ Playing: 'EndTurn' }, first);
  const next: number = engine.currentPlayer(JSON.stringify(game));
  const view = JSON.parse(engine.webView(engine.stripSecret(JSON.stringify(game), next), next));
  move(view.advances.find((advance: { id: string }) => advance.id === 'Storage').action, next);
  move('Undo', next);
  move('Redo', next);
  move({ Playing: 'EndTurn' }, next);
});

test('Writing overflow proves public gains cannot reconstruct historical balances', () => {
  let game = load('objective_cards/instant/draft');
  Object.assign(game, { options: { ...game.options, patch: 'BalancePatch' } });
  game.players[0].advances!.push('Writing');
  game.players[0].resources!.ideas = 7;
  const states = new Map<number, Game>([[publicActions(game).length, game]]);
  for (const action of publicActions(load('objective_cards/instant/draft.outcome2'))) {
    game = JSON.parse(engine.tryMove(JSON.stringify(game), JSON.stringify(action.action), action.player));
    states.set(publicActions(game).length, game);
  }
  const before = states.get(2)!;
  assert.equal(before.players[0].resources!.ideas, 7);
  assert.equal(game.players[0].resources!.ideas, 7);
  const later = publicActions(game)
    .slice(2)
    .flatMap((action) => action.items ?? []);
  const loggedNet = later.reduce(
    (total, item) =>
      total +
      (item.player === 0 && item.Resources
        ? (item.Resources.balance === 'Gain' ? 1 : -1) * (item.Resources.resources.ideas ?? 0)
        : 0),
    0,
  );
  assert.equal(loggedNet, 1, 'full Gain is logged, but after-action overflow has no Loss record');
  assert.equal(
    game.players[0].resources!.ideas! - loggedNet,
    6,
    'ledger reversal would invent the wrong value',
  );
  verify(game, states);
});

test('live engine serialization omits empty piles but the header displays known zero balances', () => {
  const game = load('incidents/pirates_spawn.outcome3');
  game.players[0].resources = {};
  const stripped: Game = JSON.parse(engine.stripSecret(JSON.stringify(game), 0));
  assert.equal(stripped.players[0].resources, undefined, 'PlayerData omits empty resource piles');
  const shown = headerResources({ game: stripped, view: null, seat: 0 })!;
  assert.deepEqual(shown.resources, {});
  assert.deepEqual(shown.resource_limit, stripped.players[0].resource_limit);
});

test('legacy resource-less frames round-trip without converting unavailable resources into zero', () => {
  let game = load('base/collect');
  const action = publicActions(load('base/collect.outcome'))[0];
  game = JSON.parse(engine.tryMove(JSON.stringify(game), JSON.stringify(action.action), action.player));
  for (const delta of game.board_history!.deltas ?? [])
    for (const player of delta.players ?? []) {
      delete player.resources;
      delete player.resource_limit;
    }
  const restored: Game = JSON.parse(engine.stripSecret(JSON.stringify(game), undefined));
  assert.ok((restored.board_history?.deltas?.length ?? 0) > 0);
  for (const delta of restored.board_history!.deltas ?? [])
    for (const player of delta.players ?? []) {
      assert.equal(player.resources, undefined);
      assert.equal(player.resource_limit, undefined);
    }
});
