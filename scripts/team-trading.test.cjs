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
  assert.deepEqual(engine.currentPlayer(after), engine.currentPlayer(before));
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
function tradeMetadata(raw) {
  return { offers: offers(raw), marks: marks(raw), revision: read(raw).next_trade_id,
    asks: read(raw).trade_asks_this_turn };
}
function assertNativeHistory(initial, acted, raw, actor, first = 'Undo') {
  const latest = tradeMetadata(raw);
  const firstResult = move(raw, first, actor);
  assert.deepEqual(tradeMetadata(firstResult), latest, `${first} must keep live trade metadata`);
  const expected = first === 'Undo' ? initial : acted;
  assert.deepEqual(read(firstResult).players[actor].resources, read(expected).players[actor].resources);
  assert.equal(read(firstResult).actions_left, read(expected).actions_left);
  const reverse = first === 'Undo' ? 'Redo' : 'Undo';
  assert.equal(view(firstResult, actor)[reverse === 'Redo' ? 'canRedo' : 'canUndo'], true);
  const secondResult = move(firstResult, reverse, actor);
  assert.deepEqual(tradeMetadata(secondResult), latest, `${reverse} must keep live trade metadata`);
  const other = first === 'Undo' ? acted : initial;
  assert.deepEqual(read(secondResult).players[actor].resources, read(other).players[actor].resources);
  assert.equal(read(secondResult).actions_left, read(other).actions_left);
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
  test(`${mode}: tradable mark edits preserve native Undo/Redo and the latest live permission`, async () => {
    for (const ownCard of [true, false]) for (const unmark of [false, true]) {
      const initial = await init(mode), actor = engine.currentPlayer(initial), owner = ownCard ? actor : actor ^ 1;
      const card = { ActionCard: read(initial).players[owner].action_cards[0] };
      let raw = move(initial, { Playing: { Advance: { advance: 'Storage', payment: { food: 2 } } } }, actor);
      assert.equal(view(raw, actor).canUndo, true);
      const beforeMark = raw;
      raw = trade(raw, { Mark: { card, marked: true } }, owner);
      if (unmark) raw = trade(raw, { Mark: { card, marked: false } }, owner);
      unchangedTurn(beforeMark, raw);
      assert.equal(view(raw, actor).canUndo, true, 'neither seat may lock gameplay Undo by toggling a mark');
      const latestMarks = marks(raw), revision = read(raw).next_trade_id;
      raw = move(raw, 'Undo', actor);
      assert.deepEqual(marks(raw), latestMarks);
      assert.equal(read(raw).next_trade_id, revision);
      assert.deepEqual(read(raw).players[actor].resources, read(initial).players[actor].resources);
      assert.equal(view(raw, actor).canRedo, true);
      raw = move(raw, 'Redo', actor);
      assert.deepEqual(marks(raw), latestMarks);
      assert.equal(read(raw).next_trade_id, revision);
      assert.equal(view(raw, actor).canUndo, true);
      assert.deepEqual(engine.timeIncrements(raw), engine.timeIncrements(initial));
    }
  });

  test(`${mode}: open posts, cancels and declines by either team keep native Undo/Redo`, async () => {
    const initial = await init(mode), actor = engine.currentPlayer(initial), ally = actor ^ 1;
    const outsider = actor ^ 2;
    const acted = move(initial, { Playing: { Advance: { advance: 'Storage', payment: { food: 2 } } } }, actor);
    assert.equal(view(acted, actor).canUndo, true);
    for (const history of ['Undo', 'Redo']) {
      const beforeMark = history === 'Undo' ? acted : move(acted, 'Undo', actor);
      const card = { ActionCard: read(beforeMark).players[outsider].action_cards[0] };
      const beforeTrade = trade(beforeMark, { Mark: { card, marked: true } }, outsider);
      unchangedTurn(beforeMark, beforeTrade);
      assert.equal(marks(beforeTrade).length, 1);
      for (const from of [actor, ally, outsider]) for (const outcome of ['cancel', 'decline']) {
        const to = from ^ 1;
        const posted = trade(beforeTrade, terms(beforeTrade, from, to), from);
        unchangedTurn(beforeTrade, posted);
        sameHoldings(beforeTrade, posted);
        assert.equal(engine.isLiveUpdate(posted), true);
        assert.equal(offers(posted).length, 1);
        assert.equal(view(posted, actor)[history === 'Undo' ? 'canUndo' : 'canRedo'], true,
          `${history} survives seat ${from}'s LeaveOpen post`);
        assertNativeHistory(initial, acted, posted, actor, history);

        const id = offers(posted)[0].id;
        const cleared = outcome === 'cancel'
          ? trade(posted, { Cancel: { id } }, from)
          : trade(posted, { Respond: { id, accept: false } }, to);
        unchangedTurn(posted, cleared);
        sameHoldings(posted, cleared);
        assert.equal(engine.isLiveUpdate(cleared), true);
        assert.deepEqual(offers(cleared), []);
        assert.equal(marks(cleared).length, 1);
        assert.ok(read(cleared).next_trade_id >= read(posted).next_trade_id);
        assert.equal(view(cleared, actor)[history === 'Undo' ? 'canUndo' : 'canRedo'], true,
          `${history} survives seat ${from}'s ${outcome}`);
        assertNativeHistory(initial, acted, cleared, actor, history);
      }
    }
  });

  test(`${mode}: pending Ask now hides native history until declined or cancelled`, async () => {
    const initial = await init(mode), actor = engine.currentPlayer(initial), ally = actor ^ 1;
    const acted = move(initial, { Playing: { Advance: { advance: 'Storage', payment: { food: 2 } } } }, actor);
    for (const history of ['Undo', 'Redo']) for (const outcome of ['decline', 'cancel']) {
      const beforeTrade = history === 'Undo' ? acted : move(acted, 'Undo', actor);
      assert.equal(view(beforeTrade, actor)[history === 'Undo' ? 'canUndo' : 'canRedo'], true);
      const asked = trade(beforeTrade, terms(beforeTrade, actor, ally, 'AskNow'), actor);
      assert.equal(read(asked).trade_asks_this_turn, (read(beforeTrade).trade_asks_this_turn ?? 0) + 1);
      assert.deepEqual(engine.timeIncrements(asked), engine.timeIncrements(beforeTrade));
      assert.deepEqual(read(asked).board_history, read(beforeTrade).board_history);
      sameHoldings(beforeTrade, asked);
      assert.equal(engine.logLength(asked), engine.logLength(beforeTrade));
      assert.equal(read(asked).log_index, read(beforeTrade).log_index);
      assert.equal(view(asked, actor).canUndo, false);
      assert.equal(view(asked, actor).canRedo, false);
      assert.throws(() => move(asked, history, actor), 'pending prompt blocks native history actions');
      const id = offers(asked)[0].id;
      const resolved = outcome === 'cancel'
        ? trade(asked, { Cancel: { id } }, actor)
        : trade(asked, { Respond: { id, accept: false } }, ally);
      unchangedTurn(beforeTrade, resolved);
      sameHoldings(beforeTrade, resolved);
      assert.deepEqual(offers(resolved), []);
      assert.equal(read(resolved).trade_asks_this_turn, read(asked).trade_asks_this_turn);
      assert.equal(view(resolved, actor)[history === 'Undo' ? 'canUndo' : 'canRedo'], true);
      assertNativeHistory(initial, acted, resolved, actor, history);
    }
  });

  test(`${mode}: production move can edit and cancel queued advances during another team's AskNow`, async () => {
    const game = read(await init(mode));
    game.starting_player_index = 0;
    game.current_player_index = 3;
    game.round = 3;
    const asked = trade(JSON.stringify(game), terms(JSON.stringify(game), 3, 2, 'AskNow'), 3);
    for (const player of [0, 1, 2]) {
      let raw = asked;
      const offer = view(raw, player).earlyChoices.find(o => o.key.endsWith('status/advance'));
      assert.ok(offer);
      for (const response of [offer.options[0].response, offer.options[1].response, null]) {
        const action = JSON.stringify({ QueueChoice: { key: offer.key, response } });
        assert.equal(engine.canMoveOutOfTurn(raw, action, player), true);
        // Use the production entrypoint: this used to panic as WASM 'unreachable'
        // despite canMoveOutOfTurn authorizing exactly the same queue edit.
        const next = engine.move(raw, action, player);
        unchangedTurn(raw, next);
        sameHoldings(raw, next);
        assert.deepEqual(tradeMetadata(next), tradeMetadata(raw));
        assert.equal(engine.isLiveUpdate(next), true);
        assert.deepEqual(read(next).early_choices?.find(c => c.player === player && c.key === offer.key)?.response ?? null, response);
        assert.deepEqual(view(next, player).earlyChoices.find(o => o.key === offer.key).selected, response);
        raw = next;
      }
      assert.equal(engine.canMoveOutOfTurn(raw, JSON.stringify({ QueueChoice: { key: 'stale/advance', response: null } }), player), false);
      assert.throws(() => move(raw, { Playing: 'EndTurn' }, 3), 'AskNow still waits for an answer');
    }
  });

  test(`${mode}: both Negotiations cards work immediately after either kind of teammate exchange`, async () => {
    for (const id of [23, 24]) for (const markedSwap of [true, false]) {
      const initial = await init(mode), actor = engine.currentPlayer(initial), ally = actor ^ 1;
      const game = read(initial);
      for (const p of game.players.slice(0, 4)) p.action_cards = [];
      game.players[actor].action_cards = [1];
      game.players[ally].action_cards = [id];
      game.players[actor].resources.culture_tokens = 1;
      let raw = JSON.stringify(game);
      if (markedSwap) {
        raw = trade(raw, { Mark: { card: { ActionCard: id }, marked: true } }, ally);
        raw = trade(raw, { Swap: { with: ally, give: { ActionCard: 1 }, take: { ActionCard: id } } }, actor);
      } else {
        raw = trade(raw, { Post: { to: ally, mode: 'AskNow', give: { cards: [{ ActionCard: 1 }] }, take: { cards: [{ ActionCard: id }] } } }, actor);
        raw = trade(raw, { Respond: { id: offers(raw)[0].id, accept: true } }, ally);
      }
      assert.equal(view(raw, actor).canUndo, markedSwap, 'marked swaps are reversible; explicit acceptances stay sealed');
      assert.ok(view(raw, actor).actionCards.find(card => card.id === id)?.action);
      raw = move(raw, { Playing: { ActionCard: id } }, actor);
      raw = move(raw, { Response: { Payment: [{ culture_tokens: 1 }] } }, actor);
      raw = move(raw, { Response: { SelectPlayer: actor ^ 2 } }, actor);
      assert.equal(read(raw).players[actor].resources.culture_tokens ?? 0, 0);
      assert.ok(read(raw).permanent_effects.some(effect => effect.Negotiations));
      assert.equal(read(raw).actions_left, game.actions_left);
    }
  });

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
    // Neither the offer nor advance permission expires on another player's turn
    // or when the round rotates back to its starting player.
    let next = advanced;
    for (let turns = 1; turns <= 4; turns++) {
      assert.deepEqual(offers(next), offers(marked), `open offer survives ${turns} turn boundaries`);
      assert.deepEqual(marks(next), marks(marked), `tradable mark survives ${turns} turn boundaries`);
      for (const seat of [actor, ally]) {
        assert.equal(view(next, seat).teamTrading.offers.length, 1);
        assert.equal(view(next, seat).teamTrading.marks.length, 1);
      }
      if (turns < 4) next = end(next);
    }
    assert.equal(engine.currentPlayer(next), actor);
  });

  test(`${mode}: Ask now keeps both seats active, uses live updates, never logs offers/declines/cancels, and logs only Commit`, async () => {
    for (const outcome of ['decline', 'cancel', 'accept']) {
      const initial = await init(mode), actor = engine.currentPlayer(initial), ally = actor ^ 1;
      const beforeLog = engine.logLength(initial), clocks = engine.timeIncrements(initial);
      const action = terms(initial, actor, ally, 'AskNow');
      const asked = trade(initial, action, actor);
      assert.deepEqual(engine.currentPlayer(asked), [actor, ally], 'proposer stays active alongside teammate so clock never pauses');
      assert.equal(engine.isLiveUpdate(asked), true);
      assert.equal(engine.logLength(asked), beforeLog, 'Ask now post adds 0 log entries');
      assert.deepEqual(engine.timeIncrements(asked), clocks);
      assert.deepEqual(read(asked).board_history, read(initial).board_history);
      assert.equal(engine.canLaunchAnalysisMode(asked), false, 'immediate response is a private pending choice');
      assert.equal(read(asked).current_player_index, actor);
      assert.throws(() => move(asked, { Playing: 'EndTurn' }, ally));
      assert.throws(() => move(asked, { Playing: 'EndTurn' }, actor));
      const id = offers(asked)[0].id;
      const done = outcome === 'cancel'
        ? trade(asked, { Cancel: { id } }, actor)
        : trade(asked, { Respond: { id, accept: outcome === 'accept' } }, ally);
      assert.equal(engine.currentPlayer(done), actor);
      assert.equal(engine.isLiveUpdate(done), true);
      assert.deepEqual(engine.timeIncrements(done), clocks);
      assert.equal(read(done).actions_left, read(initial).actions_left);
      assert.equal(offers(done).length, 0);
      assert.equal(view(done, actor).canUndo, false);
      assert.equal(engine.canUndoMove(initial, done, actor), false);
      if (outcome === 'accept') {
        assert.equal(engine.logLength(done), beforeLog + 1, 'accepted Ask now adds exactly 1 Commit entry');
        assert.ok(read(done).players[actor].action_cards.includes(action.Post.take.cards[0].ActionCard));
      } else {
        assert.equal(engine.logLength(done), beforeLog, 'declined/cancelled Ask now adds 0 log entries');
        assert.deepEqual(read(done).board_history, read(initial).board_history);
        sameHoldings(initial, done);
      }
      sameHoldings(done, engine.replay(done, {}));
    }
  });

  test(`${mode}: per-turn Ask now (3), completed trade (5), and open offer (8) caps enforce and reset next turn`, async () => {
    const initial = await init(mode), actor = engine.currentPlayer(initial), ally = actor ^ 1;
    // Give both teammates enough resources for multiple distinct offers.
    const stocked = read(initial);
    for (const p of [actor, ally]) {
      stocked.players[p].resources = { food: 6, wood: 6, ore: 6, ideas: 6, gold: 6, mood_tokens: 4, culture_tokens: 4 };
      stocked.players[p].resource_limit = { food: 20, wood: 20, ore: 20, ideas: 20, gold: 20 };
    }
    let raw = JSON.stringify(stocked);
    const resOffer = (from, to, g, t, m) => ({ Post: { to, mode: m, give: { resources: g, cards: [] }, take: { resources: t, cards: [] } } });
    // 1) 3 Ask now requests allowed; 4th rejected; resets on next turn.
    for (let i = 0; i < 3; i++) {
      raw = trade(raw, resOffer(actor, ally, { food: 1 }, { wood: 1 }, 'AskNow'), actor);
      raw = trade(raw, { Cancel: { id: offers(raw)[0].id } }, actor);
    }
    assert.throws(() => trade(raw, resOffer(actor, ally, { food: 1 }, { wood: 1 }, 'AskNow'), actor));
    raw = end(raw);
    while (engine.currentPlayer(raw) !== actor) raw = end(raw);
    raw = trade(raw, resOffer(actor, ally, { food: 1 }, { wood: 1 }, 'AskNow'), actor);
    raw = trade(raw, { Cancel: { id: offers(raw)[0].id } }, actor);

    // 2) 5 completed trades per turn; 6th rejected; resets on next turn.
    const pairs = [
      [{ wood: 1 }, { food: 1 }],
      [{ ore: 1 }, { food: 1 }],
      [{ ideas: 1 }, { food: 1 }],
      [{ gold: 1 }, { food: 1 }],
      [{ mood_tokens: 1 }, { culture_tokens: 1 }],
      [{ culture_tokens: 1 }, { mood_tokens: 1 }],
    ];
    const ids = [];
    for (const [g, t] of pairs) {
      raw = trade(raw, resOffer(ally, actor, g, t, 'LeaveOpen'), ally);
      ids.push(offers(raw).at(-1).id);
    }
    for (let i = 0; i < 5; i++) {
      raw = trade(raw, { Respond: { id: ids[i], accept: true } }, actor);
      assert.equal(engine.isLiveUpdate(raw), true);
    }
    assert.throws(() => trade(raw, { Respond: { id: ids[5], accept: true } }, actor));
    assert.throws(() => trade(raw, resOffer(actor, ally, { food: 1 }, { wood: 1 }, 'AskNow'), actor));
    raw = end(raw);
    while (engine.currentPlayer(raw) !== actor) raw = end(raw);
    raw = trade(raw, { Respond: { id: ids[5], accept: true } }, actor);

    // 3) 8 open LeaveOpen offers per player; 9th rejected.
    const openPairs = [
      [{ food: 1 }, { wood: 1 }], [{ food: 1 }, { ore: 1 }], [{ food: 1 }, { ideas: 1 }], [{ food: 1 }, { gold: 1 }],
      [{ wood: 1 }, { ore: 1 }], [{ wood: 1 }, { ideas: 1 }], [{ wood: 1 }, { gold: 1 }], [{ ore: 1 }, { ideas: 1 }],
    ];
    for (const [g, t] of openPairs) raw = trade(raw, resOffer(actor, ally, g, t, 'LeaveOpen'), actor);
    assert.throws(() => trade(raw, resOffer(actor, ally, { ore: 1 }, { gold: 1 }, 'LeaveOpen'), actor));
  });

  test(`${mode}: Leave open accepts across turns and fully replays without leaking final metadata into partial frames`, async () => {
    const initial = await init(mode), actor = engine.currentPlayer(initial), ally = actor ^ 1;
    const action = terms(initial, actor, ally);
    let raw = trade(initial, action, actor);
    const id = offers(raw)[0].id;
    // Recipient can accept LeaveOpen during their teammate's turn too, and it replays cleanly.
    const acceptedOnAllyTurn = trade(raw, { Respond: { id, accept: true } }, ally);
    assert.equal(engine.currentPlayer(acceptedOnAllyTurn), actor);
    sameHoldings(acceptedOnAllyTurn, engine.replay(acceptedOnAllyTurn, {}));
    // Opponent's turn still rejects accepting LeaveOpen.
    raw = end(raw);
    assert.notEqual(engine.currentPlayer(raw), actor);
    assert.notEqual(engine.currentPlayer(raw), ally);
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
    assert.equal(view(swapped, actor).canUndo, true);
    const withdrawn = move(swapped, 'Undo', actor);
    sameHoldings(initial, withdrawn);
    assert.deepEqual(marks(withdrawn), [], 'Undo never recreates consumed marks');
    assert.equal(view(withdrawn, actor).canRedo, true);
    const repeated = move(withdrawn, 'Redo', actor);
    sameHoldings(swapped, repeated);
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

  test(`${mode}: preapproved multi-card Ask now settles once at exhausted ask quota without a prompt`, async () => {
    const initial = await init(mode), actor = engine.currentPlayer(initial), ally = actor ^ 1;
    const data = read(initial);
    for (const p of data.players.slice(0, 4)) p.action_cards = [];
    data.players[actor].action_cards = [1, 2];
    data.players[ally].action_cards = [3, 4];
    data.players[ally].resources.wood = 1;
    let raw = JSON.stringify(data);
    const own = [{ ActionCard: 1 }, { ActionCard: 2 }];
    const requested = [{ ActionCard: 3 }, { ActionCard: 4 }];
    const offer = (mode, give = { cards: own }, take = { cards: requested }) => ({ Post: { to: ally, mode, give, take } });
    raw = trade(raw, { Mark: { card: requested[0], marked: true } }, ally);
    const partial = trade(raw, offer('AskNow'), actor);
    assert.equal(offers(partial).length, 1, 'one mark is not consent for two requested cards');
    assert.equal(read(partial).trade_asks_this_turn, 1);
    const mixed = trade(raw, offer('AskNow', { cards: own, resources: { food: 1 } }, { cards: requested, resources: { wood: 1 } }), actor);
    assert.equal(offers(mixed).length, 1, 'mixed offers require confirmation');
    raw = trade(raw, { Mark: { card: requested[1], marked: true } }, ally);
    const open = trade(raw, offer('LeaveOpen'), actor);
    assert.equal(offers(open).length, 1, 'LeaveOpen never auto-completes');
    assert.equal(marks(open).length, 2);
    const quota = read(raw);
    quota.trade_asks_this_turn = 3;
    raw = JSON.stringify(quota);
    assert.equal(view(raw, actor).teamTrading.canAskNow, false);
    assert.equal(view(raw, actor).teamTrading.canSwap, true);
    assert.equal(view(raw, actor).teamTrading.canPost, true);
    assert.throws(() => trade(raw, offer('AskNow', { cards: own, resources: { food: 1 } }, { cards: requested, resources: { wood: 1 } }), actor));
    const start = engine.logLength(raw), prior = raw;
    raw = trade(raw, offer('AskNow'), actor);
    assert.deepEqual(offers(raw), []);
    assert.deepEqual(marks(raw), []);
    assert.equal(read(raw).trade_asks_this_turn, 3);
    assert.equal(engine.logLength(raw), start + 1);
    assert.equal(engine.isLiveUpdate(raw), true);
    assert.equal(read(raw).log_index, read(prior).log_index + 1);
    assert.deepEqual(engine.timeIncrements(raw), engine.timeIncrements(prior));
    assert.equal(view(raw, actor).canUndo, true);
    assert.equal(view(raw, actor).teamTrading.completedThisTurn, 1);
    assert.deepEqual(read(raw).players[actor].action_cards, [3, 4]);
    assert.deepEqual(read(raw).players[ally].action_cards, [1, 2]);
    const withdrawn = move(raw, 'Undo', actor);
    sameHoldings(prior, withdrawn);
    assert.deepEqual(marks(withdrawn), [], 'Undo does not regrant consumed tradable marks');
    assert.equal(view(withdrawn, actor).canRedo, true);
    sameHoldings(raw, move(withdrawn, 'Redo', actor));
    const edited = trade(withdrawn, { Mark: { card: own[0], marked: true } }, actor);
    assert.equal(view(edited, actor).canRedo, false, 'newer permission edits invalidate Redo');
    assert.throws(() => move(edited, 'Redo', actor));
    for (const player of [-1, undefined, actor, ally, actor ^ 2]) {
      const publicLog = engine.logSlice(raw, { player, start });
      assert.deepEqual(publicLog[0].action, { Trade: { Cancel: { id: 0 } } });
    }
  });

  test(`${mode}: preapproved post replays without marks; canPost survives combined ask and open quotas`, async () => {
    const initial = await init(mode), actor = engine.currentPlayer(initial), ally = actor ^ 1;
    const from = { ObjectiveCard: read(initial).players[actor].objective_cards[0] };
    const to = { ObjectiveCard: read(initial).players[ally].objective_cards.find(id => id !== from.ObjectiveCard) };
    assert.ok(to.ObjectiveCard, 'seed teammate has a distinct objective');
    const mark = trade(initial, { Mark: { card: to, marked: true } }, ally);
    const settled = trade(mark, { Post: { to: ally, mode: 'AskNow', give: { cards: [from] }, take: { cards: [to] } } }, actor);
    assert.equal(offers(settled).length, 0);
    const replayed = engine.replay(settled, {});
    sameHoldings(settled, replayed);
    assert.equal(marks(replayed).length, 0);
    const partial = engine.replay(settled, { to: engine.logLength(initial) });
    sameHoldings(initial, partial);

    const data = read(initial);
    for (const p of [data.players[actor], data.players[ally]]) {
      p.resources = { food: 6, wood: 6, ore: 6, ideas: 6, gold: 6, mood_tokens: 4, culture_tokens: 4 };
      p.resource_limit = { food: 20, wood: 20, ore: 20, ideas: 20, gold: 20 };
    }
    let raw = JSON.stringify(data);
    const pairs = [
      [{ food: 1 }, { wood: 1 }], [{ food: 1 }, { ore: 1 }], [{ food: 1 }, { ideas: 1 }], [{ food: 1 }, { gold: 1 }],
      [{ wood: 1 }, { ore: 1 }], [{ wood: 1 }, { ideas: 1 }], [{ wood: 1 }, { gold: 1 }], [{ ore: 1 }, { ideas: 1 }],
    ];
    for (const [give, take] of pairs) raw = trade(raw, { Post: { to: ally, mode: 'LeaveOpen', give: { resources: give }, take: { resources: take } } }, actor);
    const capped = read(raw);
    capped.trade_asks_this_turn = 3;
    raw = JSON.stringify(capped);
    const capabilities = view(raw, actor).teamTrading;
    assert.equal(capabilities.canLeaveOpen, false);
    assert.equal(capabilities.canAskNow, false);
    assert.equal(capabilities.canSwap, true);
    assert.equal(capabilities.canPost, true);
    const marked = trade(raw, { Mark: { card: to, marked: true } }, ally);
    const completed = trade(marked, { Post: { to: ally, mode: 'AskNow', give: { cards: [from] }, take: { cards: [to] } } }, actor);
    assert.equal(offers(completed).length, 8, 'existing open offers remain open');
    assert.equal(read(completed).trade_asks_this_turn, 3);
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
