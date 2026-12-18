import test from 'node:test';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { readFileSync } from 'node:fs';
import { researchCardHints } from './research-links.ts';

const engine = createRequire(import.meta.url)(process.env.CLASH_TEST_ENGINE ?? '../.engine/server.js');
const npcs = JSON.parse(await engine.init(2, [], {}, 'synergy-ship-construction', {})).players.slice(2);
function fixture(card: number, resources: Record<string, number>, civilization = 'Vikings') {
  const game = JSON.parse(readFileSync(
    new URL('../../server/tests/test_games/action_cards/synergies.json', import.meta.url), 'utf8'));
  game.players = [...game.players.slice(0, 2), ...structuredClone(npcs)];
  Object.assign(game.players[0], {
    civilization, advances: ['Farming', 'Mining'], action_cards: [card],
    resources, incident_tokens: 3,
  });
  return game;
}
const view = (game: any, player: number | undefined = 0) =>
  JSON.parse(engine.webView(engine.stripSecret(JSON.stringify(game), player), player));
const move = (game: any, action: unknown) =>
  JSON.parse(engine.tryMove(JSON.stringify(game), JSON.stringify(action), 0));

test('Tech Synergy offers Fishing then free Navigation with only the first advance payment', () => {
  for (const id of [33, 34]) {
    for (const payment of [{ food: 2 }, { ideas: 1, gold: 1 }] as Record<string, number>[]) {
      const initial = fixture(id, payment);
      const before = JSON.stringify(initial);
      const projected = view(initial);
      const card = projected.actionCards.find((c: any) => c.id === id);
      assert.ok(card.action, 'Fishing must unlock the Navigation discount within the card');
      assert.deepEqual(card.researchAdvances, ['Fishing']);
      const fishing = projected.advances.find((a: any) => a.id === 'Fishing');
      assert.ok(researchCardHints(projected, fishing).some(c => c.id === id));
      const pending = move(initial, card.action);
      for (let repeat = 0; repeat < 3; repeat++) {
        assert.deepEqual(view(initial), projected);
        assert.deepEqual(move(initial, card.action), pending);
      }
      assert.equal(JSON.stringify(initial), before, 'availability queries must not change the game');
      assert.equal(view(pending).decision.fields[0].name, 'Pay for Fishing');
      const after = move(pending, { Response: { Payment: [payment] } });
      assert.ok(after.players[0].advances.includes('Fishing'));
      assert.ok(after.players[0].advances.includes('Navigation'));
      assert.ok(!after.players[0].advances.includes('WarShips'));
      assert.ok(!after.players[0].advances.includes('Cartography'));
      assert.equal(after.actions_left, initial.actions_left - 1);
      assert.equal(after.players[0].incident_tokens, 3);
      assert.ok(!(after.players[0].action_cards ?? []).includes(id));
      for (const resource of Object.keys(payment)) assert.equal(after.players[0].resources[resource] ?? 0, 0);
      assert.equal(view(after).decision, null, 'the second, free advance must not ask for more resources');
    }
  }
});

test('the newly unlocked discount is specific to Vikings and still requires an affordable first advance', () => {
  for (const id of [33, 34]) {
    for (const [civilization, food] of [['Vikings', 1], ['Rome', 2]] as const) {
      const game = fixture(id, { food }, civilization);
      const card = view(game).actionCards.find((c: any) => c.id === id);
      assert.equal(card.action, null);
      assert.deepEqual(card.researchAdvances, []);
      assert.throws(() => move(game, { Playing: { ActionCard: id } }), /Cannot play action card/);
    }
  }
});

test('a playable branch offers the corrected card before its next action is recorded', () => {
  const game = fixture(33, { food: 2 });
  game.synergy_ship_construction_from = 1;
  const card = view(game).actionCards.find((c: any) => c.id === 33);
  assert.ok(card.action);
  assert.deepEqual(card.researchAdvances, ['Fishing']);
});
