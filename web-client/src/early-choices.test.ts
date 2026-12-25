import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
const engine = createRequire(import.meta.url)('../.engine/server.js');
const npcs = JSON.parse(await engine.init(2, [], {}, 'early-choices', {})).players.slice(2);
function fixture(name: string) {
  const g = JSON.parse(readFileSync(new URL(`../../server/tests/test_games/${name}.json`, import.meta.url), 'utf8'));
  g.players = [...g.players.slice(0, 2), ...structuredClone(npcs)];
  return JSON.stringify(g);
}
const apply = (raw: string, move: unknown, player = engine.currentPlayer(raw)) => engine.tryMove(raw, JSON.stringify(move), player);
const view = (raw: string, player: number) => JSON.parse(engine.webView(engine.stripSecret(raw, player), player));
const queue = (raw: string, player: number, key: string, response: unknown) => apply(raw, { QueueChoice: { key, response } }, player);
const actions = (raw: string) => JSON.parse(raw).log.flatMap((a: any) => a.rounds.flatMap((r: any) => r.turns.flatMap((t: any) => t.actions ?? [])));
function research() { return apply(fixture('status_phase/free_advance'), { Playing: 'EndTurn' }); }

test('early research is private, editable and persisted without spending or advancing play', () => {
  const before = research();
  assert.equal(engine.currentPlayer(before), 1);
  const offer = view(before, 0).earlyChoices[0];
  const selected = offer.options.find((o: any) => o.response.SelectAdvance === 'Philosophy');
  assert.ok(selected);
  const command = JSON.stringify({ QueueChoice: { key: offer.key, response: selected.response } });
  assert.equal(engine.canMoveOutOfTurn(before, command, 0), true);
  const queued = queue(before, 0, offer.key, selected.response);
  assert.equal(engine.isLiveUpdate(queued), true);
  assert.equal(engine.currentPlayer(queued), 1);
  assert.deepEqual(JSON.parse(queued).players, JSON.parse(before).players);
  assert.equal(actions(queued).length, actions(before).length);
  assert.equal(JSON.parse(engine.stripSecret(queued, 1)).early_choices, undefined);
  assert.equal(JSON.parse(engine.stripSecret(queued, undefined)).early_choices, undefined);
  assert.deepEqual(view(queued, 0).earlyChoices[0].selected, selected.response);
  const cancelled = queue(queued, 0, offer.key, null);
  assert.equal(JSON.parse(cancelled).early_choices, undefined);
  const edited = queue(queued, 0, offer.key, offer.options[0].response);
  assert.equal(JSON.parse(edited).early_choices.length, 1);
});

test('queued research resolves in order as a normal journal response and replays', () => {
  const before = research();
  const offer = view(before, 0).earlyChoices[0];
  const queued = queue(before, 0, offer.key, { SelectAdvance: 'Philosophy' });
  const after = apply(queued, { Response: { SelectAdvance: 'Storage' } }, 1);
  assert.ok(JSON.parse(after).players[0].advances.includes('Philosophy'));
  assert.ok(JSON.parse(after).players[1].advances.includes('Storage'));
  assert.equal(JSON.parse(after).early_choices, undefined);
  assert.equal(engine.isLiveUpdate(after), false);
  const added = actions(after).slice(actions(before).length).map((a: any) => a.action);
  assert.deepEqual(added.slice(0, 2), [{ Response: { SelectAdvance: 'Storage' } }, { Response: { SelectAdvance: 'Philosophy' } }]);
  let replay = before;
  for (const action of added) if (action !== 'StartTurn') replay = apply(replay, action);
  assert.deepEqual(JSON.parse(replay).players, JSON.parse(after).players);
});

test('forged, stale, active-player and spectator queues are rejected', () => {
  const raw = research();
  const offer = view(raw, 0).earlyChoices[0];
  for (const [player, key, response] of [
    [0, offer.key, { SelectAdvance: 'SteelWeapons' }],
    [0, 'old-window', offer.options[0].response],
    [1, offer.key, offer.options[0].response],
    [99, offer.key, offer.options[0].response],
  ] as const) assert.throws(() => queue(raw, player, key, response));
});

