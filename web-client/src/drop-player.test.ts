import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { readFileSync } from 'node:fs';
const engine = createRequire(import.meta.url)('../.engine/server.js');
async function bankingFixture() {
  const g = JSON.parse(await engine.init(4, [], {}, 'withdraw-bank', {}));
  assert.equal(g.players[2].civilization, 'Persia');
  assert.equal(g.players[3].civilization, 'Rome');
  for (const p of g.players) p.objective_cards = [];
  g.starting_player_index = 0;
  g.current_player_index = 1;
  g.age = 4;
  g.round = 2;
  g.players[2].advances.push('Currency');
  g.players[2].resources = { gold: 1 };
  g.permanent_effects = [{ AssassinationLoseAction: 3 }];
  const pending = JSON.parse(engine.tryMove(JSON.stringify(g), JSON.stringify({ Playing: 'EndTurn' }), 1));
  assert.equal(pending.events[0].event_type, 'TurnStart');
  assert.deepEqual(pending.events[0].handler.origin, { SpecialAdvance: 'Banking' });
  return pending;
}

test('four-seat Banking withdrawal resolves the mandatory reward and starts Rome exactly once', async () => {
  const g = await bankingFixture();
  const raw = await engine.dropPlayer(JSON.stringify(g), 2);
  const result = JSON.parse(raw);
  assert.equal(engine.currentPlayer(raw), 3);
  assert.equal(result.actions_left, 2);
  assert.equal(result.round, 2);
  assert.equal(result.events?.length ?? 0, 0);
  assert.deepEqual(result.players[2].resources, { gold: 2 });
  assert.equal(result.players.length, 6);
  assert.equal(await engine.dropPlayer(raw, 2), raw);
  const next = JSON.parse(engine.tryMove(raw, JSON.stringify({ Playing: 'EndTurn' }), 3));
  assert.equal(next.current_player_index, 0);
  assert.equal(next.round, 3);
});

test('legacy advanced-pointer Banking save normalizes consistently at every engine read', async () => {
  const g = await bankingFixture();
  g.dropped_players = [2];
  g.current_player_index = 3;
  const raw = JSON.stringify(g);
  assert.equal(engine.currentPlayer(raw), 3);
  assert.equal(engine.currentPlayer(raw), 3);
  const normalized = await engine.dropPlayer(raw, 2);
  assert.equal(JSON.parse(normalized).actions_left, 2);
  assert.deepEqual(JSON.parse(normalized).players[2].resources, { gold: 2 });
  assert.deepEqual(engine.timeIncrements(normalized), engine.timeIncrements(raw));
  assert.equal(await engine.dropPlayer(normalized, 2), normalized);
  const move = JSON.stringify({ Playing: 'EndTurn' });
  assert.equal(engine.tryMove(raw, move, 3), engine.tryMove(normalized, move, 3));
});

test('opponent withdrawal does not cancel Persia Banking', async () => {
  const g = await bankingFixture();
  const result = JSON.parse(await engine.dropPlayer(JSON.stringify(g), 1));
  assert.deepEqual(result.events, g.events);
  assert.equal(engine.currentPlayer(JSON.stringify(result)), 2);
});

async function fixture() {
  const g = JSON.parse(readFileSync(new URL('../../server/tests/test_games/combat/direct_capture_city_fortress.json', import.meta.url), 'utf8'));
  const initial = JSON.parse(await engine.init(2, [], {}, 'drop-player', {}));
  g.players.push(...initial.players.slice(2));
  g.age = 2; // Withdrawal wins are tested after the Age-I cancellation window.
  return g;
}
for (const dropped of [0, 1]) test(`dropping seat ${dropped} ends the game with the remaining player winning regardless of points`, async () => {
  const g = await fixture();
  g.players[dropped].special_victory_points = [{ points: 100, origin: { Ability: "Test points" }, attribution: "Events" }];
  const scores = engine.scores(JSON.stringify(g));
  assert(scores[dropped] > scores[1 - dropped]);
  const raw = await engine.dropPlayer(JSON.stringify(g), dropped);
  const result = JSON.parse(raw);
  assert.equal(engine.ended(raw), true);
  assert.equal(engine.cancelled(raw), false);
  assert.equal(result.current_player_index, 1 - dropped);
  assert.deepEqual(Array.from(engine.rankings(raw)), dropped === 0 ? [2, 1] : [1, 2]);
  assert.deepEqual(result.players.map((p: any) => p.units), g.players.map((p: any) => p.units));
  const repeated = JSON.parse(await engine.dropPlayer(raw, dropped));
  assert.deepEqual(repeated.dropped_players, [dropped]);
});
test('dropping during a pending battle clears decisions and ends the game', async () => {
  const g = await fixture();
  g.players[0].advances.push('Siegecraft');
  const pending = engine.tryMove(JSON.stringify(g), JSON.stringify({ Movement: { Move: { units: [0, 1, 2, 3], destination: 'C1' } } }), 0);
  assert(JSON.parse(pending).events.length > 0);
  const raw = await engine.dropPlayer(pending, 0);
  assert.equal(engine.ended(raw), true);
  assert.equal(JSON.parse(raw).events?.length ?? 0, 0);
  assert.deepEqual(Array.from(engine.rankings(raw)), [2, 1]);
});
test('Age-I drop cancels immediately without a winner, achievements or board conversion', async () => {
  let initialRaw = await engine.init(4, [], {}, 'age-one-cancel', {});
  const initial = JSON.parse(initialRaw);
  assert.equal(initial.age, 1);
  assert.equal(engine.cancelled(initialRaw), false);
  initialRaw = engine.tryMove(initialRaw, JSON.stringify({ Playing: 'EndTurn' }), engine.currentPlayer(initialRaw));
  const active = engine.currentPlayer(initialRaw);
  const beforePieces = JSON.parse(initialRaw);
  const pieces = beforePieces.players.map((p: any) => ({ units: p.units, cities: p.cities }));
  const raw = await engine.dropPlayer(initialRaw, active);
  const result = JSON.parse(raw);
  assert.equal(engine.ended(raw), true);
  assert.equal(engine.cancelled(raw), true);
  assert.equal(result.cancelled, true);
  assert.equal(result.state, 'Finished');
  assert.deepEqual(result.dropped_players, [active]);
  assert.deepEqual(result.players.map((p: any) => ({ units: p.units, cities: p.cities })), pieces);
  assert.equal(result.events?.length ?? 0, 0);
  assert.ok(!result.messages.some((m: any) => m.text.includes('wins')));
  assert.deepEqual(engine.achievements(raw), []);
  assert.equal(await engine.dropPlayer(raw, (active + 1) % 4), raw, 'repeat drops are idempotent');
  assert.equal(engine.cancelled(JSON.stringify(result)), true, 'save/load preserves cancellation');

  const replayed = engine.replay(raw, {});
  assert.equal(engine.ended(replayed), true);
  assert.equal(engine.cancelled(replayed), true);
  const cursor = result.withdrawals[0][0];
  const before = engine.replay(raw, { to: cursor - 1 });
  assert.equal(engine.ended(before), false);
  assert.equal(engine.cancelled(before), false);
  const at = engine.replay(raw, { to: cursor });
  assert.equal(engine.ended(at), true);
  assert.equal(engine.cancelled(at), true);

  assert.equal(engine.canLaunchAnalysisMode(raw), false);
  assert.throws(
    () => engine.createAnalysisScenario(raw, { player: 0, seed: 'cancelled-analysis' }),
    /cancelled game/,
  );
  assert.throws(
    () => engine.createAnalysis(raw, { to: engine.logLength(raw) }),
    /cancelled game/,
  );
  assert.deepEqual(engine.achievements(raw), []);
});

