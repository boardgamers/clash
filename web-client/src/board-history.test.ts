import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { test } from 'node:test';
import { hydrateBoardFrames } from './board-history.ts';
import { journalReplayStart } from './playback.ts';
import { groupPlaybackFrames } from './replay-actions.ts';
import type { BoardFrame, BoardFrameDelta, Game, View } from './types.ts';

const engine = createRequire(import.meta.url)('../.engine/server.js');

test('hydrateBoardFrames preserves structural sharing for unchanged tiles, players, cities and units', () => {
  assert.deepEqual(hydrateBoardFrames(undefined), []);
  assert.deepEqual(hydrateBoardFrames(null), []);
  assert.deepEqual(hydrateBoardFrames({ id: 'empty' }), []);
  assert.deepEqual(hydrateBoardFrames({ id: 'empty-deltas', deltas: [] }), []);

  const prehydrated: BoardFrame[] = [
    {
      cursor: 0,
      actor: null,
      ended_turn: false,
      title: 'Game setup',
      age: 1,
      round: 1,
      tiles: [['A1', 'Fertile']],
      players: [],
    },
  ];
  assert.strictEqual(hydrateBoardFrames({ id: 'passthrough', frames: prehydrated }), prehydrated);

  const deltas: BoardFrameDelta[] = [
    {
      cursor: 0,
      actor: null,
      title: 'Game setup',
      age: 1,
      round: 1,
      tiles: [
        ['A1', 'Fertile'],
        ['B1', 'Forest'],
      ],
      players: [
        {
          id: 0,
          civilization: 'Greece',
          resources: { food: 2, wood: 1 },
          resource_limit: { food: 2, wood: 7 },
          cities: [
            { position: 'A1', mood_state: 'Neutral', city_pieces: {} },
            { position: 'A2', mood_state: 'Happy', city_pieces: { fortress: 1 } },
          ],
          units: [
            { id: 1, position: 'A1', unit_type: 'Settler' },
            { id: 2, position: 'A2', unit_type: 'Infantry' },
          ],
        },
        {
          id: 1,
          civilization: 'Rome',
          resources: { food: 2 },
          resource_limit: { food: 2, wood: 7 },
          cities: [{ position: 'B1', mood_state: 'Neutral', city_pieces: {} }],
          units: [{ id: 10, position: 'B1', unit_type: 'Settler' }],
        },
      ],
    },
    {
      cursor: 1,
      actor: 0,
      title: 'Collect',
      players: [{ id: 0, resources: { food: 3, wood: 1 } }],
    },
    {
      cursor: 2,
      actor: 0,
      ended_turn: true,
      title: 'End turn',
    },
    {
      cursor: 3,
      actor: 0,
      title: 'Recruit',
      players: [
        {
          id: 0,
          cities: [{ position: 'A1', mood_state: 'Happy', city_pieces: {} }],
          units: [{ id: 3, position: 'A1', unit_type: 'Infantry' }],
        },
      ],
    },
  ];

  const frames = hydrateBoardFrames({ id: 'sharing', deltas });
  assert.equal(frames.length, 4);

  // Unchanged tiles array is shared across every frame.
  assert.strictEqual(frames[1].tiles, frames[0].tiles);
  assert.strictEqual(frames[2].tiles, frames[0].tiles);
  assert.strictEqual(frames[3].tiles, frames[0].tiles);

  // Unchanged players array is shared when delta has no player edits.
  assert.strictEqual(frames[2].players, frames[1].players);

  // Unchanged player object is shared when another player changes.
  assert.strictEqual(frames[1].players[1], frames[0].players[1]);
  assert.strictEqual(frames[3].players[1], frames[0].players[1]);

  // Unchanged cities, units and resource_limit are shared on the modified player.
  assert.strictEqual(frames[1].players[0].cities, frames[0].players[0].cities);
  assert.strictEqual(frames[1].players[0].units, frames[0].players[0].units);
  assert.strictEqual(frames[1].players[0].resource_limit, frames[0].players[0].resource_limit);
  assert.deepEqual(frames[1].players[0].resources, { food: 3, wood: 1 });

  // Unchanged individual city and unit objects keep identity when a sibling changes.
  assert.strictEqual(frames[3].players[0].cities![1], frames[0].players[0].cities![1]);
  assert.strictEqual(frames[3].players[0].units![0], frames[0].players[0].units![0]);
  assert.strictEqual(frames[3].players[0].units![1], frames[0].players[0].units![1]);
  assert.equal(frames[3].players[0].cities![0].mood_state, 'Happy');
  assert.equal(frames[3].players[0].units![2].id, 3);
});

