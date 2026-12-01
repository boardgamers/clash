import type { MoveDestination, UnitView } from './types';
export const boardingCarrier = (d: MoveDestination) => d.pirateCarrier != null ? -d.pirateCarrier - 1 : d.carrier;
export interface BoardingGroup { carrier: number; units: number[] }
const unitTypeName = (u: Pick<UnitView, 'type'>) => (typeof u.type === 'string' ? u.type : u.type.Leader);

/**
 * True iff the selected passengers admit at least two genuinely distinct
 * canonical ship-load distributions (up to symmetry of equivalent ships and
 * equivalent passengers).
 */
export function boardingHasChoice(
  ids: readonly number[],
  units: readonly UnitView[],
  optionsForUnit: (id: number) => MoveDestination[],
  nameOf: (unit: UnitView) => string = unitTypeName,
): boolean {
  if (!ids.length) return false;
  const unitById = new Map(units.map(u => [u.id, u]));
  const passengerKey = (u: UnitView) =>
    JSON.stringify([nameOf(u), [...(u.movementNotes ?? [])].sort()]);
  const pKeys = ids.map(id => {
    const u = unitById.get(id);
    return u ? passengerKey(u) : JSON.stringify([`#${id}`, []]);
  });

  const carrierCapacity = new Map<number, number>();
  const perUnitCarriers: number[][] = ids.map(id => {
    const seen = new Set<number>();
    const list: number[] = [];
    for (const offer of optionsForUnit(id)) {
      const carrier = boardingCarrier(offer);
      if (carrier == null || Object.values(offer.payment ?? {}).some(Boolean) || seen.has(carrier)) continue;
      seen.add(carrier);
      list.push(carrier);
      if (!carrierCapacity.has(carrier)) carrierCapacity.set(carrier, offer.carrierCapacity ?? 2);
    }
    return list;
  });

  const carriers = [...carrierCapacity.keys()].sort((a, b) => a - b);
  if (carriers.length < 2) return false;
  const carrierIndex = new Map(carriers.map((c, i) => [c, i]));

  const carrierKeys: string[] = [];
  const remaining: number[] = [];
  const allowedMasks: string[] = [];
  for (let ci = 0; ci < carriers.length; ci++) {
    const carrier = carriers[ci];
    const isPirate = carrier < 0;
    const capacity = carrierCapacity.get(carrier) ?? 2;
    const existing = isPirate ? [] : units.filter(u => u.carrier === carrier);
    const existingKeys = existing.map(passengerKey).sort();
    const shipNotes = isPirate ? [] : [...(unitById.get(carrier)?.movementNotes ?? [])].sort();
    carrierKeys.push(JSON.stringify([isPirate, capacity, existingKeys, shipNotes]));
    remaining.push(Math.max(0, capacity - existing.length));
    allowedMasks.push(perUnitCarriers.map(list => (list.includes(carrier) ? '1' : '0')).join(''));
  }

  const allowedCarriers = perUnitCarriers.map(list =>
    list.map(c => carrierIndex.get(c)!).sort((a, b) => a - b),
  );
  const loads: string[][] = carriers.map(() => []);
  let firstCanonical: string | null = null;
  let steps = 0;

  function search(index: number): boolean {
    if (++steps > 4096) return true;
    if (index === ids.length) {
      const canonical = carrierKeys
        .map((ck, ci) => `${ck}=>${[...loads[ci]].sort().join(',')}`)
        .sort()
        .join('|');
      if (firstCanonical === null) {
        firstCanonical = canonical;
        return false;
      }
      return canonical !== firstCanonical;
    }
    const tried = new Set<string>();
    for (const ci of allowedCarriers[index]) {
      if (loads[ci].length >= remaining[ci]) continue;
      const sym = `${carrierKeys[ci]}|${allowedMasks[ci]}|${[...loads[ci]].sort().join(',')}`;
      if (tried.has(sym)) continue;
      tried.add(sym);
      loads[ci].push(pKeys[index]);
      if (search(index + 1)) return true;
      loads[ci].pop();
    }
    return false;
  }

  return search(0);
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
