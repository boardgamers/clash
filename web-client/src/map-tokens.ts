import type { City, Player } from './types.ts';

type TokenPlayer = Pick<Player, 'id' | 'civilization' | 'custom_data'>;

export interface MapTokenOwner {
  owner: number;
  civilization: string;
}

export interface ExplorerToken extends MapTokenOwner {
  position: string;
}

/** Count Cleopatra's Beloved culture tokens protecting a city. */
export function cityBelovedProtection(
  player: Pick<Player, 'custom_data'> | null | undefined,
  position: string,
): number {
  const value = player?.custom_data?.[['Beloved', position].join(':')]?.Number;
  return typeof value === 'number' && Number.isFinite(value) && value > 0 ? Math.floor(value) : 0;
}

/** Return the civilization that placed a Druidic Influence marker on a Barbarian city, if any. */
export function cityDruidicMarker(
  city: Pick<City, 'influence_marker'> | null | undefined,
  players: readonly Pick<Player, 'id' | 'civilization'>[],
): MapTokenOwner | null {
  if (typeof city?.influence_marker !== 'number' || !Number.isFinite(city.influence_marker)) return null;
  const markerOwner = players.find((player) => player.id === city.influence_marker);
  return markerOwner ? { owner: markerOwner.id, civilization: markerOwner.civilization } : null;
}

/** List all Erik the Red Explorer tokens placed on the map. */
export function allExplorerTokens(players: readonly TokenPlayer[]): ExplorerToken[] {
  const tokens: ExplorerToken[] = [];
  const seen = new Set<string>();
  for (const player of players) {
    const positions = player.custom_data?.explorer?.Positions;
    if (!Array.isArray(positions)) continue;
    for (const position of positions) {
      if (typeof position !== 'string' || !position) continue;
      const key = `${player.id}:${position}`;
      if (seen.has(key)) continue;
      seen.add(key);
      tokens.push({ position, owner: player.id, civilization: player.civilization });
    }
  }
  return tokens;
}

/** List Erik the Red Explorer tokens placed on a specific tile. */
export function explorerTokensAt(players: readonly TokenPlayer[], position: string): MapTokenOwner[] {
  return allExplorerTokens(players)
    .filter((token) => token.position === position)
    .map(({ owner, civilization }) => ({ owner, civilization }));
}

export function belovedSummary(count: number): string {
  if (count <= 0) return '';
  return ['Beloved', [String(count), 'culture to attack'].join(' ')].join(' · ');
}

export function druidicSummary(marker: Pick<MapTokenOwner, 'civilization'> | null): string {
  if (!marker) return '';
  return [marker.civilization, 'Druidic Influence'].join(' · ');
}

export function explorerTokenSummary(tokens: readonly Pick<MapTokenOwner, 'civilization'>[]): string {
  if (!tokens.length) return '';
  return [tokens.map((token) => token.civilization).join(', '), 'Explorer Token'].join(' · ');
}
