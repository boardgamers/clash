import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';
import { readFileSync } from 'node:fs';
import { build } from 'esbuild';
import type { Controller as ControllerType } from './controller';
import type { Session } from './types';
import { fingerprint, predictMove, predictUndo } from './prediction.ts';
import { groupPlaybackFrames } from './replay-actions.ts';

const engine = createRequire(import.meta.url)('../.engine/server.js');
// Bundle the actual controller with the same engine's Node bridge.
const bundled = await build({
  entryPoints: [fileURLToPath(new URL('./controller.ts', import.meta.url))],
  bundle: true,
  write: false,
  platform: 'node',
  format: 'esm',
  logLevel: 'silent',
  plugins: [
    {
      name: 'node-engine',
      setup(plugin) {
        plugin.onResolve({ filter: /^\.\/bridge$/ }, () => ({ path: 'bridge', namespace: 'test-engine' }));
        plugin.onLoad({ filter: /.*/, namespace: 'test-engine' }, () => ({
          contents: `import {createRequire} from 'node:module'; const engine=createRequire(${JSON.stringify(import.meta.url)})('../.engine/server.js'); export async function loadBridge(){return engine;}`,
        }));
      },
    },
  ],
});
const { Controller } = (await import(
  `data:text/javascript;base64,${Buffer.from(bundled.outputFiles[0].text).toString('base64')}`
)) as { Controller: typeof ControllerType };

const npcs = JSON.parse(await engine.init(2, [], {}, 'prediction-fixtures', {})).players.slice(2);
const move = (state: string, action: unknown, player = 0): string =>
  engine.tryMove(state, JSON.stringify(action), player);
const strip = (state: string, player = 0): string => engine.stripSecret(state, player);

/**
 * A saved test game with the public playback history a live game already has:
 * the position before `seed` as the engine records it.
 */
function fixture(name: string, seed: unknown, seat = 0) {
  const game = JSON.parse(
    readFileSync(new URL(`../../server/tests/test_games/${name}.json`, import.meta.url), 'utf8'),
  );
  for (const npc of npcs)
    if (!game.players.some((p: { civilization: string }) => p.civilization === npc.civilization))
      game.players.push({ ...npc, id: game.players.length });
  const deltas = JSON.parse(move(JSON.stringify(game), seed, seat)).board_history.deltas;
  return JSON.stringify({ ...game, board_history: { id: `prediction-${name}`, deltas: deltas.slice(0, 1) } });
}

const collect = (position: string, pile: Record<string, number>) => ({
  Playing: {
    Collect: { city_position: 'C2', collections: [{ position, pile, times: 1 }], action_type: 'Collect' },
  },
});
const ore = collect('B1', { ore: 1 }),
  wood = collect('C2', { wood: 1 }),
  exploreC7 = { Movement: { Move: { units: [0], destination: 'C7' } } };

function harness() {
  const sent: string[] = [];
  const sounds: string[] = [];
  const logs: string[][] = [];
  let accept = true;
  let session!: Session;
  const controller = new Controller(
    {
      move: (m: string) => (sent.push(m), accept),
      replaceLog: (lines: string[]) => logs.push(lines),
      fetchState: () => true,
      setReplayInfo: () => true,
      updateSetting: () => true,
      updatePreference: () => true,
    } as unknown as ControllerType['commands'],
    new URL('http://localhost/'),
  );
  controller.audio.play = ((name: string) => sounds.push(name)) as typeof controller.audio.play;
  const off = controller.session.subscribe((s) => (session = s));
  return {
    controller,
    sent,
    sounds,
    logs,
    session: () => session,
    reject: () => (accept = false),
    close: () => {
      off();
      controller.destroy();
    },
  };
}

test('deterministic moves are predicted exactly, including Undo and Redo', () => {
  const raw = fixture('advances/collect_free_economy', ore);
  const predicted = predictMove(engine, strip(raw), ore, 0);
  assert.ok('raw' in predicted);
  const after = move(raw, ore);
  assert.equal(predicted.print, fingerprint(predicted.raw));
  assert.equal(fingerprint(predicted.raw), fingerprint(strip(after)));
  const undone = move(after, 'Undo');
  assert.equal(fingerprint(predictUndo(strip(raw), strip(after))!), fingerprint(strip(undone)));
  const redo = predictMove(engine, strip(undone), 'Redo', 0);
  assert.ok('raw' in redo);
  assert.equal(fingerprint(redo.raw), fingerprint(strip(move(undone, 'Redo'))));
  const ended = predictMove(engine, strip(after), { Playing: 'EndTurn' }, 0);
  assert.ok('raw' in ended);
  assert.equal(fingerprint(ended.raw), fingerprint(strip(move(after, { Playing: 'EndTurn' }))));
});

test('moves revealing hidden tiles or cards, battles and setup choices are never predicted', () => {
  const explore = fixture('movement/explore_choose', exploreC7, 1);
  assert.deepEqual(predictMove(engine, strip(explore, 1), exploreC7, 1), { reason: 'hidden' });
  const research = { Playing: { Advance: { advance: 'Writing', payment: { food: 2 } } } };
  const seer = fixture('incidents/great_persons/great_seer', research);
  assert.deepEqual(predictMove(engine, strip(seer), research, 0), { reason: 'hidden' });
  // Combat is rejected before running the engine on masked tactics cards.
  const battle = JSON.parse(strip(explore, 1));
  const enemy = battle.players[0].units[0];
  enemy.unit_type = 'Infantry';
  assert.deepEqual(
    predictMove(
      engine,
      JSON.stringify(battle),
      { Movement: { Move: { units: [0], destination: enemy.position } } },
      1,
    ),
    { reason: 'unsupported' },
  );
  assert.deepEqual(predictMove(engine, strip(explore, 1), { ChooseCivilization: 'Rome' }, 1), {
    reason: 'unsupported',
  });
  // Without playback history the first recorded frame is named after the secret seed.
  const legacy = JSON.parse(explore);
  delete legacy.board_history;
  assert.deepEqual(predictMove(engine, JSON.stringify(legacy), { Playing: 'EndTurn' }, 1), {
    reason: 'unsupported',
  });
  // Illegal moves are left to the server's error message.
  assert.deepEqual(predictMove(engine, strip(explore, 1), collect('Z9', { ore: 1 }), 1), {
    reason: 'rejected',
  });
});

async function loaded() {
  const app = harness();
  const raw = fixture('advances/collect_free_economy', ore);
  app.controller.setPlayer(0);
  await app.controller.load(strip(raw));
  return { ...app, raw };
}

test('a predicted move shows at once and its confirmation changes nothing or replays nothing', async () => {
  const app = await loaded();
  const c = app.controller;
  try {
    const before = JSON.parse(app.raw).players[0].resources;
    c.submit(ore);
    const shown = app.session();
    assert.equal(shown.pending, false);
    assert.equal(shown.game!.players[0].resources!.ore, (before.ore ?? 0) + 1);
    assert.equal(shown.view!.canUndo, true);
    assert.deepEqual(app.sounds, ['collect']);
    assert.equal(shown.toast, 'Game updated.');
    assert.equal(app.logs.length, 2, 'the journal is published once for the prediction');
    // A resend of the earlier snapshot is not an acknowledgement.
    await c.load(strip(app.raw));
    const after = move(app.raw, ore);
    await c.load(strip(after));
    assert.equal(app.session(), shown, 'no re-render for the confirmed state');
    assert.deepEqual(app.sounds, ['collect']);
    assert.equal(app.logs.length, 2);
    assert.deepEqual(
      app.sent.map((m) => JSON.parse(m)),
      [ore],
    );
    // Queries now use the confirmed state.
    assert.ok(c.researchReferenceView()!.canUndo);
  } finally {
    app.close();
  }
});

