import type { CardEvent, Game, View, WonderCard } from './types.ts';
import { wonderName } from './wonder-names.ts';

export type DiscardTab = 'actions' | 'events' | 'objectives' | 'wonders';
export type DiscardEntry = {
  id: number | string;
  name: string;
  label: string;
  rules: string[];
  tactics?: { name: string; description: string } | null;
  wonder?: WonderCard;
  event?: CardEvent | null;
};

// Read only explicitly recorded public piles, never infer identities from cards
// absent from the deck/hand or from historical logs (which can predate recycling).
export function discardedCards(game: Game | null, view: View | null): Record<DiscardTab, DiscardEntry[]> {
  return {
    actions: [...(game?.action_cards_discarded ?? [])].reverse().map(id => {
      const card = view?.cardCatalog?.find(c => c.id === id);
      return { id, name: card?.name ?? `Action card ${id}`, label: `Action · A${id}`,
        rules: card ? [card.description] : [], tactics: card?.tactics, event: card?.event };
    }),
    events: [...(game?.incidents_discarded ?? [])].reverse().map(id => {
      const card = view?.eventCatalog?.find(c => c.id === id);
      return { id, name: card?.name ?? `Event card ${id}`, label: `Event · E${id}`, rules: card?.rules ?? [],
        event: { id, baseEffectKind: card?.baseEffectKind } };
    }),
    objectives: [...(game?.objective_cards_discarded ?? [])].reverse().map(id => {
      const card = view?.objectiveCatalog?.find(c => c.id === id);
      return { id, name: card?.name ?? `Objective card ${id}`, label: `Objective · O${id}`,
        rules: card?.objectives.map(o => `${o.name} · ${o.timing}: ${o.description}`) ?? [] };
    }),
    wonders: [...(game?.wonders_discarded ?? [])].reverse().map(id => {
      const card = view?.wonderCatalog?.find(c => c.id === id);
      return { id, name: card?.name ?? wonderName(id), label: 'Wonder', rules: card ? [card.description] : [], wonder: card };
    }),
  };
}
