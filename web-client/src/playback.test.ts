import { frameHasContent } from './replay-actions.ts';
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { recapStart, sinceLastTurn, journalReplayStart, journalReplayStarts, frameAt, seekFrame, frameEffects, frameDetails } from './playback.ts';
import type { BoardFrame, Game, LoggedAction } from './types.ts';
const frames = [
  { cursor: 10, actor: 0, ended_turn: true },
  { cursor: 11, actor: 1 },
  { cursor: 12, actor: 1, effects: [{ player: 1, kind: 'action', label: 'Drew an action card' }] },
  { cursor: 13, actor: 1, ended_turn: true },
] as BoardFrame[];
const game = { board_history: { id: 'public-key', frames } } as Game;
test('journal IDs resolve action coordinates to the preceding global board frame', () => {
  const actions = (length: number) => Array.from({ length }, () => ({ action: { Playing: 'Collect' } }));
  const history = {
    log: [
      { age: 1, rounds: [{ round: 1, turns: [{ actions: actions(2) }, { actions: actions(3) }] }] },
      { age: 2, rounds: [{ round: 1, turns: [{ actions: actions(3) }] }] },
    ],
    log_index: 2, // The third action in the current turn is undone.
    board_history: {
      id: 'journal-sparse',
      frames: [0, 2, 5, 7].map((cursor) => ({
        cursor, title: 'Collect', actor: 0, players: [], tiles: [], ended_turn: false, age: 1, round: 1,
      })) as BoardFrame[],
    },
  } as unknown as Game;
  assert.equal(journalReplayStart(history, '0-0-1-0-0'), 1);
  assert.equal(journalReplayStart(history, '1-0-0-0-0-battle'), 2,
    'composite battle begins at its contributing action, not at a row ordinal');
  assert.equal(journalReplayStart(history, '1-0-0-1-2'), 2);
  assert.equal(journalReplayStart(history, '1-0-0-2-0'), null, 'undone action is not active');
  assert.equal(journalReplayStart(history, '0-0-9-0-0'), null);
  assert.equal(journalReplayStart(history, '1-0-0-1-0-malformed'), 2);
  assert.equal(journalReplayStart(history, 'unrelated'), null);
  assert.deepEqual([...journalReplayStarts(history).entries()], [
    ['0-0-0-0', 0], ['0-0-0-1', 0], ['0-0-1-0', 1], ['0-0-1-1', 1],
    ['0-0-1-2', 1], ['1-0-0-0', 2], ['1-0-0-1', 2],
  ]);
  const retained = { ...history, board_history: { id: 'journal-sparse', frames: history.board_history!.frames.slice(2) } };
  assert.equal(journalReplayStart(retained, '0-0-1-2-0'), null,
    'a missing predecessor must not clamp to the first retained position');
  assert.equal(journalReplayStart(retained, '1-0-0-0-0-battle'), 0);
  const long = { ...history,
    log: [{ age: 1, rounds: [{ round: 1, turns: [{ actions: actions(300) }] }] }],
    log_index: 300,
    board_history: { id: 'bounded', frames: Array.from({ length: 192 }, (_, i) => ({
      ...history.board_history!.frames[1], cursor: 109 + i,
    })) },
  } as unknown as Game;
  assert.equal(journalReplayStart(long, '0-0-0-108-0'), null);
  assert.equal(journalReplayStart(long, '0-0-0-109-0'), 0);
  assert.equal(journalReplayStart(long, '0-0-0-299-0'), 190);
  assert.equal(journalReplayStart({ ...history, board_history: { id: 'empty', frames: [] } }, '0-0-0-0'), null);
  assert.equal(journalReplayStart({ ...history, board_history: { id: 'single', frames: history.board_history!.frames.slice(0, 1) } }, '0-0-0-0'), null);
  const quiet = { ...history,
    log: history.log!.map(age => ({ ...age, rounds: age.rounds.map(round => ({ ...round,
      turns: round.turns.map(turn => ({ ...turn,
        actions: turn.actions?.map(() => ({ action: { Playing: 'EndTurn' } })) })) })) })),
    board_history: { id: 'quiet', frames: history.board_history!.frames.map((frame, i) => ({ ...frame, title: 'End turn', ended_turn: i > 0 })) } };
  assert.equal(journalReplayStart(quiet, '1-0-0-0-0'), null, 'quiet transitions are not playable');
});

