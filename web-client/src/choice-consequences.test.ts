import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';

const engine = createRequire(import.meta.url)('../.engine/server.js');
const npcs = JSON.parse(await engine.init(2, [], {}, 'choice-consequences', {})).players.slice(2);
const move = (game: any, action: unknown) =>
  JSON.parse(engine.tryMove(JSON.stringify(game), JSON.stringify(action), 0));
const view = (game: any, seat = 0) =>
  JSON.parse(engine.webView(engine.stripSecret(JSON.stringify(game), seat), seat));
function fixture(name: string) {
  const game = JSON.parse(
    readFileSync(new URL(`../../server/tests/test_games/${name}.json`, import.meta.url), 'utf8'),
  );
  game.players = [...game.players.slice(0, 2), ...structuredClone(npcs)];
  return game;
}
function guillotine() {
  const game = fixture('incidents/trojan/guillotine');
  // This older fixture predates tracking previously recruited leaders.
  game.players[0].recruited_leaders = ['Caesar'];
  return move(game, { Playing: { Advance: { advance: 'Storage', payment: { gold: 2 } } } });
}

test('Revolution explains that only the victory point choice prevents future leaders', () => {
  const decision = view(guillotine()).choiceDecision;
  assert.equal(decision.binary, true);
  assert.deepEqual(
    decision.choices.map((c: any) => c.name),
    ['Choose a new leader', 'Gain 2 victory points'],
  );
  assert.match(decision.choices[0].description, /Other unused leaders remain available/);
  assert.match(decision.choices[1].description, /cannot recruit leaders for the rest of the game/);
  assert.deepEqual(
    decision.choices.map((c: any) => c.action),
    [{ Response: { Bool: true } }, { Response: { Bool: false } }],
  );
});

for (const takeLeader of [false, true]) {
  test(`Revolution's ${takeLeader ? 'new leader' : 'victory points'} choice retains every leader with the correct reason`, () => {
    let game = guillotine();
    const choice = view(game).choiceDecision.choices[takeLeader ? 0 : 1];
    game = move(game, choice.action);
    if (takeLeader) game = move(game, { Response: { SelectUnitType: { Leader: 'Augustus' } } });
    assert.deepEqual(game.players[0].available_leaders ?? [], takeLeader ? ['Sulla'] : []);
    const reasons = Object.fromEntries(view(game).cityActions[0].leaders.map((l: any) => [l.id, l.reason]));
    assert.deepEqual(reasons, {
      Augustus: takeLeader ? 'Already on board at A1' : 'Unavailable after Revolution',
      Caesar: 'Killed or replaced · Cannot recruit again',
      Sulla: takeLeader ? null : 'Unavailable after Revolution',
    });
    // Permanent availability is also visible when inspecting another civilization.
    const publicLeaders = view(game, 1).players[0].civilizationLeaders;
    assert.deepEqual(Object.fromEntries(publicLeaders.map((l: any) => [l.id, l.reason])), reasons);
    const selected = game.players[0].units.find((u: any) => u.unit_type?.Leader === 'Augustus');
    assert.equal(!!selected, takeLeader);
    if (takeLeader) {
      // Reproduce the report after the replacement leader is lost and the game reloads.
      game.players[0].units = game.players[0].units.filter((u: any) => u !== selected);
      const reloaded = JSON.parse(JSON.stringify(game));
      const remaining = view(reloaded).cityActions[0].leaders.find((l: any) => l.id === 'Sulla');
      assert.equal(remaining.reason, null);
    }
  });
}


test('Revolution has no further effect when no unused leaders remain', () => {
  const game = fixture('incidents/trojan/guillotine');
  game.players[0].available_leaders = [];
  const beforePoints = game.players[0].special_victory_points ?? [];
  const after = move(game, { Playing: { Advance: { advance: 'Storage', payment: { gold: 2 } } } });
  assert.deepEqual(after.players[0].special_victory_points ?? [], beforePoints);
  assert(!after.players[0].units.some((u: any) => u.unit_type?.Leader));
  assert(!(after.events ?? []).some((e: any) => e.event_type.Incident?.incident_id === 43));
});