test('a queued raze invalidated by a board change asks again instead of choosing another city', () => {
  let raw = fixture('status_phase/raze_city');
  const offer = view(raw, 1).earlyChoices[0];
  const pick = offer.options.find((o: any) => o.response.SelectPositions.length);
  assert.ok(pick);
  raw = queue(raw, 1, offer.key, pick.response);
  const changed = JSON.parse(raw);
  const city = changed.players[1].cities.find((c: any) => c.position === pick.response.SelectPositions[0]);
  city.city_pieces = { temple: 1 };
  raw = apply(JSON.stringify(changed), { Response: { SelectPositions: [] } }, 0);
  assert.ok(JSON.parse(raw).players[1].cities.some((c: any) => c.position === city.position));
  assert.equal(JSON.parse(raw).early_choices, undefined);
});

function person() {
  const g = JSON.parse(fixture('incidents/pirates_spawn'));
  g.incidents_left = [55];
  g.players[1].resources = { food: 2, culture_tokens: 4 };
  let raw = JSON.stringify(g);
  for (const response of [{ SelectAdvance: 'Storage' }, { SelectPositions: ['A2'] }, { SelectPositions: ['D1'] }, { Payment: [{ food: 1 }] }]) raw = apply(raw, { Response: response });
  return raw;
}

test('Great Person preacceptance respects priority and waits through the recipient pirate payment', () => {
  const raw = person();
  const offer = view(raw, 1).earlyChoices[0];
  assert.ok(offer);
  const queued = queue(raw, 1, offer.key, { Payment: [{ culture_tokens: 2 }] });
  const passed = apply(queued, { Response: { Payment: [{}] } }, 0);
  assert.equal(engine.currentPlayer(passed), 1);
  assert.ok(JSON.parse(passed).events.at(-1).handler.request.Payment[0].name.includes('pirates'));
  assert.ok(!(JSON.parse(passed).players[1].action_cards ?? []).includes(155));
  const after = apply(passed, { Response: { Payment: [{ food: 1 }] } }, 1);
  assert.ok(JSON.parse(after).players[1].action_cards.includes(155));
  assert.equal(JSON.parse(after).players[1].resources.culture_tokens, 2);
});