test('catch-up resumes only unseen opponent actions after the viewer ended their turn', () => {
  assert.equal(recapStart(game, 0), 0);
  assert.equal(recapStart(game, 0, 11), 1);
  assert.equal(recapStart(game, 0, 13), null);
  assert.equal(recapStart(game, undefined), null);
  assert.equal(recapStart(game, 1), null);
  assert.equal(
    recapStart(
      { ...game, board_history: { id: 'key', frames: [...frames, { cursor: 14, actor: 0 } as BoardFrame] } },
      0,
    ),
    null,
  );
});
test('finished games skip automatic catch-up while keeping manual last-turn replay available', () => {
  const finished = { ...game, state: 'Finished' };
  assert.equal(recapStart(finished, 0), null);
  assert.equal(recapStart(finished, 0, 11), null);
  assert.deepEqual(sinceLastTurn(finished, 0), { start: 0, end: 3 });
});
test('replay cursors clamp to the recorded range; effects identify card types only', () => {
  assert.equal(frameAt(frames, 0), 0);
  assert.equal(frameAt(frames, 100), 3);
  assert.equal(frameAt(frames, 12), 2);
  assert.deepEqual(frameEffects(game, 11), [
    { player: 1, kind: 'action', label: 'Drew an action card', key: 'public-key:12:0' },
  ]);
  assert.deepEqual(frameEffects(game, 13), []);
});

test('directional seeks cross non-consecutive cursors and clamp to recorded frames', () => {
  const frames = [0, 282, 287, 402].map((cursor) => ({ cursor })) as BoardFrame[];
  for (const [currentIndex, cursor, expected] of [
    [1, 283, 2], // Next from 282.
    [1, 285, 2], // Jump forward into a gap.
    [1, 287, 2], // Exact forward hit.
    [2, 286, 1], // Prev from 287.
    [2, 285, 1], // Jump backward into the same gap.
    [2, 282, 1], // Exact backward hit.
    [2, 287, 2], // Current cursor is unchanged.
    [0, 1, 1],
    [2, 288, 3],
    [3, 401, 2],
    [1, 1000, 3],
    [3, 403, 3],
    [2, -1, 0],
    [0, -1, 0],
  ]) {
    assert.equal(
      seekFrame(frames, cursor, currentIndex),
      expected,
      `from ${frames[currentIndex].cursor} to ${cursor}`,
    );
  }
  assert.equal(seekFrame(frames, 285), 1, 'initial seeks still round down');
  assert.equal(seekFrame(frames, 287), 2);
  assert.equal(seekFrame(frames, -1), 0);
  assert.equal(seekFrame(frames, 1000), 3);
  assert.equal(seekFrame(frames, 285, 99), 1, 'missing current frame rounds down');
  assert.equal(seekFrame([], 1), 0, 'empty history retains frameAt behavior');
});

test('since last turn includes all intervening players, even after starting your own turn', () => {
  assert.deepEqual(sinceLastTurn(game, 0), { start: 0, end: 3 });
  assert.equal(sinceLastTurn(game, undefined), null);
  const later = {
    ...game,
    board_history: {
      id: 'key',
      frames: [
        ...frames,
        { cursor: 14, actor: 0 },
        { cursor: 15, actor: 0, ended_turn: true },
      ] as BoardFrame[],
    },
  };
  assert.deepEqual(sinceLastTurn(later, 0), { start: 0, end: 3 });
  assert.deepEqual(sinceLastTurn(later, 1), { start: 3, end: 5 });
  assert.deepEqual(
    sinceLastTurn(
      {
        ...game,
        board_history: {
          id: 'key',
          frames: [...frames, { cursor: 14, actor: 2 }, { cursor: 15, actor: 0 }] as BoardFrame[],
        },
      },
      0,
    ),
    { start: 0, end: 5 },
    'responses do not split an opponent turn',
  );
  assert.deepEqual(
    sinceLastTurn({ ...game, board_history: { id: 'key', frames: frames.slice(1) } }, 0),
    { start: 0, end: 2 },
    'bounded history uses its earliest available position',
  );
  assert.equal(sinceLastTurn({ ...game, board_history: { id: 'key', frames: frames.slice(0, 1) } }, 0), null);
});

