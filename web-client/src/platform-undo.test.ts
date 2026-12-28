import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';
import { readFileSync } from 'node:fs';
import { build } from 'esbuild';
import { get } from 'svelte/store';
import type { Controller as ControllerType } from './controller';
import type { Session } from './types';
import {
  EMPTY_PLATFORM_UNDO,
  isPlatformUndoActive,
  listenPlatformUndoMessages,
  mergePlatformUndo,
  nextCountdownTickMs,
  parsePlatformUndoMessage,
  remainingUndoSeconds,
} from './platform-undo.ts';

const engine = createRequire(import.meta.url)('../.engine/server.js');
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

function createTestController() {
  let undoCalls = 0;
  let clearReplayCalls = 0;
  const moves: string[] = [];
  const controller = new Controller(
    {
      move(move: string) {
        moves.push(move);
        return true;
      },
      openPlayer: () => true,
      hoverPlayer: () => true,
      leavePlayer: () => true,
      openBoardgame: () => true,
      openChat: () => true,
      updateSetting: () => true,
      updatePreference: () => true,
      fetchState: () => true,
      fetchLog: () => true,
      addLog: () => true,
      replaceLog: () => true,
      setReplayInfo: () => true,
      clearReplayInfo() {
        clearReplayCalls += 1;
      },
      undo() {
        undoCalls += 1;
        return true;
      },
    },
    new URL('https://example.test/'),
  );
  return {
    controller,
    moves,
    undoCalls: () => undoCalls,
    clearReplayCalls: () => clearReplayCalls,
    session: (): Session => get(controller.session),
    close: () => controller.destroy(),
  };
}

function withFakeLocalStorage() {
  const store = new Map<string, string>();
  const prev = (globalThis as Record<string, unknown>).localStorage;
  (globalThis as Record<string, unknown>).localStorage = {
    getItem: (k: string) => store.get(k) ?? null,
    setItem: (k: string, v: string) => {
      store.set(k, String(v));
    },
    removeItem: (k: string) => {
      store.delete(k);
    },
  };
  return {
    store,
    restore() {
      if (prev === undefined) delete (globalThis as Record<string, unknown>).localStorage;
      else (globalThis as Record<string, unknown>).localStorage = prev;
    },
  };
}

test('platform undo state merging, message parsing, countdown math, and window listener cleanup', () => {
  // Both delivery orderings preserve expiresAt when onUndoAvailable(true) and message both arrive.
  const deadline = 1_700_000_060_000;
  const msgFirst = mergePlatformUndo(EMPTY_PLATFORM_UNDO, true, deadline);
  assert.deepEqual(msgFirst, { available: true, expiresAt: deadline });
  assert.deepEqual(
    mergePlatformUndo(msgFirst, true),
    { available: true, expiresAt: deadline },
    'onUndoAvailable(true) after window message must preserve expiresAt',
  );

  const cbFirst = mergePlatformUndo(EMPTY_PLATFORM_UNDO, true);
  assert.deepEqual(cbFirst, { available: true, expiresAt: null });
  assert.deepEqual(
    mergePlatformUndo(cbFirst, true, deadline),
    { available: true, expiresAt: deadline },
    'window message after onUndoAvailable(true) fills in expiresAt',
  );

  assert.deepEqual(mergePlatformUndo(msgFirst, false), EMPTY_PLATFORM_UNDO);

  // Message parsing validates shape strictly.
  assert.equal(parsePlatformUndoMessage(null), null);
  assert.equal(parsePlatformUndoMessage({ type: 'other', available: true }), null);
  assert.equal(parsePlatformUndoMessage({ type: 'undo:available', available: 'yes' }), null);
  assert.deepEqual(parsePlatformUndoMessage({ type: 'undo:available', available: true, expiresAt: deadline }), {
    available: true,
    expiresAt: deadline,
  });
  assert.deepEqual(parsePlatformUndoMessage({ type: 'undo:available', available: false, expiresAt: deadline }), {
    available: false,
    expiresAt: null,
  });

  // Countdown math & expiry boundary.
  assert.equal(isPlatformUndoActive(msgFirst, deadline - 47_200), true);
  assert.equal(remainingUndoSeconds(msgFirst, deadline - 47_200), 48);
  assert.equal(remainingUndoSeconds(msgFirst, deadline - 47_000), 47);
  assert.equal(nextCountdownTickMs(deadline, deadline - 47_200), 220);
  assert.equal(nextCountdownTickMs(deadline, deadline - 47_000), 1020);
  assert.equal(isPlatformUndoActive(msgFirst, deadline), false, 'auto-disables at expiresAt <= now');
  assert.equal(remainingUndoSeconds(msgFirst, deadline), 0);
  assert.equal(nextCountdownTickMs(deadline, deadline), null);
  assert.equal(isPlatformUndoActive({ available: true, expiresAt: null }, deadline + 999_999), true);
  assert.equal(remainingUndoSeconds({ available: true, expiresAt: null }, deadline), null);

  // Window message listener checks iframe parent source and removes listener on cleanup.
  const listeners = new Set<(event: MessageEvent) => void>();
  const fakeParent = {} as Window;
  const fakeWin = {
    parent: fakeParent,
    addEventListener(type: string, fn: EventListenerOrEventListenerObject) {
      if (type === 'message' && typeof fn === 'function') listeners.add(fn as (event: MessageEvent) => void);
    },
    removeEventListener(type: string, fn: EventListenerOrEventListenerObject) {
      if (type === 'message' && typeof fn === 'function') listeners.delete(fn as (event: MessageEvent) => void);
    },
  };
  const updates: [boolean, number | null | undefined][] = [];
  const stop = listenPlatformUndoMessages(fakeWin, (available, expiresAt) => {
    updates.push([available, expiresAt]);
  });
  assert.equal(listeners.size, 1);

  // Message from unrelated source is ignored when framed.
  for (const fn of listeners) {
    fn({ source: {} as Window, data: { type: 'undo:available', available: true, expiresAt: deadline } } as MessageEvent);
  }
  assert.equal(updates.length, 0);

  // Message from parent window is accepted.
  for (const fn of listeners) {
    fn({ source: fakeParent, data: { type: 'undo:available', available: true, expiresAt: deadline } } as MessageEvent);
  }
  assert.deepEqual(updates, [[true, deadline]]);

  stop();
  assert.equal(listeners.size, 0, 'destroy cleans up window message listener');
});

