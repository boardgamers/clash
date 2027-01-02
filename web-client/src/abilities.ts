import type { Move, Pile, Session, View } from './types.ts';

type Offer = NonNullable<View['specialActions']>[number];
export function abilityKey(offer: Offer) {
  // A city-bound action is one ability with several legal targets.
  if (!offer.action) return JSON.stringify([offer.name]);
  return JSON.stringify(offer.action, (key, value) => (key === 'city' ? undefined : value));
}
export function groupAbilities(offers: Offer[] = []) {
  const groups = new Map<string, { key: string; offer: Offer; offers: Offer[] }>();
  for (const offer of offers) {
    const key = abilityKey(offer);
    const group = groups.get(key);
    if (group) group.offers.push(offer);
    else groups.set(key, { key, offer, offers: [offer] });
  }
  return [...groups.values()];
}
export function activeCityAbility(s: Session) {
  if (!s.abilitiesOpen || s.mode !== 'overview' || !s.view?.canPlay || s.view.decision) return;
  return groupAbilities(s.view.specialActions).find(
    (group) => group.key === s.abilityChoice && group.offers.every((offer) => offer.position),
  );
}


export function abilityReason(reason?: string | null) {
  if (reason === 'Custom action cannot be played' || reason === 'Custom action not available') return 'Unavailable';
  if (reason === 'Not enough resources for action type') return 'Not enough resources';
  return reason ?? '';
}

export interface LeaderModifierAbility {
  kind: 'collect' | 'happiness';
  name: string;
  description: string;
  cost?: Pile;
  free: boolean;
  city?: string;
  variant: Move;
  variantIndex?: number;
}

function modifierId(value: Move): string | undefined {
  if (!value || typeof value !== 'object') return undefined;
  const modifier = (value as { Special?: { Modifier?: unknown } }).Special?.Modifier;
  return typeof modifier === 'string' ? modifier : undefined;
}

function leaderCityPosition(session: Session, leader: string): string | undefined {
  const subject = session.inspection?.subject ?? session.seat;
  const player = session.game?.players.find((p) => p.id === subject);
  if (!player) return undefined;
  const unit = (player.units ?? []).find(
    (u) => typeof u.unit_type === 'object' && u.unit_type !== null && (u.unit_type as { Leader?: string }).Leader === leader,
  );
  if (!unit) return undefined;
  return (player.cities ?? []).some((c) => c.position === unit.position) ? unit.position : undefined;
}

/** Leader action-modifier abilities (Collect/Happiness variants) exposed in Abilities as direct shortcuts. */
export function leaderModifierAbilities(session: Session): LeaderModifierAbility[] {
  const view = session.view;
  if (!view) return [];
  const result: LeaderModifierAbility[] = [];
  for (const offer of view.collectActions ?? []) {
    if (modifierId(offer.value) === 'Tributes') {
      result.push({
        kind: 'collect',
        name: offer.name,
        description:
          "Once per turn, pay 2 mood tokens to Collect from Acamapichtli's city as a free action, if its size is 3 or less.",
        cost: offer.payment,
        free: offer.free,
        city: leaderCityPosition(session, 'Acamapichtli'),
        variant: offer.value,
      });
    }
  }
  for (const [index, offer] of (view.happinessActions ?? []).entries()) {
    if (modifierId(offer.value) === 'StatesmanIncreaseHappiness') {
      result.push({
        kind: 'happiness',
        name: offer.name,
        description:
          "As a free action, you may use 'Increase happiness' to increase happiness in the leader city.",
        cost: offer.surcharge,
        free: offer.free,
        city: leaderCityPosition(session, 'Caesar'),
        variant: offer.value,
        variantIndex: index,
      });
    }
  }
  return result;
}
