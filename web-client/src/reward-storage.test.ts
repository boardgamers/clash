import { test } from 'node:test';
import assert from 'node:assert/strict';
import { rewardStorageWaste, combinedRewardStorageWaste } from './reward-storage.ts';
import { paymentWithAmount } from './payment-options.ts';
import type { Pile } from './types.ts';

test('partial and full storage overflow, including a zero cap', () => {
  assert.deepEqual(rewardStorageWaste({ food: 3 }, { food: 0 }, { food: 2 }), { food: 1 });
  assert.deepEqual(rewardStorageWaste({ food: 3 }, { food: 2 }, { food: 2 }), { food: 3 });
  assert.deepEqual(rewardStorageWaste({ gold: 1 }, { gold: 0 }, { gold: 0 }), { gold: 1 });
  assert.deepEqual(rewardStorageWaste({ food: 1 }, { food: 2 }, { food: 2 }), { food: 1 });
});

test('each capped resource is independent; tokens, captives and unknown caps are not warned', () => {
  assert.deepEqual(
    rewardStorageWaste(
      { food: 3, wood: 2, ore: 1, ideas: 2, gold: 2, mood_tokens: 4, culture_tokens: 3, captives: 2 },
      { food: 1, wood: 3, ore: 0, ideas: 2, gold: 1 },
      { food: 2, wood: 3, ore: 4, ideas: 3, gold: 2 },
    ),
    { food: 2, wood: 2, ideas: 1, gold: 1 },
  );
  assert.deepEqual(rewardStorageWaste({ food: 3, wood: 1, mood_tokens: 2 }, { food: 2 }, { wood: 2 }), {});
  assert.deepEqual(rewardStorageWaste({ food: 3 }, { food: 2 }), {});
  assert.deepEqual(rewardStorageWaste({ food: 3 }, undefined, { food: 0 }), {});
  assert.deepEqual(rewardStorageWaste({ food: 3 }, {}, { food: 0 }), {});
  assert.deepEqual(rewardStorageWaste({ food: 3 }, { food: Number.NaN }, { food: 0 }), {});
  assert.deepEqual(rewardStorageWaste({ food: 3 }, { food: 0 }, { food: 0 }), { food: 3 });
});

test('multiple fields aggregate before clamping, and allocations recompute waste', () => {
  assert.deepEqual(combinedRewardStorageWaste([{ food: 1 }, { food: 2, ideas: 1 }], { food: 0, ideas: 1 }, { food: 2, ideas: 1 }), { food: 1, ideas: 1 });
  assert.deepEqual(combinedRewardStorageWaste([{ food: 1 }, { food: 1 }], { food: 0 }, { food: 1 }), { food: 1 });
  assert.deepEqual(combinedRewardStorageWaste([{ food: 1 }, { food: 1 }], {}, { food: 1 }), {});
  const choices: Pile[] = [{ food: 3 }, { food: 2, gold: 1 }, { food: 1, gold: 2 }, { gold: 3 }];
  const stock = { food: 0, gold: 0 }, cap = { food: 2, gold: 2 };
  let allocation = choices[0];
  assert.deepEqual(rewardStorageWaste(allocation, stock, cap), { food: 1 });
  allocation = paymentWithAmount(choices, allocation, 'gold', 2, 'food');
  assert.deepEqual(allocation, choices[2]);
  assert.deepEqual(rewardStorageWaste(allocation, stock, cap), {});
  allocation = paymentWithAmount(choices, allocation, 'gold', 3, 'food');
  assert.deepEqual(rewardStorageWaste(allocation, stock, cap), { gold: 1 });
});
