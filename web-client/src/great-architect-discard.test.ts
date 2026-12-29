import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { readFileSync } from 'node:fs';
import { discardedCards } from './discard-piles.ts';
import type { Game, View } from './types.ts';

// Run against the rebuilt bridge: the pending card must not enter any discard
// pile until construction completes, including when that construction changes
// the player's discard rule.
const engine = createRequire(import.meta.url)('../.engine/server.js');
const npcs = JSON.parse(await engine.init(2, [], {}, 'architect-discard-tests', {})).players.slice(2);
const move = (game: any, action: unknown) =>
  JSON.parse(engine.tryMove(JSON.stringify(game), JSON.stringify(action), 0));
function fixture() {
  const game = JSON.parse(readFileSync(new URL(
    '../../server/tests/test_games/incidents/great_persons/great_architect.json', import.meta.url,
  ), 'utf8'));
  if (game.players.length === 2) game.players.push(...structuredClone(npcs));
  game.players[0].action_cards = [155];
  game.players[0].wonder_cards = ['GreatMausoleum', 'Pyramids'];
  const resources = { food: 7, wood: 7, ore: 7, ideas: 7, gold: 7, mood_tokens: 7, culture_tokens: 7 };
  game.players[0].resources = { ...resources };
  game.players[0].resource_limit = { ...resources };
  game.actions_left = 3;
  game.incidents_left = game.incidents_left.filter((id: number) => ![1, 2, 55].includes(id));
  game.incidents_discarded = [1, 2];
  return game;
}
function assertPiles(game: any, eventsTopFirst: number[]) {
  for (const seat of [0, 1, undefined]) {
    const raw = engine.stripSecret(JSON.stringify(game), seat);
    const visible: Game = JSON.parse(raw);
    const view: View = JSON.parse(engine.webView(raw, seat));
    const piles = discardedCards(visible, view);
    assert.deepEqual(piles.events.map(card => card.id), eventsTopFirst);
    assert.ok(!piles.actions.some(card => card.id === 155));
    if (eventsTopFirst.includes(55)) {
      const architect = piles.events.find(card => card.id === 55)!;
      assert.equal(architect.name, 'Great Architect');
      assert.equal(architect.label, 'Event · E55');
    }
  }
}

for (const wonder of ['GreatMausoleum', 'Pyramids']) {
  test(`Architect building ${wonder}: pending reloads and Undo/Redo preserve the public Event discard`, () => {
    let game = fixture();
    const payment = wonder === 'GreatMausoleum'
      ? { food: 4, wood: 4, ore: 4, culture_tokens: 2 }
      : { food: 2, wood: 3, ore: 7, culture_tokens: 2 };
    for (const action of [
      { Playing: { ActionCard: 155 } },
      { Response: { SelectHandCards: [{ Wonder: wonder }] } },
      { Response: { SelectPositions: ['A1'] } },
    ]) {
      // Each bridge invocation serializes and reloads the full pending save.
      game = move(game, action);
      assert.deepEqual(game.players[0].action_cards, [155]);
      assertPiles(game, [2, 1]);
    }
    const pending = structuredClone(game);
    const response = { Response: { Payment: [payment] } };
    game = move(game, response);
    const expected = wonder === 'GreatMausoleum' ? [2, 1, 55] : [55, 2, 1];
    assertPiles(game, expected);
    assert.deepEqual(game.players[0].action_cards ?? [], []);
    assert.deepEqual(game.players[0].wonders_built, [wonder]);
    assert.equal(game.actions_left, 2);
    assert.equal(game.events?.length ?? 0, 0);
    const undone = move(game, 'Undo');
    assertPiles(undone, [2, 1]);
    assert.deepEqual(undone.players[0].action_cards, [155]);
    assert.deepEqual(undone.events, pending.events);
    for (const completed of [move(undone, 'Redo'), move(undone, response)]) {
      assertPiles(completed, expected);
      assert.deepEqual(completed.players[0], game.players[0]);
      assert.deepEqual(completed.events, game.events);
    }
  });
}
