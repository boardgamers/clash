import type { ActionCard, Decision, Pile, PlayerView, View } from './types.ts';
export type CardRule = Pick<ActionCard, 'id' | 'name' | 'description' | 'free' | 'tactics' | 'event'>;
export interface PendingActionCardContext {
  card: CardRule;
  player: PlayerView | null;
  target: PlayerView | null;
  cost: Pile | null;
}
export interface CardReference {
  name: string;
  card: CardRule;
}
export function cardReferences(view: View | null | undefined): CardReference[] {
  const catalog = view?.cardCatalog ?? [];
  const refs = new Map(catalog.map((card) => [card.name.toLowerCase(), { name: card.name, card }]));
  for (const card of catalog) {
    if (card.tactics && !refs.has(card.tactics.name.toLowerCase())) {
      refs.set(card.tactics.name.toLowerCase(), { name: card.tactics.name, card });
    }
  }
  return [...refs.values()];
}

/** Resolve only the public declaration, never infer a card from an opponent's hand or title. */
export function pendingActionCard(view: View | null | undefined, decision: Decision): CardRule | null {
  return view?.cardCatalog?.find((card) => card.id === decision.pendingActionCard) ?? null;
}

/** Public Subterfuge declaration context: card rules, acting player, optional target, and printed cost. */
export function pendingActionCardContext(
  view: View | null | undefined,
  decision: Decision,
): PendingActionCardContext | null {
  const card = pendingActionCard(view, decision);
  if (!card) return null;
  const players = view?.players ?? [];
  const player =
    decision.pendingActionCardPlayer !== undefined
      ? (players.find((p) => p.index === decision.pendingActionCardPlayer) ?? null)
      : null;
  const target =
    decision.pendingActionCardTarget !== undefined
      ? (players.find((p) => p.index === decision.pendingActionCardTarget) ?? null)
      : null;
  const cost =
    decision.pendingActionCardCost && Object.values(decision.pendingActionCardCost).some(Boolean)
      ? decision.pendingActionCardCost
      : null;
  return { card, player, target, cost };
}