test('Controller wires platformUndo commands.undo() and enforces guards', async () => {
  const app = createTestController();
  const c = app.controller;
  try {
    const start = await engine.init(2, [], {}, 'controller-platform-undo', {});
    const seat = engine.currentPlayer(start);
    const afterEnd = engine.move(start, JSON.stringify({ Playing: 'EndTurn' }), seat);

    c.setPlayer(seat);
    await c.load(engine.stripSecret(afterEnd, seat));
    assert.equal(app.session().view?.canUndo, false);

    // Not available yet -> does not call commands.undo().
    c.requestPlatformUndo();
    assert.equal(app.undoCalls(), 0);

    // Expired deadline -> does not call commands.undo().
    c.setPlatformUndo(true, Date.now() - 1000);
    c.requestPlatformUndo();
    assert.equal(app.undoCalls(), 0);

    // Blocked while in playback or inspection or analysis.
    c.setPlatformUndo(true, Date.now() + 45_000);
    c.patch({ analysis: true });
    c.requestPlatformUndo();
    assert.equal(app.undoCalls(), 0);
    c.patch({ analysis: false });

    c.startPlayback();
    c.requestPlatformUndo();
    assert.equal(app.undoCalls(), 0);
    c.endPlayback();

    // Valid platform undo call invokes commands.undo() and marks pending.
    c.requestPlatformUndo();
    assert.equal(app.undoCalls(), 1);
    assert.equal(app.session().pending, true);

    // Duplicate click while pending is ignored.
    c.requestPlatformUndo();
    assert.equal(app.undoCalls(), 1);

    // Native canUndo takes precedence (requestPlatformUndo is a no-op when native canUndo is true).
    const city = JSON.parse(start).players[seat].cities[0].position;
    const afterCollect = engine.move(
      start,
      JSON.stringify({
        Playing: {
          Collect: {
            city_position: city,
            collections: [{ position: city, pile: { food: 1 }, times: 1 }],
            action_type: 'Collect',
          },
        },
      }),
      seat,
    );
    await c.load(engine.stripSecret(afterCollect, seat));
    assert.equal(app.session().view?.canUndo, true);
    c.setPlatformUndo(true, Date.now() + 45_000);
    c.requestPlatformUndo();
    assert.equal(app.undoCalls(), 1, 'platform undo does not fire when native canUndo is true');
  } finally {
    app.close();
  }
});

