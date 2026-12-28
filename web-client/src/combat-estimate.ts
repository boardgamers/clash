import type { Move, Pile } from './types.ts';
export interface CombatEstimate {
  exact?: boolean;
  samples: number;
  wins: number;
  draws: number;
  losses: number;
  ownLosses: number;
  enemyLosses: number;
  winProb?: number;
  drawProb?: number;
  lossProb?: number;
  ownLossAvg?: number;
  enemyLossAvg?: number;
  cost: Pile;
}
export interface CombatScenario {
  label: string;
  siege: number;
  steel: boolean;
  action?: Move;
  payment?: Pile;
}

/** Compare only legal payments offered by the engine, including declining. */
export function immortalsScenarios(choices: { payment: Pile; action: Move | null }[]): CombatScenario[] {
  return choices
    .filter((choice): choice is { payment: Pile; action: Move } => choice.action !== null)
    .sort((a, b) => (a.payment.culture_tokens ?? 0) - (b.payment.culture_tokens ?? 0))
    .map(({ payment, action }) => ({ label: 'Immortals', siege: 0, steel: true, payment, action }));
}

export function addEstimate(a: CombatEstimate | undefined, b: CombatEstimate): CombatEstimate {
  if (!a) return b;
  return {
    ...(b.exact
      ? {
          exact: true,
          winProb: b.winProb,
          drawProb: b.drawProb,
          lossProb: b.lossProb,
          ownLossAvg: b.ownLossAvg,
          enemyLossAvg: b.enemyLossAvg,
        }
      : {}),
    samples: a.samples + b.samples,
    wins: a.wins + b.wins,
    draws: a.draws + b.draws,
    losses: a.losses + b.losses,
    ownLosses: a.ownLosses + b.ownLosses,
    enemyLosses: a.enemyLosses + b.enemyLosses,
    cost: b.cost,
  };
}
export function percentages(e: CombatEstimate): number[] {
  const values =
    e.exact && e.winProb !== undefined && e.drawProb !== undefined && e.lossProb !== undefined
      ? [e.winProb * 100, e.drawProb * 100, e.lossProb * 100]
      : [e.wins, e.draws, e.losses].map((n) => (n * 100) / e.samples);
  const rounded = values.map(Math.floor);
  const order = values
    .map((n, i) => ({ i, fraction: n - rounded[i] }))
    .sort((a, b) => b.fraction - a.fraction);
  const remaining = 100 - rounded.reduce((a, b) => a + b, 0);
  for (let i = 0; i < remaining; i++) rounded[order[i].i]++;
  return rounded;
}

export interface EstimateResult {
  results: (CombatEstimate | undefined)[];
  errors: (string | undefined)[];
}
const cache = new Map<string, EstimateResult>();
export function cachedEstimate(key: string) {
  return cache.get(key);
}
export function cacheEstimate(key: string, result: EstimateResult) {
  cache.delete(key);
  cache.set(key, result);
  while (cache.size > 4) cache.delete(cache.keys().next().value!);
}
