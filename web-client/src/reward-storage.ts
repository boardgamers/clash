import type { Pile } from './types.ts';

// The engine clamps these five resources independently after adding a gain.
// Tokens and captives have no storage limit. A missing cap is unknown, not zero.
const capped = ['food', 'wood', 'ore', 'ideas', 'gold'] as const;

export function rewardStorageWaste(gain: Pile, stock?: Pile, limit?: Pile): Pile {
  const waste: Pile = {};
  for (const resource of capped) {
    const cap = limit?.[resource];
    const amount = gain[resource] ?? 0;
    const current = stock?.[resource];
    if (cap == null || !Number.isFinite(cap) || current == null || !Number.isFinite(current) || amount <= 0) continue;
    const lost = Math.min(amount, Math.max(0, current + amount - cap));
    if (lost > 0) waste[resource] = lost;
  }
  return waste;
}

// Fields can contribute to the same resource in a single decision. Calculate
// overflow from the combined gain rather than showing independent warnings.
export function combinedRewardStorageWaste(gains: Pile[], stock?: Pile, limit?: Pile): Pile {
  const total: Pile = {};
  for (const gain of gains)
    for (const resource of capped) total[resource] = (total[resource] ?? 0) + (gain[resource] ?? 0);
  return rewardStorageWaste(total, stock, limit);
}