test('moves made before the server confirms are queued in order and sent one at a time', async () => {
  const app = await loaded();
  const c = app.controller;
  try {
    c.submit(ore);
    c.submit('Undo');
    assert.equal(app.session().view!.canRedo, true);
    c.submit(wood);
    assert.equal(app.session().pending, false);
    assert.equal(
      app.session().game!.players[0].resources!.wood,
      JSON.parse(app.raw).players[0].resources.wood + 1,
    );
    assert.deepEqual(
      app.sent.map((m) => JSON.parse(m)),
      [ore],
      'later moves wait for the first result',
    );
    let raw = move(app.raw, ore);
    await c.load(strip(raw));
    assert.deepEqual(
      app.sent.map((m) => JSON.parse(m)),
      [ore, 'Undo'],
    );
    raw = move(raw, 'Undo');
    await c.load(strip(raw));
    assert.deepEqual(
      app.sent.map((m) => JSON.parse(m)),
      [ore, 'Undo', wood],
    );
    const shown = app.session();
    raw = move(raw, wood);
    await c.load(strip(raw));
    assert.equal(app.session(), shown);
    assert.equal(app.sent.length, 3);
    assert.deepEqual(app.sounds, ['collect', 'undo', 'collect']);
  } finally {
    app.close();
  }
});

test('a different server result replaces the prediction and drops moves that were not sent', async () => {
  const app = await loaded();
  const c = app.controller;
  try {
    c.submit(ore);
    c.submit({ Playing: 'EndTurn' });
    // Another tab collected wood instead.
    const actual = move(app.raw, wood);
    await c.load(strip(actual));
    assert.equal(app.session().pending, false);
    assert.deepEqual(app.session().game!.players[0].resources, JSON.parse(actual).players[0].resources);
    assert.equal(app.session().toast, 'Game updated.');
    assert.deepEqual(
      app.sent.map((m) => JSON.parse(m)),
      [ore],
    );
    await c.load(strip(move(actual, { Playing: 'EndTurn' })));
    assert.equal(app.sent.length, 1, 'the dropped End turn is never sent');
    assert.deepEqual(app.sounds, ['collect', 'confirm'], 'the server result plays nothing more');
  } finally {
    app.close();
  }
});

test('a rejected prediction rolls back to the server state and cancels queued moves', async (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const app = await loaded();
  const c = app.controller;
  try {
    const confirmed = app.session();
    c.submit(ore);
    c.submit({ Playing: 'EndTurn' });
    c.handleError('Not your turn');
    assert.deepEqual(app.session().game!.players[0].resources, confirmed.game!.players[0].resources);
    assert.equal(app.session().game!.actions_left, confirmed.game!.actions_left);
    assert.equal(app.session().error, 'Not your turn');
    assert.equal(app.session().pending, false);
    assert.equal(app.session().publicEffects?.length ?? 0, 0);
    t.mock.timers.tick(8000);
    assert.equal(app.session().error, 'Not your turn');
    assert.equal(app.sent.length, 1);
    // A failed send behaves the same way.
    app.reject();
    c.submit(ore);
    assert.match(app.session().error, /could not be sent/);
    assert.deepEqual(app.session().game!.players[0].resources, confirmed.game!.players[0].resources);
  } finally {
    app.close();
  }
});

test('an unpredictable move shows a pending state and applies the server result once', async () => {
  const app = harness();
  const c = app.controller;
  try {
    const raw = fixture('movement/explore_choose', exploreC7, 1);
    c.setPlayer(1);
    await c.load(strip(raw, 1));
    const shown = app.session();
    const explore = exploreC7;
    c.submit(explore);
    assert.equal(app.session().pending, true);
    assert.equal(app.session().game, shown.game, 'nothing is guessed about the unexplored tiles');
    assert.deepEqual(app.sounds, []);
    await c.load(strip(raw, 1));
    assert.equal(app.session().pending, true, 'a resend does not count as the result');
    const after = move(raw, explore, 1);
    await c.load(strip(after, 1));
    assert.equal(app.session().pending, false);
    assert.notEqual(app.session().game, shown.game);
    assert.equal(app.sounds.length, 1);
  } finally {
    app.close();
  }
});

test('slow confirmations keep predictions and queued moves without replaying their effects', async (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const app = await loaded();
  const c = app.controller;
  try {
    const confirmed = app.session().game!;
    c.submit(ore);
    c.submit({ Playing: 'EndTurn' });
    const shownGame = app.session().game;
    t.mock.timers.tick(8000);
    assert.equal(app.session().game, shownGame);
    assert.equal(app.session().pending, false);
    assert.equal(app.session().error, '');
    await c.load(strip(move(app.raw, ore)));
    assert.equal(app.session().pending, false);
    assert.equal(app.session().error, '');
    assert.equal(
      app.session().game!.players[0].resources!.ore,
      (confirmed.players[0].resources!.ore ?? 0) + 1,
    );
    assert.deepEqual(app.sounds, ['collect', 'confirm']);
    assert.equal(app.sent.length, 2, 'the queued End turn is sent after the first acknowledgement');
    await c.load(strip(move(move(app.raw, ore), { Playing: 'EndTurn' })));
    assert.equal(app.session().game, shownGame);
  } finally {
    app.close();
  }
});

test('predictions can be disabled, as for tutorials', async () => {
  const app = harness();
  const c = new Controller(
    {
      move: (m: string) => (app.sent.push(m), true),
      replaceLog: () => true,
      fetchState: () => true,
      setReplayInfo: () => true,
      updateSetting: () => true,
      updatePreference: () => true,
    } as unknown as ControllerType['commands'],
    new URL('http://localhost/'),
    { predict: false },
  );
  try {
    c.setPlayer(0);
    await c.load(strip(fixture('advances/collect_free_economy', ore)));
    c.submit(ore);
    assert.equal(get(c).pending, true);
  } finally {
    c.destroy();
    app.close();
  }
});

function get(c: ControllerType) {
  let value!: Session;
  c.session.subscribe((s) => (value = s))();
  return value;
}