test('an active player can cancel a saved advance while answering a pirate raid, then chooses normally', () => {
  const g = JSON.parse(fixture('incidents/pirates_spawn'));
  g.incidents_left = [55];
  g.players[1].resources = { food: 2, culture_tokens: 4 };
  let raw = JSON.stringify(g);
  const early = view(raw, 1).earlyChoices.find((offer: any) => offer.key.endsWith('/advance'));
  assert.ok(early);
  raw = queue(raw, 1, early.key, { SelectAdvance: 'Math' });
  for (const response of [
    { SelectAdvance: 'Storage' },
    { SelectPositions: ['A2'] },
    { SelectPositions: ['D1'] },
    { Payment: [{ food: 1 }] },
    { Payment: [{}] },
  ]) raw = apply(raw, { Response: response }, 0);
  assert.equal(engine.currentPlayer(raw), 1);
  assert.equal(JSON.parse(raw).events.at(-1).handler.request.Payment[0].name, 'Pay 1 Resource or token to bribe the pirates');
  assert.deepEqual(JSON.parse(raw).early_choices, [{ player: 1, key: early.key, response: { SelectAdvance: 'Math' } }]);

  const before = JSON.parse(raw);
  const visible = view(raw, 1).earlyChoices.find((offer: any) => offer.key === early.key);
  assert.deepEqual(visible.selected, { SelectAdvance: 'Math' }, 'saved choice remains visible during the active response');
  assert.equal(visible.cancelOnly, true);
  assert.deepEqual(visible.options.map((option: any) => option.response), [{ SelectAdvance: 'Math' }], 'active view is cancel-only');
  const activeView = view(raw, 1);
  assert.ok(activeView.advances.every((advance: any) => advance.action === null && advance.payments.every((payment: any) => payment.action === null)), 'no new advance action is offered while cancelling');
  assert.equal(view(raw, 0).earlyChoices.find((offer: any) => offer.key === early.key)?.selected ?? null, null, 'choice stays private');
  const command = JSON.stringify({ QueueChoice: { key: early.key, response: null } });
  assert.equal(engine.canMoveOutOfTurn(raw, command, 1), true);
  assert.equal(engine.canMoveOutOfTurn(raw, JSON.stringify({ QueueChoice: { key: early.key, response: { SelectAdvance: 'Storage' } } }), 1), false, 'active player cannot edit in a new commitment');
  raw = queue(raw, 1, early.key, null);
  const cancelled = JSON.parse(raw);
  assert.equal(engine.isLiveUpdate(raw), true);
  assert.equal(engine.currentPlayer(raw), 1);
  assert.equal(cancelled.events.at(-1).handler.request.Payment[0].name, 'Pay 1 Resource or token to bribe the pirates', 'cancellation does not answer the raid');
  assert.equal(cancelled.early_choices, undefined);
  assert.deepEqual(cancelled.players, before.players);
  assert.deepEqual(cancelled.log, before.log);
  assert.equal(view(raw, 1).earlyChoices.some((offer: any) => offer.key === early.key), false);
  assert.throws(() => queue(raw, 1, early.key, null), 'clearing an absent choice is not authorization to queue');

  raw = apply(raw, { Response: { Payment: [{ food: 1 }] } }, 1);
  raw = apply(raw, { Response: { Payment: [{}] } }, 1);
  assert.equal(engine.currentPlayer(raw), 1);
  assert.equal(JSON.parse(raw).events.at(-1).event_type.StatusPhase, 'FreeAdvance');
  const request = JSON.parse(raw).events.at(-1).handler.request.SelectAdvance;
  assert.ok(request.choices.includes('Storage'), 'the normal free-advance prompt remains available');
  assert.ok(!JSON.parse(raw).players[1].advances.includes('Math'), 'cancelling never grants the old advance');
  const prompt = view(raw, 1);
  assert.ok(prompt.earlyChoices.every((offer: any) => !offer.cancelOnly));
  assert.ok(prompt.advances.some((advance: any) => advance.action?.Response?.SelectAdvance === 'Storage'), 'the actual prompt keeps its normal Response action');
  raw = apply(raw, { Response: { SelectAdvance: 'Storage' } }, 1);
  assert.ok(JSON.parse(raw).players[1].advances.includes('Storage'));
  assert.ok(!JSON.parse(raw).players[1].advances.includes('Math'));
});

test('Great Person claimed by earlier player expires conditional offers without charging others', () => {
  const raw = person();
  const offer = view(raw, 1).earlyChoices[0];
  const queued = queue(raw, 1, offer.key, { Payment: [{ culture_tokens: 2 }] });
  let after = apply(queued, { Response: { Payment: [{ culture_tokens: 1 }] } }, 0);
  after = apply(after, { Response: { Payment: [{ food: 1 }] } }, 1);
  assert.equal(JSON.parse(after).players[1].resources.culture_tokens, 4);
  assert.ok(JSON.parse(after).players[0].action_cards.includes(155));
  assert.equal(JSON.parse(after).early_choices, undefined);
});

