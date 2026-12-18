import type { Game, View, HandTradeCard, TeamTradeSide, Pile, Player } from './types';
import { rewardStorageWaste } from './reward-storage';

/** Trades pay both outgoing piles before receiving gains; use each recipient's own caps. */
export function teamTradeStorageWaste(player: Player | undefined, give: Pile, receive: Pile): Pile {
  const stock = player?.resources;
  if (!stock) return {};
  const afterPayment = { ...stock };
  for (const key of materialResources) {
    if (stock[key] != null) afterPayment[key] = Math.max(0, stock[key]! - (give[key] ?? 0));
  }
  return rewardStorageWaste(receive, afterPayment, player?.resource_limit);
}

export function handTradeCard(kind: TradeCardKind, id: number | string): HandTradeCard {
  if (kind === 'action') return { ActionCard: Number(id) };
  if (kind === 'objective') return { ObjectiveCard: Number(id) };
  return { Wonder: String(id) };
}

export function cardMarked(view: View | null, seat: number, card: HandTradeCard): boolean {
  return !!view?.teamTrading?.marks.some(mark => mark.player === seat && JSON.stringify(mark.card) === JSON.stringify(card));
}

/** Marks authorize only card-only trades, with every requested card preapproved. */
export function isMarkedCardTrade(view: View | null, give: TeamTradeSide, take: TeamTradeSide): boolean {
  const teammate = view?.teamTrading?.teammate;
  return teammate != null
    && validateTradeSides(give, take) === null
    && [give, take].every(side => Object.values(side.resources).every(amount => !amount))
    && take.cards.length > 0
    && take.cards.every(card => cardMarked(view, teammate, card));
}

/** An explicit mode check is essential: the string "none" is truthy. */
export function hasTeams(options: Game['options'] | undefined): boolean {
  return options?.teams === true || options?.teams === 'opposite' || options?.teams === 'adjacent';
}

export type TradeCardKind = 'action' | 'objective' | 'wonder';
export type TradeItem = { kind: 'card'; cardKind: TradeCardKind; id: number | string };

export function sameCardKind(a: TradeItem | null, b: TradeItem | null): boolean {
  return !!a && !!b && a.cardKind === b.cardKind;
}

export function ownsTradeCard(view: View | null, item: TradeItem | null): boolean {
  if (!view || !item || item.kind !== 'card') return false;
  if (item.cardKind === 'action') return !!view.actionCards?.some(card => card.id === item.id);
  if (item.cardKind === 'objective') return view.objectiveCards.some(card => card.id === item.id);
  return view.wonderCards.some(card => card.id === item.id);
}

export function teammateIndex(view: View | null, seat: number | undefined): number | undefined {
  if (seat === undefined || !view?.teams?.length) return undefined;
  return view.teams.find(team => team.players.includes(seat))?.players.find(index => index !== seat);
}

const materialResources = ['food', 'wood', 'ore', 'ideas', 'gold'] as const;
const tokens = ['mood_tokens', 'culture_tokens'] as const;

export function validateTradeSides(give: TeamTradeSide, take: TeamTradeSide, available?: Pile): string | null {
  const amounts = (side: TeamTradeSide, keys: readonly (keyof Pile)[]) =>
    keys.reduce((sum, key) => sum + (side.resources[key] ?? 0), 0);
  for (const side of [give, take]) {
    if (side.resources.captives) return 'Captives cannot be traded.';
    if (Object.values(side.resources).some(n => !Number.isInteger(n) || n < 0 || n > 255))
      return 'Choose valid whole resource amounts.';
    if (new Set(side.cards.map(c => JSON.stringify(c))).size !== side.cards.length)
      return 'Choose each card only once.';
  }
  if (give.cards.some(card => take.cards.some(other => JSON.stringify(card) === JSON.stringify(other))))
    return 'Choose different cards on each side.';
  if ([...materialResources, ...tokens].some(key => (give.resources[key] ?? 0) > 0 && (take.resources[key] ?? 0) > 0))
    return 'A resource cannot be on both sides of the trade.';
  if (available && [...materialResources, ...tokens].some(key => (give.resources[key] ?? 0) > (available[key] ?? 0)))
    return 'You do not have enough resources.';
  if (amounts(give, materialResources) !== amounts(take, materialResources)
    || amounts(give, tokens) !== amounts(take, tokens))
    return 'Exchange equal totals of resources and tokens.';
  for (const key of ['ActionCard', 'ObjectiveCard', 'Wonder'] as const) {
    if (give.cards.filter(c => key in c).length !== take.cards.filter(c => key in c).length)
      return 'Exchange equal numbers of each card kind.';
  }
  if (!amounts(give, materialResources) && !amounts(give, tokens) && !give.cards.length)
    return 'Choose something to trade.';
  if ([...materialResources, ...tokens].every(key => (give.resources[key] ?? 0) === (take.resources[key] ?? 0))
    && JSON.stringify(give.cards) === JSON.stringify(take.cards)) return 'Choose different trade terms.';
  return null;
}

export function hasTradeSelection(give: TeamTradeSide, take: TeamTradeSide): boolean {
  return [give, take].some(
    side => side.cards.length > 0 || Object.values(side.resources).some(n => (n ?? 0) > 0),
  );
}

/** Actionable imbalance hint for the trade builder (falls back to validateTradeSides). */
export function tradeBalanceHint(give: TeamTradeSide, take: TeamTradeSide, available?: Pile): string | null {
  const error = validateTradeSides(give, take, available);
  if (!error) return null;
  const sum = (side: TeamTradeSide, keys: readonly (keyof Pile)[]) =>
    keys.reduce((total, key) => total + (side.resources[key] ?? 0), 0);
  const resDiff = sum(give, materialResources) - sum(take, materialResources);
  if (resDiff > 0) return `Resources: receive ${resDiff} more`;
  if (resDiff < 0) return `Resources: give ${-resDiff} more`;
  const tokDiff = sum(give, tokens) - sum(take, tokens);
  if (tokDiff > 0) return `Tokens: receive ${tokDiff} more`;
  if (tokDiff < 0) return `Tokens: give ${-tokDiff} more`;
  for (const [key, label] of [
    ['ActionCard', 'Action cards'],
    ['ObjectiveCard', 'Objectives'],
    ['Wonder', 'Wonders'],
  ] as const) {
    const diff =
      give.cards.filter(c => key in c).length - take.cards.filter(c => key in c).length;
    if (diff > 0) return `${label}: receive ${diff} more`;
    if (diff < 0) return `${label}: give ${-diff} more`;
  }
  return error;
}

/** A pending offer is incoming only if the other teammate sent it to this seat. */
export function incomingCount<T extends { to: number }>(offers: T[] | undefined, seat: number | undefined): number {
  return seat === undefined ? 0 : (offers ?? []).filter(offer => offer.to === seat).length;
}
