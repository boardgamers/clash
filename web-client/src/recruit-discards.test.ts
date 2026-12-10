import { test } from 'node:test';
import assert from 'node:assert/strict';
import { recruitDiscardSelection, requiredRecruitDiscards } from './recruit-discards.ts';
import type { View } from './types.ts';

function fleetView(available = 0): View {
  return {
    cityActions: [
      {
        position: 'C2',
        buildings: [],
        happiness: [],
        recruits: [{ type: 'Ship', available, payment: { wood: 2 }, reason: null }],
      },
    ],
    units: [
      { id: 10, type: 'Ship', position: 'C3', carrier: null, pirate: true },
      { id: 1, type: 'Ship', position: 'C3', carrier: null, pirate: false },
      { id: 2, type: 'Ship', position: 'C3', carrier: null },
      { id: 3, type: 'Infantry', position: 'C2', carrier: null },
    ],
  } as unknown as View;
}

test('recruitment replacements include regular ships but not allied pirates', () => {
  const view = fleetView();
  const groups = requiredRecruitDiscards(view, 'C2', { ships: 1 });
  assert.deepEqual(
    groups.map(({ type, count }) => ({ type, count })),
    [{ type: 'Ship', count: 1 }],
  );
  assert.deepEqual(
    groups[0].units.map((unit) => unit.id),
    [1, 2],
  );
  assert.deepEqual(recruitDiscardSelection(view, 'C2', { ships: 1 }, [1]), [1]);
  assert.deepEqual(recruitDiscardSelection(view, 'C2', { ships: 1 }, [2]), [2]);
  assert.equal(
    view.units!.find((unit) => unit.id === 10)!.pirate,
    true,
    'the pirate remains in the view for other actions',
  );
});

test('stale pirate selections are removed before the replacement count is capped', () => {
  const view = fleetView();
  assert.deepEqual(recruitDiscardSelection(view, 'C2', { ships: 1 }, [10]), []);
  assert.deepEqual(recruitDiscardSelection(view, 'C2', { ships: 1 }, [10, 3, 99, 2, 2, 1]), [2]);
  assert.deepEqual(recruitDiscardSelection(view, 'C2', { ships: 2 }, [10, 1, 1, 2]), [1, 2]);
  assert.deepEqual(recruitDiscardSelection(view, 'C2', {}, [10, 1]), []);
});

test('recruitment needs only missing supply pieces and never substitutes an allied pirate', () => {
  const view = fleetView(1);
  assert.deepEqual(requiredRecruitDiscards(view, 'C2', { ships: 1 }), []);
  assert.deepEqual(recruitDiscardSelection(view, 'C2', { ships: 1 }, [1]), []);
  assert.equal(requiredRecruitDiscards(view, 'C2', { ships: 2 })[0].count, 1);
  view.units = view.units!.filter((unit) => unit.pirate);
  assert.deepEqual(requiredRecruitDiscards(view, 'C2', { ships: 2 }), [
    { type: 'Ship', count: 1, units: [] },
  ]);
  assert.deepEqual(recruitDiscardSelection(view, 'C2', { ships: 2 }, [10]), []);
});
