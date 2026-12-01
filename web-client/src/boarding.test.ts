import { test } from 'node:test';
import assert from 'node:assert/strict';
import { boardingHasChoice, boardingPlan } from './boarding.ts';
import type { MoveDestination, UnitView } from './types.ts';
const query = (capacity: number[], forbidden: number[] = []) => (ids: number[]): MoveDestination[] =>
  ids.some(id => forbidden.includes(id)) ? [] : capacity.flatMap((slots, carrier) => ids.length <= slots ? [{position:'E6',carrier,terrain:'Water',payment:{},attack:false,action:{}} as MoveDestination] : []);
test('boarding respects remaining capacity including occupied ships', () => {
  const plan = boardingPlan([1,2,3], 'E6', query([1,2]))!;
  assert.equal(plan.find(g=>g.carrier===0)!.units.length,1);
  assert.equal(plan.find(g=>g.carrier===1)!.units.length,2);
  assert.equal(boardingPlan([1,2,3], 'E6', query([1,1])),null);
  assert.equal(boardingPlan([1,2,3], 'E6', query([0,2])),null);
});
test('boarding can redistribute a passenger but cannot bypass a unit restriction', () => {
  const plan = boardingPlan([1,2,3], 'E6', query([2,2]), {unit:1,carrier:1})!;
  assert(plan.find(g=>g.carrier===1)!.units.includes(1));
  assert.equal(boardingPlan([1,2,3], 'E6', query([2,2],[2])),null);
  assert.equal(boardingPlan([1,2,3], 'E6', query([2,2]),{unit:1,carrier:9}),null);
});
test('explicit passenger choice preserves the other passenger (1+1 and 2+0)', () => {
  const initial = boardingPlan([1,2], 'E6', query([2,2]))!;
  const split = boardingPlan([1,2], 'E6', query([2,2]), {unit:2,carrier:1}, initial)!;
  assert.deepEqual(split.find(g => g.carrier === 0)?.units, [1]);
  assert.deepEqual(split.find(g => g.carrier === 1)?.units, [2]);
  const packed = boardingPlan([1,2], 'E6', query([2,2]), {unit:2,carrier:0}, split)!;
  assert.equal(packed.length, 1);
  assert.equal(packed[0].units.length, 2);
});
test('neutral and owned carrier IDs occupy separate namespaces', () => {
  const pirateQuery = (ids: number[]) => query([2,2])(ids).map((d,i) => i ? {...d,carrier:null,pirateCarrier:0} : d);
  const plan = boardingPlan([1,2,3,4], 'E6', pirateQuery)!;
  assert.deepEqual(plan.map(g => [g.carrier,g.units.length]), [[0,2],[-1,2]]);
});

const offer = (
  carrier: number | null,
  { pirateCarrier, capacity = 2 }: { pirateCarrier?: number; capacity?: number } = {},
): MoveDestination =>
  ({
    position: 'F6',
    carrier,
    ...(pirateCarrier != null ? { pirateCarrier } : {}),
    carrierCapacity: capacity,
    terrain: 'Water',
    payment: {},
    attack: false,
    action: {},
  }) as MoveDestination;

const unit = (
  id: number,
  type: UnitView['type'],
  { carrier = null, movementNotes }: { carrier?: number | null; movementNotes?: string[] } = {},
): UnitView => ({
  id,
  type,
  position: carrier == null ? 'F7' : 'F6',
  carrier,
  ...(movementNotes ? { movementNotes } : {}),
});

test('boardingHasChoice hides redundant dropdowns for 3 Infantry + Leader or 4 Infantry onto 2 identical empty cap-2 ships', () => {
  const ships = [unit(10, 'Ship'), unit(11, 'Ship')];
  const offers = () => [offer(10), offer(11)];

  const threeInfAndLeader: UnitView[] = [
    unit(0, 'Infantry'),
    unit(1, 'Infantry'),
    unit(2, 'Infantry'),
    unit(3, { Leader: 'Pygmalion' }),
    ...ships,
  ];
  assert.equal(boardingHasChoice([0, 1, 2, 3], threeInfAndLeader, offers), false);

  const fourInf: UnitView[] = [
    unit(0, 'Infantry'),
    unit(1, 'Infantry'),
    unit(2, 'Infantry'),
    unit(3, 'Infantry'),
    ...ships,
  ];
  assert.equal(boardingHasChoice([0, 1, 2, 3], fourInf, offers), false);
});

