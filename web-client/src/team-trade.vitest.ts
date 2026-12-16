import { describe, expect, it } from 'vitest';
import { hasTeams, hasTradeSelection, incomingCount, sameCardKind, teammateIndex, validateTradeSides, handTradeCard } from './team-trade';
import type { View, Game } from './types';
import { CardDrawTracker } from './card-draws';
import { predictMove } from './prediction';

describe('team option compatibility', () => {
  it('does not treat the truthy string none as enabled', () => {
    expect(hasTeams(undefined)).toBe(false);
    expect(hasTeams({ teams: 'none' })).toBe(false);
    expect(hasTeams({ teams: false })).toBe(false);
    for (const teams of [true, 'opposite', 'adjacent'] as const) expect(hasTeams({ teams })).toBe(true);
  });
  it('uses the team roster and never exposes a teammate for a spectator', () => {
    const view = { teams: [{ players: [0, 1] }, { players: [2, 3] }] } as View;
    expect(teammateIndex(view, 1)).toBe(0);
    expect(teammateIndex(view, 2)).toBe(3);
    expect(teammateIndex(view, undefined)).toBeUndefined();
    expect(teammateIndex({ teams: null } as View, 0)).toBeUndefined();
  });
});

describe('trade card reveals', () => {
  it('does not present a swapped teammate card as a newly drawn card', () => {
    const tracker = new CardDrawTracker();
    const before = { log_index: 0, log: [{ rounds: [{ turns: [{ actions: [] }] }] }] } as unknown as Game;
    const after = { log_index: 1, log: [{ rounds: [{ turns: [{ actions: [{ action: { Trade: { Cancel: { id: 1 } } } }] }] }] }] } as unknown as Game;
    const hand = (id: number) => ({ actionCards: [{ id }], wonderCards: [], objectiveCards: [] }) as unknown as View;
    expect(tracker.update(0, before, hand(1))).toEqual([]);
    expect(tracker.update(0, after, hand(3))).toEqual([]);
  });
});

describe('trade builder validation', () => {
  const action = { kind: 'card', cardKind: 'action', id: 155 } as const;
  const objective = { kind: 'card', cardKind: 'objective', id: 3 } as const;
  it('only enables direct swaps for the same card kind (including Great People)', () => {
    expect(sameCardKind(action, { ...action, id: 14 })).toBe(true);
    expect(sameCardKind(action, objective)).toBe(false);
    expect(sameCardKind(action, null)).toBe(false);
  });
  it('allows combined trades with independent equal resource, token and card-kind totals', () => {
    const give = { resources: { food: 1, wood: 2, mood_tokens: 1 }, cards: [handTradeCard('action', 155), handTradeCard('objective', 3)] };
    const take = { resources: { gold: 3, culture_tokens: 1 }, cards: [handTradeCard('action', 6), handTradeCard('objective', 4)] };
    expect(validateTradeSides(give, take, { food: 1, wood: 2, mood_tokens: 1 })).toBeNull();
    expect(validateTradeSides(give, { ...take, cards: [handTradeCard('action', 6)] })).toMatch(/card kind/);
    expect(validateTradeSides(give, { ...take, resources: { gold: 2, culture_tokens: 1 } })).toMatch(/equal totals/);
    expect(validateTradeSides(give, take, { food: 0, wood: 2, mood_tokens: 1 })).toMatch(/enough/);
    expect(validateTradeSides({ ...give, resources: { ...give.resources, ore: -1 } }, take)).toMatch(/whole/);
    expect(validateTradeSides({ ...give, cards: [handTradeCard('action', 155), handTradeCard('action', 155)] }, take)).toMatch(/only once/);
    expect(validateTradeSides({ resources: {}, cards: [] }, { resources: {}, cards: [] })).toMatch(/something/);
    expect(validateTradeSides({ resources: { food: 1 }, cards: [] }, { resources: { food: 1 }, cards: [] })).toMatch(/both sides/);
    expect(validateTradeSides({ resources: {}, cards: [handTradeCard('action', 155)] }, { resources: {}, cards: [handTradeCard('action', 155)] })).toMatch(/different cards/);
  });
  it('never predicts off-seat trade mutations locally', () => {
    const engine = { tryMove: () => { throw Error('Must not execute'); }, stripSecret: () => { throw Error('Must not strip'); } };
    const raw = JSON.stringify({ board_history: { id: 'stable' }, options: { teams: 'adjacent' }, players: [] });
    expect(predictMove(engine, raw, { Trade: { Mark: { card: { ActionCard: 155 }, marked: true } } }, 0)).toEqual({ reason: 'unsupported' });
    expect(predictMove(engine, raw, { Trade: { Respond: { id: 1, accept: true } } }, 1)).toEqual({ reason: 'unsupported' });
  });
  it('counts only incoming offers in the authoritative pending-only view', () => {
    const offers = [
      { from: 1, to: 0 },
      { from: 0, to: 1 },
    ];
    expect(incomingCount(offers, 0)).toBe(1);
    expect(incomingCount(offers, undefined)).toBe(0);
  });
  it('detects whether the user has started selecting trade items', () => {
    expect(hasTradeSelection({ resources: {}, cards: [] }, { resources: {}, cards: [] })).toBe(false);
    expect(hasTradeSelection({ resources: { food: 0 }, cards: [] }, { resources: {}, cards: [] })).toBe(false);
    expect(hasTradeSelection({ resources: { food: 1 }, cards: [] }, { resources: {}, cards: [] })).toBe(true);
    expect(hasTradeSelection({ resources: {}, cards: [] }, { resources: {}, cards: [handTradeCard('wonder', 'Pyramids')] })).toBe(true);
  });
});
