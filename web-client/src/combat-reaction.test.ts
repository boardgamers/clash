import test from 'node:test';
import assert from 'node:assert/strict';
import { engine, fireworksFixture } from '../scripts/combat-reaction-fixture.mjs';

const view = (raw: string, seat?: number) => JSON.parse(engine.webView(engine.stripSecret(raw, seat), seat));
const items = (raw: string) =>
  JSON.parse(raw).log.flatMap((a: any) =>
    a.rounds.flatMap((r: any) =>
      r.turns.flatMap((t: any) => (t.actions ?? []).flatMap((a: any) => a.items ?? [])),
    ),
  );
const rolls = (raw: string) => items(raw).filter((i: any) => i.CombatRoll);

test('pending real Fireworks exposes current committed totals to attacker, defender and spectator without private hands', async () => {
  for (const crowdedDefender of [false, true]) {
    const pending = JSON.parse(await fireworksFixture({ crowdedDefender }));
    const decider = crowdedDefender ? 1 : 0;
    assert.deepEqual(pending.events.at(-1).handler.origin, { SpecialAdvance: 'Fireworks' });
    // Unrelated private cards must never become part of this public projection.
    pending.players[0].action_cards = [7, 8];
    pending.players[1].action_cards = [9, 10];
    const raw = JSON.stringify(pending);
    const expected = crowdedDefender
      ? { round: 1, attacker: { value: 16, hits: 3 }, defender: { value: 15, hits: 3 } }
      : { round: 1, attacker: { value: 7, hits: 1 }, defender: { value: 6, hits: 1 } };
    const next = JSON.stringify({ Response: { Payment: [{ gold: 2 }] } });
    const after = engine.tryMove(raw, next, decider);
    for (const seat of [undefined, 0, 1]) {
      const publicRaw = engine.stripSecret(raw, seat);
      for (let repeat = 0; repeat < 3; repeat++) {
        const projected = JSON.parse(engine.webView(publicRaw, seat));
        assert.deepEqual(projected.combatRoundStatus, expected);
        assert.equal(projected.combatSummary, null, 'rolled rounds are not pre-roll bonus estimates');
        assert.equal(
          engine.tryMove(raw, next, decider),
          after,
          'projection must not alter RNG or the next committed action',
        );
      }
      assert.ok(
        JSON.parse(publicRaw).players.every(
          (p: any, i: number) => i === seat || (p.action_cards ?? []).every((card: number) => card === 0),
        ),
      );
      assert.equal(engine.stripSecret(raw, seat), publicRaw);
    }
    assert.equal(JSON.stringify(pending), raw);
    assert.deepEqual(
      rolls(after).slice(0, rolls(raw).length),
      rolls(raw),
      'payments do not rewrite committed rolls',
    );
  }
});

test('the next reaction uses already-paid Tactician cancellation, never initial or predicted Fireworks hits', async () => {
  const initial = await fireworksFixture({ crowdedDefender: true, tactician: 'pending' });
  assert.deepEqual(JSON.parse(initial).events.at(-1).handler.origin, { LeaderAbility: 'Tactician' });
  const paid = engine.tryMove(initial, JSON.stringify({ Response: { Payment: [{ culture_tokens: 2 }] } }), 1);
  assert.deepEqual(JSON.parse(paid).events.at(-1).handler.origin, { SpecialAdvance: 'Fireworks' });
  const declined = engine.tryMove(initial, JSON.stringify({ Response: { Payment: [{}] } }), 1);
  for (const seat of [undefined, 0, 1]) {
    assert.equal(view(initial, seat).combatRoundStatus.attacker.hits, 3);
    assert.deepEqual(view(paid, seat).combatRoundStatus, {
      round: 1,
      attacker: { value: 16, hits: 2 },
      defender: { value: 15, hits: 3 },
    });
    assert.equal(view(declined, seat).combatRoundStatus.attacker.hits, 3);
  }
  assert.deepEqual(rolls(paid), rolls(initial));
  assert.deepEqual(rolls(declined), rolls(initial));
});