test('end-of-age pirate placements and undo predict and queue without waiting', async () => {
  const first = { Response: { SelectPositions: ['A2'] } };
  const second = { Response: { SelectPositions: ['D2'] } };
  const raw = fixture('incidents/pirates_spawn.outcome1', first);
  const app = harness();
  const c = app.controller;
  try {
    c.setPlayer(0);
    await c.load(strip(raw));
    c.submit(first);
    assert.equal(app.session().pending, false, 'the next pirate choice opens immediately');
    const loaded = (state: string) => {
      const g = JSON.parse(state);
      if (g.board_history) g.board_history = { id: g.board_history.id, frames: groupPlaybackFrames(g) };
      return JSON.stringify(g);
    };
    const afterFirst = move(raw, first);
    assert.equal(fingerprint(JSON.stringify(app.session().game)), fingerprint(loaded(strip(afterFirst))));
    c.submit(second);
    assert.equal(app.session().pending, false, 'the second pirate placement also predicts');
    const afterSecond = move(afterFirst, second);
    assert.equal(app.session().view!.decision!.fields.length, 1, 'the incident reward is already available');
    c.submit('Undo');
    assert.equal(app.session().pending, false, 'undoing a pirate placement is immediate');
    const undone = move(afterSecond, 'Undo');
    assert.equal(fingerprint(JSON.stringify(app.session().game)), fingerprint(loaded(strip(undone))));
    assert.equal(app.sent.length, 1, 'only the first move is sent before acknowledgement');
    const visible = app.session();
    for (const confirmed of [afterFirst, afterSecond, undone]) await c.load(strip(confirmed));
    assert.equal(app.session(), visible, 'confirmations preserve the latest predicted choice');
    assert.deepEqual(
      app.sent.map((m) => JSON.parse(m)),
      [first, second, 'Undo'],
    );
    c.submit(second);
    await c.load(strip(afterSecond));
    const payment = { Response: { Payment: [{ ore: 1 }] } };
    assert.ok('raw' in predictMove(engine, strip(afterSecond), payment, 0));
    c.submit(payment);
    assert.equal(app.session().pending, false, 'the visible bribe also continues immediately');
  } finally {
    app.close();
  }
});

test('the last end-of-age free advance waits when it draws hidden cards', () => {
  const end = { Playing: 'EndTurn' };
  let raw = fixture('status_phase/free_advance', end);
  raw = move(raw, end);
  raw = move(raw, { Response: { SelectAdvance: 'Storage' } }, 1);
  assert.deepEqual(predictMove(engine, strip(raw), { Response: { SelectAdvance: 'Philosophy' } }, 0), {
    reason: 'hidden',
  });
});

test('a fresh game exposes a stable public history ID and predicts its first action and Undo', async () => {
  const raw = await engine.init(2, [], { civilization: 'Random' }, 'first-action-prediction', {});
  const seat = engine.currentPlayer(raw);
  const publicRaw = strip(raw, seat),
    initial = JSON.parse(publicRaw);
  assert.ok(initial.board_history.id);
  assert.deepEqual(initial.board_history.deltas ?? [], []);
  assert.ok(!initial.seed);
  const app = harness();
  try {
    app.controller.setPlayer(seat);
    await app.controller.load(publicRaw);
    const city = app.session().view!.cities.find((c) => !c.reason && c.choices.length)!;
    const choice = city.choices[0];
    const preview = JSON.parse(
      engine.webCollectPreview(publicRaw, seat, city.position, JSON.stringify([{ ...choice, times: 1 }])),
    );
    app.controller.submit(preview.action);
    assert.equal(app.session().pending, false);
    const after = move(raw, preview.action, seat);
    assert.equal(JSON.parse(after).board_history.id, initial.board_history.id);
    app.controller.submit('Undo');
    assert.equal(app.session().pending, false);
    assert.deepEqual(app.session().game!.players[seat].resources, initial.players[seat].resources);
    await app.controller.load(strip(after, seat));
    const shown = app.session();
    await app.controller.load(strip(move(after, 'Undo', seat), seat));
    assert.equal(app.session(), shown);
  } finally {
    app.close();
  }
});

test('normal actions use prediction by default across construction, recruitment, happiness, research and abilities', async () => {
  const g = JSON.parse(await engine.init(2, [], { civilization: 'Random' }, 'all-action-prediction', {}));
  const seat = engine.currentPlayer(JSON.stringify(g)),
    p = g.players[seat];
  p.civilization = 'Rome';
  p.resources = { food: 7, wood: 7, ore: 7, ideas: 7, gold: 7, mood_tokens: 7, culture_tokens: 7 };
  p.advances = ['Farming', 'Mining', 'Tactics', 'Myths', 'Fishing', 'Bartering', 'Storage', 'Taxes'];
  p.incident_tokens = 3;
  p.cities[0].mood_state = 'Neutral';
  const empty = g.map.tiles.find(
    ([pos, terrain]: string[]) =>
      ['Fertile', 'Forest', 'Mountain'].includes(terrain) &&
      !g.players.some((q: any) => (q.cities ?? []).some((c: any) => c.position === pos)),
  );
  p.cities.push({ position: empty[0], mood_state: 'Happy' });
  const raw = JSON.stringify(g),
    filtered = strip(raw, seat);
  const view = JSON.parse(engine.webView(filtered, seat));
  const city = view.cityActions[0];
  const query = (q: unknown) => JSON.parse(engine.webQuery(filtered, seat, JSON.stringify(q)));
  const actions: [string, unknown][] = [
    ['construction', city.buildings.find((b: any) => b.name === 'Fortress').choices[0].action],
    [
      'recruitment',
      query({ kind: 'recruit', city: city.position, units: { infantry: 1 }, replaced: [] }).action,
    ],
    ['happiness', city.happiness[0].action],
    ['research', view.advances.find((a: any) => a.id === 'Irrigation' || a.name === 'Irrigation').action],
    ['ability', view.specialActions.find((a: any) => a.name === 'Taxes').action],
    ['end turn', { Playing: 'EndTurn' }],
  ];
  for (const [name, action] of actions) {
    assert.ok(action, name);
    const prediction = predictMove(engine, filtered, action, seat);
    assert.ok('raw' in prediction, `${name}: ${JSON.stringify(prediction)}`);
    assert.equal(fingerprint(prediction.raw), fingerprint(strip(move(raw, action, seat), seat)), name);
  }
});

test('round three End turn predicts until it actually reaches objective completion', () => {
  const g = JSON.parse(fixture('advances/collect_free_economy', ore));
  g.round = 3;
  g.current_player_index = 0;
  g.starting_player_index = 0;
  const raw = JSON.stringify(g),
    end = { Playing: 'EndTurn' };
  const prediction = predictMove(engine, strip(raw), end, 0);
  assert.ok('raw' in prediction);
  const next = move(raw, end);
  assert.equal(fingerprint(prediction.raw), fingerprint(strip(next)));
  assert.deepEqual(predictMove(engine, strip(next, 1), end, 1), { reason: 'unsupported' });
});

test('rolls and hidden draws wait even when sampled visible outcomes could coincide', () => {
  const before = { board_history: { id: 'known', frames: [] }, rng: '1', action_cards_left: [1, 2] };
  for (const change of [{ rng: '2' }, { dice_roll_log: [1] }, { action_cards_left: [2] }]) {
    let executions = 0;
    const simulation = {
      tryMove: () => {
        executions++;
        return JSON.stringify({ ...before, ...change });
      },
      stripSecret: () => JSON.stringify(before),
    };
    assert.deepEqual(predictMove(simulation, JSON.stringify(before), { Playing: 'EndTurn' }, 0), {
      reason: 'hidden',
    });
    assert.equal(executions, 1);
  }
});

test('Calendar never predicts a private top-card preview even if sampled cards could coincide', () => {
  let executions = 0;
  const raw = JSON.stringify({ board_history: { id: 'calendar', frames: [] } });
  const simulation = { tryMove: () => { executions++; return raw; }, stripSecret: () => raw };
  assert.deepEqual(predictMove(simulation, raw, { Playing: { Custom: { action: 'Calendar' } } }, 0),
    { reason: 'unsupported' });
  assert.equal(executions, 0, 'do not inspect a shuffled local deck at all');
});