test('hydrateBoardFrames applies tile, city, unit and player additions, updates and removals', () => {
  const deltas: BoardFrameDelta[] = [
    {
      cursor: 0,
      actor: null,
      title: 'Game setup',
      age: 1,
      round: 1,
      tiles: [
        ['B1', 'Forest'],
        ['A1', 'Fertile'],
      ],
      players: [
        {
          id: 2,
          civilization: 'Barbarians',
          resources: {},
          resource_limit: {},
          cities: [],
          units: [],
        },
        {
          id: 0,
          civilization: 'Egypt',
          resources: { food: 1 },
          resource_limit: { food: 2 },
          cities: [{ position: 'A1', mood_state: 'Neutral', city_pieces: {} }],
          units: [
            { id: 2, position: 'A1', unit_type: 'Infantry' },
            { id: 1, position: 'A1', unit_type: 'Settler' },
          ],
        },
      ],
    },
    {
      cursor: 1,
      actor: 0,
      title: 'Explore and build',
      tiles: [
        ['B1', { Exhausted: 'Forest' }],
        ['C1', 'Mountain'],
      ],
      tiles_removed: ['A1'],
      effects: [{ player: 0, kind: 'action', label: 'Drew a card' }],
      combat: {
        round: 1,
        attacker: { player: 0, position: 'B1' },
        defender: { player: 2, position: 'C1' },
      },
      players: [
        {
          id: 0,
          cities: [
            { position: 'A1', mood_state: 'Happy', city_pieces: { fortress: 1 } },
            { position: 'C1', mood_state: 'Neutral', city_pieces: {} },
          ],
          units: [
            { id: 1, position: 'B1', unit_type: 'Settler' },
            { id: 10, position: 'C1', unit_type: 'Cavalry' },
          ],
          units_removed: [2],
        },
      ],
    },
    {
      cursor: 2,
      actor: 0,
      ended_turn: true,
      title: 'Raze and advance age',
      age: 2,
      round: 1,
      players: [
        {
          id: 0,
          cities_removed: ['A1'],
        },
      ],
      players_removed: [2],
    },
  ];

  const frames = hydrateBoardFrames({ id: 'mutations', deltas });
  assert.equal(frames.length, 3);

  // Frame 0 sorts tiles, players and units deterministically.
  assert.deepEqual(
    frames[0].tiles.map(([p]) => p),
    ['A1', 'B1'],
  );
  assert.deepEqual(
    frames[0].players.map((p) => p.id),
    [0, 2],
  );
  assert.deepEqual(
    frames[0].players[0].units!.map((u) => u.id),
    [1, 2],
  );

  // Frame 1 reflects tile add/update/remove, city add/update, unit add/update/remove, and scoped combat/effects.
  assert.deepEqual(frames[1].tiles, [
    ['B1', { Exhausted: 'Forest' }],
    ['C1', 'Mountain'],
  ]);
  assert.deepEqual(frames[1].players[0].cities, [
    { position: 'A1', mood_state: 'Happy', city_pieces: { fortress: 1 } },
    { position: 'C1', mood_state: 'Neutral', city_pieces: {} },
  ]);
  assert.deepEqual(frames[1].players[0].units, [
    { id: 1, position: 'B1', unit_type: 'Settler' },
    { id: 10, position: 'C1', unit_type: 'Cavalry' },
  ]);
  assert.equal(frames[1].age, 1);
  assert.equal(frames[1].round, 1);
  assert.equal(frames[1].effects?.length, 1);
  assert.equal(frames[1].combat?.round, 1);

  // Frame 2 reflects city removal, player removal, age update, and clears per-frame combat/effects.
  assert.deepEqual(frames[2].players.map((p) => p.id), [0]);
  assert.deepEqual(frames[2].players[0].cities, [{ position: 'C1', mood_state: 'Neutral', city_pieces: {} }]);
  assert.equal(frames[2].age, 2);
  assert.equal(frames[2].round, 1);
  assert.equal(frames[2].ended_turn, true);
  assert.equal(frames[2].combat, undefined);
  assert.equal(frames[2].effects, undefined);
});

