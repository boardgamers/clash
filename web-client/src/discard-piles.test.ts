import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { readFileSync } from 'node:fs';
import { discardedCards } from './discard-piles.ts';
import { journal } from './journal.ts';
import type { Game, View } from './types.ts';

const engine = createRequire(import.meta.url)('../.engine/server.js');
const npcs = JSON.parse(await engine.init(2, [], {}, 'discard-tests', {})).players.slice(2);
function fixture(name: string) {
  const game = JSON.parse(readFileSync(new URL(`../../server/tests/test_games/${name}.json`, import.meta.url), 'utf8'));
  if (game.players.length === 2) game.players.push(...structuredClone(npcs));
  return game;
}
const move = (g: any, action: unknown) => JSON.parse(engine.tryMove(JSON.stringify(g), JSON.stringify(action), 0));
function projected(g: any, seat?: number): { game: Game; view: View } {
  const raw = engine.stripSecret(JSON.stringify(g), seat);
  return { game: JSON.parse(raw), view: JSON.parse(engine.webView(raw, seat)) };
}
for (const [field, card, pile] of [
  ['action_cards', { ActionCard: 1 }, 'actions'],
  ['objective_cards', { ObjectiveCard: 1 }, 'objectives'],
  ['wonder_cards', { Wonder: 'GreatGardens' }, 'wonders'],
] as const) {
  test(`Bartering ${field}: actor, opponent and spectator see the true discard in journal and pile`, () => {
    let game = fixture('advances/bartering');
    Object.assign(game.players[0], { action_cards: [1], objective_cards: [1], wonder_cards: ['GreatGardens'] });
    const offer = projected(game, 0).view.specialActions!.find(a => a.name === 'Bartering')!;
    game = move(game, offer.action);
    game = move(game, { Response: { SelectHandCards: [card] } });
    for (const seat of [0, 1, undefined]) {
      const p = projected(game, seat);
      const entries = discardedCards(p.game, p.view)[pile];
      assert.equal(entries.length, 1);
      assert.equal(entries[0].id, Object.values(card)[0]);
      assert.ok(entries[0].rules.length);
      const text = JSON.stringify(journal(p.game, p.view));
      assert.ok(text.includes(`Discard ${entries[0].name}`), text);
      if (seat !== 0) {
        assert.ok((p.game.players[0].objective_cards ?? []).every(id => id === 0));
        assert.ok((p.game.players[0].wonder_cards ?? []).every(id => id === 'Hidden'));
      }
    }
    const undone = move(game, 'Undo');
    const u = projected(undone);
    assert.deepEqual(discardedCards(u.game, u.view)[pile], []);
    const redone = move(undone, 'Redo');
    const r = projected(redone);
    assert.equal(discardedCards(r.game, r.view)[pile][0].id, Object.values(card)[0]);
  });
}

test('Great Statue exposes its discarded objective in the public journal and pile', () => {
  let game = fixture('wonders/great_statue');
  game = move(game, { Playing: { WonderCard: 'GreatStatue' } });
  game = move(game, { Response: { Payment: [{ food: 3, wood: 4, ore: 5, culture_tokens: 5 }] } });
  game = move(game, { Playing: { Custom: { action: 'GreatStatue' } } });
  // Single available objective is selected automatically by the engine.
  for (const seat of [0, 1, undefined]) {
    const p = projected(game, seat);
    const entries = discardedCards(p.game, p.view).objectives;
    assert.equal(entries.length, 1);
    assert.ok(JSON.stringify(journal(p.game, p.view)).includes(`Discard ${entries[0].name}`));
  }
});

for (const id of [31, 32]) test(`New Goals A${id} returns and unchosen offers remain private and never join the discard pile`, () => {
  let game = fixture('action_cards/new_plans');
  game.players[0].action_cards = [id];
  game = move(game, { Playing: { ActionCard: id } });
  game = move(game, { Response: { Payment: [{ culture_tokens: 1 }] } });
  game = move(game, { Response: { SelectHandCards: [{ ObjectiveCard: 3 }, { ObjectiveCard: 2 }] } });
  for (const seat of [0, 1, undefined]) {
    const p = projected(game, seat);
    assert.deepEqual(discardedCards(p.game, p.view).objectives, []);
    const text = JSON.stringify(journal(p.game, p.view));
    assert.match(text, /Shuffle 1 objective card back into the draw pile/);
    assert.doesNotMatch(text, /Discard 1 objective card/);
    for (const id of [2, 3, 4]) {
      const name = p.view.objectiveCatalog!.find(c => c.id === id)!.name;
      assert.ok(!text.includes(name), name);
    }
    if (seat !== 0) {
      const actions = p.game.log!.flatMap(a => a.rounds.flatMap(r => r.turns.flatMap(t => t.actions ?? [])));
      for (const action of actions) for (const item of action.items ?? []) {
        const card = item.HandCard?.card;
        if (card && typeof card === 'object' && 'ObjectiveCard' in card) assert.equal(card.ObjectiveCard, 0);
      }
    }
  }
});

test('legacy saves never infer missing piles from logs, hands, or draw decks', () => {
  const game = fixture('wonders/great_statue.outcome2');
  delete game.objective_cards_discarded;
  delete game.wonders_discarded;
  const p = projected(game);
  assert.deepEqual(discardedCards(p.game, p.view).objectives, []);
  assert.deepEqual(discardedCards(p.game, p.view).wonders, []);
  // Existing structured public history remains readable, independent of piles.
  const name = p.view.objectiveCatalog!.find(c => c.id === 1)!.name;
  assert.ok(JSON.stringify(journal(p.game, p.view)).includes(`Discard ${name}`));
});

test('pile view preserves top-first order and never mixes destroyed wonders into discards', () => {
  const p = projected(fixture('advances/bartering'));
  Object.assign(p.game, { objective_cards_discarded: [1, 2], wonders_discarded: ['GreatGardens'], destroyed_wonders: ['GreatWall'] });
  assert.deepEqual(discardedCards(p.game, p.view).objectives.map(c => c.id), [2, 1]);
  assert.deepEqual(discardedCards(p.game, p.view).wonders.map(c => c.id), ['GreatGardens']);
});