test('team status frames never use a teammate as the last-turn anchor', () => {
  const teamFrames = [
    { cursor: 120, actor: 0, ended_turn: true, title: 'End turn' },
    { cursor: 121, actor: 1, title: 'Collect' },
    { cursor: 122, actor: 1, ended_turn: true, title: 'End turn' },
    { cursor: 123, actor: 2, ended_turn: true, title: 'Status phase' }, // Same team as seat 0.
    { cursor: 124, actor: 3, ended_turn: true, title: 'End turn' },
    { cursor: 125, actor: 0, title: 'Collect' },
  ] as BoardFrame[];
  const teamGame = { board_history: { id: 'team-status', frames: teamFrames },
    options: { teams: 'opposite' } } as Game;
  assert.deepEqual(sinceLastTurn(teamGame, 0), { start: 0, end: 4 });
  assert.deepEqual(sinceLastTurn(teamGame, 2), { start: 3, end: 5 });
});

test('player 2 round 3 replay includes player 3 round 2 and player 1 round 3', () => {
  const turns = [
    { cursor: 20, actor: 1, ended_turn: true, round: 2 },
    { cursor: 21, actor: 2, round: 2 },
    { cursor: 22, actor: 1, round: 2 }, // Response during player 3's turn.
    { cursor: 23, actor: 2, ended_turn: true, round: 3 },
    { cursor: 24, actor: 0, round: 3 },
    { cursor: 25, actor: 0, ended_turn: true, round: 3 },
    { cursor: 26, actor: 1, round: 3 }, // Current own turn stays out of the replay.
  ] as BoardFrame[];
  const game = { board_history: { id: 'three-players', frames: turns } } as Game;
  assert.deepEqual(sinceLastTurn(game, 1), { start: 0, end: 5 });
  const inProgress = { ...game, board_history: { id: 'three-players', frames: turns.slice(0, 5) } };
  assert.deepEqual(sinceLastTurn(inProgress, 1), { start: 0, end: 4 });
  const earlier = [
    { cursor: 18, actor: 2, ended_turn: true, round: 2 },
    { cursor: 19, actor: 1, round: 2 },
    ...turns,
  ] as BoardFrame[];
  assert.deepEqual(sinceLastTurn({ ...game, board_history: { id: 'three-players', frames: earlier } }, 1), {
    start: 2,
    end: 7,
  });
});

test('since last turn spans four players and an age transition without resetting at the round', () => {
  const frames = [
    { cursor: 1, actor: 2, ended_turn: true, age: 1, round: 3 },
    { cursor: 2, actor: 3, ended_turn: true, age: 1, round: 3 },
    { cursor: 3, actor: null, age: 1, round: 0 },
    { cursor: 4, actor: 2, age: 1, round: 0 },
    { cursor: 5, actor: 0, age: 2, round: 1 },
    { cursor: 6, actor: 0, ended_turn: true, age: 2, round: 1 },
    { cursor: 7, actor: 1, ended_turn: true, age: 2, round: 1 },
  ] as BoardFrame[];
  assert.deepEqual(sinceLastTurn({ board_history: { id: 'four-players', frames } } as Game, 2), {
    start: 0,
    end: 6,
  });
});

