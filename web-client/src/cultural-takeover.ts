import type { Game } from './types';

/** A resolved, owned continuation. Bare legacy/global markers are not authority. */
export function culturalTakeoverKey(game: Game | null, seat: number | undefined): string | null {
  if (!game || seat === undefined || game.current_player_index !== seat) return null;
  for (const effect of game.permanent_effects ?? []) {
    if (!effect || typeof effect !== 'object' || !('CulturalTakeoverPending' in effect)) continue;
    const pending = effect.CulturalTakeoverPending as Record<string, unknown> | null;
    if (!pending || pending.player !== seat || pending.age !== game.age || pending.round !== game.round ||
      ![15, 16].includes(pending.card as number) || !Number.isInteger(pending.action)) continue;
    return JSON.stringify([game.board_history?.id, seat, pending.age, pending.round, pending.action, pending.card]);
  }
  return null;
}
