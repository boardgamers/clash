import { createRequire } from 'node:module';
import { readFileSync } from 'node:fs';

export const engine = createRequire(import.meta.url)('../.engine/server.js');

/** Real engine Fireworks fixture. The crowded defender variant matches the
 * reported mobile layout (four Infantry vs Qin and three Infantry). */
export async function fireworksFixture({ crowdedDefender = false, tactician = 'declined', overkill = false } = {}) {
  const game = JSON.parse(
    readFileSync(
      new URL('../../server/tests/test_games/civilizations/china/fireworks.json', import.meta.url),
      'utf8',
    ),
  );
  const npcs = JSON.parse(await engine.init(2, [], {}, 'combat-reaction', {})).players.slice(2);
  for (const npc of npcs)
    if (!game.players.some((p) => p.civilization === npc.civilization)) game.players.push(npc);
  if (crowdedDefender) {
    game.players[0].civilization = 'Rome';
    game.players[0].advances = ['Farming', 'Mining', 'Tactics'];
    game.players[1].civilization = 'China';
    game.players[1].advances = ['Farming', 'Mining', 'Tactics', 'Metallurgy'];
    for (const [index, player] of game.players.slice(0, 2).entries()) {
      player.units = [0, 1, 2, 3].map((id) => ({
        id,
        position: index === 0 ? 'C2' : 'C1',
        unit_type: index === 1 && id === 0 ? { Leader: 'Qin' } : 'Infantry',
      }));
      player.next_unit_id = 4;
    }
    game.dice_roll_outcomes = Array(8).fill(5); // four 3/Infantry faces per side
    if (overkill) {
      // Popped in reverse order: Rome rolls 28 (five raw hits), China 23
      // (four hits). Both armies die unless China combines both cancellations.
      game.dice_roll_outcomes = [...Array(4).fill(9), ...Array(4).fill(10)];
      Object.assign(game.players[1].resources, { culture_tokens: 4, wood: 2, ore: 0, gold: 5 });
    }
  }
  const units = crowdedDefender ? [0, 1, 2, 3] : [0];
  const raw = JSON.stringify(game);
  const query = JSON.parse(engine.webQuery(raw, 0, JSON.stringify({ kind: 'movement', units })));
  const action = query.destinations.find((d) => d.position === 'C1' && d.attack)?.action;
  if (!action) throw new Error('Fireworks fixture has no attack');
  let pending = engine.tryMove(raw, JSON.stringify(action), 0);
  // Qin's Tactician is offered before Fireworks; resolve it through the real
  // engine so the next card must show the updated (or explicitly unchanged) hits.
  if (crowdedDefender && tactician !== 'pending')
    pending = engine.tryMove(
      pending,
      JSON.stringify({ Response: { Payment: [tactician === 'paid' ? { culture_tokens: 2 } : {}] } }),
      1,
    );
  return pending;
}