test('responses after your attack replay from your last choice, not the defender’s earlier turn', () => {
  // Orderly-dungeon: Maya captures D6, chooses Stelas, then Carthage places
  // Fanaticism infantry and a settler in D7 during Maya's turn.
  const frames = [
    { cursor: 175, actor: 0, ended_turn: true },
    { cursor: 178, actor: 1, title: 'Taxes' },
    { cursor: 179, actor: 1, title: 'Build' },
    { cursor: 181, actor: 1, ended_turn: true },
    { cursor: 182, actor: 0, title: 'Collect' },
    { cursor: 187, actor: 0, title: 'Move' },
    { cursor: 188, actor: 0, title: 'Stelas' },
    { cursor: 189, actor: 1, title: 'Fanaticism' },
    { cursor: 190, actor: 1, title: 'Place Settler' },
  ].map((f) => ({
    players: [],
    tiles: [],
    age: 4,
    round: 3,
    title: '',
    ended_turn: false,
    ...f,
  })) as BoardFrame[];
  const game = { board_history: { id: 'attack-responses', frames } } as Game;
  assert.deepEqual(sinceLastTurn(game, 0), { start: 6, end: 8 });
  assert.equal(recapStart(game, 0), 6, 'returning to your turn catches up on the responses');
  assert.equal(recapStart(game, 0, 189), 7, 'already seen infantry placement stays out');
  assert.equal(recapStart(game, 0, 190), null);
  assert.deepEqual(sinceLastTurn(game, 1), { start: 3, end: 8 }, 'defender still sees the whole attack turn');
  const continued = {
    ...game,
    board_history: { ...game.board_history!, frames: [...frames, { cursor: 191, actor: 0 } as BoardFrame] },
  };
  assert.deepEqual(sinceLastTurn(continued, 0), { start: 6, end: 8 });
  assert.equal(recapStart(continued, 0), null, 'do not interrupt after the attacker has resumed');
  continued.board_history.frames.push({ cursor: 192, actor: 1 } as BoardFrame);
  assert.deepEqual(sinceLastTurn(continued, 0), { start: 9, end: 10 }, 'later responses use the new handoff');
  continued.board_history.frames.push(
    { cursor: 193, actor: 0, ended_turn: true } as BoardFrame,
    { cursor: 194, actor: 1 } as BoardFrame,
  );
  assert.deepEqual(
    sinceLastTurn(continued, 0),
    { start: 11, end: 12 },
    'next ordinary turn uses the usual boundary',
  );
});

test('responses during the first turn need no earlier completed turn', () => {
  const frames = [
    { cursor: 0, actor: null },
    { cursor: 1, actor: 0, title: 'Move' },
    { cursor: 2, actor: 1, title: 'Place Settler' },
  ] as BoardFrame[];
  const game = { board_history: { id: 'first-attack', frames } } as Game;
  assert.deepEqual(sinceLastTurn(game, 0), { start: 1, end: 2 });
  assert.equal(recapStart(game, 0), 1);
  assert.equal(sinceLastTurn(game, undefined), null);
});

test('recap captions and highlights describe public recruitment and movement without coordinates in text', () => {
  const before = {
    cursor: 1,
    title: 'End turn',
    actor: 0,
    tiles: [['A1', 'Fertile']],
    players: [{ id: 1, civilization: 'Greece', units: [], cities: [] }],
  } as unknown as BoardFrame;
  const after = {
    ...before,
    cursor: 2,
    actor: 1,
    title: 'Recruit',
    players: [
      {
        ...before.players[0],
        units: [
          { id: 1, unit_type: 'Infantry', position: 'A1' },
          { id: 2, unit_type: 'Infantry', position: 'A1' },
        ],
      },
    ],
  } as BoardFrame;
  assert.deepEqual(frameDetails(before, after), {
    caption: 'Greece · recruited 2 infantry',
    positions: ['A1'],
  });
  const moved = structuredClone(after);
  moved.title = 'Move';
  moved.players[0].units![0].position = 'A2';
  assert.deepEqual(frameDetails(after, moved), { caption: 'Greece · Move', positions: ['A2', 'A1'] });
  const unchanged = structuredClone(moved);
  unchanged.title = 'Research';
  assert.deepEqual(frameDetails(moved, unchanged), { caption: 'Greece · Advance', positions: [] });
});

