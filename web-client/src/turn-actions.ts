import type { Game, View } from './types.ts';

/** A reaction changes activePlayer, not the owner of the public turn budget. */
export function turnActions(game: Game | null, view: View | null, playback: boolean) {
  if (!game || !view || playback || view.civilizationDraft || game.round < 1 || game.round > 3)
    return null;
  if (game.state !== 'Playing' && !(game.state && typeof game.state === 'object' && 'Movement' in game.state))
    return null;
  const player = view.players.find((p) => p.index === game.current_player_index);
  return player ? { civilization: player.civilization, remaining: game.actions_left } : null;
}
