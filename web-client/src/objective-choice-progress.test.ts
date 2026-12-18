import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import type { View } from './types.ts';

const engine = createRequire(import.meta.url)('../.engine/server.js');
const view = (state: string, seat?: number): View =>
  JSON.parse(engine.webView(engine.stripSecret(state, seat), seat));

async function offered(cards: number[]) {
  const game = JSON.parse(await engine.init(2, [], {}, 'choice-progress', {}));
  game.current_player_index = 0;
  game.players[0].action_cards = [31];
  game.players[0].objective_cards = [1];
  game.players[1].objective_cards = [2];
  game.objective_cards_left = cards;
  Object.assign(game.players[0].resources, { culture_tokens: 5, food: 3, ore: 1, wood: 7 });
  const move = (state: string, action: unknown) => engine.tryMove(state, JSON.stringify(action), 0);
  return move(move(JSON.stringify(game), { Playing: { ActionCard: 31 } }), {
    Response: { Payment: [{ culture_tokens: 1 }] },
  });
}

// Actual meters and responsive layouts are checked in scripts/new-goals-smoke.mjs.
test('new Focused/Daring and Dominion/Military Might choices have the same progress as the hand', async () => {
  const state = await offered([16, 26]);
  const options = view(state, 0).decision!.options.filter((o) => o.exchangeRole === 'keep');
  assert.equal(options.length, 2);
  for (const option of options) {
    assert.ok(option.card?.kind === 'objective');
    assert.equal(option.owner, undefined, 'Offered cards are not owned yet');
    const inHand = JSON.parse(state);
    inHand.players[0].objective_cards = [(option.value as { ObjectiveCard: number }).ObjectiveCard];
    assert.deepEqual(option.card.objectives, view(JSON.stringify(inHand), 0).objectiveCards[0].objectives);
  }
  const focused = options[0].card,
    dominion = options[1].card;
  assert.ok(focused?.kind === 'objective' && dominion?.kind === 'objective');
  assert.equal(focused.objectives[0].name, 'Goal Focused');
  assert.equal(focused.objectives[0].progress?.length, 1);
  assert.deepEqual(
    dominion.objectives.map((o) => [o.name, o.progress?.length]),
    [
      ['Expansionist', 1],
      ['Military Might', 1],
    ],
    'Both end-of-age halves have progress',
  );
  const daring = focused.objectives[1];
  assert.equal(daring.name, 'Bold');
  assert.equal(daring.timing, 'Instant');
  assert.equal(daring.conditionMet, false);
  assert.deepEqual(daring.progress, [], 'An undrawn event objective does not claim a historical battle');
  for (const seat of [1, undefined]) {
    const hidden = engine.stripSecret(state, seat);
    assert.ok(!JSON.parse(engine.webView(state, seat)).decision);
    assert.ok(!JSON.parse(engine.webView(hidden, seat)).decision);
    assert.equal(
      JSON.parse(engine.webView(hidden, 0)).decision?.options.length ?? 0,
      0,
      'Filtered request cannot be recovered',
    );
  }
});

test('offered resources update counters and readiness without completing or gaining the cards', async () => {
  const state = await offered([10, 29]);
  const first = view(state, 0).decision!.options.find((o) => o.exchangeRole === 'keep')!;
  assert.ok(first.card?.kind === 'objective');
  assert.deepEqual(first.card.objectives[0].progress, [
    { label: 'Food', current: 3, target: 3 },
    { label: 'Ore', current: 1, target: 3 },
    { label: 'Wood', current: 7, target: 3 },
  ]);
  assert.equal(first.card.objectives[0].conditionMet, false);
  const game = JSON.parse(state);
  game.players[0].resources.ore = 3;
  const updatedState = JSON.stringify(game);
  const updated = view(updatedState, 0).decision!.options.find(
    (o) => (o.value as { ObjectiveCard: number }).ObjectiveCard === 10,
  )!;
  assert.ok(updated.card?.kind === 'objective');
  assert.equal(updated.card.objectives[0].conditionMet, true);
  assert.equal(updated.card.objectives[0].scoringAge, game.age);
  const terror = view(updatedState, 0).decision!.options.find(
    (o) => (o.value as { ObjectiveCard: number }).ObjectiveCard === 29,
  )!;
  assert.ok(terror.card?.kind === 'objective');
  assert.equal(terror.card.objectives[1].progress?.[0].label, 'Angry cities');
  assert.equal(terror.card.objectives[1].timing, 'Instant');
  assert.equal(terror.card.objectives[1].conditionMet, false);
  const kept = engine.tryMove(updatedState, JSON.stringify({ Response: { SelectHandCards: [] } }), 0);
  assert.deepEqual(JSON.parse(kept).players[0].objective_cards, [1]);
  assert.deepEqual(JSON.parse(kept).players[0].completed_objectives ?? [], []);
});

test('Spies objective choices expose viewer and target progress and allow undoing back to the swap dialog', async () => {
  const game = JSON.parse(await engine.init(2, [], {}, 'spy-progress-wasm', {}));
  game.current_player_index = 0;
  game.players[0].action_cards = [7];
  game.players[0].objective_cards = [10];
  game.players[1].objective_cards = [16, 26];
  Object.assign(game.players[0].resources, { culture_tokens: 5, food: 3, ore: 3, wood: 3 });
  Object.assign(game.players[1].resources, { culture_tokens: 1, food: 1, ore: 0, wood: 1 });
  const move = (state: string, action: unknown) => engine.tryMove(state, JSON.stringify(action), 0);
  const dialog = move(move(JSON.stringify(game), { Playing: { ActionCard: 7 } }), {
    Response: { Payment: [{ culture_tokens: 1 }] },
  });
  const dialogView = view(dialog, 0);
  assert.equal(dialogView.canUndo, false, 'cannot undo seeing opponent cards');
  const options = dialogView.decision!.options;
  const own = options.find((o) => (o.value as { ObjectiveCard?: number }).ObjectiveCard === 10)!;
  assert.ok(own.card?.kind === 'objective');
  const ownStorage = own.card.objectives[0];
  assert.equal(ownStorage.conditionMet, true);
  assert.equal(ownStorage.otherProgress?.civilization, game.players[1].civilization);
  assert.equal(ownStorage.otherProgress?.conditionMet, false);
  assert.deepEqual(ownStorage.otherProgress?.progress, [
    { label: 'Food', current: 1, target: 3 },
    { label: 'Ore', current: 0, target: 3 },
    { label: 'Wood', current: 1, target: 3 },
  ]);
  const opp = options.find((o) => (o.value as { ObjectiveCard?: number }).ObjectiveCard === 26)!;
  assert.ok(opp.card?.kind === 'objective');
  for (const objective of opp.card.objectives) {
    assert.equal(objective.otherProgress?.civilization, game.players[1].civilization);
  }
  const swapped = move(dialog, { Response: { SelectHandCards: [{ ObjectiveCard: 10 }, { ObjectiveCard: 16 }] } });
  assert.equal(view(swapped, 0).canUndo, true, 'card selection in Spies can be undone');
  const undone = move(swapped, 'Undo');
  assert.equal(view(undone, 0).canUndo, false, 'undo stops at the Spies swap dialog');
  assert.equal(view(undone, 0).decision?.name, 'Spy');
});