test('early objective choices stay private and complete only when that player is reached', () => {
  const g = JSON.parse(fixture('objective_cards/status_phase/standing_army'));
  g.players[1].objective_cards = [13];
  g.players[1].resources.wood = 7;
  let raw = apply(JSON.stringify(g), { Playing: 'EndTurn' }, 1);
  const offer = view(raw, 1).earlyChoices.find((o: any) => o.title === 'Wood Supplies');
  assert.ok(offer, 'other player can queue a qualifying status objective');
  const pick = offer.options.find((o: any) => o.response.SelectHandCards.length);
  for (const other of view(raw, 1).earlyChoices.filter((o: any) => o.key.includes(':objective:'))) {
    raw = queue(raw, 1, other.key, other.key === offer.key ? pick.response : { SelectHandCards: [] });
  }
  assert.ok(!JSON.parse(raw).players[1].completed_objectives?.length);
  for (let i = 0; i < 3 && engine.currentPlayer(raw) === 0; i++) {
    if (!JSON.parse(raw).events.at(-1)?.handler?.request.SelectHandCards) break;
    raw = apply(raw, { Response: { SelectHandCards: [] } }, 0);
  }
  assert.ok(JSON.parse(raw).players[1].completed_objectives.some((o: any) => o.name === 'Wood Supplies'));
});

test('objectives can be queued before status, replace the other side, and expire when no longer met', () => {
  const g = JSON.parse(fixture('objective_cards/status_phase/standing_army'));
  g.players[1].objective_cards = [13];
  g.players[1].resources.wood = 7;
  const before = JSON.stringify(g);
  const offers = view(before, 1).earlyChoices;
  const wood = offers.find((o: any) => o.title === 'Wood Supplies');
  assert.ok(wood, 'objective is available before ending the turn');
  const response = { SelectHandCards: [{ ObjectiveCard: 13 }] };
  const queued = queue(before, 1, wood.key, response);
  assert.equal(JSON.parse(queued).early_choices.length, 1);
  const other = offers.find((o: any) => o.key !== wood.key && o.options.some((v: any) => JSON.stringify(v.response) === JSON.stringify(response)));
  if (other) {
    const replaced = queue(queued, 1, other.key, response);
    assert.equal(JSON.parse(replaced).early_choices.length, 1);
    assert.equal(JSON.parse(replaced).early_choices[0].key, other.key);
  }
  const changed = JSON.parse(queued);
  changed.players[1].resources.wood = 0;
  const after = apply(JSON.stringify(changed), { Playing: 'EndTurn' }, 1);
  assert.ok(!(JSON.parse(after).early_choices ?? []).some((c: any) => c.key === wood.key));
});

test('a pre-status objective queue resolves only at that player’s objective check', () => {
  const g = JSON.parse(fixture('objective_cards/status_phase/standing_army'));
  g.players[1].objective_cards = [13];
  g.players[1].resources.wood = 7;
  let raw = JSON.stringify(g);
  for (const offer of view(raw, 1).earlyChoices) {
    raw = queue(raw, 1, offer.key, offer.title === 'Wood Supplies'
      ? { SelectHandCards: [{ ObjectiveCard: 13 }] } : { SelectHandCards: [] });
  }
  raw = apply(raw, { Playing: 'EndTurn' }, 1);
  assert.ok(!JSON.parse(raw).players[1].completed_objectives?.length);
  for (let i = 0; i < 3 && engine.currentPlayer(raw) === 0; i++) {
    if (!JSON.parse(raw).events.at(-1)?.handler?.request.SelectHandCards) break;
    raw = apply(raw, { Response: { SelectHandCards: [] } }, 0);
  }
  assert.ok(JSON.parse(raw).players[1].completed_objectives.some((o: any) => o.name === 'Wood Supplies'));
});

function governmentQueueSetup() {
  const g = JSON.parse(fixture('status_phase/change_government'));
  g.players[1].advances = [...g.players[0].advances];
  g.players[0].resources.mood_tokens = 6;
  return apply(JSON.stringify(g), {Response:{SelectPositions:[]}});
}

test('first player can be queued during government choices and resolves only for the actual chooser', () => {
  const before = governmentQueueSetup();
  const offer = view(before, 1).earlyChoices.find((o: any) => o.key.endsWith(':first'));
  assert.ok(offer);
  let state = queue(before, 1, offer.key, {SelectPlayer:1});
  state = engine.setPlayerSettings(state, 1, {keepGovernment:true});
  state = apply(state, {Response:{Payment:[{}]}});
  assert.equal(JSON.parse(state).starting_player_index, 1);
  assert.equal(JSON.parse(state).early_choices, undefined);
});