test('Calendar Cancel never optimistically undoes the committed move before the preview', async () => {
  let raw = await engine.init(2, [], { civilization: 'ChooseCivilization' }, 'calendar-prediction', {});
  for (const civilization of ['Maya', 'Rome']) {
    raw = move(raw, { ChooseCivilization: civilization }, engine.currentPlayer(raw));
  }
  const seat = engine.currentPlayer(raw);
  const initial = JSON.parse(raw);
  initial.players[seat].advances.push('Fishing', 'Navigation', 'Cartography', 'Astronomy');
  initial.players[seat].resources.food = 0;
  raw = JSON.stringify(initial);
  const city = initial.players[seat].cities[0].position;
  const collection = { Playing: { Collect: { city_position: city,
    collections: [{ position: city, pile: { food: 1 }, times: 1 }], action_type: 'Collect' } } };
  const app = harness();
  try {
    app.controller.setPlayer(seat);
    await app.controller.load(strip(raw, seat));
    raw = move(raw, collection, seat);
    await app.controller.load(strip(raw, seat));
    const collected = structuredClone(app.session().game!);
    const calendar = app.session().view!.specialActions!.find(a => a.name === 'Calendar')!.action;
    const pending = move(raw, calendar, seat);
    assert.equal(engine.logLength(pending), engine.logLength(raw));
    await app.controller.load(strip(pending, seat));
    assert.equal(app.session().view!.canUndo, true);
    app.controller.submit('Undo');
    assert.deepEqual(app.sent.map(action => JSON.parse(action)), ['Undo']);
    assert.equal(app.session().game!.actions_left, collected.actions_left);
    assert.deepEqual(app.session().game!.players[seat].resources, collected.players[seat].resources);
    assert.equal(app.session().game!.log_index, collected.log_index);
    const closed = move(pending, 'Undo', seat);
    await app.controller.load(strip(closed, seat));
    assert.equal(app.session().pending, false);
    assert.ok(!app.session().view!.decision);
    assert.equal(app.session().view!.canUndo, true, 'known preview adds no knowledge lock');
    assert.deepEqual(app.session().game!.players[seat].resources, collected.players[seat].resources);
  } finally { app.close(); }
});

test('Spy waits before looking at a masked hand without trapping the local engine', () => {
  const game = JSON.parse(
    readFileSync(new URL('../../server/tests/test_games/action_cards/spy.json', import.meta.url), 'utf8'),
  );
  for (const npc of npcs)
    if (!game.players.some((p: any) => p.civilization === npc.civilization))
      game.players.push({ ...npc, id: game.players.length });
  const raw = JSON.stringify(game);
  const card = JSON.parse(engine.webView(strip(raw), 0)).actionCards.find((c: any) => c.id === 7);
  const payment = move(raw, card.action);
  assert.deepEqual(
    predictMove(engine, strip(payment), { Response: { Payment: [{ culture_tokens: 1 }] } }, 0),
    { reason: 'unsupported' },
  );
  // The reveal boundary must not disable prediction for subsequent ordinary actions.
  const next = fixture('advances/collect_free_economy', ore);
  assert.ok('raw' in predictMove(engine, strip(next), ore, 0));
});

test('prediction fingerprints ignore nested map field order but preserve values and array order', () => {
  const a = {
    players: [{ id: 0, resources: { food: 2, gold: 1 }, event_info: { first: 'a', second: 'b' } }],
    events: [{ details: { target: 'A1', amount: 1 } }],
  };
  const b = {
    events: [{ details: { amount: 1, target: 'A1' } }],
    players: [{ event_info: { second: 'b', first: 'a' }, resources: { gold: 1, food: 2 }, id: 0 }],
  };
  assert.equal(fingerprint(JSON.stringify(a)), fingerprint(JSON.stringify(b)));
  b.players[0].resources.food = 3;
  assert.notEqual(fingerprint(JSON.stringify(a)), fingerprint(JSON.stringify(b)));
  assert.notEqual(fingerprint('{"choices":[1,2]}'), fingerprint('{"choices":[2,1]}'));
});

test('collection fingerprints normalize only resource-option sets, never actual selections or outcomes', () => {
  const raw = {
    events: [{ event_type: { Collect: { choices: { C2: [{ food: 1 }, { wood: 1 }] }, total: { food: 1 } } } }],
    log: [{ selections: [{ food: 1 }, { wood: 1 }] }],
  };
  const swapped = structuredClone(raw);
  swapped.events[0].event_type.Collect.choices.C2.reverse();
  const print = fingerprint(JSON.stringify(raw));
  assert.equal(fingerprint(JSON.stringify(swapped)), print, 'Rust HashSet iteration order is not information');
  for (const change of [
    (g: typeof raw) => { g.events[0].event_type.Collect.choices.C2[0] = { food: 2 }; },
    (g: typeof raw) => { g.events[0].event_type.Collect.choices.C2.pop(); },
    (g: typeof raw) => { g.events[0].event_type.Collect.total.food = 2; },
    (g: typeof raw) => { g.log[0].selections.reverse(); },
  ]) {
    const changed = structuredClone(raw);
    change(changed);
    assert.notEqual(fingerprint(JSON.stringify(changed)), print);
  }
});

test('Theaters opens its direction choice and completes locally before any server acknowledgement', async () => {
  const g = JSON.parse(fixture('advances/sanitation_and_draft', { Playing: 'EndTurn' }));
  g.players[0].advances.push('Arts', 'Theaters');
  g.players[0].resources.mood_tokens = 2;
  g.players[0].resources.culture_tokens = 2;
  // Multiple nested map entries exercise hash-map iteration in engine serialization.
  g.players[0].event_info = { first: 'a', second: 'b', third: 'c' };
  const raw = JSON.stringify(g),
    app = harness();
  try {
    app.controller.setPlayer(0);
    await app.controller.load(strip(raw));
    const theater = app.session().view!.specialActions!.find((a) => a.name === 'Theaters')!;
    app.controller.submit(theater.action);
    assert.equal(app.sent.length, 1);
    assert.equal(app.session().pending, false);
    assert.equal(app.session().view!.decision?.name, 'Theaters');
    const response = app.controller.query<{ action: any }>({
      kind: 'decision',
      values: [],
      payments: [{ mood_tokens: 1 }],
    }).action;
    app.controller.submit(response);
    assert.equal(app.sent.length, 1, 'Second move is queued without waiting to update the UI');
    assert.equal(app.session().pending, false);
    assert.equal(app.session().game!.players[0].resources!.culture_tokens, 3);
    const first = move(raw, theater.action);
    await app.controller.load(strip(first));
    assert.equal(app.sent.length, 2);
    await app.controller.load(strip(move(first, response)));
    assert.equal(app.session().pending, false);
    assert.equal(app.session().game!.players[0].resources!.culture_tokens, 3);
  } finally {
    app.close();
  }
});

// The received pre-action snapshot and the latest snapshot can differ through
// unlogged trade edits, even though the recorded action is still undoable.
function tradeUndoSnapshots(previousTrade: Record<string, unknown>, currentTrade: Record<string, unknown>) {
  const previous = {
    log_index: 0,
    log: [{ rounds: [{ turns: [{ actions: [] }] }] }],
    ...previousTrade,
  };
  const current = {
    ...previous,
    log_index: 1,
    log: [{ rounds: [{ turns: [{ actions: [{ action: ore, items: ['result'] }] }] }] }],
    ...currentTrade,
  };
  return [JSON.stringify(previous), JSON.stringify(current)] as const;
}