test('boardingHasChoice keeps choice for 2 Infantry or 2 Infantry + 2 Elephants onto 2 identical empty cap-2 ships', () => {
  const ships = [unit(10, 'Ship'), unit(11, 'Ship')];
  const offers = () => [offer(10), offer(11)];

  const twoInf: UnitView[] = [unit(0, 'Infantry'), unit(1, 'Infantry'), ...ships];
  assert.equal(boardingHasChoice([0, 1], twoInf, offers), true);

  const twoInfTwoEle: UnitView[] = [
    unit(0, 'Infantry'),
    unit(1, 'Infantry'),
    unit(2, 'Elephant'),
    unit(3, 'Elephant'),
    ...ships,
  ];
  assert.equal(boardingHasChoice([0, 1, 2, 3], twoInfTwoEle, offers), true);
});

test('boardingHasChoice keeps choice when carriers differ by ownership, cargo, notes, or capacity', () => {
  const threeInfAndLeader: UnitView[] = [
    unit(0, 'Infantry'),
    unit(1, 'Infantry'),
    unit(2, 'Infantry'),
    unit(3, { Leader: 'Pygmalion' }),
    unit(10, 'Ship'),
  ];
  // 1 owned ship + 1 allied pirate ship -> Leader on owned vs pirate ship.
  assert.equal(
    boardingHasChoice([0, 1, 2, 3], threeInfAndLeader, () => [
      offer(10),
      offer(null, { pirateCarrier: 2 }),
    ]),
    true,
  );
  // 4 identical Infantry onto 1 owned + 1 pirate cap-2 ship -> still only one load.
  const fourInf: UnitView[] = [
    unit(0, 'Infantry'),
    unit(1, 'Infantry'),
    unit(2, 'Infantry'),
    unit(3, 'Infantry'),
    unit(10, 'Ship'),
  ];
  assert.equal(
    boardingHasChoice([0, 1, 2, 3], fourInf, () => [offer(10), offer(null, { pirateCarrier: 2 })]),
    false,
  );

  // Pre-loaded cargo: ship 10 already carries 1 Infantry (remaining 1), ship 11 is empty (remaining 2).
  const preloaded: UnitView[] = [
    unit(0, 'Infantry'),
    unit(1, 'Infantry'),
    unit(2, { Leader: 'Pygmalion' }),
    unit(9, 'Infantry', { carrier: 10 }),
    unit(10, 'Ship'),
    unit(11, 'Ship'),
  ];
  assert.equal(boardingHasChoice([0, 1, 2], preloaded, () => [offer(10), offer(11)]), true);
  // 3 identical Infantry onto (1 remaining) + (2 remaining) -> unique distribution.
  const preloadedSame: UnitView[] = [
    unit(0, 'Infantry'),
    unit(1, 'Infantry'),
    unit(2, 'Infantry'),
    unit(9, 'Infantry', { carrier: 10 }),
    unit(10, 'Ship'),
    unit(11, 'Ship'),
  ];
  assert.equal(boardingHasChoice([0, 1, 2], preloadedSame, () => [offer(10), offer(11)]), false);

  // Different movement notes on one ship distinguishes Leader placement.
  const shipWithNotes: UnitView[] = [
    unit(0, 'Infantry'),
    unit(1, 'Infantry'),
    unit(2, 'Infantry'),
    unit(3, { Leader: 'Pygmalion' }),
    unit(10, 'Ship', { movementNotes: ['Reduced speed'] }),
    unit(11, 'Ship'),
  ];
  assert.equal(boardingHasChoice([0, 1, 2, 3], shipWithNotes, () => [offer(10), offer(11)]), true);

  // Viking cap-3 ships: 3 Infantry + Leader onto 2 cap-3 ships can split [3,1] or [2,2],
  // whereas 5 Infantry + Leader onto 2 cap-3 ships has only one load ([3 Inf] + [2 Inf, Leader]).
  const vikingOffers = () => [offer(10, { capacity: 3 }), offer(11, { capacity: 3 })];
  assert.equal(
    boardingHasChoice(
      [0, 1, 2, 3],
      [...threeInfAndLeader, unit(11, 'Ship')],
      vikingOffers,
    ),
    true,
  );
  const sixUnits: UnitView[] = [
    unit(0, 'Infantry'),
    unit(1, 'Infantry'),
    unit(2, 'Infantry'),
    unit(3, 'Infantry'),
    unit(4, 'Infantry'),
    unit(5, { Leader: 'Pygmalion' }),
    unit(10, 'Ship'),
    unit(11, 'Ship'),
  ];
  assert.equal(boardingHasChoice([0, 1, 2, 3, 4, 5], sixUnits, vikingOffers), false);
});