test('a changed first-player chooser does not consume another player’s queued selection', () => {
  const before = governmentQueueSetup();
  const offer = view(before, 1).earlyChoices.find((o:any) => o.key.endsWith(':first'));
  let state = queue(before,1,offer.key,{SelectPlayer:1});
  const g = JSON.parse(state);
  g.players[1].resources.mood_tokens = 5;
  state = engine.setPlayerSettings(JSON.stringify(g), 1, {keepGovernment:true});
  state = apply(state,{Response:{Payment:[{}]}});
  assert.equal(engine.currentPlayer(state),0);
  assert.deepEqual(JSON.parse(state).events.at(-1).handler.request.SelectPlayer.choices, [0,1]);
  assert.equal(JSON.parse(state).starting_player_index, 0);
});

test('first-player queue is visible only to the current eligible chooser, including ties', () => {
  const g = JSON.parse(governmentQueueSetup());
  const hasOffer = () => view(JSON.stringify(g), 1).earlyChoices.some((o: any) => o.key.endsWith(':first'));
  assert.equal(hasOffer(), true); // Greece: 14 tokens, Rome: 13.
  g.players[1].resources.mood_tokens = 6;
  assert.equal(hasOffer(), false); // Tie goes to Rome, first in turn order.
  g.players[1].resources.mood_tokens = 5;
  assert.equal(hasOffer(), false);
});

test('keep-government preference skips the optional payment without changing advances or resources', () => {
  const before = governmentQueueSetup();
  const queued = engine.setPlayerSettings(before, 1, {keepGovernment:true});
  const after = apply(queued, {Response:{Payment:[{}]}});
  const p = JSON.parse(after).players[1];
  assert.deepEqual(p.advances, JSON.parse(before).players[1].advances);
  assert.deepEqual(p.resources, JSON.parse(before).players[1].resources);
  assert.ok(JSON.parse(after).events.at(-1).handler.request.SelectPlayer);
  assert.ok(!view(before,1).earlyChoices.some((o:any) => o.key.endsWith('/government')));
});

test('disabling keep-government restores the normal payment prompt', () => {
  let state = engine.setPlayerSettings(governmentQueueSetup(),1,{keepGovernment:true});
  state = engine.setPlayerSettings(state,1,{keepGovernment:false});
  state = apply(state,{Response:{Payment:[{}]}});
  assert.equal(engine.currentPlayer(state),1);
  assert.equal(JSON.parse(state).events.at(-1).handler.request.Payment[0].name,'Pay to change government');
});

test('free research can be queued after round three and survives entry into status phase', () => {
  const before = fixture('status_phase/free_advance');
  // Player 1 went first and has finished; player 0 is taking the last turn.
  assert.equal(JSON.parse(before).starting_player_index, 1);
  assert.equal(engine.currentPlayer(before), 0);
  const offer = view(before, 1).earlyChoices.find((o: any) => o.key.endsWith('/advance'));
  assert.ok(offer);
  assert.ok(!view(before, 0).earlyChoices.some((o: any) => o.key.endsWith('/advance')));
  const response = { SelectAdvance: 'Storage' };
  assert.ok(offer.options.some((o: any) => o.response.SelectAdvance === 'Storage'));
  const queued = queue(before, 1, offer.key, response);
  assert.deepEqual(JSON.parse(queued).players, JSON.parse(before).players);
  assert.deepEqual(view(queued, 1).earlyChoices.find((o: any) => o.key === offer.key).selected, response);
  assert.equal(JSON.parse(engine.stripSecret(queued, 0)).early_choices, undefined);
  const after = apply(queued, { Playing: 'EndTurn' }, 0);
  assert.ok(JSON.parse(after).players[1].advances.includes('Storage'));
  assert.equal(engine.currentPlayer(after), 0);
  assert.equal(JSON.parse(after).early_choices, undefined);
});