test('overkill still offers both Chinese cancellations and saves one defender through serialized decisions', async () => {
  const initial = await fireworksFixture({ crowdedDefender: true, tactician: 'pending', overkill: true });
  assert.deepEqual(JSON.parse(initial).events?.at(-1)?.handler?.origin, { LeaderAbility: 'Tactician' },
    'five raw hits against four fighters must not skip the first cancellation');
  const paid = engine.tryMove(initial, JSON.stringify({ Response: { Payment: [{ culture_tokens: 2 }] } }), 1);
  assert.deepEqual(JSON.parse(paid).events.at(-1).handler.origin, { SpecialAdvance: 'Fireworks' });
  // The first payment reduces raw hits from five to four, not casualties yet.
  for (const seat of [undefined, 0, 1]) {
    assert.deepEqual(view(initial, seat).combatRoundStatus, {
      round: 1, attacker: { value: 28, hits: 4 }, defender: { value: 23, hits: 4 },
    });
    assert.deepEqual(view(paid, seat).combatRoundStatus, view(initial, seat).combatRoundStatus);
  }
  // Gold substitutes for the missing ore, as in Nocturnal-flamingo-2943.
  const both = engine.tryMove(paid, JSON.stringify({ Response: { Payment: [{ wood: 1, gold: 1 }] } }), 1);
  assert.deepEqual(rolls(both), rolls(initial), 'cancellations do not reroll or rewrite the dice');
  for (const seat of [undefined, 0, 1]) {
    assert.equal(view(both, seat).combatRoundStatus.attacker.hits, 3);
    const reports = items(engine.stripSecret(both, seat))
      .filter((i: any) => i.player === 0 && i.CombatHitReport);
    assert.deepEqual(reports.at(-1).CombatHitReport, {
      combat_value: 28, hit_cancels: 2, extra_hits: 0, casualties: 3,
    });
  }
  const won = engine.tryMove(both, JSON.stringify({ Response: { SelectUnits: [1, 2, 3] } }), 1);
  const after = JSON.parse(won);
  assert.equal((after.players[0].units ?? []).length, 0);
  assert.deepEqual(after.players[1].units.map((u: any) => u.unit_type), [{ Leader: 'Qin' }]);
  assert.equal(after.players[1].resources.culture_tokens, 2);
  assert.equal(after.players[1].resources.wood, 1);
  assert.equal(after.players[1].resources.gold, 4);
  assert.ok(items(won).some((i: any) => i.player === 1 && i.Text === 'wins the battle'));
});

test('reaction totals follow CombatHits cancellation, uncancellable extras, unit caps and explicit zeroes', async () => {
  const pending = JSON.parse(await fireworksFixture());
  const round = pending.events[0].event_type.CombatRoundEnd;
  round.attacker = { combat_value: 29, opponent_hit_cancels: 2, extra_hits: 1, opponent_fighters: 3 };
  round.defender = { combat_value: 0, opponent_hit_cancels: 7, extra_hits: 2, opponent_fighters: 4 };
  assert.deepEqual(view(JSON.stringify(pending)).combatRoundStatus, {
    round: 1,
    attacker: { value: 29, hits: 3 },
    defender: { value: 0, hits: 2 },
  });
  round.defender.extra_hits = 0;
  assert.deepEqual(view(JSON.stringify(pending)).combatRoundStatus.defender, { value: 0, hits: 0 });
});

test('only the current rolled event is read: nested decisions retain it; pre-roll, ended and absent combats do not', async () => {
  const raw = await fireworksFixture();
  const pending = JSON.parse(raw);
  const expected = view(raw).combatRoundStatus;
  const event = pending.events[0];
  const combat = event.event_type.CombatRoundEnd.combat;
  pending.events.push({ ...event, event_type: 'TurnStart' });
  assert.deepEqual(
    view(JSON.stringify(pending)).combatRoundStatus,
    expected,
    'nested ability must not hide current totals',
  );
  pending.events[1].event_type = {
    CombatRoundStart: {
      combat,
      phase: 'Default',
      attacker_strength: { tactics_card: 6 },
      defender_strength: { tactics_card: 9 },
    },
  };
  for (const seat of [undefined, 0, 1])
    assert.equal(
      view(JSON.stringify(pending), seat).combatRoundStatus,
      null,
      'hidden tactics are not projected as a roll',
    );
  pending.events[1].event_type = { CombatEnd: combat.stats };
  assert.equal(view(JSON.stringify(pending)).combatRoundStatus, null);
  pending.events = [];
  assert.equal(
    view(JSON.stringify(pending)).combatRoundStatus,
    null,
    'historical reports never masquerade as an active round',
  );
});
