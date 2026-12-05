import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { readFileSync } from 'node:fs';
const engine = createRequire(import.meta.url)('../.engine/server.js');
const read = (file: string) => JSON.parse(readFileSync(new URL(`../../server/tests/${file}`, import.meta.url), 'utf8'));
const move = (raw: string, action: unknown, player: number) => engine.tryMove(raw, JSON.stringify(action), player) as string;
const attempt = { Playing: { InfluenceCultureAttempt: { selected_structure: { position: 'B3', structure: 'CityCenter' }, action_type: 'InfluenceCultureAttempt' } } };
function fixture(card: number) {
  const game = read('test_games/action_cards/cultural_takeover.json');
  for (const p of game.players) { p.action_cards = []; p.objective_cards = []; }
  game.players[0].action_cards = [card];
  game.players[1].civilization = 'Egypt';
  game.dice_roll_outcomes = [10];
  return JSON.stringify(game);
}
const pending = (raw: string) => JSON.parse(raw).permanent_effects?.find((e: any) => e?.CulturalTakeoverPending)?.CulturalTakeoverPending;

for (const card of [15, 16]) {
  test(`A${card}: owner End Turn forfeits the modifier; Egypt cannot target B3, even after another ended turn`, () => {
    let raw = move(fixture(card), { Playing: { ActionCard: card } }, 0);
    assert.equal(pending(raw)?.player, 0);
    assert.equal(pending(raw)?.card, card);
    raw = move(raw, { Playing: 'EndTurn' }, 0);
    assert.equal(pending(raw), undefined);
    assert.throws(() => move(raw, attempt, 1), /City center can't be influenced/);
    assert.equal(JSON.parse(raw).players[2].cities[0].position, 'B3');
    raw = move(raw, { Playing: 'EndTurn' }, 1);
    assert.throws(() => move(raw, attempt, 0), /City center can't be influenced/);
  });

  test(`A${card}: real owner explicitly selects B3, pays normal range and replaces one unit; card is discarded once`, () => {
    let raw = move(fixture(card), { Playing: { ActionCard: card } }, 0);
    assert.equal(JSON.parse(raw).actions_left, 3);
    raw = move(raw, attempt, 0);
    assert(pending(raw), 'the payment prompt is still the same owned attempt');
    raw = move(raw, { Response: { Payment: [{ culture_tokens: 2 }] } }, 0);
    assert.equal(pending(raw), undefined);
    // All Settlers are on the board; Infantry is the only replacement and
    // resolves automatically. The native synthetic fixture covers the choice.
    const game = JSON.parse(raw);
    assert(game.players[0].cities.some((c: any) => c.position === 'B3'));
    assert.equal(game.players[0].resources.culture_tokens, 5);
    assert.equal(game.actions_left, 2);
    assert.equal(game.action_cards_discarded.filter((id: number) => id === card).length, 1);
    assert.equal(game.players[2].units.filter((u: any) => u.position === 'B3').length, 0);
    assert.equal(game.players[0].units.filter((u: any) => u.position === 'B3').length, 1);
  });
}

test('previous published-engine saves: keep a proven pending A16 but drop the stale A15 passed to Egypt', () => {
  const oldPending = JSON.stringify(read('fixtures/cultural_awe_legacy_pending.json'));
  // Public save normalization uses the same loader as actual play.
  const normalized = engine.stripSecret(oldPending, 0);
  assert.equal(pending(normalized)?.player, 0);
  assert.equal(pending(normalized)?.card, 16);
  assert.equal(JSON.parse(engine.webView(normalized, 0)).activeEffects[0].source.id, 16);
  const oldStale = JSON.stringify(read('fixtures/cultural_awe_legacy_stale.json'));
  const stale = engine.stripSecret(oldStale, 1);
  assert.equal(pending(stale), undefined);
  assert.equal(JSON.parse(stale).permanent_effects?.length ?? 0, 0);
  assert.throws(() => move(oldStale, attempt, 1), /City center can't be influenced/);
});
