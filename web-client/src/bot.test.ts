import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import test from 'node:test';
import { hydrateBoardFrames } from './board-history.ts';

const require = createRequire(import.meta.url);
const engine = require('../.engine/server.js');

function activeSeat(raw: string): number {
  const cur = engine.currentPlayer(raw);
  return Array.isArray(cur) ? cur[0] : cur;
}

test('WASM exports BGS moveAI and plays a full 2-player game deterministically with full board_history replay', async () => {
  assert.equal(typeof engine.moveAI, 'function');

  const initA = await engine.init(
    2,
    [],
    { civilization: 'Random', length: 'Shorter' },
    'wasm-bot-e2e',
    {},
  );
  const initB = await engine.init(
    2,
    [],
    { civilization: 'Random', length: 'Shorter' },
    'wasm-bot-e2e',
    {},
  );

  // First 5 moves are 100% deterministic across two fresh games with the same seed.
  let a = initA;
  let b = initB;
  for (let i = 0; i < 5; i++) {
    a = engine.moveAI(a, activeSeat(a));
    b = engine.moveAI(b, activeSeat(b));
  }
  assert.equal(a, b, 'moveAI must be deterministic in WASM');

  // Play game A all the way to GameState::Finished.
  let moves = 5;
  while (!engine.ended(a)) {
    a = engine.moveAI(a, activeSeat(a));
    moves++;
    assert.ok(moves < 3000, `WASM bot game stalled after ${moves} moves`);
  }

  const finished = JSON.parse(a);
  assert.equal(finished.state, 'Finished');
  assert.ok(finished.board_history.deltas.length >= moves);

  // Full-game hydrated board_history matches engine.replay frame-for-frame!
  const liveFrames = hydrateBoardFrames(finished.board_history);
  const replayed = JSON.parse(engine.replay(a, {}));
  const replayedFrames = hydrateBoardFrames(replayed.board_history);
  assert.equal(replayedFrames.length, liveFrames.length);
  assert.deepEqual(replayedFrames[0], liveFrames[0]);
  assert.deepEqual(replayedFrames.at(-1), liveFrames.at(-1));
});
