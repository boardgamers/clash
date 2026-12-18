import { describe, expect, it } from 'vitest';
import { hasTeams, hasTradeSelection, incomingCount, sameCardKind, teammateIndex, validateTradeSides, tradeBalanceHint, handTradeCard, teamTradeStorageWaste, isMarkedCardTrade } from './team-trade';
import type { View, Game, Player } from './types';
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

describe('teammate trade storage warnings', () => {
  const own = { id: 0, civilization: 'Rome', resources: { food: 7, wood: 6 }, resource_limit: { food: 7, wood: 7 } } satisfies Player;
  const teammate = { id: 1, civilization: 'Vikings', resources: { food: 5, wood: 3 }, resource_limit: { food: 5, wood: 7 } } satisfies Player;

  it('previews partial and full loss independently for both recipients without mutating stock', () => {
    expect(teamTradeStorageWaste(own, { food: 2 }, { wood: 2 })).toEqual({ wood: 1 });
    expect(teamTradeStorageWaste(teammate, { wood: 2 }, { food: 2 })).toEqual({ food: 2 });
    expect(own.resources).toEqual({ food: 7, wood: 6 });
    expect(teammate.resources).toEqual({ food: 5, wood: 3 });
  });
  it('recomputes from current stock and terms, and subtracts outgoing resources before gains', () => {
    expect(teamTradeStorageWaste(own, { food: 1 }, { wood: 1 })).toEqual({});
    expect(teamTradeStorageWaste({ ...own, resources: { wood: 7 } }, { food: 1 }, { wood: 1 })).toEqual({ wood: 1 });
    expect(teamTradeStorageWaste(own, { wood: 2 }, { wood: 3 })).toEqual({});
    expect(teamTradeStorageWaste(own, {}, {})).toEqual({});
  });
  it('does not warn for tokens, cards, missing stock or unknown caps; zero caps are real', () => {
    expect(teamTradeStorageWaste(own, {}, { mood_tokens: 3, culture_tokens: 2, captives: 1 })).toEqual({});
    expect(teamTradeStorageWaste(undefined, {}, { food: 2 })).toEqual({});
    expect(teamTradeStorageWaste({ ...own, resources: undefined }, {}, { food: 2 })).toEqual({});
    expect(teamTradeStorageWaste({ ...own, resource_limit: undefined }, {}, { food: 2 })).toEqual({});
    expect(teamTradeStorageWaste(own, {}, { gold: 2 })).toEqual({});
    expect(teamTradeStorageWaste({ ...own, resource_limit: { food: 0 } }, { food: 7 }, { food: 2 })).toEqual({ food: 2 });
  });
});

describe('preapproved card trades', () => {
  const give = { resources: {}, cards: [handTradeCard('action', 1), handTradeCard('objective', 3), handTradeCard('wonder', 'Pyramids')] };
  const take = { resources: {}, cards: [handTradeCard('action', 2), handTradeCard('objective', 4), handTradeCard('wonder', 'GreatLibrary')] };
  const view = { teamTrading: { teammate: 1, marks: take.cards.map(card => ({ player: 1, card })) } } as View;

  it('recognizes all marked requested cards without requiring outgoing marks', () => {
    expect(isMarkedCardTrade(view, give, take)).toBe(true);
    expect(isMarkedCardTrade(view, { ...give, resources: { food: 0 } }, take)).toBe(true);
  });
  it('requires every requested card to be marked by the recipient', () => {
    expect(isMarkedCardTrade({ teamTrading: { ...view.teamTrading!, marks: view.teamTrading!.marks.slice(1) } } as View, give, take)).toBe(false);
    expect(isMarkedCardTrade({ teamTrading: { ...view.teamTrading!, marks: take.cards.map(card => ({ player: 0, card })) } } as View, give, take)).toBe(false);
    expect(isMarkedCardTrade(null, give, take)).toBe(false);
  });
  it('excludes resources, tokens, empty or unbalanced card selections', () => {
    expect(isMarkedCardTrade(view, { ...give, resources: { food: 1 } }, { ...take, resources: { wood: 1 } })).toBe(false);
    expect(isMarkedCardTrade(view, { ...give, resources: { mood_tokens: 1 } }, { ...take, resources: { culture_tokens: 1 } })).toBe(false);
    expect(isMarkedCardTrade(view, { resources: {}, cards: [] }, { resources: {}, cards: [] })).toBe(false);
    expect(isMarkedCardTrade(view, { ...give, cards: give.cards.slice(1) }, take)).toBe(false);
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
    expect(tradeBalanceHint({ resources: { food: 2 }, cards: [] }, { resources: { wood: 1 }, cards: [] })).toBe('Resources: receive 1 more');
    expect(tradeBalanceHint({ resources: { food: 1 }, cards: [] }, { resources: { wood: 3 }, cards: [] })).toBe('Resources: give 2 more');
    expect(tradeBalanceHint({ resources: { mood_tokens: 1 }, cards: [] }, { resources: {}, cards: [] })).toBe('Tokens: receive 1 more');
    expect(tradeBalanceHint({ resources: {}, cards: [handTradeCard('action', 1)] }, { resources: {}, cards: [] })).toBe('Action cards: receive 1 more');
    expect(tradeBalanceHint({ resources: {}, cards: [] }, { resources: {}, cards: [handTradeCard('objective', 2)] })).toBe('Objectives: give 1 more');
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
