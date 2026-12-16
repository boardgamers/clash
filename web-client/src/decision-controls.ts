import type { Decision, Game, MapPick, TradeRouteMarketOutcome, View } from './types.ts';

export const researchDecision = (view: View | null | undefined) => !!view?.decision?.advanceSelection;

/** Selected ships become Settlers; every unselected ship becomes Infantry. */
export function shipConversionDecision(decision?: Decision | null): boolean {
  return decision?.origin?.SpecialAdvance === 'ShipConstruction' &&
    decision.fields.length === 0 && decision.options.length > 0 &&
    decision.options.every((option) => option.mapTarget?.kind === 'unit' && option.mapTarget.unitType === 'Ship');
}

export function captiveUnitType(value: unknown): 'Infantry' | 'Cavalry' | 'Elephant' | null {
  if (!value || typeof value !== 'object' || !('unit_type' in value)) return null;
  const type = (value as { unit_type?: unknown }).unit_type;
  return type === 'Infantry' || type === 'Cavalry' || type === 'Elephant' ? type : null;
}

/** Post-battle Aztecs Captives capture choice (excludes Human Sacrifice spending). */
export function captiveCaptureDecision(decision?: Decision | null): boolean {
  return (
    decision?.origin?.SpecialAdvance === 'Captives' &&
    decision.fields.length === 0 &&
    decision.min === 0 &&
    decision.max > 0 &&
    decision.options.length > 0
  );
}

export function defaultDecisionSelection(decision?: Decision | null): number[] {
  const defaults = decision?.tradeRouteMarkets?.defaultSelected;
  if (defaults?.length) {
    return decision!.options.flatMap((option, index) =>
      typeof option.value === 'number' && defaults.includes(option.value) ? [index] : [],
    );
  }
  if (captiveCaptureDecision(decision)) {
    const priority = { Elephant: 0, Cavalry: 1, Infantry: 2 } as const;
    const limit = Math.min(decision!.max, decision!.options.length);
    return decision!.options
      .map((option, index) => ({
        index,
        rank: priority[captiveUnitType(option.value) ?? 'Infantry'],
      }))
      .sort((a, b) => a.rank - b.rank || a.index - b.index)
      .slice(0, limit)
      .map(({ index }) => index)
      .sort((a, b) => a - b);
  }
  return [];
}

export function tradeRouteMarketOutcome(
  decision: Decision | null | undefined,
  selected: number[],
): TradeRouteMarketOutcome | null {
  const info = decision?.tradeRouteMarkets;
  if (!info) return null;
  const players = selected
    .map((index) => decision!.options[index]?.value)
    .filter((value): value is number => typeof value === 'number')
    .sort((a, b) => a - b);
  return (
    info.outcomes.find(
      (outcome) =>
        outcome.players.length === players.length &&
        outcome.players.every((player, index) => player === players[index]),
    ) ?? null
  );
}

/** Only the public commitment status is shown, never a hidden card's identity. */
export function opponentTacticsLabel(decision: Pick<Decision, 'tacticsSelection' | 'opponentTactics'>): string | null {
  if (!decision.tacticsSelection) return null;
  switch (decision.opponentTactics) {
    case 'played': return 'Opponent played a face-down tactics card.';
    case 'pending': return 'Opponent has not chosen tactics yet.';
    case 'none': return 'Opponent is not playing a tactics card.';
    default: return null;
  }
}

export function mapDecisionOptions(decision?: Decision | null) {
  if (!decision?.options.length || decision.fields.length) return [];
  const options = decision.options;
  return options.every(
    (o) =>
      o.position &&
      (o.mapTarget ||
        (o.value === o.position && options.filter((other) => other.position === o.position).length === 1)),
  )
    ? options
    : [];
}

type StructureTarget = string | { Building: string } | { Wonder: string };

/** Stable key shared by decision options, influence offers and board models. */
export function structureKey(structure: StructureTarget) {
  if (typeof structure === 'string') return structure;
  return 'Building' in structure ? `Building:${structure.Building}` : `Wonder:${structure.Wonder}`;
}

export function mapDecisionIndex(decision: Decision, position: string, pick: MapPick) {
  const options = mapDecisionOptions(decision);
  if (pick.kind === 'decision') {
    const index = pick.decisionIndex ?? -1;
    return options[index]?.position === position ? index : -1;
  }
  if (pick.kind === 'unit') {
    return options.findIndex(
      (o) =>
        o.position === position &&
        (!o.mapTarget ||
          (o.mapTarget.kind === 'unit' &&
            o.mapTarget.player === pick.player &&
            o.mapTarget.unit === pick.unit)),
    );
  }
  if (pick.structure) {
    // A clicked building model chooses exactly that structure.
    const exact = options.findIndex(
      (o) =>
        o.position === position &&
        o.mapTarget?.kind === 'structure' &&
        structureKey(o.mapTarget.structure) === pick.structure,
    );
    if (exact >= 0) return exact;
  }
  const matches = options.flatMap((o, index) => (o.position === position ? [index] : []));
  // A tile or stack click must never silently choose one of several pieces.
  return matches.length === 1 ? matches[0] : -1;
}

export function toggleDecisionSelection(decision: Decision, selected: number[], index: number) {
  if (!decision.options[index]) return selected;
  if (selected.includes(index)) return selected.filter((i) => i !== index);
  if (decision.objectiveExchange) {
    const role = decision.options[index].exchangeRole;
    if (!role) return selected;
    return [...selected.filter((i) => decision.options[i]?.exchangeRole !== role), index];
  }
  if (decision.max === 1) return [index];
  return selected.length < decision.max ? [...selected, index] : selected;
}

/** Calendar may have an uncommitted prompt without an action-log entry. */
export function calendarDecision(game: Game | null): boolean {
  const type = game?.events?.at(-1)?.event_type;
  if (!type || typeof type !== 'object') return false;
  const custom = type.CustomAction;
  return !!custom && typeof custom === 'object' && 'action' in custom && custom.action === 'Calendar';
}

/** Cancel an initial ability prompt or refund a pending government-change payment. */
export function canCancelAbility(game: Game | null, view: View | null): boolean {
  if (!game || !view?.decision || !view.canUndo) return false;
  if (calendarDecision(game)) return true;
  const governmentChoice = view.decision.options.some((option) =>
    option.value && typeof option.value === 'object' && 'new_government' in option.value);
  if (governmentChoice) return true; // Undo refunds the optional government-change payment.
  const actions = game.log?.at(-1)?.rounds.at(-1)?.turns.at(-1)?.actions;
  const action = actions?.[game.log_index - 1]?.action;
  return !!(action && typeof action === 'object' && 'Playing' in action &&
    typeof action.Playing === 'object' && action.Playing !== null && 'Custom' in action.Playing);
}