test('recruitment distinguishes a leader on the board, a previously used leader and an unused leader', () => {
  const game = fixture('incidents/trojan/guillotine');
  game.players[0].recruited_leaders = ['Caesar', 'Sulla'];
  game.players[0].available_leaders = ['Augustus'];
  game.players[0].cities[0].mood_state = 'Happy';
  const leaders = view(game).cityActions[0].leaders;
  assert.equal(leaders.length, 3);
  assert.equal(leaders.find((l: any) => l.id === 'Caesar').reason, 'Already on board at A1');
  assert.equal(
    leaders.find((l: any) => l.id === 'Sulla').reason,
    'Killed or replaced · Cannot recruit again',
  );
  assert.equal(leaders.find((l: any) => l.id === 'Augustus').reason, null);
  game.players[0].resources = {};
  const poor = view(game).cityActions[0].leaders;
  assert.equal(poor.find((l: any) => l.id === 'Augustus').reason, 'Not enough resources');
  assert.equal(poor.find((l: any) => l.id === 'Caesar').reason, 'Already on board at A1');
});

test('Great Athlete describes both conversion directions instead of treating No as skipping', () => {
  let game = fixture('incidents/great_persons/great_athlete');
  game = move(game, { Playing: { Advance: { advance: 'Storage', payment: { food: 2 } } } });
  game = move(game, { Response: { Payment: [{ culture_tokens: 1 }] } });
  game = move(game, { Playing: { ActionCard: 156 } });
  const decision = view(game).choiceDecision;
  assert.equal(decision.binary, true);
  assert.deepEqual(
    decision.choices.map((c: any) => c.name),
    ['Culture → mood tokens', 'Mood → culture tokens'],
  );
  for (const choice of decision.choices) {
    assert.match(choice.description, /Choose how many/);
    const after = move(game, choice.action);
    assert.ok(view(after).decision.fields.length, 'Either option leads to choosing an exchange amount');
  }
});

test('Great Engineer explains the cost of constructing and the consequence of skipping', () => {
  let game = fixture('incidents/great_persons/great_engineer');
  for (const action of [
    { Playing: { Advance: { advance: 'Storage', payment: { food: 2 } } } },
    { Response: { Payment: [{ culture_tokens: 1 }] } },
    { Playing: { ActionCard: 126 } },
    { Response: { SelectAdvance: 'Engineering' } },
  ])
    game = move(game, action);
  const decision = view(game).choiceDecision;
  assert.equal(decision.choices[0].name, 'Construct a building');
  assert.match(decision.choices[0].description, /normal resource cost/);
  assert.equal(decision.choices[1].name, 'Skip construction');
  assert.match(decision.choices[1].description, /Keep your resources/);
  const before = game.players[0].resources;
  const declined = move(game, decision.choices[1].action);
  assert.deepEqual(declined.players[0].resources, before);
  assert.ok(!declined.permanent_effects?.some((e: any) => e.Construct === 'GreatEngineer'));
  const accepted = move(game, decision.choices[0].action);
  assert.ok(accepted.permanent_effects.some((e: any) => e.Construct === 'GreatEngineer'));
});


