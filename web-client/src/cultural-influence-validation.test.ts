import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { readFileSync } from 'node:fs';

const engine = createRequire(import.meta.url)(process.env.CLASH_TEST_ENGINE ?? '../.engine/server.js');
const move = (game: any, action: unknown) =>
  JSON.parse(engine.tryMove(JSON.stringify(game), JSON.stringify(action), 0));
const view = (game: any) => JSON.parse(engine.webView(JSON.stringify(game), 0));
const influence = (structure: unknown, position = 'C2') => ({
  Playing: {
    InfluenceCultureAttempt: {
      selected_structure: { position, structure },
      action_type: 'InfluenceCultureAttempt',
    },
  },
});
const market = { Building: 'Market' };

function fixture(celts = false, centers = 1, markets = 0, targetBuilding = true) {
  const game = JSON.parse(readFileSync(new URL('../../server/tests/test_games/base/recruit.json', import.meta.url), 'utf8'));
  const p = game.players[0];
  p.civilization = celts ? 'Celts' : 'Rome';
  p.advances = ['Farming', 'Mining', 'Myths', 'Priesthood', 'Bartering'];
  p.cities = [{ position: 'C3', mood_state: 'Happy', city_pieces: { academy: 0 } }];
  for (let i = 1; i < centers; i++) p.cities.push({ position: `A${i}`, mood_state: 'Happy' });
  p.action_cards = [15];
  p.resources = { food: 7, wood: 7, ore: 7, ideas: 7, gold: 7, culture_tokens: 7, mood_tokens: 7 };
  p.resource_limit = { ...p.resources };
  game.players[1].cities = [];
  game.players.push(
    { id: 2, civilization: 'Barbarians', next_unit_id: 0, cities: [] },
    { id: 3, civilization: 'Pirates', next_unit_id: 0 },
  );
  const owner = celts ? 2 : 1;
  game.players[owner].cities.push({ position: 'C2', mood_state: 'Happy', city_pieces: targetBuilding ? { market: 1 } : {} });
  for (let i = 0; i < markets; i++) {
    // Our pieces in someone else's cities consume the same physical supply.
    game.players[1].cities.push({ position: `E${i + 1}`, mood_state: 'Happy', city_pieces: { market: 0 } });
  }
  for (const player of game.players) { player.units = []; player.objective_cards = []; }
  const positions = new Set(game.players.flatMap((player: any) => (player.cities ?? []).map((city: any) => city.position)));
  game.map.tiles = [...positions].map((position) => [position, 'Fertile']);
  game.map.unexplored_blocks = [];
  game.current_player_index = 0;
  game.actions_left = 3;
  game.round = 1;
  game.dice_roll_outcomes = [10];
  // Deliberately omit the new boundary: old live saves must be strict as well.
  delete game.cultural_influence_validation_from;
  return game;
}

const offersMarket = (game: any) => view(game).influence.some((offer: any) => offer.position === 'C2' && offer.name === 'Market');

test('WASM: exact-type supply counts influenced buildings; last piece works and exhausted supply is not offered', () => {
  const last = fixture(false, 1, 4);
  assert.ok(offersMarket(last));
  assert.equal(move(last, influence(market)).players[1].cities[0].city_pieces.market, 0);
  const full = fixture(false, 1, 5);
  assert.equal(offersMarket(full), false);
  assert.throws(() => move(full, influence(market)), /Structure is not available/);
});

test('WASM: missing building, nonexistent city, and wonder are rejected at the authoritative boundary', () => {
  const game = fixture(false, 1, 0, false);
  assert.throws(() => move(game, influence(market)), /Target building does not exist/);
  assert.throws(() => move(game, influence(market, 'D6')), /Target city does not exist/);
  assert.throws(() => move(game, influence({ Wonder: 'Colosseum' })), /Wonder can't be influenced/);
});

test('WASM: Druidic Influence does not waive replacement building supply', () => {
  const full = fixture(true, 1, 5);
  assert.equal(offersMarket(full), false);
  assert.throws(() => move(full, influence(market)), /Structure is not available/);
  const spare = fixture(true, 1, 4);
  assert.equal(move(spare, influence(market)).players[2].cities[0].city_pieces.market, 0);
});

test('WASM: Druidic marker works at the city limit, but Cultural Takeover requires a spare center', () => {
  const full = fixture(true, 7, 0, false);
  assert.throws(() => move(full, { Playing: { ActionCard: 15 } }));
  const marked = move(full, influence('CityCenter'));
  assert.equal(marked.players[0].cities.length, 7);
  assert.equal(marked.players[2].cities[0].influence_marker, 0);
  const pending = move(fixture(true, 6, 0, false), { Playing: { ActionCard: 15 } });
  const captured = move(pending, influence('CityCenter'));
  assert.equal(captured.players[0].cities.length, 7);
  assert.equal(captured.players[2].cities?.length ?? 0, 0);
  assert.equal(captured.players[0].cities.find((city: any) => city.position === 'C2').influence_marker, undefined);
});