test('recap names researched advances from its public log interval, including old recordings', () => {
  const before = {
    cursor: 1,
    actor: 0,
    title: 'End turn',
    tiles: [],
    players: [{ id: 1, civilization: 'Greece', units: [], cities: [] }],
  } as unknown as BoardFrame;
  const after = { ...before, cursor: 2, actor: 1, title: 'Research' };
  const history = {
    log_index: 3,
    log: [
      {
        age: 1,
        rounds: [
          {
            round: 1,
            turns: [
              {
                turn_type: { Player: 1 },
                actions: [
                  { items: [{ player: 1, Advance: { advance: 'Navigation', balance: 'Gain' } }] },
                  {
                    items: [
                      { player: 1, Advance: { advance: 'SteelWeapons', balance: 'Gain' } },
                      { player: 1, Advance: { advance: 'Dogma', balance: 'Loss' } },
                    ],
                  },
                  { items: [{ player: 1, Advance: { advance: 'Metallurgy', balance: 'Gain' } }] },
                ],
              },
            ],
          },
        ],
      },
    ],
  } as Game;
  for (const title of ['Advance', 'Research'])
    assert.equal(frameDetails(before, { ...after, title }, history).caption, 'Greece · researched Steel Weapons');
  assert.equal(
    frameDetails(before, after, { ...history, log_index: 1 }).caption,
    'Greece · Advance',
    'undone research is not presented',
  );
});

test('recap details name construction and collected amounts without exposing coordinates or cards', () => {
  const before = {
    cursor: 0,
    actor: 0,
    title: 'End turn',
    tiles: [],
    players: [{ id: 1, civilization: 'Greece', units: [], cities: [] }],
  } as unknown as BoardFrame;
  const game = {
    log_index: 1,
    log: [
      {
        age: 1,
        rounds: [
          {
            round: 1,
            turns: [
              {
                turn_type: { Player: 1 },
                actions: [
                  {
                    items: [
                      {
                        player: 1,
                        Structure: { structure: { Building: 'Academy' }, balance: 'Gain', position: 'A1' },
                      },
                      { player: 1, Resources: { resources: { food: 2, wood: 1 }, balance: 'Gain' } },
                      { player: 1, HandCard: { to: { Hand: 1 }, card: { ActionCard: 123 } } },
                    ],
                  },
                ],
              },
            ],
          },
        ],
      },
    ],
  } as Game;
  const after = { ...before, cursor: 1, actor: 1, title: 'Build' };
  for (const title of ['Construct', 'Construct wonder', 'Build', 'Build wonder'])
    assert.equal(frameDetails(before, { ...after, title }, game).caption, 'Greece · built Academy · gained 2 food, 1 wood');
  assert.equal(
    frameDetails(before, { ...after, title: 'Collect' }, game).caption,
    'Greece · collected 2 food, 1 wood',
  );
});

test('older recaps name the public civilization ability, including free leader actions', () => {
  const before = {
    cursor: 1,
    actor: 0,
    title: 'End turn',
    tiles: [],
    players: [{ id: 1, civilization: 'Carthage', units: [], cities: [] }],
  } as unknown as BoardFrame;
  const after = { ...before, cursor: 2, actor: 1, title: 'Civilization ability' };
  for (const [id, name, start] of [
    ['Hegemony', 'Hegemony', 'Pay 1 action, Start action, Choose a Ship'],
    ['Founder', 'Founder', 'Start action'],
    ['HegemonyFounder', 'Founder', 'Start action in city D2'],
  ]) {
    const action: LoggedAction = {
      action: { Playing: { Custom: { action: id, city: 'D2' } } },
      log: [`Player2: ${name}: ${start}`],
    };
    const game = {
      log_index: 3,
      log: [
        {
          age: 1,
          rounds: [
            {
              round: 1,
              turns: [
                {
                  turn_type: { Player: 1 },
                  actions: [
                    { ...action, log: ['Player2: Previous ability: Start action'] },
                    action,
                    { ...action, log: ['Player2: Later ability: Start action'] },
                  ],
                },
              ],
            },
          ],
        },
      ],
    } as Game;
    assert.equal(frameDetails(before, after, game).caption, `Carthage · ${name}`);
    assert.equal(
      frameDetails(before, after, { ...game, log_index: 1 }).caption,
      'Carthage · Civilization ability',
      'undone entries are excluded',
    );
    assert.equal(
      frameDetails(before, { ...after, title: 'Navigator' }, game).caption,
      'Carthage · Navigator',
      'new recordings keep their authoritative ability name',
    );
  }
});