test('Great People return to the event pile, never the Mausoleum action draw', () => {
  let game = fixture('incidents/great_persons/great_engineer');
  game = move(game, { Playing: { Advance: { advance: 'Storage', payment: { food: 2 } } } });
  assert.deepEqual(game.incidents_discarded, [26]);
  game = move(game, { Response: { Payment: [{ culture_tokens: 1 }] } });
  assert.deepEqual(game.incidents_discarded ?? [], [], 'claimed event leaves the event discard');
  assert.deepEqual(game.players[0].action_cards, [126]);
  const heldReshuffle = structuredClone(game);
  heldReshuffle.players[0].incident_tokens = 1;
  heldReshuffle.incidents_left = [];
  const whileHeld = move(heldReshuffle, view(heldReshuffle).advances.find((a: any) => a.id === 'Math').action);
  assert.deepEqual(whileHeld.players[0].action_cards, [126]);
  assert.ok(!whileHeld.incidents_left?.includes(26), 'event reshuffle cannot duplicate a held Great Person');
  assert.ok(!whileHeld.incidents_discarded?.includes(26));
  assert.ok(!whileHeld.events?.some((e: any) => e.event_type.Incident?.incident_id === 26));
  game = move(game, { Playing: { ActionCard: 126 } });
  game = move(game, { Response: { SelectAdvance: 'Engineering' } });
  game = move(game, view(game).choiceDecision.choices[1].action);
  assert.deepEqual(game.players[0].action_cards ?? [], []);
  assert.deepEqual(game.incidents_discarded, [26]);
  assert.deepEqual(game.action_cards_discarded ?? [], []);

  const reshuffle = structuredClone(game);
  reshuffle.players[0].incident_tokens = 1;
  reshuffle.incidents_left = [];
  const afterReshuffle = move(reshuffle, view(reshuffle).advances.find((a: any) => a.id === 'Math').action);
  const recycledCopies = (afterReshuffle.incidents_left ?? []).filter((id: number) => id === 26).length
    + (afterReshuffle.events ?? []).filter((e: any) => e.event_type.Incident?.incident_id === 26).length;
  assert.equal(recycledCopies, 1, 'event reshuffle returns exactly one Great Engineer to the deck or current event');
  assert.deepEqual(afterReshuffle.action_cards_discarded ?? [], []);
  assert.deepEqual(afterReshuffle.players[0].action_cards ?? [], []);

  game.players[0].cities[0].city_pieces ??= {};
  game.players[0].cities[0].city_pieces.wonders = ['GreatMausoleum'];
  game.players[0].incident_tokens = 3;
  // With no ordinary action discards, Writing draws normally without offering the Great Person.
  const emptyDiscard = structuredClone(game);
  emptyDiscard.action_cards_left = [4, 5];
  const drawn = move(emptyDiscard, view(emptyDiscard).advances.find((a: any) => a.id === 'Writing').action);
  assert.deepEqual(drawn.players[0].action_cards, [4]);
  assert.deepEqual(drawn.action_cards_left, [5]);
  assert.deepEqual(drawn.action_cards_discarded ?? [], []);
  assert.deepEqual(drawn.incidents_discarded, [26]);
  assert.equal(view(drawn).choiceDecision, null);

  for (const accept of [false, true]) {
    const actionDraw = structuredClone(game);
    actionDraw.action_cards_discarded = [3];
    actionDraw.action_cards_left = [4, 5];
    const pending = move(actionDraw, view(actionDraw).advances.find((a: any) => a.id === 'Writing').action);
    assert.match(JSON.stringify(pending.events), /Great Mausoleum/);
    const after = move(pending, { Response: { Bool: accept } });
    assert.deepEqual(after.players[0].action_cards, [accept ? 3 : 4]);
    assert.deepEqual(after.action_cards_discarded ?? [], accept ? [] : [3]);
    assert.deepEqual(after.action_cards_left, accept ? [4, 5] : [5]);
    assert.deepEqual(after.incidents_discarded, [26], 'action draw leaves the Great Person in the event discard');
  }

  // Recycling an event does offer the Great Person, but it must still be purchased.
  game.players[0].incident_tokens = 1;
  game = move(game, view(game).advances.find((a: any) => a.id === 'Math').action);
  assert.equal(view(game).choiceDecision.preview.name, 'Great Engineer');
  game = move(game, { Response: { Bool: true } });
  assert.deepEqual(game.players[0].action_cards ?? [], []);
  const culture = game.players[0].resources.culture_tokens;
  game = move(game, { Response: { Payment: [{ culture_tokens: 1 }] } });
  assert.equal(game.players[0].resources.culture_tokens, culture - 1);
  assert.deepEqual(game.players[0].action_cards, [126]);
  assert.deepEqual(game.action_cards_discarded ?? [], []);
  assert.deepEqual(game.incidents_discarded ?? [], []);
  assert.ok(!game.incidents_left?.includes(26));
});
