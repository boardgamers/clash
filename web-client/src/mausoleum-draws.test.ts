import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import test from 'node:test';

const engine = createRequire(import.meta.url)(process.env.CLASH_TEST_ENGINE ?? '../.engine/server.js');
const fixture = (discarded: number[], owns = true, government = false) => {
  const game = JSON.parse(
    readFileSync(
      new URL('../../server/tests/test_games/wonders/great_mausoleum.json', import.meta.url),
      'utf8',
    ),
  );
  game.great_person_discard_from = 0;
  game.mausoleum_draws_from = 0;
  game.action_cards_left = [11, 12, 13, 14];
  game.action_cards_discarded = discarded;
  game.players[0].action_cards = [123];
  if (!owns) game.players[0].cities[0].city_pieces.wonders = [];
  if (government) game.players[0].advances.push('Nationalism');
  return JSON.stringify(game);
};
const move = (raw: string, action: unknown) => engine.tryMove(raw, JSON.stringify(action), 0);
const view = (raw: string) => JSON.parse(engine.webView(engine.stripSecret(raw, 0), 0));
const remaining = (raw: string) => JSON.parse(raw).players[0].great_mausoleum_action_cards ?? 0;
const play = (raw: string) => move(raw, { Playing: { ActionCard: 123 } });
const respond = (raw: string, choice: boolean) => move(raw, { Response: { Bool: choice } });

for (const government of [false, true])
  for (const first of [false, true])
    for (const second of [false, true])
      test(`Elder Statesman + Mausoleum: government=${government}, choices=${first}/${second}, every move crosses save/load`, () => {
        let raw = play(fixture([1, 2], true, government));
        if (government) raw = move(raw, { Response: { SelectAdvance: 'Totalitarianism' } });
        assert.equal(remaining(raw), 1, 'one draw queued behind the first persisted prompt');
        assert.ok(view(raw).choiceDecision);
        // Metadata updates also clone/reload the saved game, as reconnecting does.
        raw = engine.setPlayerMetaData(raw, 0, { name: 'Reloaded owner' });
        assert.equal(remaining(raw), 1);
        raw = respond(raw, first);
        assert.equal(JSON.parse(raw).players[0].action_cards.length, 1);
        assert.ok(view(raw).choiceDecision, 'second draw has its own discard/deck choice');
        raw = engine.setPlayerMetaData(raw, 0, { name: 'Reloaded again' });
        raw = respond(raw, second);
        const game = JSON.parse(raw);
        assert.deepEqual(
          game.players[0].action_cards,
          first ? (second ? [2, 1] : [2, 11]) : second ? [11, 2] : [11, 12],
        );
        assert.deepEqual(
          game.action_cards_left,
          first && second ? [11, 12, 13, 14] : !first && !second ? [13, 14] : [12, 13, 14],
        );
        assert.deepEqual(
          game.action_cards_discarded ?? [],
          first && second ? [] : !first && !second ? [1, 2] : [1],
        );
        assert.equal(remaining(raw), 0);
        assert.equal(view(raw).choiceDecision, null);
        assert.ok(game.incidents_discarded.includes(23), 'Elder Statesman remains an event discard');
      });

test('empty discard resolves both draws immediately without a phantom pending draw', () => {
  const raw = play(fixture([]));
  assert.deepEqual(JSON.parse(raw).players[0].action_cards, [11, 12]);
  assert.deepEqual(JSON.parse(raw).action_cards_left, [13, 14]);
  assert.equal(remaining(raw), 0);
  assert.equal(view(raw).choiceDecision, null);
  assert.equal(view(raw).canUndo, false, 'drawing hidden cards seals undo');
});

test('taking the last discard automatically draws the second card from the deck', () => {
  const raw = respond(play(fixture([2])), true);
  assert.deepEqual(JSON.parse(raw).players[0].action_cards, [2, 11]);
  assert.equal(remaining(raw), 0);
  assert.equal(view(raw).choiceDecision, null);
});

test('without Mausoleum, Elder Statesman still draws two normally', () => {
  const raw = play(fixture([1, 2], false));
  assert.deepEqual(JSON.parse(raw).players[0].action_cards, [11, 12]);
  assert.equal(remaining(raw), 0);
  assert.equal(view(raw).choiceDecision, null);
});

test('undo/redo restores the pending second draw when taking public discards', () => {
  const first = play(fixture([1, 2]));
  const after = respond(first, true);
  assert.equal(view(after).canUndo, true);
  const undone = move(after, 'Undo');
  assert.equal(remaining(undone), 1);
  assert.deepEqual(JSON.parse(undone).players[0].action_cards ?? [], []);
  const redone = move(undone, 'Redo');
  assert.equal(remaining(redone), 0);
  assert.deepEqual(JSON.parse(redone).players[0].action_cards, [2]);
  const finished = respond(redone, true);
  assert.deepEqual(JSON.parse(finished).players[0].action_cards, [2, 1]);
});
