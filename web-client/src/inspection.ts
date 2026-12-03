import type { Session, View, UnitKind, Resource, PublicInspectionRow } from './types.ts';

/** A display-only projection for the existing panels. The authoritative view and seat
 * remain untouched. Every action-bearing field is empty/null; no engine query is used. */
export function inspectionSession(session: Session): Session {
  const context = session.inspection;
  const original = session.view;
  if (!context || !original) return session;
  const data = original.publicInspection?.find(p => p.subject === context.subject);
  const player = original.players.find(p => p.index === context.subject);
  if (!data || !player) return session;
  const rows = data.sections;
  const cities = player.cities.map(city => ({
    ...city, capital: player.capital === city.position,
    maxPerTile: rows.collect.find(r => r.position === city.position)?.maxPerTile ?? 1,
    maxRange2: rows.collect.find(r => r.position === city.position)?.maxRange2 ?? 0, canActivate: true,
    activationMood: city.mood, activationCapacity: city.capacity, reason: null,
    ...data.cityDetails?.find(c => c.position === city.position),
    choices: rows.collect.filter(r => r.position === city.position && r.target)
      .map(r => ({ position: r.target!, pile: r.payment ?? {} })),
  }));
  const view: View = {
    ...original, canPlay: false, canEndTurn: false, canUndo: false, canRedo: false,
    decision: null, choiceDecision: null, objectiveDecision: null, explorationDecision: null,
    earlyChoices: [], actionCards: [], objectiveCards: [], wonderCards: [],
    collectActions: [], happinessActions: [], stopMovement: null,
    cities,
    cityActions: cities.map(city => ({
      position: city.position,
      buildings: rows.cities.filter(r => r.position === city.position).map(r => ({
        name: r.name, owned: !!r.owned, required: r.requirement ?? '', payment: r.payment ?? {},
        reason: r.reason ?? null, moodWillDecrease: false, choices: [],
      })),
      recruits: rows.recruit.filter(r => r.position === city.position && ['Settler', 'Infantry', 'Cavalry', 'Elephant', 'Ship'].includes(r.name)).map(r => ({
        type: r.name as UnitKind, payment: r.payment ?? {}, available: r.available ?? 0,
        limit: r.limit, reason: r.reason ?? null,
      })),
      leaders: rows.recruit.filter(r => r.position === city.position && r.id).map(r => ({
        id: String(r.id), name: r.name, description: r.description ?? '', abilities: r.abilities ?? [],
        payment: r.payment ?? {},
      })),
      happiness: rows.happiness.filter(r => r.position === city.position).map(r => ({
        name: r.name, steps: r.steps ?? 1, mood: r.name, payment: r.payment ?? {},
        action: null, reason: r.reason ?? null,
      })),
    })),
    advances: rows.advances.filter(r => r.id && r.group).map((r: PublicInspectionRow, index) => ({
      id: String(r.id ?? r.name), name: r.name, description: r.description ?? '',
      group: r.group ?? '', order: r.order ?? index, owned: !!r.owned,
      payment: r.payment ?? {}, costAmount: Object.values(r.payment ?? {}).reduce((a, b) => a + (b ?? 0), 0),
      costResources: Object.keys(r.payment ?? {}) as Resource[],
      required: r.required ?? r.requirement ?? null, bonus: r.bonus ?? null, unlocks: r.unlocks ?? null,
      reason: null, payments: [], action: null,
    })),
    specialActions: rows.abilities.map(r => ({
      name: r.name, description: r.description ?? '', cost: r.payment, free: r.free,
      position: r.position ?? null, reason: r.reason ?? null, action: null,
    })), unavailableSpecialActions: [],
    units: (session.game?.players.find(p => p.id === context.subject)?.units ?? []).flatMap(u => [
      { id: u.id, position: u.position, type: u.unit_type, carrier: u.carrier_id ?? null, movementNotes: rows.move.find(r => r.id === u.id)?.description?.split(' · ') ?? [] },
      ...(u.carried_units ?? []).map(c => ({ id: c.id, position: u.position, type: c.unit_type, carrier: u.id })),
    ]),
    settlers: [], influence: [],
  };
  view.settlers = (view.units ?? []).filter(u => u.type === 'Settler').map(u => ({
    id: u.id, position: u.position, foundReason: null, foundAction: null, destinations: [],
  }));
  return { ...session, view, availableOnly: false };
}