test('native Undo waits for on-turn and off-turn card marks instead of restoring an old mark snapshot', () => {
  for (const player of [0, 1]) {
    const mark = { player, card: { ActionCard: 7 } };
    const [previous, current] = tradeUndoSnapshots(
      { trade_marks: [], next_trade_id: 0 },
      { trade_marks: [mark], next_trade_id: 1 },
    );
    assert.equal(predictUndo(previous, current), null, `player ${player} mark survives native Undo`);
  }
});

test('native Undo waits for unmarks and ownership-pruned marks instead of reviving them', () => {
  const mark = { player: 1, card: { ActionCard: 7 } };
  const [previous, current] = tradeUndoSnapshots(
    { trade_marks: [mark], next_trade_id: 1 },
    { trade_marks: [], next_trade_id: 2 },
  );
  assert.equal(predictUndo(previous, current), null);
});

test('mark then unmark still invalidates predicted Undo through its trade revision', () => {
  const [previous, current] = tradeUndoSnapshots(
    { trade_marks: [], next_trade_id: 0 },
    { trade_marks: [], next_trade_id: 2 },
  );
  assert.equal(predictUndo(previous, current), null, 'net-zero marks still change unlogged metadata');
});

test('offer and per-turn ask changes also prevent predicting native Undo', () => {
  for (const change of [
    { trade_offers: [{ id: 1, from: 0, to: 1 }] },
    { trade_asks_this_turn: 1 },
  ]) {
    const [previous, current] = tradeUndoSnapshots({}, change);
    assert.equal(predictUndo(previous, current), null);
  }
});

test('unchanged trade metadata still permits Undo, retaining the current serialized fields', () => {
  const mark = { player: 1, card: { ActionCard: 7 } };
  const metadata = { trade_marks: [mark], trade_offers: [], next_trade_id: 3, trade_asks_this_turn: 1 };
  const [previous, current] = tradeUndoSnapshots(metadata, metadata);
  const predicted = JSON.parse(predictUndo(previous, current)!);
  assert.deepEqual(Object.fromEntries(Object.keys(metadata).map(key => [key, predicted[key]])), metadata);
  assert.equal(predicted.log_index, 0);
  assert.deepEqual(predicted.log[0].rounds[0].turns[0].actions, [{ action: ore }]);

  // Older saves omit default-valued fields; an equivalent new state should
  // still predict, but must keep the *current* wire representation on Undo.
  const [legacy, explicit] = tradeUndoSnapshots({}, {
    trade_marks: [], trade_offers: [], next_trade_id: 0, trade_asks_this_turn: 0,
  });
  assert.deepEqual(JSON.parse(predictUndo(legacy, explicit)!).trade_marks, []);
  assert.equal(JSON.parse(predictUndo(legacy, explicit)!).next_trade_id, 0);
  const [older, omitted] = tradeUndoSnapshots(metadata, metadata);
  const omittedCurrent = JSON.parse(omitted);
  delete omittedCurrent.trade_offers;
  assert.equal('trade_offers' in JSON.parse(predictUndo(older, JSON.stringify(omittedCurrent))!), false);
});

test('Undo counts empty historic turns as zero actions', () => {
  const previous = { log_index: 1, log: [{ rounds: [{ turns: [{}, { actions: [{ action: 'a' }] }] }] }] };
  const current = structuredClone(previous);
  current.log_index = 2;
  current.log[0].rounds[0].turns[1].actions!.push({ action: 'b' });
  const board_history = {
    id: 'empty-turn',
    deltas: [{ cursor: 0 }, { cursor: 1 }, { cursor: 2 }],
    frames: [{ cursor: 0 }, { cursor: 1 }, { cursor: 2 }],
  };
  const undone = JSON.parse(
    predictUndo(JSON.stringify(previous), JSON.stringify({ ...current, board_history }))!,
  );
  assert.equal(undone.log_index, 1);
  assert.deepEqual(undone.board_history.deltas, [{ cursor: 0 }, { cursor: 1 }]);
  assert.deepEqual(undone.board_history.frames, [{ cursor: 0 }, { cursor: 1 }]);
});

test('canonical state comparisons preserve nested keys, arrays and special property names', async () => {
  const { canonicalJson } = await import('./prediction.ts');
  const source = JSON.parse('{"z":[{"b":2,"a":1},null],"__proto__":{"safe":true},"10":10,"2":2,"a":"é"}');
  const old = JSON.stringify(source, (_key, item) => item && typeof item === 'object' && !Array.isArray(item)
    ? Object.fromEntries(Object.entries(item).sort(([a], [b]) => a < b ? -1 : 1)) : item);
  assert.equal(canonicalJson(source), old);
  assert.deepEqual(JSON.parse(canonicalJson(source)), source);
});

test('Technology Trade plans use persisted queue commands, restore on reconnect, and support Undo and Wait', async () => {
  const app=harness();
  let raw=readFileSync(new URL('../scripts/tech-queue-fixture.json',import.meta.url),'utf8');
  try {
    app.controller.setPlayer(0);await app.controller.load(strip(raw));
    assert.equal(app.session().planning?.label,'Choosing an advance');
    assert.equal(app.session().view?.canPlay,true);
    app.controller.submit({Playing:'EndTurn'});
    const queued=JSON.parse(app.sent.at(-1)!);
    assert.deepEqual(queued.QueueMoves.actions,[{Playing:'EndTurn'}]);
    raw=engine.tryMove(raw,app.sent.at(-1)!,0);
    assert.equal(engine.isLiveUpdate(raw),true);
    await app.controller.load(strip(raw));
    assert.equal(app.session().planning?.ended,true);
    const other=harness();
    try {
      other.controller.setPlayer(0);await other.controller.load(strip(raw));
      assert.equal(other.session().planning?.queued,1,'queue survives a new browser/controller');
    } finally {other.close();}
    app.controller.undoQueuedAction();raw=engine.tryMove(raw,app.sent.at(-1)!,0);await app.controller.load(strip(raw));
    assert.equal(app.session().planning?.queued,0);
    app.controller.waitForChoice();raw=engine.tryMove(raw,app.sent.at(-1)!,0);await app.controller.load(strip(raw));
    assert.equal(app.session().planning?.waiting,true);
    assert.equal(app.session().view?.canPlay,false);
    raw=engine.tryMove(raw,JSON.stringify({Response:{SelectAdvance:'Fishing'}}),1);
    await app.controller.load(strip(raw));
    assert.equal(app.session().planning,undefined);
    assert.equal(app.session().view?.canPlay,true);
  } finally {app.close();}
});

function explorerPlan(id = 'deferred-explorer') {
  const game = JSON.parse(readFileSync(new URL('../../server/tests/test_games/action_cards/explorer.json', import.meta.url), 'utf8'));
  const interruption = JSON.parse(readFileSync(new URL('../scripts/async-preview-fixture.json', import.meta.url), 'utf8'));
  game.board_history = { id, frames: [] };
  game.events = interruption.events;
  game.events[0].player = 0;
  game.events[0].handler.request.SelectPositions.choices = ['D1'];
  game.players[1].action_cards = [21];
  let raw = JSON.stringify(game);
  const key = JSON.parse(engine.webPlanning(strip(raw, 1), 1)).key;
  const prefix = [{Playing:{ActionCard:21}}, {Response:{Payment:[{culture_tokens:1}]}}];
  raw = move(raw, {QueueMoves:{key,actions:prefix,waiting:false}}, 1);
  return { raw, key, prefix, game };
}