test('legacy ability captions fall back safely when the start entry is unavailable', () => {
  const before = { cursor: 0, tiles: [], players: [] } as unknown as BoardFrame;
  const after = { ...before, cursor: 1, title: 'Civilization ability' };
  const game = {
    log_index: 1,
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
                    action: { Playing: { Custom: { action: 'Hegemony' } } },
                    log: ['Player1: Secret card title: Drew a card'],
                  },
                ],
              },
            ],
          },
        ],
      },
    ],
  } as unknown as Game;
  assert.equal(frameDetails(before, after, game).caption, 'Civilization ability');
});

function choiceRecap(items: NonNullable<LoggedAction['items']>, effects: BoardFrame['effects'] = []) {
  const before = {
    cursor: 0,
    actor: 0,
    title: 'Earlier position',
    tiles: [],
    players: [
      { id: 0, civilization: 'India', cities: [], units: [] },
      { id: 4, civilization: 'Pirates', cities: [], units: [] },
    ],
  } as unknown as BoardFrame;
  const after = { ...before, cursor: 1, title: 'Resolve choice', effects };
  const game = {
    log_index: 1,
    log: [
      {
        age: 1,
        rounds: [
          {
            round: 1,
            turns: [{ turn_type: { Player: 0 }, actions: [{ action: { Response: { Bool: true } }, items }] }],
          },
        ],
      },
    ],
  } as unknown as Game;
  return { before, after, game };
}

test('choice recaps name research and payments without generic engine labels', () => {
  const { before, after, game } = choiceRecap([
    { player: 0, Advance: { advance: 'SteelWeapons', balance: 'Gain' } },
    { player: 0, Resources: { balance: 'Pay', resources: { culture_tokens: 1 } } },
  ]);
  assert.equal(
    frameDetails(before, after, game).caption,
    'India · researched Steel Weapons · paid 1 culture',
  );
});

test('choice recaps name pirate placements and card draws without revealing card identities', () => {
  const { before, after, game } = choiceRecap(
    [{ player: 0, HandCard: { card: { ActionCard: 156 }, to: { Hand: 0 } } }],
    [{ player: 0, kind: 'action', label: 'Drew an action card' }],
  );
  after.players = structuredClone(before.players);
  after.players[1].units = [{ id: 10, position: 'C4', unit_type: 'Ship' }];
  const caption = frameDetails(before, after, game).caption;
  assert.equal(caption, 'India · Pirates: placed 1 ship at C4 · Drew an action card');
  assert.doesNotMatch(caption, /156|Resolve choice/);
  assert.equal(frameDetails(before, { ...after, title: 'Pay for action' }, game).caption, caption);
});

test('choice recaps use public decisions and happiness outcomes', () => {
  const { before, after, game } = choiceRecap([{ player: 0, MoodChange: { city: 'B7', mood: 'Happy' } }]);
  assert.equal(frameDetails(before, after, game).caption, 'India · B7 is now happy');
  game.log![0].rounds[0].turns[0].actions![0].items = [
    { player: 0, Text: 'Decided to convert mood to culture tokens' },
  ];
  assert.equal(
    frameDetails(before, after, game).caption,
    'India · Decided to convert mood to culture tokens',
  );
});