test('round-three research is absent before finishing, in earlier rounds and in the final age', () => {
  for (const changes of [{ round: 2 }, { age: 6 }, { current_player_index: 1 }]) {
    const game = { ...JSON.parse(fixture('status_phase/free_advance')), ...changes };
    assert.ok(!view(JSON.stringify(game), 1).earlyChoices.some((o: any) => o.key.endsWith('/advance')));
  }
});

test('an invalid pre-status research choice asks again instead of granting another advance', () => {
  let raw = fixture('status_phase/free_advance');
  const offer = view(raw, 1).earlyChoices.find((o: any) => o.key.endsWith('/advance'));
  raw = queue(raw, 1, offer.key, { SelectAdvance: 'Storage' });
  const changed = JSON.parse(raw);
  changed.players[1].advances.push('Storage');
  const after = apply(JSON.stringify(changed), { Playing: 'EndTurn' }, 0);
  assert.equal(engine.currentPlayer(after), 1);
  assert.equal(JSON.parse(after).early_choices, undefined);
  assert.equal(JSON.parse(after).players[1].advances.filter((a: string) => a === 'Storage').length, 1);
});

test('previously saved status-phase research keys still resolve', () => {
  const raw = research(), game = JSON.parse(raw);
  game.early_choices = [{
    player: 0, key: `${game.age}:${game.round}:0:status:FreeAdvance/advance`,
    response: { SelectAdvance: 'Philosophy' },
  }];
  const restored = JSON.stringify(game);
  assert.deepEqual(view(restored, 0).earlyChoices.find((o: any) => o.key.endsWith('/advance')).selected,
    { SelectAdvance: 'Philosophy' });
  const after = apply(restored, { Response: { SelectAdvance: 'Storage' } }, 1);
  assert.ok(JSON.parse(after).players[0].advances.includes('Philosophy'));
  assert.equal(JSON.parse(after).early_choices, undefined);
});

function shorter() {
  const game = JSON.parse(fixture('status_phase/free_advance'));
  game.options = { ...game.options, length: 'Shorter' };
  return JSON.stringify(game);
}
const advances = (raw: string, player: number) => view(raw, player).earlyChoices.filter((o: any) => o.key.endsWith('/advance'));
const pickAdvance = (raw: string, player: number, second: boolean, advance: string | null) => {
  const offer = advances(raw, player).find((o: any) => o.key.endsWith('/second/advance') === second);
  assert.ok(offer, `${second ? 'second' : 'first'} slot is available`);
  return queue(raw, player, offer.key, advance ? { SelectAdvance: advance } : null);
};

test('Shorter exposes two private independent slots only in the nonfinal pre-status window', () => {
  const raw = shorter();
  const offers = advances(raw, 1);
  assert.deepEqual(offers.map((o: any) => o.title), ['First free advance', 'Second free advance']);
  assert.equal(offers[0].key, '2:status/advance');
  assert.equal(offers[1].key, '2:status/second/advance');
  for (const changes of [{ age: 4 }, { round: 2 }, { current_player_index: 1 }]) {
    assert.equal(advances(JSON.stringify({ ...JSON.parse(raw), ...changes }), 1).length, 0);
  }
  assert.equal(advances(fixture('status_phase/free_advance'), 1).length, 1);
  let saved = pickAdvance(raw, 1, false, 'Math');
  saved = pickAdvance(saved, 1, true, 'Medicine');
  assert.deepEqual(JSON.parse(saved).players, JSON.parse(raw).players, 'planning runs no advance effects');
  assert.deepEqual(JSON.parse(saved).log, JSON.parse(raw).log);
  assert.equal(engine.currentPlayer(saved), 0);
  assert.equal(JSON.parse(saved).early_choices.length, 2);
  assert.equal(JSON.parse(engine.stripSecret(saved, 0)).early_choices, undefined);
  assert.equal(JSON.parse(engine.stripSecret(saved, undefined)).early_choices, undefined);
  assert.deepEqual(advances(saved, 1).map((o: any) => o.selected), [{ SelectAdvance: 'Math' }, { SelectAdvance: 'Medicine' }]);
});