test('Explorer selected region is a local reminder, never a queued response or automatic skip', async () => {
  let { raw, key, prefix, game } = explorerPlan();
  const app = harness();
  try {
    app.controller.setPlayer(1);
    await app.controller.load(strip(raw, 1));
    const decision = app.session().view?.decision;
    assert.equal(decision?.description, 'Choose a region to explore');
    const selected = decision!.options[0].position!;
    app.controller.deferExplorer(selected, 21);
    assert.deepEqual(JSON.parse(app.sent.at(-1)!), {QueueMoves:{key,actions:prefix,waiting:true}});
    raw = move(raw, JSON.parse(app.sent.at(-1)!), 1);
    await app.controller.load(strip(raw, 1));
    assert.equal(app.session().planning?.waiting, true);
    assert.equal(app.sent.length, 1);
    assert.equal(JSON.parse(raw).events[0].player, 0, 'waiting is still off-turn');
    raw = move(raw, {Response:{SelectPositions:['D1']}}, 0);
    await app.controller.load(strip(raw, 1));
    assert.equal(app.session().planning, undefined);
    assert.equal(app.session().view?.decision?.description, 'Choose a region to explore');
    assert.equal(app.session().view?.decision?.options[app.session().decisionSelection[0]].position, selected);
    assert.equal(app.sent.length, 1, 'user must manually confirm exploration');
    assert.equal(JSON.parse(raw).map.unexplored_blocks.length, game.map.unexplored_blocks.length);
  } finally { app.close(); }
});

test('Explorer reminder expires when the authoritative choice no longer offers the region', async () => {
  let { raw, game } = explorerPlan();
  const app = harness();
  try {
    app.controller.setPlayer(1);
    await app.controller.load(strip(raw, 1));
    const selected = app.session().view!.decision!.options[0].position!;
    app.controller.deferExplorer(selected, 21);
    raw = move(raw, JSON.parse(app.sent.at(-1)!), 1);
    await app.controller.load(strip(raw, 1));
    raw = move(raw, {Response:{SelectPositions:['D1']}}, 0);
    const changed = JSON.parse(raw);
    changed.events[0].handler.request.SelectPositions.choices = changed.events[0].handler.request.SelectPositions.choices.filter((p: string) => p !== selected);
    await app.controller.load(strip(JSON.stringify(changed), 1));
    assert.deepEqual(app.session().decisionSelection, []);
    assert.match(app.session().error, /saved Explorer region is no longer available/);
    assert.equal(app.sent.length, 1, 'no automatic exploration or skip');
    assert.equal(JSON.parse(raw).map.unexplored_blocks.length, game.map.unexplored_blocks.length);
    await app.controller.load(strip(raw, 1));
    assert.deepEqual(app.session().decisionSelection, [], 'expired reminder is never reused');
  } finally { app.close(); }
});

test('Explorer reminder expires at an unrelated authoritative prompt, even in the same round', async () => {
  let { raw } = explorerPlan('unrelated-explorer');
  const app = harness();
  try {
    app.controller.setPlayer(1);
    await app.controller.load(strip(raw, 1));
    app.controller.deferExplorer(app.session().view!.decision!.options[0].position!, 21);
    raw = move(raw, JSON.parse(app.sent.at(-1)!), 1);
    await app.controller.load(strip(raw, 1));
    raw = move(raw, {Response:{SelectPositions:['D1']}}, 0);
    const unrelated = JSON.parse(raw);
    unrelated.events[0].handler.origin = {CivilCard:22};
    unrelated.events[0].event_type.ActionCard.id = 22;
    await app.controller.load(strip(JSON.stringify(unrelated), 1));
    assert.deepEqual(app.session().decisionSelection, []);
    await app.controller.load(strip(raw, 1));
    assert.deepEqual(app.session().decisionSelection, [], 'a later same-round Explorer is not preselected');
  } finally { app.close(); }
});

test('Explorer reminder does not cross game identity, seat, or explicit skip', async () => {
  for (const change of ['game', 'seat', 'round', 'playback', 'skip'] as const) {
    let { raw } = explorerPlan(`explorer-${change}`);
    const app = harness();
    try {
      app.controller.setPlayer(1);
      await app.controller.load(strip(raw, 1));
      const selected = app.session().view!.decision!.options[0].position!;
      app.controller.deferExplorer(selected, 21);
      raw = move(raw, JSON.parse(app.sent.at(-1)!), 1);
      await app.controller.load(strip(raw, 1));
      if (change === 'seat') {
        app.controller.setPlayer(0);
        app.controller.setPlayer(1);
      } else if (change === 'skip') {
        app.controller.submit({Response:{SelectPositions:[]}});
      } else if (change === 'playback') {
        app.controller.startPlayback();
        app.controller.endPlayback();
      } else {
        const anotherGame = JSON.parse(raw);
        if (change === 'round') anotherGame.round++;
        else anotherGame.board_history.id = 'another-game';
        await app.controller.load(strip(JSON.stringify(anotherGame), 1));
      }
      raw = move(raw, {Response:{SelectPositions:['D1']}}, 0);
      await app.controller.load(strip(raw, 1));
      assert.deepEqual(app.session().decisionSelection, [], `${change} cannot preselect ${selected}`);
    } finally { app.close(); }
  }
});

test('replacement settler planning keeps remaining movement groups available', async () => {
  const app = harness();
  let raw = readFileSync(new URL('../scripts/async-preview-fixture.json', import.meta.url), 'utf8');
  try {
    app.controller.setPlayer(0);
    await app.controller.load(strip(raw));
    assert.equal(app.session().planning?.label, 'Placing a settler');
    assert.equal(app.session().view?.movementLeft, 2);
    app.controller.openSettlers();
    app.controller.focusUnitPosition('B3', 3);
    const destination = app.session().moveDestinations.find(d => d.position === 'A3');
    assert.ok(destination, 'the other settler group can still move');
    app.controller.submit(destination.action);
    assert.ok(app.sent.length, app.session().error);
    raw = engine.tryMove(raw, app.sent.at(-1)!, 0);
    await app.controller.load(strip(raw));
    assert.equal(app.session().view?.movementLeft, 1);
    app.controller.focusUnitPosition('C2', 0);
    assert.ok(app.session().moveDestinations.some(d => d.position === 'D1'));
    app.controller.submit(app.session().view!.stopMovement!);
    raw = engine.tryMove(raw, app.sent.at(-1)!, 0);
    await app.controller.load(strip(raw));
    assert.equal(app.session().view?.canPlay, true);
  } finally { app.close(); }
});