function nextLegalAction(raw: string, seat: number): unknown {
  const stripped = engine.stripSecret(raw, seat);
  const view: View = JSON.parse(engine.webView(stripped, seat));
  if (view.objectiveDecision?.skip) return view.objectiveDecision.skip;
  if (view.choiceDecision?.choices.length) return view.choiceDecision.choices[0].action;
  if (view.decision) {
    const values = view.decision.options.slice(0, view.decision.min).map((o) => o.value);
    const payments = view.decision.fields.map((f) => (f.optional ? {} : (f.choices?.[0] ?? {})));
    const resolved = JSON.parse(
      engine.webQuery(stripped, seat, JSON.stringify({ kind: 'decision', values, payments })),
    );
    assert.ok(resolved.action, `decision ${view.decision.name} should resolve to a legal action`);
    return resolved.action;
  }
  const game: Game = JSON.parse(stripped);
  if (game.state && typeof game.state === 'object' && 'Movement' in game.state) {
    return { Movement: 'Stop' };
  }
  if (game.state === 'Playing' && game.actions_left > 0) {
    const tiles = new Map(game.map.tiles);
    const unit = game.players[seat]?.units?.[0];
    if (unit) {
      const routes = JSON.parse(
        engine.webQuery(stripped, seat, JSON.stringify({ kind: 'movement', units: [unit.id] })),
      ).destinations as { position: string; attack: boolean; action: unknown }[];
      const safe = routes.find((d) => !d.attack && tiles.get(d.position) !== 'Unexplored');
      if (safe) return safe.action;
    }
  }
  return { Playing: 'EndTurn' };
}

