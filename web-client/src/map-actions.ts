import type { Game, MoveDestination, View } from './types';

export function canMoveOnMap(view: View | null, game: Game | null) {
  return (
    !!view &&
    !view.decision &&
    !view.explorationDecision &&
    !view.choiceDecision &&
    !view.objectiveDecision &&
    (!!view.stopMovement || (view.canPlay && (game?.actions_left ?? 0) > 0))
  );
}

export function moveOrigins(
  view: View | null,
  game: Game | null,
  target: string,
  destinations: (units: number[]) => MoveDestination[],
) {
  if (!canMoveOnMap(view, game)) return [];
  return (view?.units ?? []).filter(
    (unit) =>
      // Units aboard ships may disembark onto the tile they already occupy.
      (unit.position !== target || unit.carrier !== null) &&
      destinations([unit.id]).some((route) => route.position === target),
  );
}

// Only engine-approved passenger moves are offered; the ship itself stays at sea.
export function passengerLandings(
  view: View | null,
  ships: number[],
  destinations: (ids: number[]) => MoveDestination[],
  selectedCargo?: number[],
) {
  const passengers = selectedCargo?.length
    ? (view?.units ?? []).filter((u) => u.carrier !== null && selectedCargo.includes(u.id))
    : (view?.units ?? []).filter((u) => u.carrier !== null && ships.includes(u.carrier));
  if (!passengers.length) return [];
  const groups = [passengers.map((u) => u.id), ...passengers.map((u) => [u.id])];
  const targets = new Map<string, number[]>();
  for (const group of groups)
    for (const d of destinations(group)) {
      if (d.terrain !== 'Water' && d.terrain !== 'Unexplored' && !targets.has(d.position))
        targets.set(d.position, group);
    }
  return [...targets].map(([position, units]) => ({ position, units }));
}

const CITY_LIMIT = 7;

/** Return raze info when attacking an enemy city with no available city centers left. */
export function cityRazeWarning(
  game: Pick<Game, 'players'> | null | undefined,
  seat: number | undefined,
  destination: Pick<MoveDestination, 'position' | 'attack'> | null | undefined,
): { goldReward: number } | null {
  if (!game || seat === undefined || !destination?.attack) return null;
  const attacker = game.players.find((p) => p.id === seat);
  if (!attacker) return null;
  const cityLimit = CITY_LIMIT - (attacker.destroyed_structures?.cities ?? 0);
  if ((attacker.cities?.length ?? 0) < cityLimit) return null;
  const targetCity = game.players
    .filter((p) => p.id !== seat)
    .flatMap((p) => p.cities ?? [])
    .find((c) => c.position === destination.position);
  if (!targetCity) return null;
  const pieces = Object.entries(targetCity.city_pieces ?? {}).reduce<number>(
    (count, [key, value]) =>
      count + (key === 'wonders' ? (Array.isArray(value) ? value.length : 0) : typeof value === 'number' ? 1 : 0),
    0,
  );
  return { goldReward: 1 + pieces };
}