test('acknowledging a predicted city capture keeps movement queries on the planning board', async () => {
  const app = harness();
  const game = JSON.parse(readFileSync(new URL('../scripts/async-preview-fixture.json', import.meta.url), 'utf8'));
  game.events = [];
  game.state = 'Playing';
  game.actions_left = 1;
  game.board_history = { id: 'city-capture-queue', frames: [] };
  game.players[0].cities.find((c: any) => c.position === 'B1').city_pieces = {};
  game.players[1].cities.push(game.players[0].cities.find((c: any) => c.position === 'B1'));
  game.players[0].cities = game.players[0].cities.filter((c: any) => c.position !== 'B1');
  const infantry = game.players[0].units.find((u: any) => u.id === 10);
  infantry.position = 'A1';
  delete infantry.movement_restrictions;
  const raw = JSON.stringify(game);
  try {
    app.controller.setPlayer(0);
    await app.controller.load(strip(raw));
    const attack = { Movement: { Move: { units: [10], destination: 'B1' } } };
    app.controller.submit(attack);
    assert.equal(app.session().planning?.label, 'Placing a settler', 'capture is predicted');
    const confirmed = engine.tryMove(raw, app.sent.at(-1)!, 0);
    await app.controller.load(strip(confirmed));
    assert.equal(app.session().planning?.label, 'Placing a settler');
    app.controller.focusUnitPosition('B3', 3);
    assert.ok(app.session().moveDestinations.some(d => d.position === 'A3'), 'another group remains movable after confirmation');
    app.controller.focusUnitPosition('C3', 7);
    const sail = app.session().moveDestinations.find(d => d.position === 'C4');
    assert.ok(sail, 'ships remain movable after confirmation');
    app.controller.submit(sail.action);
    const queued = JSON.parse(app.sent.at(-1)!);
    assert.deepEqual(queued.QueueMoves.actions, [sail.action]);
    const saved = engine.tryMove(confirmed, app.sent.at(-1)!, 0);
    assert.equal(JSON.parse(saved).players[0].units.find((u: any) => u.id === 7).position, 'C3');
    await app.controller.load(strip(saved));
    assert.equal(app.session().view?.movementLeft, 1);
    assert.equal(app.session().view?.units?.find(u => u.id === 7)?.position, 'C4');
    const resumed = move(saved, { Response: { SelectPositions: ['B2'] } }, 1);
    assert.equal(JSON.parse(resumed).players[0].units.find((u: any) => u.id === 7).position, 'C4');
    assert.equal(JSON.parse(resumed).action_plan, undefined);
    await app.controller.load(strip(resumed));
    assert.equal(app.session().planning, undefined);
    assert.equal(app.session().view?.movementLeft, 1);
  } finally { app.close(); }
});

test('D2 collection selection submits a persisted plan and opens Metallurgy while the opponent places a settler', async () => {
  const app = harness();
  let raw = readFileSync(new URL('../scripts/egypt-collect-queue-fixture.json', import.meta.url), 'utf8');
  const c = app.controller;
  const confirmPlan = async () => {
    raw = engine.tryMove(raw, app.sent.at(-1)!, 0);
    await c.load(strip(raw));
  };
  try {
    c.setPlayer(0);
    await c.load(strip(raw));
    assert.equal(app.session().planning?.label, 'Placing a settler');
    c.submit(app.session().view!.stopMovement!);
    await confirmPlan();
    c.beginCollect('D2');
    assert.equal(app.session().selection.length, 0);
    const city = app.session().view!.cities.find(city => city.position === 'D2')!;
    for (const [position, resource] of [
      ['D2', 'food'], ['B3', 'ore'], ['E2', 'ore'], ['C2', 'wood'], ['D1', 'wood'],
    ]) {
      const choice = city.choices.find(choice => choice.position === position && (choice.pile as Record<string, number>)[resource] === 1)!;
      assert.ok(choice);
      c.toggleChoice(choice);
    }
    assert.equal(app.session().selection.length, 5);
    assert.deepEqual(app.session().preview!.total, { food: 1, ideas: 1, ore: 2, wood: 2 });
    c.collect();
    assert.equal(app.sent.length, 2, app.session().error);
    assert.ok(JSON.parse(app.sent.at(-1)!).QueueMoves.actions[1].Playing.Collect);
    await confirmPlan();
    assert.equal(app.session().planning?.queued, 2);
    const keepOre = app.session().view!.choiceDecision!.choices.find(choice => choice.name === 'Keep the ore')!;
    assert.ok(keepOre, 'the deterministic Metallurgy choice is immediately available for planning');
    c.submit(keepOre.action);
    await confirmPlan();
    assert.equal(app.session().planning?.queued, 2);
    assert.equal(app.session().error, '');
    const before = JSON.parse(raw).players[0].resources;
    assert.deepEqual(before, { food: 4, ideas: 1, gold: 3, mood_tokens: 1, culture_tokens: 3 }, 'no collection happens on the real board before the settler choice');
    raw = move(raw, { Response: { SelectPositions: ['B6'] } }, 1);
    await c.load(strip(raw));
    assert.equal(app.session().planning, undefined);
    assert.deepEqual(app.session().game!.players[0].resources, { food: 5, wood: 2, ore: 2, ideas: 2, gold: 3, mood_tokens: 1, culture_tokens: 3 });
    assert.equal(app.session().error, '');
  } finally { app.close(); }
});

test('Great Person offers expose the normal queue and Wait controls', async () => {
  const app = harness();
  let raw = readFileSync(new URL('../../server/tests/test_games/incidents/great_persons/great_artist.outcome.json', import.meta.url), 'utf8');
  try {
    app.controller.setPlayer(0);
    await app.controller.load(strip(raw));
    assert.equal(app.session().planning?.label, 'Great Artist');
    assert.equal(app.session().view?.canPlay, true);
    app.controller.submit({Playing: 'EndTurn'});
    assert.deepEqual(JSON.parse(app.sent.at(-1)!).QueueMoves.actions, [{Playing: 'EndTurn'}]);
    raw = engine.tryMove(raw, app.sent.at(-1)!, 0);
    await app.controller.load(strip(raw));
    app.controller.undoQueuedAction();
    raw = engine.tryMove(raw, app.sent.at(-1)!, 0);
    await app.controller.load(strip(raw));
    app.controller.waitForChoice();
    raw = engine.tryMove(raw, app.sent.at(-1)!, 0);
    await app.controller.load(strip(raw));
    assert.equal(app.session().planning?.waiting, true);
    assert.equal(app.session().view?.canPlay, false);
    raw = engine.tryMove(raw, JSON.stringify({Response: {Payment: [{}]}}), 1);
    await app.controller.load(strip(raw));
    assert.equal(app.session().planning, undefined);
    assert.equal(app.session().view?.canPlay, true);
  } finally { app.close(); }
});

