import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';

// Exercise the real WASM view, query and move paths, not a copied stack formula.
const engine = createRequire(import.meta.url)(process.env.CLASH_TEST_ENGINE ?? '../.engine/server.js');

async function fixture(civilization = 'Rome', oldLeader = 'Caesar', infantry = 2) {
  let raw = await engine.init(2, [], { civilization: 'ChooseCivilization' }, `replace-stack-${civilization}`, {});
  for (const civ of [civilization, 'Greece'])
    raw = engine.tryMove(raw, JSON.stringify({ ChooseCivilization: civ }), engine.currentPlayer(raw));
  const game = JSON.parse(raw);
  const seat = game.players.findIndex((p: any) => p.civilization === civilization);
  game.current_player_index = seat;
  const player = game.players[seat];
  const city = player.cities[0].position;
  // Two buildings make a neutral city's recruitment capacity exactly three.
  player.cities[0].city_pieces = { market: seat, academy: seat };
  player.cities[0].mood_state = 'Neutral';
  player.resources = { food: 7, wood: 7, ore: 7, mood_tokens: 7, culture_tokens: 7, gold: 7 };
  const oldId = 40;
  player.units = [
    { id: oldId, position: city, unit_type: { Leader: oldLeader } },
    ...Array.from({ length: infantry }, (_, n) => ({ id: oldId + n + 1, position: city, unit_type: 'Infantry' })),
  ];
  player.next_unit_id = oldId + infantry + 1;
  player.recruited_leaders = [oldLeader];
  return { raw: JSON.stringify(game), seat, city, oldId };
}

function view(raw: string, seat: number) {
  return JSON.parse(engine.webView(engine.stripSecret(raw, seat), seat));
}
function quote(raw: string, seat: number, city: string, oldId: number, leader: string, infantry = 0) {
  return JSON.parse(engine.webQuery(engine.stripSecret(raw, seat), seat, JSON.stringify({
    kind: 'recruit', city, units: { leader, ...(infantry ? { infantry } : {}) }, replaced: [oldId],
  })));
}
function army(raw: string, seat: number, city: string) {
  return JSON.parse(raw).players[seat].units.filter((u: any) =>
    u.position === city && (u.unit_type === 'Infantry' || u.unit_type?.Leader));
}

test('local retiring leader gives stack credit in preview, query and executed mixed recruitment', async () => {
  const { raw, seat, city, oldId } = await fixture();
  const offers = view(raw, seat);
  assert.equal(offers.cities.find((c: any) => c.position === city).capacity, 3);
  assert.equal(offers.cityActions.find((c: any) => c.position === city).leaders.find((l: any) => l.id === 'Sulla').reason, null);
  assert.equal(army(raw, seat, city).length, 3);
  const offer = quote(raw, seat, city, oldId, 'Sulla', 1);
  assert.deepEqual(offer.action.Playing.Recruit.replaced_units, [oldId]);
  const after = engine.tryMove(raw, JSON.stringify(offer.action), seat);
  const deployed = army(after, seat, city);
  assert.equal(deployed.length, 4, 'retire one local leader before placing the two new army units');
  assert(!deployed.some((u: any) => u.id === oldId));
  assert.equal(deployed.filter((u: any) => u.unit_type?.Leader === 'Sulla').length, 1);
  assert.equal(deployed.filter((u: any) => u.unit_type === 'Infantry').length, 3);
  assert.deepEqual(JSON.parse(after).players[seat].recruited_leaders.sort(), ['Caesar', 'Sulla']);
});

test('five final non-Xerxes army units remain illegal; a remote retiring leader gives no local stack credit', async () => {
  const local = await fixture('Rome', 'Caesar', 3);
  assert.throws(() => quote(local.raw, local.seat, local.city, local.oldId, 'Sulla', 1), /Too many units in stack/);
  const remote = JSON.parse(local.raw);
  remote.players[local.seat].units.find((u: any) => u.id === local.oldId).position = 'A1';
  const remoteRaw = JSON.stringify(remote);
  assert.equal(army(remoteRaw, local.seat, local.city).length, 3);
  assert.throws(() => quote(remoteRaw, local.seat, local.city, local.oldId, 'Sulla', 2), /Too many units in stack/);
});

test('full four-army stack permits a leader-only replacement in the same city', async () => {
  const { raw, seat, city, oldId } = await fixture('Rome', 'Caesar', 3);
  const leader = view(raw, seat).cityActions.find((c: any) => c.position === city).leaders.find((l: any) => l.id === 'Sulla');
  assert.equal(leader.reason, null, 'the city offer must not disable the selectable leader');
  const offer = quote(raw, seat, city, oldId, 'Sulla');
  const after = engine.tryMove(raw, JSON.stringify(offer.action), seat);
  assert.equal(army(after, seat, city).length, 4);
  assert(!army(after, seat, city).some((u: any) => u.id === oldId));
});

test('incoming Xerxes enables five; outgoing Xerxes does not lend five-capacity to his replacement', async () => {
  const incoming = await fixture('Persia', 'Cyrus', 3);
  assert.equal(view(incoming.raw, incoming.seat).cityActions.find((c: any) => c.position === incoming.city)
    .leaders.find((l: any) => l.id === 'Xerxes').reason, null);
  const incomingQuote = quote(incoming.raw, incoming.seat, incoming.city, incoming.oldId, 'Xerxes', 1);
  const after = engine.tryMove(incoming.raw, JSON.stringify(incomingQuote.action), incoming.seat);
  assert.equal(army(after, incoming.seat, incoming.city).length, 5);
  assert.equal(army(after, incoming.seat, incoming.city).filter((u: any) => u.unit_type?.Leader === 'Xerxes').length, 1);
  const outgoing = await fixture('Persia', 'Xerxes', 4);
  assert.throws(() => quote(outgoing.raw, outgoing.seat, outgoing.city, outgoing.oldId, 'Cyrus'), /Too many units in stack/);
  const allowed = await fixture('Persia', 'Xerxes', 3);
  const swap = quote(allowed.raw, allowed.seat, allowed.city, allowed.oldId, 'Cyrus');
  assert.equal(army(engine.tryMove(allowed.raw, JSON.stringify(swap.action), allowed.seat), allowed.seat, allowed.city).length, 4);
});

test('leader replacement keeps Draft payment attribution accurate for mixed recruitment', async () => {
  const { raw, seat, city, oldId } = await fixture();
  const game = JSON.parse(raw);
  game.players[seat].advances.push('Tactics', 'Draft');
  for (const [payment, usesDraft] of [
    [{ food: 1, ore: 1, mood_tokens: 1, culture_tokens: 1 }, false],
    [{ mood_tokens: 2, culture_tokens: 1 }, true],
  ] as const) {
    const state = JSON.stringify(game);
    const offer = JSON.parse(engine.webQuery(engine.stripSecret(state, seat), seat, JSON.stringify({
      kind: 'recruit', city, units: { leader: 'Sulla', infantry: 1 }, replaced: [oldId], payment,
    })));
    const after = engine.tryMove(state, JSON.stringify(offer.action), seat);
    assert.equal(army(after, seat, city).length, 4);
    const actions = JSON.parse(after).log.flatMap((age: any) => age.rounds.flatMap((round: any) =>
      round.turns.flatMap((turn: any) => turn.actions)));
    assert.equal(actions.at(-1).items.some((item: any) => item.origin?.Advance === 'Draft'), usesDraft);
  }
});
