import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { shipConversionDecision } from './decision-controls.ts';
import type { Decision } from './types.ts';

// Run against the checked-in WASM bridge, not a model of the conversion rules.
const engine = createRequire(import.meta.url)(process.env.CLASH_TEST_ENGINE ?? '../.engine/server.js');
const fixture = () => {
  const game = JSON.parse(readFileSync(
    new URL('../../server/tests/test_games/civilizations/vikings/ship_construction.json', import.meta.url),
    'utf8',
  ));
  // Round 6 crosses a status-phase Free Advance during the real turn cycle below.
  game.round = 2;
  return game;
};
const move = (raw: string, action: unknown, seat = 0): string =>
  engine.tryMove(raw, JSON.stringify(action), seat);
const view = (raw: string, seat = 0) => JSON.parse(engine.webView(engine.stripSecret(raw, seat), seat));
const unit = (raw: string, id: number) => JSON.parse(raw).players[0].units.find((u: { id: number }) => u.id === id);
const sail = (raw: string, ids: number[], destination: string) =>
  move(raw, { Movement: { Move: { units: ids, destination, payment: {} } } });
const chooseSettlers = (raw: string, ids: number[]) => move(raw, { Response: { SelectUnits: ids } });

function assertConversion(raw: string, ids: number[], min: number, max: number): Decision {
  const decision: Decision = view(raw).decision;
  assert.ok(decision, 'ship landing should request a conversion');
  assert.equal(shipConversionDecision(decision), true);
  assert.deepEqual(decision.origin, { SpecialAdvance: 'ShipConstruction' });
  assert.deepEqual(decision.fields, []);
  assert.equal(decision.min, min);
  assert.equal(decision.max, max);
  assert.deepEqual(decision.options.map((o) => o.value), ids);
  assert.deepEqual(decision.options.map((o) => o.mapTarget), ids.map((id) => ({
    kind: 'unit', player: 0, unit: id, unitType: 'Ship',
  })));
  return decision;
}

for (const original of ['Settler', 'Infantry'] as const) {
  for (const result of ['Settler', 'Infantry'] as const) {
    test(`${original} sails as Ship and returns to land as ${result}, regardless of origin`, () => {
      const game = fixture();
      const id = original === 'Settler' ? 3 : 4;
      let raw = JSON.stringify(game);
      raw = sail(raw, [id], 'D2');
      assert.equal(unit(raw, id).unit_type, 'Ship');
      assert.equal(unit(raw, id).position, 'D2');
      // A unit that moved this turn cannot move again; use actual turn actions.
      raw = move(raw, { Movement: 'Stop' });
      raw = move(raw, { Playing: 'EndTurn' });
      raw = move(raw, { Playing: 'EndTurn' }, 1);
      assert.equal(engine.currentPlayer(raw), 0);
      raw = sail(raw, [id], 'C2');
      assertConversion(raw, [id], 0, 1);
      raw = chooseSettlers(raw, result === 'Settler' ? [id] : []);
      assert.equal(unit(raw, id).unit_type, result);
      assert.equal(unit(raw, id).position, 'C2');
      assert.equal(view(raw).decision, null);
    });
  }
}

test('a ship built as a ship has the same Settler/Infantry choice (no original-type provenance)', () => {
  const game = fixture();
  game.players[0].units.push({ id: 9, position: 'D2', unit_type: 'Ship' });
  const landed = sail(JSON.stringify(game), [9], 'C2');
  assertConversion(landed, [9], 0, 1);
  for (const [chosen, expected] of [[[9], 'Settler'], [[], 'Infantry']] as const) {
    const result = chooseSettlers(landed, [...chosen]);
    assert.equal(unit(result, 9).unit_type, expected);
    assert.equal(view(result).decision, null);
  }
});

test('finite Settler supply limits selection but does not forbid Infantry', () => {
  const game = fixture();
  game.players[0].units.push(
    { id: 8, position: 'D2', unit_type: 'Ship' },
    { id: 9, position: 'D2', unit_type: 'Ship' },
  );
  // Two settlers already on the map, one held: only one more Settler piece is available.
  game.players[0].held_units = { settlers: 1 };
  const landed = sail(JSON.stringify(game), [8, 9], 'C2');
  assertConversion(landed, [8, 9], 0, 1);
  const infantry = chooseSettlers(landed, []);
  assert.deepEqual([unit(infantry, 8).unit_type, unit(infantry, 9).unit_type], ['Infantry', 'Infantry']);
  const mixed = chooseSettlers(landed, [9]);
  assert.deepEqual([unit(mixed, 8).unit_type, unit(mixed, 9).unit_type], ['Infantry', 'Settler']);
  assert.equal(view(landed).decision.max, 1, 'cannot use a fifth Settler piece');
});

