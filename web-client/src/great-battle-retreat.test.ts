import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';

const engine = createRequire(import.meta.url)('../.engine/server.js');
const move = (game: string, action: unknown, player = engine.currentPlayer(game)) =>
  engine.tryMove(game, JSON.stringify(action), player);

async function battle(card: number) {
  const game = JSON.parse(await engine.init(2, [], {}, 'great-battle-retreat-replay-1', {}));
  assert.equal(game.starting_player_index, 0, 'fixture seed must start with seat 0');
  game.map = { tiles: [['C2', 'Fertile'], ['C1', 'Fertile']], unexplored_blocks: [] };
  for (const [index, player] of game.players.entries()) {
    player.cities = index === 1 ? [{ position: 'C1', mood_state: 'Neutral' }] : [];
    player.units = Array.from({ length: 3 }, (_, id) => ({
      id,
      position: index === 0 ? 'C2' : 'C1',
      unit_type: 'Infantry',
    }));
    player.next_unit_id = 3;
    player.objective_cards = [card];
    player.action_cards = [];
    player.advances = ['Farming', 'Mining', 'Tactics'];
  }
  game.dice_roll_outcomes = Array(6).fill(6);
  return move(JSON.stringify(game), {
    Movement: { Move: { units: [0, 1, 2], destination: 'C1', payment: {} } },
  });
}

const objective = (game: string, player: number) =>
  JSON.parse(game).events?.find(
    (event: any) =>
      event.player === player &&
      event.event_type?.SelectObjectives?.shown_objective === 'Great Battle',
  );

for (const card of [6, 19]) {
  test(`Great Battle card ${card}: saved JSON retreat offer and completion replay`, async () => {
    const pending = await battle(card);
    const pendingState = JSON.parse(pending);
    assert.equal(
      pendingState.events.at(-1).handler.request.BoolRequest,
      'Do you want to retreat?',
    );
    assert.equal(objective(pending, 0), undefined);
    assert.equal(objective(pending, 1), undefined);

    const offered = move(pending, { Response: { Bool: true } }, 0);
    assert.ok(objective(offered, 0), 'retreat must offer Great Battle');
    assert.equal(JSON.parse(offered).players[0].units[0].position, 'C2');
    assert.equal(JSON.parse(offered).players[1].cities[0].position, 'C1');

    const skipped = move(offered, { Response: { SelectHandCards: [] } }, 0);
    assert.ok(objective(skipped, 1), 'skipping must hand the offer to the defender');
    const completed = move(
      skipped,
      { Response: { SelectHandCards: [{ ObjectiveCard: card }] } },
      1,
    );
    const completedState = JSON.parse(completed);
    assert.equal(completedState.events, undefined);
    assert.equal(completedState.players[0].completed_objectives, undefined);
    assert.deepEqual(completedState.players[1].completed_objectives, [
      { card, name: 'Great Battle' },
    ]);
    assert.equal(completedState.players[1].objective_cards, undefined);

    const reloaded = engine.stripSecret(completed, 1);
    assert.deepEqual(
      JSON.parse(reloaded).players[1].completed_objectives,
      completedState.players[1].completed_objectives,
    );
    assert.equal(JSON.parse(reloaded).events, undefined);
  });
}

test('Great Battle retreat boundary is serialized with the save', async () => {
  const offered = move(await battle(6), { Response: { Bool: true } }, 0);
  assert.ok(objective(offered, 0));
  const state = JSON.parse(offered);
  assert.equal(state.great_battle_retreat_from, 0);
  const reloaded = JSON.parse(engine.stripSecret(offered, 0));
  assert.equal(reloaded.great_battle_retreat_from, 0);
  assert.ok(objective(JSON.stringify(reloaded), 0));
});

test('Great Battle and Legend can share a hand without listener collisions', async () => {
  const game = JSON.parse(await engine.init(2, [], {}, 'great-battle-retreat-replay-1', {}));
  game.players[0].objective_cards = [6, 18];
  assert.doesNotThrow(() => engine.stripSecret(JSON.stringify(game), 0));
});
