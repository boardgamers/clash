import type { BoardFrame, BoardFrameDelta, City, Player, Terrain } from './types.ts';

type RawBoardHistory = {
  id: string;
  frames?: BoardFrame[];
  deltas?: BoardFrameDelta[];
};

const cmpPos = (a: string, b: string) => (a < b ? -1 : a > b ? 1 : 0);

/** Expand delta-encoded engine board history into hydrated BoardFrame snapshots with structural sharing. */
export function hydrateBoardFrames(history: RawBoardHistory | undefined | null): BoardFrame[] {
  if (!history) return [];
  if (history.frames) return history.frames;
  const deltas = history.deltas;
  if (!deltas?.length) return [];
  const result: BoardFrame[] = [];
  let tiles: [string, Terrain][] = [];
  let players: Player[] = [];
  let age = 0;
  let round = 0;
  for (const delta of deltas) {
    if (delta.age !== undefined) age = delta.age;
    if (delta.round !== undefined) round = delta.round;
    if (delta.tiles_removed?.length || delta.tiles?.length) {
      const map = new Map<string, Terrain>(tiles);
      for (const pos of delta.tiles_removed ?? []) map.delete(pos);
      for (const [pos, terrain] of delta.tiles ?? []) map.set(pos, terrain);
      tiles = [...map.entries()].sort((a, b) => cmpPos(a[0], b[0]));
    }
    if (delta.players_removed?.length || delta.players?.length) {
      const removed = new Set(delta.players_removed ?? []);
      const byId = new Map<number, Player>();
      for (const p of players) if (!removed.has(p.id)) byId.set(p.id, p);
      for (const dp of delta.players ?? []) {
        const prev = byId.get(dp.id);
        let cities = prev?.cities ?? [];
        if (dp.cities_removed?.length || dp.cities?.length) {
          const cmap = new Map<string, City>(cities.map((c) => [c.position, c]));
          for (const pos of dp.cities_removed ?? []) cmap.delete(pos);
          for (const c of dp.cities ?? []) cmap.set(c.position, c);
          cities = [...cmap.values()].sort((a, b) => cmpPos(a.position, b.position));
        }
        let units = prev?.units ?? [];
        if (dp.units_removed?.length || dp.units?.length) {
          const umap = new Map(units.map((u) => [u.id, u]));
          for (const id of dp.units_removed ?? []) umap.delete(id);
          for (const u of dp.units ?? []) umap.set(u.id, u);
          units = [...umap.values()].sort((a, b) => a.id - b.id);
        }
        byId.set(dp.id, {
          id: dp.id,
          civilization: dp.civilization ?? prev?.civilization ?? '',
          resources: dp.resources ?? prev?.resources ?? {},
          resource_limit: dp.resource_limit ?? prev?.resource_limit ?? {},
          cities,
          units,
        });
      }
      players = [...byId.values()].sort((a, b) => a.id - b.id);
    }
    result.push({
      ...(delta.combat ? { combat: delta.combat } : {}),
      cursor: delta.cursor,
      actor: delta.actor ?? null,
      ended_turn: delta.ended_turn ?? false,
      title: delta.title,
      age,
      round,
      tiles,
      ...(delta.effects?.length ? { effects: delta.effects } : {}),
      players,
    });
  }
  return result;
}
