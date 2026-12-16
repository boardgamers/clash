import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { journal } from './journal.ts';
import { combatJournal } from './combat-journal.ts';

// Synthetic public fixture only. Exercise the shipped WASM API and the journal,
// including the saved payment boundary where Routing used to be skipped.
test('Routing waits for Protector and publishes its uncancellable extra casualty', async () => {
  const engine = createRequire(import.meta.url)('../.engine/server.js');
  const npcs = JSON.parse(await engine.init(2, [], {}, 'routing-regression', {})).players.slice(2);
  for (const [outcome, hit] of [
    [8, true],
    [4, false],
  ] as const) {
    const game = JSON.parse(
      readFileSync(new URL('../../server/tests/test_games/combat/retreat.json', import.meta.url), 'utf8'),
    );
    for (const npc of npcs)
      if (!game.players.some((p: any) => p.civilization === npc.civilization))
        game.players.push(structuredClone(npc));
    game.routing_casualties_from = 0;
    game.finalized_combat_from = 0;
    game.players[0].civilization = 'India';
    game.players[1].civilization = 'Phoenicia';
    for (const p of game.players.slice(0, 2)) p.advances = ['Farming', 'Mining', 'Tactics'];
    game.players[0].units = [0, 1, 2].map((id) => ({ id, position: 'C2', unit_type: 'Infantry' }));
    game.players[0].next_unit_id = 3;
    game.players[1].units = [
      { id: 0, position: 'C1', unit_type: { Leader: 'Pygmalion' } },
      { id: 1, position: 'C1', unit_type: 'Settler' },
    ];
    game.players[1].next_unit_id = 2;
    game.players[0].action_cards = [21];
    game.players[1].action_cards = [7];
    game.dice_roll_outcomes = [outcome, 2, 0, 9, 0, 0];
    let raw = JSON.stringify(game);
    const move = (player: number, action: unknown) => {
      raw = engine.tryMove(raw, JSON.stringify(action), player);
    };
    move(0, { Movement: { Move: { units: [0, 1, 2], destination: 'C1', payment: {} } } });
    move(0, { Response: { SelectHandCards: [{ ActionCard: 21 }] } });
    move(1, { Response: { SelectHandCards: [{ ActionCard: 7 }] } });
    assert.deepEqual(JSON.parse(raw).dice_roll_outcomes, [outcome]);
    assert.doesNotMatch(JSON.stringify(JSON.parse(raw).log), /Cannot do damage - all units already die/);
    // Every API call reloads serialized JSON, including this pending payment.
    move(1, { Response: { Payment: [{ culture_tokens: 1 }] } });
    for (const seat of [undefined, 0, 1]) {
      const visible = JSON.parse(engine.stripSecret(raw, seat));
      const combat = combatJournal(journal(visible)).find((entry) => entry.combat)!.combat!;
      assert.equal(combat.attacker.hits, hit ? 1 : 0);
      assert.match(
        JSON.stringify(visible.log),
        hit ? /rolls a 5 and added a hit that cannot be ignored/ : /rolls a 3 \(no 5 or 6\)/,
      );
      const items = visible.log.flatMap((age: any) =>
        age.rounds.flatMap((round: any) =>
          round.turns.flatMap((turn: any) =>
            (turn.actions ?? []).flatMap((action: any) => action.items ?? []),
          ),
        ),
      );
      const report = items
        .filter((item: any) => item.player === 0 && item.CombatHitReport)
        .at(-1).CombatHitReport;
      assert.deepEqual(report, {
        combat_value: 5,
        hit_cancels: 1,
        extra_hits: hit ? 1 : 0,
        casualties: hit ? 1 : 0,
      });
      assert.equal(
        items.filter((item: any) => item.player === 1 && item.CombatHitReport).length,
        2,
        'Routing must not repeat the unchanged defending hit report',
      );
      assert.equal(
        items.filter((item: any) => item.CombatRoll).length,
        2,
        'Routing must not fabricate ordinary combat rolls',
      );
    }
  }
});