test('setup drops cancel both civilization selection modes and preserve their replay boundaries', async () => {
  for (const civilization of ['DraftThree', 'ChooseCivilization']) {
    for (const chosen of civilization === 'DraftThree' ? [false] : [false, true]) {
      let initial = await engine.init(3, [], { civilization }, `setup-cancel-${civilization}`, {});
      let before = JSON.parse(initial);
      assert.equal(before.age, 0);
      if (chosen) {
        initial = engine.tryMove(initial, JSON.stringify({ ChooseCivilization: 'Rome' }), engine.currentPlayer(initial));
        before = JSON.parse(initial);
      }
      const dropped = civilization === 'DraftThree' ? 1 : engine.currentPlayer(initial);
      const cursor = engine.logLength(initial);
      const raw = await engine.dropPlayer(initial, dropped);
      const result = JSON.parse(raw);
      assert.equal(result.age, 0);
      assert.equal(result.state, 'Finished');
      assert.equal(engine.ended(raw), true);
      assert.equal(engine.cancelled(raw), true);
      assert.equal(result.civilization_draft, undefined);
      assert.deepEqual(result.dropped_players, [dropped]);
      assert.deepEqual(result.withdrawals, [[cursor, dropped]]);
      assert.deepEqual(result.players, before.players);
      assert.deepEqual(result.map, before.map);
      assert.equal(result.rng, before.rng);
      assert.deepEqual(engine.achievements(raw), []);
      assert.equal(engine.canLaunchAnalysisMode(raw), false);
      assert.throws(() => engine.createAnalysisScenario(raw, { player: 0, seed: 'cancelled-setup' }), /cancelled game/);
      assert.throws(() => engine.createAnalysis(raw, { to: cursor }), /cancelled game/);
      assert.equal(await engine.dropPlayer(raw, (dropped + 1) % 3), raw);
      assert.equal(engine.cancelled(engine.replay(raw, {})), true);
      assert.equal(engine.cancelled(engine.replay(raw, { to: cursor })), true);
      if (chosen) {
        const beforeDrop = engine.replay(raw, { to: cursor - 1 });
        assert.equal(engine.cancelled(beforeDrop), false);
        assert.equal(engine.ended(beforeDrop), false);
        assert.equal(JSON.parse(beforeDrop).age, 0);
      }
      const legacy = JSON.parse(raw);
      delete legacy.cancelled;
      if (cursor === 0) assert.throws(() => engine.replay(JSON.stringify(legacy), {}), /empty action history/);
    }
  }
});

test('full replay repairs an old unfinished dropped game without replaying an extra move', async () => {
  const start = await engine.init(2, [], {}, 'drop-replay', {});
  const next = engine.tryMove(start, JSON.stringify({ Playing: 'EndTurn' }), engine.currentPlayer(start));
  const g = JSON.parse(next);
  g.dropped_players = [1];
  const saved = JSON.stringify(g);
  const result = engine.replay(saved, {});
  assert.equal(engine.ended(result), true);
  assert.equal(engine.cancelled(result), false, 'legacy unflagged saves keep their historical outcome');
  assert.deepEqual(Array.from(engine.rankings(result)), [1, 2]);
  assert.equal(engine.logLength(result), engine.logLength(saved));
  assert.equal(engine.ended(engine.replay(saved, { to: engine.logLength(start) })), false);
});