test('recap names a publicly played action card, never a drawn card', () => {
  const before = {
    cursor: 0,
    actor: 0,
    title: 'End turn',
    tiles: [],
    players: [{ id: 0, civilization: 'Greece', units: [], cities: [] }],
  } as unknown as BoardFrame;
  const after = { ...before, cursor: 1, title: 'Play action card' };
  const action = { player: 0, action: { Playing: { ActionCard: 2 } }, items: [] } as LoggedAction;
  const history = {
    log_index: 1,
    log: [{ age: 1, rounds: [{ round: 1, turns: [{ actions: [action] }] }] }],
  } as Game;
  const catalog = [{ id: 2, name: 'Great Ideas', description: 'Gain ideas.', free: true, tactics: null }];
  assert.equal(frameDetails(before, after, history, [], catalog).caption, 'Greece · Played Good Ideas');
  action.action = { Response: { Bool: true } };
  action.items = [{ player: 0, HandCard: { card: { ActionCard: 2 }, to: { Hand: 0 } } }];
  assert.ok(!frameDetails(before, after, history, [], catalog).caption.includes('Good Ideas'));
});

test('objective completion recaps name the completed side, without repeating its effect', () => {
  const { before, after, game } = choiceRecap(
    [{ player: 0, HandCard: { card: { ObjectiveCard: 1 }, to: { CompleteObjective: 'Bold' } } }],
    [{ player: 0, kind: 'completed', label: 'Bold' }],
  );
  before.players[0].civilization = 'Maya';
  for (const title of ['Select Objective Cards to Complete', 'Complete Objectives', 'Resolve choice']) {
    after.title = title;
    assert.equal(frameDetails(before, after, game).caption, 'Maya · Completed Daring');
  }
  // A second public completion in the same frame is retained.
  game.log![0].rounds[0].turns[0].actions![0].items!.push({
    player: 0,
    HandCard: { to: { CompleteObjective: 'Conqueror' } },
  });
  assert.equal(frameDetails(before, after, game).caption, 'Maya · Completed Daring, Conqueror');
});

function influenceFrames(messages: string[][]) {
  const before: BoardFrame = {
    cursor: 0,
    actor: 0,
    ended_turn: false,
    title: 'Earlier position',
    age: 1,
    round: 1,
    tiles: [],
    players: [
      { id: 0, civilization: 'Greece', cities: [] },
      { id: 1, civilization: 'Rome', cities: [] },
      {
        id: 2,
        civilization: 'Babylonia',
        cities: [{ position: 'C2', mood_state: 'Happy', city_pieces: { fortress: 1 } }],
      },
    ],
  };
  const actions: LoggedAction[] = messages.map((lines) => ({
    player: 0,
    action: { Response: { Payment: [] } },
    items: lines.map((Text) => ({ player: 0, Text })),
  }));
  actions[0].items!.unshift({
    player: 0,
    InfluenceCultureAttempt: {
      position: 'C2',
      starting_city_position: 'B1',
      structure: { Building: 'Fortress' },
      target_player: 2,
    },
  });
  const game = {
    log_index: actions.length,
    log: [{ age: 1, rounds: [{ round: 1, turns: [{ actions }] }] }],
  } as Game;
  const after = { ...structuredClone(before), cursor: 1, title: 'Cultural influence' };
  after.players[2].cities![0].city_pieces!.fortress = 0;
  return { before, after, game };
}

test('influence recap names the building owner and result, not the coordinates or current owner', () => {
  for (const result of ['succeeded', 'failed']) {
    const { before, after, game } = influenceFrames([['Cultural influence ' + result + ' (rolls 5)']]);
    const details = frameDetails(before, after, game);
    assert.equal(details.caption, `Greece · Cultural influence ${result} against Rome’s Fortress`);
    assert.deepEqual(new Set(details.positions), new Set(['C2', 'B1']));
    assert.doesNotMatch(details.caption, /C2|B1|Babylonia/);
  }
});

test('influence recap waits for the boost decision and resolves later payment frames', () => {
  for (const [message, result] of [
    ['pays to increase the dice roll', 'succeeded'],
    ['Declined to pay to increase the dice roll', 'failed'],
  ]) {
    const { before, after, game } = influenceFrames([
      [
        'rolls a 2 and now has the option to pay 3 culture tokens to increase the dice roll and proceed with the cultural influence',
      ],
      [message],
    ]);
    const waiting = { ...before, cursor: 1, title: 'Cultural influence' };
    assert.equal(
      frameDetails(before, waiting, game).caption,
      'Greece · Cultural influence against Rome’s Fortress · Awaiting boost',
    );
    after.cursor = 2;
    after.title = 'Resolve choice';
    assert.equal(
      frameDetails(waiting, after, game).caption,
      `Greece · Cultural influence ${result} against Rome’s Fortress`,
    );
  }
});