test('real WASM game with 220+ actions retains frame 0 and resolves journalReplayStart for the opening action', async () => {
  let raw = await engine.init(4, [], {}, 'board-history-no-cap', {});
  const initialCursor: number = engine.logLength(raw);
  const shuttle = new Map<number, [string, string]>();
  let steps = 0;
  while (!engine.ended(raw)) {
    const game: Game = JSON.parse(raw);
    const deltaCount = game.board_history?.deltas?.length ?? 0;
    if (deltaCount >= 225) break;
    const seat: number = engine.currentPlayer(raw);
    let action: unknown;
    if (!game.events?.length && game.state && typeof game.state === 'object' && 'Movement' in game.state) {
      action = { Movement: 'Stop' };
    } else if (!game.events?.length && game.state === 'Playing' && game.actions_left > 0) {
      const unit = game.players[seat]?.units?.[0];
      if (unit) {
        if (!shuttle.has(seat)) {
          const tiles = new Map(game.map.tiles);
          const routes = JSON.parse(
            engine.webQuery(engine.stripSecret(raw, seat), seat, JSON.stringify({ kind: 'movement', units: [unit.id] })),
          ).destinations as { position: string; attack: boolean }[];
          const safe = routes.find(
            (d) => !d.attack && tiles.get(d.position) !== 'Unexplored' && tiles.get(d.position) !== 'Mountain',
          );
          if (safe) shuttle.set(seat, [unit.position, safe.position]);
        }
        const pair = shuttle.get(seat);
        if (pair) {
          const destination = unit.position === pair[0] ? pair[1] : pair[0];
          action = { Movement: { Move: { units: [unit.id], destination } } };
        }
      }
      action ??= { Playing: 'EndTurn' };
    } else if (!game.events?.length && game.state === 'Playing' && game.actions_left === 0) {
      action = { Playing: 'EndTurn' };
    } else {
      action = nextLegalAction(raw, seat);
    }
    raw = engine.tryMove(raw, JSON.stringify(action), seat);
    steps++;
    assert.ok(steps < 400, 'game should reach 220+ deltas promptly');
  }

  assert.ok(engine.logLength(raw) >= 220, `expected 220+ actions, got ${engine.logLength(raw)}`);

  const parsed = JSON.parse(raw);
  assert.equal(parsed.board_history.frames, undefined, 'raw engine JSON serializes deltas, not frames');
  assert.ok(
    parsed.board_history.deltas.length >= 220,
    `no 192-frame cap on board_history.deltas (got ${parsed.board_history.deltas.length})`,
  );
  assert.equal(parsed.board_history.deltas[0].cursor, initialCursor, 'initial frame 0 is retained');

  const publicGame: Game = JSON.parse(engine.stripSecret(raw, undefined));
  const hydrated = hydrateBoardFrames(publicGame.board_history);
  assert.equal(hydrated.length, parsed.board_history.deltas.length);
  assert.equal(hydrated[0].cursor, initialCursor);
  assert.equal(hydrated.at(-1)!.cursor, engine.logLength(raw));

  const grouped: Game = {
    ...publicGame,
    board_history: { id: publicGame.board_history!.id, frames: groupPlaybackFrames(publicGame) },
  };
  // Age 0 in engine.init holds setup entries; age index 1 (Age 1, round 1, turn 1, action 0) is the first player action.
  assert.equal(journalReplayStart(grouped, '1-0-0-0'), 0);
  // Also verify 0-0-0-0 resolves to frame 0 when the log starts directly at cursor 0 without an age-0 setup block.
  const withoutSetup: Game = {
    ...grouped,
    log: grouped.log!.slice(1),
    board_history: {
      id: grouped.board_history!.id,
      frames: grouped.board_history!.frames.map((f) => ({ ...f, cursor: f.cursor - initialCursor })),
    },
  };
  assert.equal(journalReplayStart(withoutSetup, '0-0-0-0'), 0);
});

test('real WASM engine.replay populates board_history.deltas matching live tryMove hydrated frames', async () => {
  let raw = await engine.init(2, [], { civilization: 'Random' }, 'replay-delta-parity', {});
  const snapshots: { cursor: number; raw: string }[] = [];

  for (let i = 0; i < 12; i++) {
    const seat: number = engine.currentPlayer(raw);
    const stripped = engine.stripSecret(raw, seat);
    const view: View = JSON.parse(engine.webView(stripped, seat));
    let action: unknown;
    if (i === 0) {
      const city = view.cities.find((c) => !c.reason && c.choices.length)!;
      const preview = JSON.parse(
        engine.webCollectPreview(stripped, seat, city.position, JSON.stringify([{ ...city.choices[0], times: 1 }])),
      );
      action = preview.action;
    } else if (i === 1) {
      action = view.advances.find((a) => a.action)?.action ?? nextLegalAction(raw, seat);
    } else {
      action = nextLegalAction(raw, seat);
    }
    raw = engine.tryMove(raw, JSON.stringify(action), seat);
    snapshots.push({ cursor: engine.logLength(raw), raw });
  }

  const liveGame = JSON.parse(raw);
  const liveFrames = hydrateBoardFrames(liveGame.board_history);
  assert.ok(liveFrames.length > 5);

  // Full replay reproduces the exact same history ID and hydrated frames.
  const fullReplayed = JSON.parse(engine.replay(raw, {}));
  assert.equal(fullReplayed.board_history.id, liveGame.board_history.id);
  assert.deepEqual(hydrateBoardFrames(fullReplayed.board_history), liveFrames);

  // Partial replay (as used by platform undo) matches the live hydrated history at that cursor.
  const mid = snapshots[Math.floor(snapshots.length / 2)];
  const midLive = JSON.parse(mid.raw);
  const midReplayed = JSON.parse(engine.replay(raw, { to: mid.cursor }));
  assert.equal(midReplayed.board_history.id, midLive.board_history.id);
  assert.deepEqual(hydrateBoardFrames(midReplayed.board_history), hydrateBoardFrames(midLive.board_history));
});