test('external rewind via replay() clears battles, exits playback, and clamps board-seen downward even with empty frames', async () => {
  const storage = withFakeLocalStorage();
  const app = createTestController();
  const c = app.controller;
  try {
    const start = await engine.init(2, [], {}, 'controller-rewind-edges', {});
    const seat = engine.currentPlayer(start);
    const city = JSON.parse(start).players[seat].cities[0].position;
    const beforeEnd = engine.move(
      start,
      JSON.stringify({
        Playing: {
          Collect: {
            city_position: city,
            collections: [{ position: city, pile: { food: 1 }, times: 1 }],
            action_type: 'Collect',
          },
        },
      }),
      seat,
    );
    const afterEnd = engine.move(beforeEnd, JSON.stringify({ Playing: 'EndTurn' }), seat);
    const beforeCursor = engine.logLength(beforeEnd);
    const afterCursor = engine.logLength(afterEnd);
    assert(afterCursor > beforeCursor);

    c.setPlayer(seat);
    await c.load(engine.stripSecret(afterEnd, seat));

    const gameId = app.session().game!.board_history!.id;
    const seenKey = `clash:board-seen:${gameId}:${seat}`;
    assert.equal(Number(storage.store.get(seenKey)), afterCursor, 'forward move marks higher cursor seen');

    // Simulate an active battle overlay and open playback before external rewind arrives.
    c.startPlayback();
    assert.ok(app.session().playback, 'playback is open before rewind');
    c.patch({
      battles: [
        {
          key: 'stale-battle',
          combat: { round: 1, attacker: { player: 0, value: 5, hits: 1, rolls: [] }, defender: { player: 1, value: 3, hits: 0, rolls: [] } } as never,
          location: null,
          roll: true,
          losses: [],
        },
      ],
    });
    assert.equal(app.session().battles?.length, 1);

    // BGS performs undo via engine.replay(afterEnd, { to: beforeCursor }), which now populates board_history.deltas.
    const rewoundRaw = engine.replay(afterEnd, { to: beforeCursor });
    const rewoundStripped = engine.stripSecret(rewoundRaw, seat);
    const rewoundDeltas = JSON.parse(rewoundStripped).board_history.deltas;
    assert(rewoundDeltas.length > 0, 'replay populates board_history.deltas');
    assert.equal(rewoundDeltas.at(-1).cursor, beforeCursor, 'replay ends at rewound cursor');

    await c.load(rewoundStripped);

    assert.equal(app.session().playback, null, 'external rewind must close open playback');
    assert.deepEqual(app.session().battles, [], 'external rewind must clear stale battles overlay');
    assert.equal(
      Number(storage.store.get(seenKey)),
      beforeCursor,
      'external rewind must clamp clash:board-seen downward to rewound cursor',
    );
    assert(app.clearReplayCalls() >= 1, 'endPlayback informs host to clear replay toolbar');

    // Also verify the 0-frames fallback with an empty board_history payload.
    await c.load(engine.stripSecret(afterEnd, seat));
    c.startPlayback();
    assert.ok(app.session().playback, 'playback is open before 0-frame rewind');
    c.patch({
      battles: [
        {
          key: 'stale-battle-empty',
          combat: { round: 1, attacker: { player: 0, value: 5, hits: 1, rolls: [] }, defender: { player: 1, value: 3, hits: 0, rolls: [] } } as never,
          location: null,
          roll: true,
          losses: [],
        },
      ],
    });
    const emptyHistoryRewound = JSON.parse(rewoundStripped);
    emptyHistoryRewound.board_history = { id: gameId };
    await c.load(JSON.stringify(emptyHistoryRewound));
    assert.equal(app.session().playback, null, 'external rewind must close open playback even with 0 frames');
    assert.deepEqual(app.session().battles, [], 'external rewind must clear stale battles overlay even with 0 frames');
    assert.equal(
      Number(storage.store.get(seenKey)),
      beforeCursor,
      'external rewind must clamp clash:board-seen downward even with 0 frames',
    );

    // Also check clamping does NOT bump a lower unseen bookmark upward on rewind.
    storage.store.set(seenKey, String(beforeCursor - 1));
    await c.load(engine.stripSecret(afterEnd, seat));
    storage.store.set(seenKey, String(beforeCursor - 1));
    await c.load(rewoundStripped);
    assert.equal(
      Number(storage.store.get(seenKey)),
      beforeCursor - 1,
      'clamping downward must preserve a lower unseen cursor',
    );
  } finally {
    app.close();
    storage.restore();
  }
});

