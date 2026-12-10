import type { Game } from './types';

export type MapLayout = 'Standard' | 'CommunityV1';

/** Old saves omit options.map; home_layout controls seats, not map geometry. */
export function mapLayout(game: Pick<Game, 'options'> | null | undefined): MapLayout {
  return game?.options?.map ?? 'Standard';
}

export function mapLayoutName(game: Pick<Game, 'options'> | null | undefined): string {
  return mapLayout(game) === 'CommunityV1' ? 'Community map' : 'Standard map';
}
