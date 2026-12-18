import test from 'node:test';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { readFileSync } from 'node:fs';

const engine = createRequire(import.meta.url)(process.env.CLASH_TEST_ENGINE ?? '../.engine/server.js');
const serialize = (game: any) => typeof game === 'string' ? game : JSON.stringify(game);
const view = (game: any, player: number) =>
  JSON.parse(engine.webView(engine.stripSecret(serialize(game), player), player));
const move = (game: any, player: number, action: unknown) =>
  engine.tryMove(serialize(game), JSON.stringify(action), player);
const items = (raw: string) => JSON.parse(raw).log.flatMap((a: any) =>
  a.rounds.flatMap((r: any) => r.turns.flatMap((t: any) =>
    (t.actions ?? []).flatMap((a: any) => a.items ?? []))));

async function fixture(culture: number | undefined, persia: number, legacy = false) {
  const game = JSON.parse(readFileSync(
    new URL('../../server/tests/test_games/civilizations/china/fast_war.json', import.meta.url), 'utf8'));
  const npcs = JSON.parse(await engine.init(2, [], {}, 'immortals-payment', {})).players.slice(2);
  game.players = [...game.players.slice(0, 2), ...npcs];
  for (const [seat, player] of game.players.slice(0, 2).entries()) {
    player.civilization = seat === persia ? 'Persia' : 'Rome';
    player.advances = ['Farming', 'Mining', 'Tactics', ...(seat === persia ? ['Draft'] : [])];
    player.units[0].unit_type = 'Infantry';
    player.action_cards = [];
    player.objective_cards = [];
  }
  game.players[persia].resources.gold = 7;
  if (culture === undefined) delete game.players[persia].resources.culture_tokens;
  else game.players[persia].resources.culture_tokens = culture;
  if (legacy) game.immortals_payment_from = 1_000_000;
  game.dice_roll_outcomes = [10, 10];
  return game;
}
const attack = (game: any) => move(game, 0,
  { Movement: { Move: { units: [0], destination: 'D8', payment: {} } } });

test('Immortals silently skips zero or absent culture for either combat role, even with gold', async () => {
  for (const persia of [0, 1]) {
    for (const culture of [0, undefined]) {
      const after = attack(await fixture(culture, persia));
      assert.notEqual(view(after, persia).decision?.name, 'Immortals');
      assert.equal(items(after).filter((item: any) => item.CombatRoll).length, 2,
        'the battle rolls without a pointless zero-payment response');
      assert.equal(JSON.parse(after).players[persia].resources.gold, 7);
    }
  }
});

test('Immortals still offers affordable culture amounts up to four and supports pay or decline', async () => {
  for (const persia of [0, 1]) {
    for (const culture of [1, 4, 7]) {
      const pending = attack(await fixture(culture, persia));
      const decision = view(pending, persia).decision;
      assert.equal(decision.name, 'Immortals');
      assert.deepEqual(decision.fields[0].choices.map((p: any) => p.culture_tokens ?? 0).sort(),
        Array.from({ length: Math.min(culture, 4) + 1 }, (_, i) => i));
      for (const amount of [0, Math.min(culture, 4)]) {
        // Each call reloads the serialized pending decision.
        const after = move(pending, persia,
          { Response: { Payment: [amount ? { culture_tokens: amount } : {}] } });
        assert.equal(JSON.parse(after).players[persia].resources.culture_tokens ?? 0, culture - amount);
        assert.equal(items(after).filter((item: any) => item.CombatRoll).length, 2);
      }
    }
  }
});

test('a legacy zero-culture Immortals decision remains resumable after a save reload', async () => {
  for (const persia of [0, 1]) {
    const pending = attack(await fixture(0, persia, true));
    assert.equal(view(pending, persia).decision.name, 'Immortals');
    const saved = JSON.parse(pending);
    saved.immortals_payment_from = 0;
    const after = move(saved, persia, { Response: { Payment: [{}] } });
    assert.equal(items(after).filter((item: any) => item.CombatRoll).length, 2);
    assert.notEqual(view(after, persia).decision?.name, 'Immortals');
  }
});
