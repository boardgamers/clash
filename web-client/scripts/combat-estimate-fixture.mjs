// Real rules/continuations, with the 4-v-3 defended Steel Weapons decision.
import { createRequire } from 'node:module';
import { readFileSync } from 'node:fs';
export const engine = createRequire(import.meta.url)('../.engine/server.js');
export const paidSteel = { Response: { Payment: [{ ore: 1 }] } };
export const skippedSteel = { Response: { Payment: [{}] } };
export function steelBattle(eclipse = false) {
  const game = JSON.parse(
    readFileSync(
      new URL('../../server/tests/test_games/combat/direct_capture_city_metallurgy.json', import.meta.url),
      'utf8',
    ),
  );
  for (let seat = 0; seat < 2; seat++) {
    const player = game.players[seat];
    player.advances = ['Farming', 'Mining', 'SteelWeapons', 'Tactics'];
    player.units = Array.from({ length: seat === 0 ? 4 : 3 }, (_, id) => ({
      id,
      position: seat === 0 ? 'C2' : 'C1',
      unit_type: id === 0 ? { Leader: 'Caesar' } : 'Infantry',
    }));
    player.next_unit_id = 4;
  }
  game.asynchronous_combat_from = 0;
  game.finalized_combat_from = 0;
  game.permanent_effects = eclipse ? ['SolarEclipse'] : [];
  return engine.tryMove(
    JSON.stringify(game),
    JSON.stringify({
      Movement: { Move: { units: [0, 1, 2, 3], destination: 'C1', payment: {} } },
    }),
    0,
  );
}
