import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  boardingPlan,
  expandShipSelectionWithCargo,
  seaTransportState,
  toggleMoveUnitSelection,
} from './boarding.ts';
import type { MoveDestination, UnitView } from './types.ts';

const query = (capacity: number[], forbidden: number[] = []) => (ids: number[]): MoveDestination[] =>
  ids.some(id => forbidden.includes(id))
    ? []
    : capacity.flatMap((slots, carrier) =>
        ids.length <= slots
          ? [{ position: 'E6', carrier, terrain: 'Water', payment: {}, attack: false, action: {} } as MoveDestination]
          : [],
      );

test('boarding respects remaining capacity including occupied ships', () => {
  const plan = boardingPlan([1, 2, 3], 'E6', query([1, 2]))!;
  assert.equal(plan.find(g => g.carrier === 0)!.units.length, 1);
  assert.equal(plan.find(g => g.carrier === 1)!.units.length, 2);
  assert.equal(boardingPlan([1, 2, 3], 'E6', query([1, 1])), null);
  assert.equal(boardingPlan([1, 2, 3], 'E6', query([0, 2])), null);
});

test('boarding can redistribute a passenger but cannot bypass a unit restriction', () => {
  const plan = boardingPlan([1, 2, 3], 'E6', query([2, 2]), { unit: 1, carrier: 1 })!;
  assert(plan.find(g => g.carrier === 1)!.units.includes(1));
  assert.equal(boardingPlan([1, 2, 3], 'E6', query([2, 2], [2])), null);
  assert.equal(boardingPlan([1, 2, 3], 'E6', query([2, 2]), { unit: 1, carrier: 9 }), null);
});

test('explicit passenger choice preserves the other passenger (1+1 and 2+0)', () => {
  const initial = boardingPlan([1, 2], 'E6', query([2, 2]))!;
  const split = boardingPlan([1, 2], 'E6', query([2, 2]), { unit: 2, carrier: 1 }, initial)!;
  assert.deepEqual(split.find(g => g.carrier === 0)?.units, [1]);
  assert.deepEqual(split.find(g => g.carrier === 1)?.units, [2]);
  const packed = boardingPlan([1, 2], 'E6', query([2, 2]), { unit: 2, carrier: 0 }, split)!;
  assert.equal(packed.length, 1);
  assert.equal(packed[0].units.length, 2);
});

test('neutral and owned carrier IDs occupy separate namespaces', () => {
  const pirateQuery = (ids: number[]) =>
    query([2, 2])(ids).map((d, i) => (i ? { ...d, carrier: null, pirateCarrier: 0 } : d));
  const plan = boardingPlan([1, 2, 3, 4], 'E6', pirateQuery)!;
  assert.deepEqual(plan.map(g => [g.carrier, g.units.length]), [[0, 2], [-1, 2]]);
});

const e7Units: UnitView[] = [
  { id: 1, type: 'Ship', position: 'E7', carrier: null },
  { id: 2, type: 'Ship', position: 'E7', carrier: null },
  { id: 7, type: 'Settler', position: 'E7', carrier: 2 },
  { id: 10, type: 'Ship', position: 'E7', carrier: null },
  { id: 3, type: 'Infantry', position: 'E7', carrier: 10 },
  { id: 5, type: 'Infantry', position: 'E7', carrier: 10 },
  { id: 14, type: 'Ship', position: 'E7', carrier: null },
  { id: 12, type: 'Infantry', position: 'E7', carrier: 14 },
  { id: 13, type: { Leader: 'Pygmalion' }, position: 'E7', carrier: 14 },
];

test('expandShipSelectionWithCargo adds carried units only for ship-only selections', () => {
  assert.deepEqual(expandShipSelectionWithCargo([1, 2], e7Units), [1, 2, 7]);
  assert.deepEqual(expandShipSelectionWithCargo([1, 2, 3], e7Units), [1, 2, 3]);
  assert.deepEqual(expandShipSelectionWithCargo([3, 5], e7Units), [3, 5]);
});