test('known Calendar open/keep/cancel is purely local with zero history or calls; burial is authoritative', async () => {
  let raw = await engine.init(2, [], { civilization: 'ChooseCivilization' }, 'calendar-local-cache', {});
  for (const civilization of ['Maya', 'Rome']) raw = move(raw, { ChooseCivilization: civilization }, engine.currentPlayer(raw));
  const seat = engine.currentPlayer(raw);
  const initial = JSON.parse(raw);
  initial.players[seat].advances.push('Fishing', 'Navigation', 'Cartography', 'Astronomy');
  initial.players[seat].resources.food = 0;
  initial.players[seat].resources.culture_tokens = 2;
  raw = JSON.stringify(initial);
  const city = initial.players[seat].cities[0].position;
  const collection = { Playing: { Collect: { city_position: city,
    collections: [{ position: city, pile: { food: 1 }, times: 1 }], action_type: 'Collect' } } };
  const app = harness();
  try {
    app.controller.setPlayer(seat);
    await app.controller.load(strip(raw, seat));
    raw = move(raw, collection, seat);
    await app.controller.load(strip(raw, seat));
    const base = structuredClone(app.session().game!);
    const calendar = app.session().view!.specialActions!.find(a => a.name === 'Calendar')!.action;
    assert.ok(base.calendar_knowledge?.incident != null);
    const journalUpdates = app.logs.length;
    for (let i = 0; i < 30; i++) {
      app.controller.submit(calendar);
      assert.ok(app.session().view!.decision);
      assert.equal(app.session().pending, false);
      assert.deepEqual(app.session().game!.log, base.log);
      assert.deepEqual(app.session().game!.board_history, base.board_history);
      assert.equal(app.session().game!.log_index, base.log_index);
      app.controller.submit(i % 2 ? 'Undo' : { Response: { Payment: [{}] } });
      assert.ok(!app.session().view!.decision);
      assert.equal(app.session().view!.canUndo, true);
      assert.deepEqual(app.session().game, base);
      assert.equal(app.sent.length, 0);
      assert.equal(app.logs.length, journalUpdates, 'local peek does not even replace the host journal');
    }
    app.controller.submit('Undo');
    assert.deepEqual(app.sent.map(s => JSON.parse(s)), ['Undo']);
    const undone = move(raw, 'Undo', seat);
    await app.controller.load(strip(undone, seat));
    assert.equal(app.session().game!.log_index, base.log_index - 1);
    app.controller.submit('Redo');
    raw = move(undone, 'Redo', seat);
    await app.controller.load(strip(raw, seat));
    assert.equal(app.session().game!.log_index, base.log_index);
    app.controller.submit(calendar);
    app.controller.submit({ Response: { Payment: [{ culture_tokens: 1 }] } });
    const burial = JSON.parse(app.sent.at(-1)!);
    assert.ok(burial.CalendarBury);
    assert.equal(app.session().pending, true);
    assert.deepEqual(app.session().game!.players[seat].resources, base.players[seat].resources);
    raw = move(raw, burial, seat);
    await app.controller.load(strip(raw, seat));
    assert.equal(app.session().game!.calendar_knowledge?.incident, null);
    assert.equal(app.session().view!.canUndo, true);
    const count = app.sent.length;
    app.controller.submit(calendar);
    assert.equal(app.sent.length, count + 1, 'unknown replacement requires explicit server inspection');
  } finally { app.close(); }
});

test('known local Calendar stays local across an optimistic move acknowledgement', async () => {
  let raw = await engine.init(2, [], { civilization: 'ChooseCivilization' }, 'calendar-pending-cache', {});
  for (const civilization of ['Maya', 'Rome']) raw = move(raw, { ChooseCivilization: civilization }, engine.currentPlayer(raw));
  const seat = engine.currentPlayer(raw);
  const data = JSON.parse(raw);
  data.players[seat].advances.push('Fishing', 'Navigation', 'Cartography', 'Astronomy');
  data.players[seat].resources.food = 0;
  const calendar = { Playing: { Custom: { action: 'Calendar' } } };
  raw = move(move(JSON.stringify(data), calendar, seat), 'Undo', seat);
  const city = data.players[seat].cities[0].position;
  const collection = { Playing: { Collect: { city_position: city,
    collections: [{ position: city, pile: { food: 1 }, times: 1 }], action_type: 'Collect' } } };
  const app = harness();
  try {
    app.controller.setPlayer(seat);
    await app.controller.load(strip(raw, seat));
    app.controller.submit(collection);
    assert.equal(app.session().pending, false);
    assert.equal(app.sent.length, 1);
    app.controller.submit(calendar);
    assert.ok(app.session().view!.decision);
    assert.equal(app.sent.length, 1, 'cached preview never enters the pending outbox');
    raw = move(raw, collection, seat);
    await app.controller.load(strip(raw, seat));
    assert.ok(app.session().view!.decision, 'acknowledgement preserves local prompt');
    app.controller.submit('Undo');
    assert.equal(app.sent.length, 1);
    assert.ok(!app.session().view!.decision);
    assert.equal(app.session().game!.players[seat].resources?.food, JSON.parse(raw).players[seat].resources.food);
    assert.equal(app.session().view!.canUndo, true);
  } finally { app.close(); }
});

test('Subterfuge conditional queue projects Inspiration, replays when allowed, and clears cleanly when cancelled', async () => {
  let raw = await engine.init(2, [], { civilization: 'ChooseCivilization' }, 'subterfuge-queue', {});
  for (const civ of ['Greece', 'Japan']) raw = move(raw, { ChooseCivilization: civ }, engine.currentPlayer(raw));
  const actor = engine.currentPlayer(raw), japan = 1 - actor;
  const setup = JSON.parse(raw);
  setup.players[actor].civilization = 'Greece';
  setup.players[japan].civilization = 'Japan';
  setup.players[japan].advances.push('Tactics', 'Husbandry');
  setup.players[japan].units[0].position = setup.players[actor].cities[0].position;
  setup.players[japan].units[0].unit_type = 'Infantry';
  setup.players[actor].action_cards = [4];
  setup.players[japan].action_cards = [9];
  const declared = move(JSON.stringify(setup), { Playing: { ActionCard: 4 } }, actor);
  assert.equal(engine.currentPlayer(declared), japan);

  const app = harness();
  try {
    app.controller.setPlayer(actor);
    await app.controller.load(strip(declared, actor));
    assert.equal(app.session().planning?.label, 'Subterfuge (if allowed)');
    assert.ok(app.session().view?.decision?.advanceSelection, 'projects Inspiration advance selection');

    app.controller.submit({ Response: { SelectAdvance: 'Husbandry' } });
    let saved = engine.tryMove(declared, app.sent.at(-1)!, actor);
    await app.controller.load(strip(saved, actor));
    assert.equal(app.session().planning?.queued, 1);
    assert.equal(app.session().view?.canPlay, true);

    app.controller.submit({ Playing: 'EndTurn' });
    saved = engine.tryMove(saved, app.sent.at(-1)!, actor);
    await app.controller.load(strip(saved, actor));
    assert.equal(app.session().planning?.ended, true);

    // Branch 1: Japan allows -> Husbandry + EndTurn replay automatically.
    const allowed = engine.tryMove(saved, JSON.stringify({ Response: { SelectHandCards: [] } }), japan);
    const allowedGame = JSON.parse(allowed);
    assert.ok(allowedGame.players[actor].advances.includes('Husbandry'));
    assert.equal(allowedGame.current_player_index, japan);
    assert.equal(allowedGame.action_plan, undefined);

    // Branch 2: Japan cancels -> queue discarded, no advance gained, still actor's turn.
    const cancelled = engine.tryMove(saved, JSON.stringify({ Response: { SelectHandCards: [{ ActionCard: 9 }] } }), japan);
    await app.controller.load(strip(cancelled, actor));
    assert.equal(app.session().planning, undefined);
    assert.equal(app.session().view?.canPlay, true);
    assert.ok(!JSON.parse(cancelled).players[actor].advances.includes('Husbandry'));
    assert.equal(JSON.parse(cancelled).current_player_index, actor);
    assert.equal(JSON.parse(cancelled).actions_left, 3);
  } finally { app.close(); }
});
