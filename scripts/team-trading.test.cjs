// Exercise the real protocol/WASM boundary, including the host live-update hooks.
const assert = require('node:assert/strict');
const { test } = require('node:test');
const engine = require(process.env.CLASH_WASM || '../web-client/.engine/server.js');
const read = JSON.parse;
const move = (raw, action, actor) => engine.tryMove(raw, JSON.stringify(action), actor);
const trade = (raw, action, actor) => move(raw, { Trade: action }, actor);
const view = (raw, actor) => read(engine.webView(raw, actor));
const end = raw => move(raw, { Playing: 'EndTurn' }, engine.currentPlayer(raw));
const offers = raw => read(raw).trade_offers ?? [];
const marks = raw => read(raw).trade_marks ?? [];
const init = mode => engine.init(4, [], { teams: mode, civilization: 'Random' }, 'team-trading-protocol', {});
function terms(raw, from, to, mode = 'LeaveOpen') {
  const game = read(raw);
  return { Post: { to, mode,
    give: { resources: {}, cards: [{ ActionCard: game.players[from].action_cards[0] }] },
    take: { resources: {}, cards: [{ ActionCard: game.players[to].action_cards[0] }] },
  } };
}
function unchangedTurn(before, after) {
  assert.equal(engine.currentPlayer(after), engine.currentPlayer(before));
  assert.equal(read(after).current_player_index, read(before).current_player_index);
  assert.equal(read(after).log_index, read(before).log_index);
  assert.equal(engine.logLength(after), engine.logLength(before));
  assert.deepEqual(engine.timeIncrements(after), engine.timeIncrements(before));
  assert.deepEqual(read(after).board_history, read(before).board_history);
}
function sameHoldings(a, b) {
  for (let p = 0; p < 4; p++) for (const key of ['resources', 'action_cards', 'objective_cards', 'wonder_cards'])
    assert.deepEqual(read(a).players[p][key], read(b).players[p][key], `seat ${p} ${key}`);
}

test('BGS lowercase select modes and legacy booleans survive the WASM boundary', async () => {
  for (const mode of [true, false, 'none', 'opposite', 'adjacent']) {
    const raw = await init(mode);
    const enabled = mode === true || mode === 'opposite' || mode === 'adjacent';
    assert.deepEqual(engine.teams(raw), enabled ? ['A', 'A', 'B', 'B'] : undefined);
    assert.deepEqual(view(raw, 0).turnOrder, enabled ? [0, 2, 1, 3] : [0, 1, 2, 3]);
    assert.equal(read(raw).options?.teams, mode === true ? 'opposite' : enabled ? mode : undefined);
  }
});