test('finite Infantry supply requires at least one Settler, independent of ship origin', () => {
  const game = fixture();
  game.players[0].units.push(
    { id: 8, position: 'D2', unit_type: 'Ship' },
    { id: 9, position: 'D2', unit_type: 'Ship' },
  );
  // Two Infantry on the map plus thirteen held: only one Infantry piece is available.
  game.players[0].held_units = { infantry: 13 };
  const landed = sail(JSON.stringify(game), [8, 9], 'C2');
  assertConversion(landed, [8, 9], 1, 2);
  assert.equal(view(landed).decision.min, 1, 'cannot use two more Infantry pieces');
  const mixed = chooseSettlers(landed, [8]);
  assert.deepEqual([unit(mixed, 8).unit_type, unit(mixed, 9).unit_type], ['Settler', 'Infantry']);
});

test('a crowded landing hex requires settlers to keep the four-army stack cap', () => {
  const game = fixture();
  game.players[0].units.push(
    { id: 8, position: 'D2', unit_type: 'Ship' },
    { id: 9, position: 'D2', unit_type: 'Ship' },
    ...[10, 11, 12].map((id) => ({ id, position: 'C2', unit_type: 'Infantry' })),
  );
  game.players[0].next_unit_id = 13;
  const landed = sail(JSON.stringify(game), [8, 9], 'C2');
  assertConversion(landed, [8, 9], 1, 2);
  assert.equal(view(landed).decision.min, 1, 'fifth army cannot join the stack');
  const mixed = chooseSettlers(landed, [9]);
  assert.deepEqual([unit(mixed, 8).unit_type, unit(mixed, 9).unit_type], ['Infantry', 'Settler']);
  assert.equal(JSON.parse(mixed).players[0].units.filter(
    (u: { position: string; unit_type: string }) => u.position === 'C2' && u.unit_type === 'Infantry',
  ).length, 4);
});

test('exhausted Infantry pieces or a full army stack automatically resolve a ship to Settler', () => {
  for (const constraint of ['supply', 'stack'] as const) {
    const game = fixture();
    game.players[0].units.push({ id: 9, position: 'D2', unit_type: 'Ship' });
    if (constraint === 'supply') {
      // Two Infantry on the map, fourteen held: all sixteen pieces are occupied.
      game.players[0].held_units = { infantry: 14 };
    } else {
      game.players[0].units.push(...[10, 11, 12, 13].map((id) => (
        { id, position: 'C2', unit_type: 'Infantry' }
      )));
      game.players[0].next_unit_id = 14;
    }
    const landed = sail(JSON.stringify(game), [9], 'C2');
    assert.equal(view(landed).decision, null, `${constraint}: only one legal outcome needs no prompt`);
    assert.equal(unit(landed, 9).unit_type, 'Settler');
  }
});

test('conversion identification rejects other real unit choices and lookalike decisions', () => {
  const game = fixture();
  game.players[0].units.push({ id: 9, position: 'D2', unit_type: 'Ship' });
  const conversion = assertConversion(sail(JSON.stringify(game), [9], 'C2'), [9], 0, 1);
  const blackDeath = readFileSync(
    new URL('../../server/tests/test_games/incidents/pandemics/black_death.outcome.json', import.meta.url),
    'utf8',
  );
  assert.equal(shipConversionDecision(view(blackDeath).decision), false);
  assert.equal(shipConversionDecision(null), false);
  assert.equal(shipConversionDecision({ ...conversion, origin: { Ability: 'Move' } }), false);
  assert.equal(shipConversionDecision({ ...conversion, fields: [{ name: 'Cost' }] } as Decision), false);
  assert.equal(shipConversionDecision({ ...conversion, options: [] }), false);
  assert.equal(shipConversionDecision({ ...conversion, options: [{ ...conversion.options[0], mapTarget: {
    kind: 'unit', player: 0, unit: 9, unitType: 'Infantry',
  } }] }), false);
});
