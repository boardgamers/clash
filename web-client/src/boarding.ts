import type { MoveDestination, UnitView } from './types';
export const boardingCarrier = (d: MoveDestination) => d.pirateCarrier != null ? -d.pirateCarrier - 1 : d.carrier;
export interface BoardingGroup { carrier: number; units: number[] }

export interface SeaTransportState {
  position: string;
  shipIds: number[];
  cargoIds: number[];
  totalLand: number;
  departingCap: number;
  stayingCap: number;
  leftBehind: number;
  overDeparting: boolean;
  overStaying: boolean;
  valid: boolean;
  /** `undefined` when `cargoIds` exactly equals the selected ships' existing passengers. */
  transportUnits: number[] | undefined;
}

/**
 * Expands a ship-only selection to include those ships' currently carried land units.
 * Leaves non-ship selections or selections that already contain carried land units unchanged.
 */
export function expandShipSelectionWithCargo(
  ids: readonly number[],
  units: readonly UnitView[],
): number[] {
  const byId = new Map(units.map((u) => [u.id, u]));
  const ships = ids.filter((id) => byId.get(id)?.type === 'Ship');
  const cargo = ids.filter((id) => {
    const u = byId.get(id);
    return u != null && u.carrier !== null;
  });
  if (!ships.length || cargo.length) return [...ids];
  const shipSet = new Set(ships);
  const carried = units
    .filter((u) => u.carrier !== null && shipSet.has(u.carrier) && !ids.includes(u.id))
    .map((u) => u.id);
  return [...ids, ...carried];
}

/**
 * Computes the next unit selection when toggling `clickedId` in the movement unit picker.
 * On sea hexes, Ships and carried Land Units can be selected together to form a sea-space
 * transport pool move while keeping zero-extra-click defaults for normal ship sailing.
 */
export function toggleMoveUnitSelection(
  selectedIds: readonly number[],
  clickedId: number,
  units: readonly UnitView[],
): number[] {
  const byId = new Map(units.map((u) => [u.id, u]));
  const clicked = byId.get(clickedId);
  if (!clicked) return [...selectedIds];

  const isSeaUnit = (u: UnitView) => u.type === 'Ship' || u.carrier !== null;
  if (!isSeaUnit(clicked)) {
    if (selectedIds.includes(clickedId)) return selectedIds.filter((id) => id !== clickedId);
    return [
      ...selectedIds.filter((id) => {
        const u = byId.get(id);
        return u != null && u.position === clicked.position && !isSeaUnit(u);
      }),
      clickedId,
    ];
  }

  const sameHex = selectedIds.filter((id) => {
    const u = byId.get(id);
    return u != null && u.position === clicked.position && isSeaUnit(u);
  });

  if (sameHex.includes(clickedId)) {
    return sameHex.filter((id) => id !== clickedId);
  }

  if (clicked.type !== 'Ship') {
    // Toggling a carried land unit ON keeps any selected ships and other cargo.
    return [...sameHex, clickedId];
  }

  // Toggling a Ship ON:
  // - If no carried land units are selected yet, automatically include this ship's passengers.
  // - If other ships are already selected and all currently selected cargo belongs to those
  //   selected ships, also include this ship's passengers (normal multi-ship fleet selection).
  // - If carried land units were already selected independently (e.g. picking 4 army units
  //   first, then clicking unmoved ships), preserve the user's chosen cargo without pulling
  //   in this ship's old passengers.
  const selectedShips = sameHex.filter((id) => byId.get(id)?.type === 'Ship');
  const selectedCargo = sameHex.filter((id) => byId.get(id)?.carrier !== null);
  const selectedShipSet = new Set(selectedShips);
  const cargoBelongsToSelectedShips =
    selectedShips.length > 0 &&
    selectedCargo.every((id) => {
      const carrier = byId.get(id)?.carrier;
      return carrier !== null && carrier !== undefined && selectedShipSet.has(carrier);
    });
  if (selectedCargo.length === 0 || cargoBelongsToSelectedShips) {
    const carried = units
      .filter((u) => u.carrier === clickedId && !sameHex.includes(u.id))
      .map((u) => u.id);
    return [...sameHex, clickedId, ...carried];
  }
  return [...sameHex, clickedId];
}

