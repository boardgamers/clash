import type { Player, Session } from './types.ts';

/** Only public HUD data: never a borrowed seat, private hand or action-bearing view. */
export type HeaderResources = Pick<Player, 'id' | 'civilization' | 'resources' | 'resource_limit'>;
type Context = Pick<Session, 'game' | 'view' | 'seat' | 'playback' | 'inspection'>;

function publicResources(player: Player): HeaderResources {
  return {
    id: player.id,
    civilization: player.civilization,
    resources: player.resources,
    resource_limit: player.resource_limit,
  };
}

export function headerResources({
  game,
  view,
  seat,
  playback,
  inspection,
}: Context): HeaderResources | undefined {
  if (!game) return;
  if (!playback) {
    // Live players retain their own budget while another civilization is acting;
    // public inspection and spectators follow the explicitly displayed subject.
    const subject = inspection?.subject ?? seat ?? (view?.civilizationDraft ? undefined : view?.activePlayer);
    const player = game.players.find((p) => p.id === subject);
    // Live PlayerData omits an entirely empty pile during serialization. That
    // means zero, unlike missing resources in legacy historical snapshots.
    return player && { ...publicResources(player), resources: player.resources ?? {} };
  }
  const frame = playback.frame;
  if (!frame) return;
  const humans = frame.players.filter((p) => view?.players.some((summary) => summary.index === p.id));
  // BGS can emit player:{} before replay:start. Do not recover a private seat or
  // use the current live active player. Setup/NPC frames use the first public
  // human in that frame as a stable fallback, not an NPC resource pile.
  const player = humans.find((p) => p.id === seat) ?? humans.find((p) => p.id === frame.actor) ?? humans[0];
  // The viewer's Game remains live while only playback.frame is historical.
  // Use exact public snapshots, not the current budget or reversed log deltas:
  // some gains are clipped before a later hook can log their storage overflow.
  // Legacy recordings have no resource snapshots; show unavailable, not zero.
  return player && publicResources(player);
}