test('external rewind into active movementBonus suppresses spurious toast and sound', async () => {
  const app = createTestController();
  const c = app.controller;
  const playedCues: string[] = [];
  const origPlay = c.audio.play.bind(c.audio);
  c.audio.play = (cue) => {
    playedCues.push(cue);
    origPlay(cue);
  };
  try {
    // Load a fixture with Expansion movement bonus active at cursor N, and a later state at cursor N+1.
    const base = JSON.parse(
      readFileSync(new URL('../../server/tests/test_games/base/recruit.json', import.meta.url), 'utf8'),
    );
    // Construct a movement-bonus state at cursor 1 (Expansion free settler moves)
    // and a post-action state at cursor 2 (state: Playing, no active movement bonus).
    const bonusState = {
      ...base,
      state: { Movement: { movement_actions_left: 2 } },
      current_player_index: 0,
      log: [
        {
          age: 1,
          rounds: [
            {
              round: 1,
              turns: [
                {
                  turn_type: { Player: 0 },
                  actions: [
                    {
                      action: { Playing: { Recruit: { units: { settlers: 1 }, city_position: 'A1', payment: { food: 2 } } } },
                      player: 0,
                      items: [{ player: 0, origin: { SpecialAdvance: 'Expansion' }, Text: 'Expansion allows to move the settlers at A1' }],
                    },
                  ],
                },
              ],
            },
          ],
        },
      ],
      log_index: 1,
    };
    const afterState = {
      ...bonusState,
      state: 'Playing',
      log: [
        {
          age: 1,
          rounds: [
            {
              round: 1,
              turns: [
                {
                  turn_type: { Player: 0 },
                  actions: [
                    ...bonusState.log[0].rounds[0].turns[0].actions,
                    { action: { Movement: 'Stop' }, player: 0 },
                  ],
                },
              ],
            },
          ],
        },
      ],
      log_index: 2,
    };

    // Sanity check: moving forward (0 -> 1) into bonusState triggers the Expansion toast & sound.
    const beforeState = {
      ...bonusState,
      state: 'Playing',
      log: [{ age: 1, rounds: [{ round: 1, turns: [{ turn_type: { Player: 0 }, actions: [] }] }] }],
      log_index: 0,
    };
    c.setPlayer(0);
    await c.load(engine.stripSecret(JSON.stringify(beforeState), 0));
    playedCues.length = 0;
    await c.load(engine.stripSecret(JSON.stringify(bonusState), 0));
    assert.match(app.session().toast, /Expansion/, 'forward transition into Expansion triggers bonus toast');
    assert.equal(playedCues.includes('research'), true, 'forward transition plays research cue');

    // Now advance to cursor 2 (out of movement bonus), clear toast/cues, then externally rewind 2 -> 1!
    await c.load(engine.stripSecret(JSON.stringify(afterState), 0));
    playedCues.length = 0;
    c.patch({ toast: '' });

    // External rewind (submittedMove is null, NOT 'Undo'!) drops cursor 2 -> 1 back into movementBonus!
    await c.load(engine.stripSecret(JSON.stringify(bonusState), 0));
    assert.equal(app.session().toast, '', 'external rewind must suppress spurious movementBonus toast');
    assert.equal(
      playedCues.includes('research'),
      false,
      'external rewind must suppress spurious movementBonus research sound',
    );
  } finally {
    app.close();
  }
});

test('WASM engine exports canUndoMove with deterministic true/false results and safe error handling', async () => {
  assert.equal(typeof engine.canUndoMove, 'function', 'WASM bridge must export canUndoMove');
  const start = await engine.init(2, [], {}, 'wasm-can-undo-move', {});
  const seat = engine.currentPlayer(start);

  // Round-1 EndTurn handoff -> true, and replay rewinds cleanly.
  const afterEnd = engine.move(start, JSON.stringify({ Playing: 'EndTurn' }), seat);
  assert.equal(engine.canUndoMove(start, afterEnd, seat), true);
  const rewound = engine.replay(afterEnd, { to: engine.logLength(start) });
  assert.equal(engine.currentPlayer(rewound), seat);
  assert.equal(engine.logLength(rewound), engine.logLength(start));

  // Same-player Collect -> false.
  const city = JSON.parse(start).players[seat].cities[0].position;
  const afterCollect = engine.move(
    start,
    JSON.stringify({
      Playing: {
        Collect: {
          city_position: city,
          collections: [{ position: city, pile: { food: 1 }, times: 1 }],
          action_type: 'Collect',
        },
      },
    }),
    seat,
  );
  assert.equal(engine.canUndoMove(start, afterCollect, seat), false);

  // Invalid JSON fails closed without throwing.
  assert.equal(engine.canUndoMove('{bad', afterEnd, seat), false);
});
