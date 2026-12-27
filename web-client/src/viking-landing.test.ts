import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { fingerprint, predictMove } from './prediction.ts';

// Exercise the real WASM movement, conversion, save and private-state paths.
const engine = createRequire(import.meta.url)(process.env.CLASH_TEST_ENGINE ?? '../.engine/server.js');
const move = (raw: string, action: unknown): string => engine.tryMove(raw, JSON.stringify(action), 0);
const travel = (raw: string, ids: number[], destination: string) =>
  move(raw, { Movement: { Move: { units: ids, destination, payment: {} } } });
const respond = (raw: string, settlers: number[]) => move(raw, { Response: { SelectUnits: settlers } });
const unit = (raw: string, id: number) => JSON.parse(raw).players[0].units.find((u: { id: number }) => u.id === id);
const restrictions = (raw: string, id: number): string[] => unit(raw, id).movement_restrictions ?? [];

function fixture(terrain: 'Forest' | 'Mountain' = 'Forest') {
  const game = JSON.parse(readFileSync(
    new URL('../../server/tests/test_games/civilizations/vikings/ship_construction.json', import.meta.url),
    'utf8',
  ));
  game.players[0].recruited_leaders = ['Ragnar'];
  game.players[0].units = [
    { id: 3, position: 'D2', unit_type: 'Ship' },
    { id: 4, position: 'D2', unit_type: { Leader: 'Ragnar' }, carrier_id: 3 },
    { id: 5, position: 'D2', unit_type: 'Infantry', carrier_id: 3 },
    // An untouched group keeps automatic conversions inside the Move action.
    { id: 6, position: 'D1', unit_type: 'Cavalry' },
  ];
  game.players[0].next_unit_id = 7;
  game.map.tiles.find((tile: [string, string]) => tile[0] === 'C2')[1] = terrain;
  return game;
}

const landing = (game = fixture()) => travel(JSON.stringify(game), [3], 'C2');
const assertLanded = (raw: string, converted: 'Infantry' | 'Settler', terrain: string) => {
  assert.deepEqual(JSON.parse(raw).players[0].units.map((u: { id: number }) => u.id), [3, 4, 5, 6]);
  assert.equal(unit(raw, 3).unit_type, converted);
  assert.deepEqual(unit(raw, 4).unit_type, { Leader: 'Ragnar' });
  assert.equal(unit(raw, 5).unit_type, 'Infantry');
  for (const id of [3, 4, 5]) {
    assert.equal(unit(raw, id).position, 'C2');
    assert.equal(unit(raw, id).carrier_id, undefined);
    assert.equal(restrictions(raw, id).includes(terrain), terrain !== 'Forest' || id !== 3 || converted === 'Infantry', `unit ${id}`);
  }
  assert.deepEqual(JSON.parse(raw).state.Movement.moved_units, [3, 4, 5]);
};

test('Forest landing blocks newly unloaded cargo in this Move, but permits peaceful moves after Stop', () => {
  const pending = landing();
  assert.deepEqual(JSON.parse(pending).events[0].handler.request.SelectUnits.choices, [3]);
  const resumed = respond(JSON.stringify(JSON.parse(pending)), []);
  assertLanded(resumed, 'Infantry', 'Forest');
  assert.equal(JSON.parse(resumed).state.Movement.movement_actions_left, 2);
  for (const id of [4, 5])
    assert.throws(() => travel(resumed, [id], 'D1'), /already moved/i, `cargo ${id} cannot move twice in one action`);
  const next = move(resumed, { Movement: 'Stop' });
  assert.throws(() => travel(next, [5], 'B2'), /forest movement attack restriction/i);
  assert.equal(unit(travel(next, [5], 'D1'), 5).position, 'D1', 'Forest does not stop a later peaceful move');
});

test('Mountain landing restricts converted units and unloaded cargo, even in a later Move action', () => {
  const resumed = respond(landing(fixture('Mountain')), [3]);
  assertLanded(resumed, 'Settler', 'Mountain');
  const next = move(resumed, { Movement: 'Stop' });
  for (const id of [3, 4, 5])
    assert.throws(() => travel(next, [id], 'D1'), /mountain movement restriction/i, `unit ${id}`);
});

test('a Settler converted on Forest has no Forest penalty, while the army cargo does', () => {
  const resumed = respond(landing(), [3]);
  assertLanded(resumed, 'Settler', 'Forest');
  const next = move(resumed, { Movement: 'Stop' });
  assert.equal(unit(travel(next, [3], 'D1'), 3).position, 'D1');
  assert.ok(restrictions(resumed, 4).includes('Forest'));
  assert.ok(restrictions(resumed, 5).includes('Forest'));
});

test('zero available Settler pieces auto-convert to Infantry and finish the landing (max 0)', () => {
  const game = fixture();
  // Four pieces are already occupied; one existing Infantry cargo remains available.
  game.players[0].held_units = { settlers: 4 };
  const raw = landing(game);
  assert.equal(JSON.parse(raw).events?.length ?? 0, 0, '0..=0 choice needs no response');
  assertLanded(raw, 'Infantry', 'Forest');
  assert.throws(() => travel(raw, [5], 'D1'), /already moved/i);
});

test('no available Infantry pieces auto-convert to Settler and finish the landing', () => {
  const game = fixture();
  // The carried Infantry uses one of the sixteen pieces.
  game.players[0].held_units = { infantry: 15 };
  const raw = landing(game);
  assert.equal(JSON.parse(raw).events?.length ?? 0, 0, 'forced Settler needs no response');
  assertLanded(raw, 'Settler', 'Forest');
});

test('ordinary sea travel leaves cargo aboard and does not mark its ID as moved', () => {
  const raw = travel(JSON.stringify(fixture()), [3], 'C3');
  assert.equal(unit(raw, 3).unit_type, 'Ship');
  const passengers = JSON.parse(raw).players[0].units.filter((u: { carrier_id?: number }) => u.carrier_id === 3);
  assert.deepEqual(passengers.map((u: { id: number }) => u.id), [4, 5]);
  assert.deepEqual(passengers.map((u: { unit_type: unknown }) => u.unit_type), [{ Leader: 'Ragnar' }, 'Infantry']);
  assert.ok(passengers.every((u: { position: string; movement_restrictions?: string[] }) => u.position === 'C3' && !u.movement_restrictions?.includes('Forest')));
  assert.deepEqual(JSON.parse(raw).players[0].units.map((u: { id: number }) => u.id), [3, 4, 5, 6]);
  assert.deepEqual(JSON.parse(raw).state.Movement.moved_units, [3]);
});

test('saved pending response agrees between authoritative and private WASM prediction', () => {
  const pending = landing();
  const privatePending = engine.stripSecret(pending, 0);
  const action = { Response: { SelectUnits: [] } };
  const authoritative = move(JSON.stringify(JSON.parse(pending)), action);
  const privatelyResumed = move(privatePending, action);
  assertLanded(authoritative, 'Infantry', 'Forest');
  assertLanded(privatelyResumed, 'Infantry', 'Forest');
  assert.equal(fingerprint(engine.stripSecret(authoritative, 0)), fingerprint(engine.stripSecret(privatelyResumed, 0)));
  // Some fixture saves have no history ID; in that case prediction intentionally
  // declines, but the filtered WASM path above still must match authority.
  if (JSON.parse(privatePending).board_history?.id) {
    const prediction = predictMove(engine, privatePending, action, 0);
    assert.ok('raw' in prediction, JSON.stringify(prediction));
    assert.equal(fingerprint(prediction.raw), fingerprint(engine.stripSecret(authoritative, 0)));
  }
});
