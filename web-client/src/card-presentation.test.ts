import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import test from 'node:test';
import { eventPresentation } from './card-presentation.ts';
import { discardedCards } from './discard-piles.ts';

const engine = createRequire(import.meta.url)(process.env.CLASH_TEST_ENGINE ?? '../.engine/server.js');

test('event icons distinguish each printed base effect and keep unknown effects neutral', () => {
  const kinds = ['BarbariansSpawn', 'BarbariansMove', 'PiratesSpawnAndRaid', 'ExhaustedLand', 'GoldDeposits'];
  assert.equal(new Set(kinds.map(kind => eventPresentation(kind).icon)).size, 5);
  for (const kind of kinds) assert(eventPresentation(kind).label);
  for (const kind of [undefined, null, '', 'FutureEffect']) {
    assert.deepEqual(eventPresentation(kind), { icon: 'event', label: '', tone: 'neutral' });
  }
});

test('static event metadata follows Great People into hands, references and discards', async () => {
  const raw = await engine.init(2, [], {}, 'card-presentation', {});
  const game = JSON.parse(raw);
  game.players[0].action_cards = [155, 123, 1];
  const changed = JSON.stringify(game);
  const view = JSON.parse(engine.webView(engine.stripSecret(changed, 0), 0));
  const architect = view.actionCards.find((card: any) => card.id === 155);
  assert.deepEqual(architect.event, { id: 55, baseEffectKind: 'PiratesSpawnAndRaid' });
  assert.equal(view.actionCards.find((card: any) => card.id === 123).event.baseEffectKind, 'BarbariansMove');
  assert.equal(view.actionCards.find((card: any) => card.id === 1).event, null);
  assert.deepEqual(view.cardCatalog.find((card: any) => card.id === 155).event, architect.event);
  assert.equal(view.eventCatalog.find((event: any) => event.id === 55).baseEffectKind, 'PiratesSpawnAndRaid');
  assert.equal(new Set(view.eventCatalog.map((event: any) => event.baseEffectKind).filter(Boolean)).size, 5);

  const spectator = JSON.parse(engine.webView(engine.stripSecret(changed)));
  assert.deepEqual(spectator.cardCatalog, view.cardCatalog, 'catalog is public, not inferred from a hand');
  assert.deepEqual(spectator.eventCatalog, view.eventCatalog);
  assert.deepEqual(spectator.actionCards, [], 'public metadata does not expose a spectator hand');

  game.incidents_discarded = [55];
  const piles = discardedCards(game, view);
  assert.deepEqual(piles.events[0].event, architect.event);
});