test('second-slot dependencies use hypothetical first ownership and invalidate only affected plans on edit or clear', () => {
  const before = shorter();
  assert.throws(() => pickAdvance(before, 1, true, 'Medicine'));
  let saved = pickAdvance(before, 1, false, 'Math');
  assert.throws(() => pickAdvance(saved, 1, true, 'Math'), 'cannot research the first advance twice');
  saved = pickAdvance(saved, 1, true, 'Medicine');
  for (const first of ['Storage', null]) {
    const edited = pickAdvance(saved, 1, false, first);
    assert.equal(advances(edited, 1)[1].selected, null);
    assert.ok(!advances(edited, 1)[1].options.some((o: any) => o.response.SelectAdvance === 'Medicine'));
  }
  saved = pickAdvance(saved, 1, true, 'Irrigation');
  const independent = pickAdvance(saved, 1, false, null);
  assert.deepEqual(advances(independent, 1)[1].selected, { SelectAdvance: 'Irrigation' });
  const cleared = pickAdvance(saved, 1, true, null);
  assert.deepEqual(advances(cleared, 1)[0].selected, { SelectAdvance: 'Math' });
});

test('Shorter queued advances resolve in two full passes, surviving save/load and first-pass expiry', () => {
  const before = shorter();
  let saved = pickAdvance(before, 1, false, 'Math');
  saved = pickAdvance(saved, 1, true, 'Medicine');
  let raw = apply(saved, { Playing: 'EndTurn' }, 0);
  assert.equal(engine.currentPlayer(raw), 0);
  assert.ok(JSON.parse(raw).players[1].advances.includes('Math'));
  assert.ok(!JSON.parse(raw).players[1].advances.includes('Medicine'));
  assert.deepEqual(JSON.parse(raw).early_choices.map((c: any) => c.key), ['2:status/second/advance']);
  assert.deepEqual(advances(raw, 1).map((o: any) => o.title), ['Second free advance']);
  const firstTokens = JSON.parse(raw).players[1].incident_tokens;
  raw = apply(JSON.stringify(JSON.parse(raw)), { Response: { SelectAdvance: 'Philosophy' } }, 0);
  assert.equal(engine.currentPlayer(raw), 0);
  assert.equal(JSON.parse(raw).events[0].event_type.StatusPhase, 'SecondFreeAdvance');
  assert.ok(JSON.parse(raw).players[1].advances.includes('Medicine'));
  assert.equal(JSON.parse(raw).players[1].incident_tokens, firstTokens, 'second pass consumes no marker');
  assert.equal(JSON.parse(raw).early_choices, undefined);
  const added = actions(raw).slice(actions(before).length).map((a: any) => a.action);
  assert.deepEqual(added.filter((a: any) => a.Response?.SelectAdvance).map((a: any) => a.Response.SelectAdvance), ['Math', 'Philosophy', 'Medicine']);
  let replayed = before;
  for (const action of added) if (action !== 'StartTurn') replayed = apply(replayed, action);
  assert.deepEqual(JSON.parse(replayed).players, JSON.parse(raw).players);
});

test('second-slot actual request revalidation discards an invalid plan and leaves the normal prompt', () => {
  let raw = pickAdvance(shorter(), 1, false, 'Math');
  raw = pickAdvance(raw, 1, true, 'Medicine');
  raw = apply(raw, { Playing: 'EndTurn' }, 0);
  const changed = JSON.parse(raw);
  changed.players[1].advances = changed.players[1].advances.filter((a: string) => a !== 'Math');
  raw = apply(JSON.stringify(changed), { Response: { SelectAdvance: 'Philosophy' } }, 0);
  assert.equal(engine.currentPlayer(raw), 1);
  assert.equal(JSON.parse(raw).early_choices, undefined);
  assert.ok(!JSON.parse(raw).players[1].advances.includes('Medicine'));
  assert.ok(JSON.parse(raw).events.at(-1).handler.request.SelectAdvance);
  assert.ok(!JSON.parse(raw).events.at(-1).handler.request.SelectAdvance.choices.includes('Medicine'));
});

