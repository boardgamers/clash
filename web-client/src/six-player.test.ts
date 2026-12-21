import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import test from 'node:test';
import { playerColor, playerColors, playerSymbol } from './types.ts';

const engine = createRequire(import.meta.url)('../.engine/server.js');
const readJson = (relative: string) => JSON.parse(readFileSync(new URL(relative, import.meta.url), 'utf8'));

test('BGS metadata offers only feasible draft sizes and defaults to three, or two for six players', () => {
  assert.deepEqual(readJson('../bgs-players.json'), [2, 3, 4, 6]);
  const civOption = readJson('../bgs-civilization-option.json');
  assert.deepEqual(civOption.requiredPlayers, [2, 3, 4, 6]);
  assert.equal(civOption.default, 'DraftThree');
  for (const [count, expected] of [
    [2, ['DraftTwo', 'DraftThree', 'DraftFour', 'Random', 'ChooseCivilization']],
    [3, ['DraftTwo', 'DraftThree', 'DraftFour', 'Random', 'ChooseCivilization']],
    [4, ['DraftTwo', 'DraftThree', 'Random', 'ChooseCivilization']],
    [6, ['DraftTwo', 'Random']],
  ] as const) {
    const available = civOption.items.filter((item: { requiredPlayers?: number[] }) =>
      !item.requiredPlayers || item.requiredPlayers.includes(count));
    assert.deepEqual(available.map((item: { name: string }) => item.name), expected);
    const selected = available.find((item: { name: string }) => item.name === civOption.default) ?? available[0];
    assert.equal(selected.name, count === 6 ? 'DraftTwo' : 'DraftThree');
  }
  assert.deepEqual(readJson('../bgs-map-option.json').requiredPlayers, [2, 3, 4]);
  assert.deepEqual(readJson('../bgs-teams-option.json').requiredPlayers, [4, 6]);
});

test('all six seats have distinct fallback colors, accessible colors, and ownership symbols', () => {
  assert.equal(playerColors.length, 6);
  const normal = Array.from({ length: 6 }, (_, seat) => playerColor(seat, false));
  const accessible = Array.from({ length: 6 }, (_, seat) => playerColor(seat, true));
  const symbols = Array.from({ length: 6 }, (_, seat) => playerSymbol(seat));
  assert.equal(new Set(normal).size, 6);
  assert.equal(new Set(accessible).size, 6);
  assert.equal(new Set(symbols).size, 6);
});

test('WASM engine initializes six-player games with random civilizations, 31 regions, and analysis support', async () => {
  const raw = await engine.init(6, [], { civilization: 'DraftThree' }, 'six-player-wasm', {});
  const game = JSON.parse(raw);
  assert.equal(game.state, 'Playing');
  assert.equal(game.six_player_layout, 'SymmetricV1');
  assert.equal(game.civilization_draft, undefined);
  assert.equal(game.players.length, 8);
  assert.equal(game.map.tiles.length, 121);
  assert.equal(game.map.tiles.find(([p]: [string, unknown]) => p === 'G7')?.[1], 'Water');

  const stripped = engine.stripSecret(raw, 5);
  const view = JSON.parse(engine.webView(stripped, 5));
  assert.equal(view.regions.length, 31);
  assert.deepEqual(
    view.regions.find((r: { id: number }) => r.id === 31),
    { id: 31, homePlayer: null, tiles: ['G7'] },
  );
  assert.equal(engine.scores(raw).length, 6);
  assert.equal(typeof engine.currentPlayer(raw), 'number');

  const scenario = JSON.parse(
    engine.createAnalysisScenario(raw, { player: 0, seed: 'six-player-analysis-wasm' }),
  );
  assert.equal(scenario.map.tiles.length, 121);
  assert.equal(scenario.six_player_layout, 'SymmetricV1');
  assert.equal(JSON.parse(stripped).six_player_layout, 'SymmetricV1');
});

test('new six-player region boundaries have sixfold symmetry in FFA and both team modes', async () => {
  const rotate = (position: string) => {
    const q = position.charCodeAt(0) - 65;
    const r = Number(position.slice(1)) - 1 - (q - q % 2) / 2;
    // Rotate axial coordinates 60 degrees around G7 (q=6, r=3).
    const nextQ = 6 - (r - 3);
    const nextR = 3 + (q - 6) + (r - 3);
    return String.fromCharCode(65 + nextQ) + (nextR + (nextQ - nextQ % 2) / 2 + 1);
  };
  const key = (tiles: string[]) => tiles.slice().sort().join(',');
  for (const teams of ['none', 'opposite', 'adjacent']) {
    let raw = await engine.init(6, [], { teams }, 'symmetric-six-regions', {});
    const regions = JSON.parse(engine.webView(engine.stripSecret(raw, 0), 0)).regions;
    const shapes = new Set(regions.map((r: { tiles: string[] }) => key(r.tiles)));
    for (const region of regions) assert.ok(shapes.has(key(region.tiles.map(rotate))));
    const actor = engine.currentPlayer(raw);
    raw = engine.move(raw, JSON.stringify({ Playing: 'EndTurn' }), actor);
    const replayed = engine.replay(raw, {});
    assert.equal(JSON.parse(replayed).six_player_layout, 'SymmetricV1');
    assert.deepEqual(JSON.parse(engine.webView(engine.stripSecret(replayed, 0), 0)).regions, regions);
  }
});

test('WASM engine supports 6-player 2v2v2 Teams (Opposite and Side by side)', async () => {
  for (const mode of ['opposite', 'adjacent'] as const) {
    const raw = await engine.init(6, [], { teams: mode }, `six-player-teams-${mode}`, {});
    assert.deepEqual(engine.teams(raw), ['A', 'A', 'B', 'B', 'C', 'C']);
    const view = JSON.parse(engine.webView(engine.stripSecret(raw, 4), 4));
    assert.deepEqual(view.turnOrder, [0, 2, 4, 1, 3, 5]);
    assert.equal(view.teamTrading.teammate, 5);
    assert.deepEqual(
      view.teams.map((t: { id: string; players: number[] }) => [t.id, t.players]),
      [
        ['A', [0, 1]],
        ['B', [2, 3]],
        ['C', [4, 5]],
      ],
    );
  }
});