test('toggleMoveUnitSelection supports default ship sailing, cargo toggling, and custom cargo first', () => {
  // Selecting a loaded ship from empty auto-includes its passengers.
  assert.deepEqual(toggleMoveUnitSelection([], 2, e7Units), [2, 7]);
  // Selecting a second loaded ship while default cargo is selected auto-includes its passengers too.
  assert.deepEqual(toggleMoveUnitSelection([10, 3, 5], 14, e7Units), [10, 3, 5, 14, 12, 13]);
  // Toggling carried land units while ships are selected keeps the ships intact.
  let sel = [1, 2, 7];
  sel = toggleMoveUnitSelection(sel, 7, e7Units);
  assert.deepEqual(sel, [1, 2]);
  for (const id of [3, 5, 12, 13]) sel = toggleMoveUnitSelection(sel, id, e7Units);
  assert.deepEqual(sel, [1, 2, 3, 5, 12, 13]);
  // Selecting 4 army units first, then clicking Ship #1 and Ship #2 preserves the 4 army units (does not pull in Settler #7).
  let cargoFirst = [3, 5, 12, 13];
  cargoFirst = toggleMoveUnitSelection(cargoFirst, 1, e7Units);
  assert.deepEqual(cargoFirst, [3, 5, 12, 13, 1]);
  cargoFirst = toggleMoveUnitSelection(cargoFirst, 2, e7Units);
  assert.deepEqual(cargoFirst, [3, 5, 12, 13, 1, 2]);
  // Toggling a ship OFF keeps carried land units so user can swap ships or disembark.
  assert.deepEqual(toggleMoveUnitSelection([2, 7], 2, e7Units), [7]);
  assert.deepEqual(toggleMoveUnitSelection([7], 1, e7Units), [7, 1]);
  // Land hex units keep standard land selection.
  const landUnits: UnitView[] = [
    { id: 20, type: 'Infantry', position: 'F7', carrier: null },
    { id: 21, type: 'Settler', position: 'F7', carrier: null },
  ];
  assert.deepEqual(toggleMoveUnitSelection([20], 21, landUnits), [20, 21]);
  assert.deepEqual(toggleMoveUnitSelection([20, 21], 20, landUnits), [21]);
});

test('seaTransportState validates departing/staying capacity and omits transportUnits for default cargo', () => {
  // Disembark-only returns null.
  assert.equal(seaTransportState([3, 5], e7Units, 2), null);

  // Default cargo on Ships #1, #2 (Settler #7) omits transportUnits.
  const def = seaTransportState([1, 2, 7], e7Units, 2)!;
  assert.equal(def.valid, true);
  assert.equal(def.transportUnits, undefined);
  assert.equal(def.departingCap, 4);
  assert.equal(def.stayingCap, 4);

  // Relaying 4 army units onto Ships #1, #2 leaves Settler #7 behind (1 <= stayingCap 4).
  const relay = seaTransportState([1, 2, 3, 5, 12, 13], e7Units, 2)!;
  assert.equal(relay.valid, true);
  assert.deepEqual(relay.transportUnits, [3, 5, 12, 13]);
  assert.equal(relay.leftBehind, 1);

  // 5 cargo units on 2 cap-2 ships exceeds departing capacity.
  const overDepart = seaTransportState([1, 2, 3, 5, 7, 12, 13], e7Units, 2)!;
  assert.equal(overDepart.valid, false);
  assert.equal(overDepart.overDeparting, true);
  assert.equal(overDepart.overStaying, false);

  // Sailing empty with 2 ships leaves 5 units behind for 2 cap-2 ships (5 > 4).
  const overStay = seaTransportState([1, 2], e7Units, 2)!;
  assert.equal(overStay.valid, false);
  assert.equal(overStay.overDeparting, false);
  assert.equal(overStay.overStaying, true);
  assert.equal(overStay.leftBehind, 5);

  // Viking Longships (capacity 3) allow sailing empty with 2 ships leaving 5 units behind (5 <= 6)
  // and carrying 5 units on 2 ships (5 <= 6).
  const vikingEmpty = seaTransportState([1, 2], e7Units, 3)!;
  assert.equal(vikingEmpty.valid, true);
  assert.deepEqual(vikingEmpty.transportUnits, []);
  const vikingFive = seaTransportState([1, 2, 3, 5, 7, 12, 13], e7Units, 3)!;
  assert.equal(vikingFive.valid, true);
  assert.deepEqual(vikingFive.transportUnits, [3, 5, 7, 12, 13]);
});
