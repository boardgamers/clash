import type { Game, View } from './types';

/** Main-turn actions are public, including while another seat finishes movement.
 * Do not attach the turn owner's count to a private/event responder's banner.
 */
export function showActionMarkers(
  game: Game | null | undefined,
  view: View | null | undefined,
  playback: boolean,
): boolean {
  if (
    !game ||
    !view ||
    playback ||
    game.round > 3 ||
    game.events?.length ||
    view.civilizationDraft ||
    view.decision ||
    view.choiceDecision ||
    view.objectiveDecision ||
    view.explorationDecision ||
    view.activePlayer !== game.current_player_index
  )
    return false;

  return (
    game.state === 'Playing' || (!!game.state && typeof game.state === 'object' && 'Movement' in game.state)
  );
}