/**
 * Evaluates sea-space transport pool capacity and `transport_units` payload for a selection.
 * Returns `null` when no Ships are selected.
 */
export function seaTransportState(
  selectedUnits: readonly number[],
  units: readonly UnitView[],
  shipCapacity: number,
): SeaTransportState | null {
  const byId = new Map(units.map((u) => [u.id, u]));
  const selected = selectedUnits.map((id) => byId.get(id)).filter((u): u is UnitView => !!u);
  const ships = selected.filter((u) => u.type === 'Ship');
  if (!ships.length) return null;

  const position = ships[0].position;
  const allSamePosition = selected.every((u) => u.position === position);
  const cargo = selected.filter((u) => u.carrier !== null);
  const shipIds = ships.map((u) => u.id);
  const cargoIds = cargo.map((u) => u.id).sort((a, b) => a - b);
  const shipSet = new Set(shipIds);

  const shipsHere = units.filter((u) => u.position === position && u.type === 'Ship');
  const stayingShips = shipsHere.filter((u) => !shipSet.has(u.id));
  const landHere = units.filter((u) => u.position === position && u.carrier !== null);

  const departingCap = ships.length * shipCapacity;
  const stayingCap = stayingShips.length * shipCapacity;
  const leftBehind = landHere.length - cargo.length;
  const overDeparting = cargo.length > departingCap;
  const overStaying = leftBehind > stayingCap;
  const valid = allSamePosition && !overDeparting && !overStaying;

  const defaultCargoIds = landHere
    .filter((u) => u.carrier !== null && shipSet.has(u.carrier))
    .map((u) => u.id)
    .sort((a, b) => a - b);
  const matchesDefault =
    defaultCargoIds.length === cargoIds.length &&
    defaultCargoIds.every((id, i) => id === cargoIds[i]);

  return {
    position,
    shipIds,
    cargoIds,
    totalLand: landHere.length,
    departingCap,
    stayingCap,
    leftBehind,
    overDeparting,
    overStaying,
    valid,
    transportUnits: matchesDefault ? undefined : cargoIds,
  };
}

// Ask the engine about each partial load: this includes existing passengers,
// civilization capacity bonuses and every selected unit's movement restrictions.
export function boardingPlan(ids: number[], position: string,
  query: (ids: number[]) => MoveDestination[], forced?: { unit: number; carrier: number }, preferred: BoardingGroup[] = []): BoardingGroup[] | null {
  const options = new Map(ids.map(id => [id, query([id]).filter(d => d.position === position && boardingCarrier(d) != null && !Object.values(d.payment).some(Boolean))]));
  const groups: BoardingGroup[] = [];
  const ordered = [...ids].sort((a,b) => Number(b === forced?.unit) - Number(a === forced?.unit));
  const cache = new Map<string, boolean>();
  const failed = new Set<string>();
  function assign(index: number): boolean {
    if (index === ordered.length) return true;
    const state = index + ':' + groups.map(g => g.carrier + '=' + [...g.units].sort((a,b)=>a-b).join(',')).sort().join(';');
    if (failed.has(state)) return false;
    const id = ordered[index];
    const prior = preferred.find(g => g.units.includes(id))?.carrier;
    const offers = [...(options.get(id) ?? [])].sort((a,b) => Number(boardingCarrier(b) === prior) - Number(boardingCarrier(a) === prior));
    for (const offer of offers) {
      const carrier = boardingCarrier(offer)!;
      if (forced?.unit === id && forced.carrier !== carrier) continue;
      const existing = groups.find(g => g.carrier === carrier);
      const units = [...(existing?.units ?? []), id];
      const key = carrier + ':' + [...units].sort((a,b)=>a-b).join(',');
      if (!cache.has(key)) cache.set(key, query(units).some(d => d.position === position && boardingCarrier(d) === carrier && !Object.values(d.payment).some(Boolean)));
      if (!cache.get(key)) continue;
      if (existing) existing.units.push(id); else groups.push({carrier, units:[id]});
      if (assign(index+1)) return true;
      if (existing) existing.units.pop(); else groups.pop();
    }
    failed.add(state);
    return false;
  }
  return assign(0) ? groups : null;
}