test('influence recap describes insufficient boost resources as failure and ignores unrelated later choices', () => {
  const { before, after, game } = influenceFrames([
    ['rolls a 2 and does not have enough resources to increase the roll'],
    ['Decided to keep the current government'],
  ]);
  assert.equal(
    frameDetails(before, after, game).caption,
    'Greece · Cultural influence failed against Rome’s Fortress',
  );
  const next = { ...after, cursor: 2, title: 'Resolve choice' };
  assert.doesNotMatch(frameDetails(after, next, game).caption, /Cultural influence/);
});

test('recap keeps a declined influence boost even when the board does not change', () => {
  const { before, game } = influenceFrames([
    ['rolls a 2 and now has the option to pay 3 culture tokens to increase the dice roll'],
    ['Declined to pay to increase the dice roll'],
  ]);
  const pending = { ...before, cursor: 1, title: 'Cultural influence' };
  const failed = { ...before, cursor: 2, title: 'Resolve choice' };
  assert.equal(frameHasContent(game, pending, failed), true);
  assert.match(frameDetails(pending, failed, game).caption, /failed against Rome’s Fortress/);
});

test('legacy and current action frame titles share display labels without mutating recordings', () => {
  for (const [legacy, current] of [['Research', 'Advance'], ['Build', 'Construct'], ['Build wonder', 'Construct wonder']]) {
    for (const title of [legacy, current]) {
      const frame = { cursor: 1, actor: 0, title, tiles: [], players: [{ id: 0, civilization: 'Rome', cities: [], units: [] }] } as unknown as BoardFrame;
      assert.equal(frameDetails(undefined, frame).caption, `Rome · ${current}`);
      assert.equal(frame.title, title);
      assert.equal(frameHasContent({ log: [], log_index: 0 } as unknown as Game, undefined, frame), true);
    }
  }
});

test('recap keeps Roll to End frames across turn boundaries and normalizes legacy 6–6 captions', () => {
  for (const [raw, expected] of [
    ['Roll to End: 2 (end on 6–6)', 'Roll to End: 2 (end on 6)'],
    ['Roll to End: 6 (end on 6)', 'Roll to End: 6 (end on 6)'],
    ['Roll to End: 3 (end on 5–6)', 'Roll to End: 3 (end on 5–6)'],
  ]) {
    const before = {
      cursor: 1,
      actor: 0,
      title: 'Action',
      tiles: [],
      players: [{ id: 0, civilization: 'Rome', cities: [], units: [] }],
    } as unknown as BoardFrame;
    const after = {
      cursor: 3,
      actor: 0,
      ended_turn: true,
      title: 'End turn',
      tiles: [],
      players: [{ id: 0, civilization: 'Rome', cities: [], units: [] }],
    } as unknown as BoardFrame;
    const rollGame = {
      log_index: 2,
      log: [
        {
          age: 6,
          rounds: [
            {
              round: 1,
              turns: [{ turn_type: { Player: 0 }, actions: [{ action: { Playing: 'EndTurn' }, items: [] }] }],
            },
            {
              round: 2,
              turns: [
                {
                  turn_type: { Player: 0 },
                  actions: [
                    { action: { Playing: 'EndTurn' }, items: [] },
                    {
                      action: 'StartTurn',
                      items: [{ player: 0, origin: { Ability: 'Roll to End' }, Text: raw }],
                    },
                  ],
                },
              ],
            },
          ],
        },
      ],
    } as unknown as Game;
    assert.equal(frameHasContent(rollGame, before, after), true);
    assert.equal(frameDetails(before, after, rollGame).caption, `Rome · End turn · ${expected}`);
  }
});