for (const mode of ['opposite', 'adjacent']) {
  test(`${mode}: off-turn offers and marks are narrow live updates, not turns or board frames`, async () => {
    const initial = await init(mode), actor = engine.currentPlayer(initial), ally = actor ^ 1;
    const action = terms(initial, ally, actor);
    assert.equal(engine.canMoveOutOfTurn(initial, JSON.stringify({ Trade: action }), ally), true);
    assert.equal(engine.canMoveOutOfTurn(initial, JSON.stringify({ Playing: 'EndTurn' }), ally), false);
    let raw = trade(initial, action, ally);
    unchangedTurn(initial, raw);
    assert.equal(engine.isLiveUpdate(raw), true);
    const card = { ActionCard: read(raw).players[ally].action_cards[0] };
    const marked = trade(raw, { Mark: { card, marked: true } }, ally);
    unchangedTurn(raw, marked);
    assert.equal(engine.isLiveUpdate(marked), true);
    assert.equal(marks(marked).length, 1);
    for (const branch of [
      engine.createAnalysisScenario(marked, { player: undefined, seed: 'private-trade-analysis' }),
      engine.createAnalysisScenario(marked, { player: actor ^ 2, seed: 'private-trade-analysis' }),
      engine.createAnalysis(marked, { to: engine.logLength(marked) }),
    ]) {
      assert.deepEqual(offers(branch), []);
      assert.deepEqual(marks(branch), []);
      assert.equal(read(branch).next_trade_id ?? 0, 0);
      assert.equal(engine.isLiveUpdate(branch), false);
    }
    const advanced = end(marked);
    assert.equal(engine.isLiveUpdate(advanced), false, 'an existing offer/mark does not make normal moves live updates');
    assert.equal(engine.currentPlayer(advanced), [0, 2, 1, 3][([0, 2, 1, 3].indexOf(actor) + 1) % 4]);
  });

  test(`${mode}: Ask now accept/decline returns immediately to the same turn`, async () => {
    for (const accept of [false, true]) {
      const initial = await init(mode), actor = engine.currentPlayer(initial), ally = actor ^ 1;
      const action = terms(initial, actor, ally, 'AskNow');
      const asked = trade(initial, action, actor);
      assert.equal(engine.currentPlayer(asked), ally);
      assert.equal(engine.canLaunchAnalysisMode(asked), false, 'immediate response is a private pending choice');
      assert.equal(read(asked).current_player_index, actor);
      assert.throws(() => move(asked, { Playing: 'EndTurn' }, ally));
      assert.throws(() => move(asked, { Playing: 'EndTurn' }, actor));
      const accepted = trade(asked, { Respond: { id: offers(asked)[0].id, accept } }, ally);
      assert.equal(engine.currentPlayer(accepted), actor);
      assert.equal(read(accepted).actions_left, read(initial).actions_left);
      assert.equal(offers(accepted).length, 0);
      assert.equal(view(accepted, actor).canUndo, false);
      assert.equal(engine.canUndoMove(initial, accepted, actor), false);
      if (!accept) sameHoldings(initial, accepted);
      else assert.ok(read(accepted).players[actor].action_cards.includes(action.Post.take.cards[0].ActionCard));
      sameHoldings(accepted, engine.replay(accepted, {}));
    }
  });

  test(`${mode}: Leave open accepts across turns and fully replays without leaking final metadata into partial frames`, async () => {
    const initial = await init(mode), actor = engine.currentPlayer(initial), ally = actor ^ 1;
    const action = terms(initial, actor, ally);
    let raw = trade(initial, action, actor);
    const id = offers(raw)[0].id;
    assert.throws(() => trade(raw, { Respond: { id, accept: true } }, ally));
    while (engine.currentPlayer(raw) !== ally) raw = end(raw);
    const before = raw, beforeLength = engine.logLength(before);
    raw = trade(raw, { Respond: { id, accept: true } }, ally);
    assert.equal(engine.logLength(raw), beforeLength + 1, 'accepted trade is one deterministic free action');
    assert.equal(engine.currentPlayer(raw), ally);
    assert.equal(engine.canUndoMove(before, raw, ally), false);
    assert.throws(() => move(raw, 'Undo', ally));
    sameHoldings(raw, engine.replay(raw, {}));
    const partial = engine.replay(raw, { to: engine.logLength(initial) });
    sameHoldings(initial, partial);
    assert.equal(offers(partial).length, 0);
    assert.equal(marks(partial).length, 0);
  });

  test(`${mode}: instant marked swap is logged once, conserved, private and replayable`, async () => {
    const initial = await init(mode), actor = engine.currentPlayer(initial), ally = actor ^ 1;
    const give = { ActionCard: read(initial).players[actor].action_cards[0] };
    const take = { ActionCard: read(initial).players[ally].action_cards[0] };
    const marked = trade(initial, { Mark: { card: take, marked: true } }, ally);
    const swapped = trade(marked, { Swap: { with: ally, give, take } }, actor);
    assert.equal(engine.logLength(swapped), engine.logLength(initial) + 1);
    assert.equal(marks(swapped).length, 0);
    assert.equal(read(swapped).actions_left, read(initial).actions_left);
    assert.deepEqual(engine.timeIncrements(swapped), engine.timeIncrements(initial));
    assert.ok(read(swapped).players[actor].action_cards.includes(take.ActionCard));
    assert.ok(read(swapped).players[ally].action_cards.includes(give.ActionCard));
    sameHoldings(swapped, engine.replay(swapped, {}));
    for (const player of [-1, undefined, actor, ally, actor < 2 ? 2 : 0]) {
      const publicLog = engine.logSlice(swapped, { player, start: engine.logLength(initial) });
      assert.equal(publicLog.length, 1);
      assert.deepEqual(publicLog[0].action, { Trade: { Cancel: { id: 0 } } }, 'public log redacts even authoritative history');
    }
    for (const outsider of [actor < 2 ? 2 : 0, undefined]) {
      const filtered = read(engine.stripSecret(marked, outsider));
      assert.deepEqual(filtered.trade_marks ?? [], []);
      assert.deepEqual(view(marked, outsider).teamTrading?.marks ?? [], []);
      const hidden = read(engine.stripSecret(swapped, outsider));
      // Host/viewer JSON round trips must never turn a redaction sentinel into
      // an out-of-range u64 that traps and poisons the WASM view cache.
      assert.doesNotThrow(() => engine.webView(JSON.stringify(hidden), outsider));
      const actions = hidden.log.flatMap(age => age.rounds.flatMap(round => round.turns.flatMap(turn => turn.actions)));
      for (const entry of actions) if (entry.action?.Trade)
        assert.ok(!JSON.stringify(entry.action).includes(`\"ActionCard\":${give.ActionCard}`), 'action payload must not leak transferred card');
    }
  });

  test(`${mode}: off-turn cancel/decline and metadata save/full replay preserve state`, async () => {
    const initial = await init(mode), actor = engine.currentPlayer(initial), ally = actor ^ 1;
    for (const cancel of [true, false]) {
      const posted = trade(initial, terms(initial, ally, actor), ally);
      const restored = engine.replay(posted, {});
      assert.deepEqual(offers(restored), offers(posted));
      const action = cancel ? { Cancel: { id: offers(posted)[0].id } } : { Respond: { id: offers(posted)[0].id, accept: false } };
      const cleared = trade(posted, action, cancel ? ally : actor);
      unchangedTurn(posted, cleared);
      assert.equal(engine.isLiveUpdate(cleared), true);
      assert.equal(offers(cleared).length, 0);
    }
  });
}
