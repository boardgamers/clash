import type { Game, PlayerView } from './types.ts';

export type RoundStatus = 'done' | 'current' | 'upcoming' | 'left';
export interface PlayerTurn {
  player: PlayerView;
  order?: number;
  status?: RoundStatus;
}

export function roundProgress(
  game: Game | null,
  players: PlayerView[],
  turnOrder?: number[],
): PlayerTurn[] {
  const ring = turnOrder?.length ? turnOrder : players.map((p) => p.index);
  const rankInRing = (seat: number) => {
    const pos = ring.indexOf(seat);
    return pos < 0 ? ring.length + seat : pos;
  };
  const byRing = [...players].sort((a, b) => rankInRing(a.index) - rankInRing(b.index));
  if (!game || game.state === 'Finished' || game.state === 'ChooseCivilization' || game.round < 1)
    return byRing.map((player) => ({ player }));
  const start = game.starting_player_index ?? byRing[0]?.index ?? 0;
  const startPos = byRing.findIndex((p) => p.index === start);
  const ordered = startPos > 0 ? [...byRing.slice(startPos), ...byRing.slice(0, startPos)] : byRing;
  const playing = ordered.filter((p) => !game.dropped_players?.includes(p.index));
  // The turn owner is distinct from activePlayer: an opponent may currently be
  // choosing casualties, placing a settler, or completing an objective.
  const current = playing.findIndex((p) => p.index === game.current_player_index);
  return [...playing, ...ordered.filter((p) => game.dropped_players?.includes(p.index))].map((player) => {
    const index = playing.indexOf(player);
    return {
      player,
      order: index < 0 ? undefined : index + 1,
      status:
        index < 0
          ? 'left'
          : game.round > 3
            ? 'done'
            : current < 0
              ? undefined
              : index < current
                ? 'done'
                : index === current
                  ? 'current'
                  : 'upcoming',
    };
  });
}

export function personalRoundLabel(round: number, status?: RoundStatus): string | null {
  if (round !== 3 || !status || status === 'left') return null;
  return status === 'done'
    ? 'Final turn complete'
    : status === 'current'
      ? 'Your final turn'
      : 'Final turn ahead';
}