test('second-only queue views never warn of an event and legacy first aliases do not replace second slots', () => {
  let raw = shorter();
  const g = JSON.parse(raw);
  g.early_choices = [{ player: 1, key: '2:3:0:status:FreeAdvance/advance', response: { SelectAdvance: 'Math' } }];
  raw = pickAdvance(JSON.stringify(g), 1, true, 'Medicine');
  raw = queue(raw, 1, '2:3:0:status:FreeAdvance/advance', { SelectAdvance: 'Math' });
  assert.deepEqual(JSON.parse(raw).early_choices.map((c: any) => c.key).sort(), ['2:status/advance', '2:status/second/advance']);
  raw = apply(raw, { Playing: 'EndTurn' }, 0);
  const pending = JSON.parse(raw);
  pending.players[1].incident_tokens = 1;
  const second = view(JSON.stringify(pending), 1);
  assert.equal(second.earlyChoices.filter((o: any) => o.key.endsWith('/advance')).length, 1);
  assert.ok(second.advances.some((a: any) => a.action?.QueueChoice?.key === '2:status/second/advance'));
  assert.ok(second.advances.every((a: any) => !a.triggersEvent));
});

test('full and historical replay retain dependent second queues only in the matching window', async () => {
  let raw = await engine.init(2, [], { length: 'Shorter' }, 'early-queue-replay', {});
  for (let turn = 0; turn < 5; turn++) raw = apply(raw, { Playing: 'EndTurn' });
  const player = 1 - engine.currentPlayer(raw);
  raw = pickAdvance(raw, player, false, 'Math');
  raw = pickAdvance(raw, player, true, 'Medicine');
  const cursor = engine.logLength(raw);
  const replayed = engine.replay(raw, {});
  assert.deepEqual(JSON.parse(replayed).early_choices, JSON.parse(raw).early_choices);
  // Add a recorded action without leaving the pre-status window, then rewind.
  const after = apply(raw, { Playing: { Advance: { advance: 'Storage', payment: { food: 2 } } } });
  const historical = engine.replay(after, { to: cursor });
  assert.deepEqual(JSON.parse(historical).early_choices, JSON.parse(raw).early_choices);
  const tooEarly = engine.replay(after, { to: cursor - 2 });
  assert.equal(JSON.parse(tooEarly).early_choices, undefined);
});

test('historical replay retains the active first-pass player’s independent second advance', async () => {
  let raw = await engine.init(2, [], { length: 'Shorter' }, 'early-queue-active-replay', {});
  for (let turn = 0; turn < 5; turn++) raw = apply(raw, { Playing: 'EndTurn' });
  const player = 1 - engine.currentPlayer(raw);
  raw = pickAdvance(raw, player, true, 'Irrigation');
  raw = apply(raw, { Playing: 'EndTurn' });
  assert.equal(engine.currentPlayer(raw), player);
  assert.equal(JSON.parse(raw).events[0].event_type.StatusPhase, 'FreeAdvance');
  const cursor = engine.logLength(raw);
  const expected = JSON.parse(raw).early_choices;
  assert.deepEqual(expected.map((choice: any) => choice.key), ['1:status/second/advance']);
  const after = apply(raw, { Response: { SelectAdvance: 'Math' } }, player);
  const historical = engine.replay(after, { to: cursor });
  assert.equal(engine.currentPlayer(historical), player);
  assert.deepEqual(JSON.parse(historical).early_choices, expected);
  let continued = apply(historical, { Response: { SelectAdvance: 'Math' } }, player);
  continued = apply(continued, { Response: { SelectAdvance: 'Storage' } });
  assert.ok(JSON.parse(continued).players[player].advances.includes('Irrigation'));
  assert.equal(JSON.parse(continued).early_choices, undefined);
});
