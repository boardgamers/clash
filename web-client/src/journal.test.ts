import { test } from 'node:test';
import assert from 'node:assert/strict';
import { journal, journalParts } from './model.ts';
import { journalBlocks } from './journal-groups.ts';

test('reference text can add icons to resource names without changing journal parsing', () => {
  const text =
    'Gold replaces wood or ideas. Spend mood tokens, 1 culture token, or 2 food. Golden ages are separate.';
  const parts = journalParts(text, true);
  assert.equal(parts.map((p) => p.text).join(''), text);
  assert.deepEqual(
    parts.filter((p) => p.resource).map((p) => p.resource),
    ['gold', 'wood', 'ideas', 'mood_tokens', 'culture_tokens', 'food'],
  );
  assert.deepEqual(
    journalParts(text)
      .filter((p) => p.resource)
      .map((p) => p.resource),
    ['culture_tokens', 'food'],
  );
});
import type { Game, LoggedAction } from './types.ts';

test('resource ranges stay together with their icon rather than splitting the endpoints', () => {
  for (const amount of ['1-4', '1–4', '1 – 4', '0.5–2']) {
    const text = `Pay ${amount} mood or culture tokens. Then gain 2 ideas.`;
    const parts = journalParts(text);
    assert.equal(parts.map((p) => p.text).join(''), text);
    assert.deepEqual(
      parts.filter((p) => p.resource),
      [
        { text: `${amount} mood`, resource: 'mood_tokens' },
        { text: '2 ideas', resource: 'ideas' },
      ],
    );
    assert.deepEqual(parts[0], { text: 'Pay ' });
    assert.equal(journalParts(`Pay ${amount} culture tokens`, true)[1].text, `${amount} culture tokens`);
  }
});

test('map references preserve surrounding text and avoid matching names or resource amounts', () => {
  const text = 'Move from D2 to E8; gain 3 food. Player1 has 2 ideas.';
  const parts = journalParts(text);
  assert.equal(parts.map((p) => p.text).join(''), text);
  assert.deepEqual(
    parts.filter((p) => p.position).map((p) => p.position),
    ['D2', 'E8'],
  );
  assert.deepEqual(
    parts.filter((p) => p.resource).map((p) => p.resource),
    ['food', 'ideas'],
  );
});

test('display names matching game terms do not overwrite research or resources', () => {
  const state = game([
    {
      items: [
        { player: 0, origin: { Ability: 'Advance' }, Resources: { balance: 'Pay', resources: { food: 2 } } },
        {
          player: 0,
          origin: { Ability: 'Advance' },
          Advance: { advance: 'Engineering', balance: 'Gain', incident_token: { Take: 2 } },
        },
      ],
    },
  ]);
  state.players[0].name = 'Engineering';
  state.players[1].name = 'food';
  const [entry] = journal(state);
  assert.equal(entry.tokens.find((t) => t.icon === 'research')?.label, 'Engineering');
  assert.equal(entry.tokens.find((t) => t.icon === 'food')?.value, '−2');
});

function game(actions: LoggedAction[]): Game {
  return {
    state: 'Playing',
    players: [
      { id: 0, name: 'Leif', civilization: 'Vikings' },
      { id: 1, name: 'Aurelia', civilization: 'Rome' },
    ],
    map: { tiles: [] },
    current_player_index: 0,
    actions_left: 1,
    age: 1,
    round: 1,
    log_index: actions.length,
    log: [{ age: 1, rounds: [{ round: 1, turns: [{ turn_type: { Player: 0 }, actions }] }] }],
  };
}

test('undo shortens the journal without showing retained redo outcomes or changing earlier turns', () => {
  const state = game([
    {
      items: [
        { player: 0, origin: { Ability: 'Advance' }, Action: { balance: 'Pay', amount: 1 } },
        { player: 0, origin: { Ability: 'Advance' }, Advance: { advance: 'Storage', balance: 'Gain' } },
      ],
    },
    {
      items: [
        { player: 0, origin: { Ability: 'Collect' }, Action: { balance: 'Pay', amount: 1 } },
        { player: 0, origin: { Ability: 'Collect' }, Resources: { balance: 'Gain', resources: { food: 2 } } },
      ],
    },
  ]);
  state.log![0].rounds[0].turns.unshift({
    turn_type: { Player: 1 },
    actions: [
      {
        items: [
          { player: 1, origin: { Ability: 'Advance' }, Action: { balance: 'Pay', amount: 1 } },
          { player: 1, origin: { Ability: 'Advance' }, Advance: { advance: 'Fishing', balance: 'Gain' } },
        ],
      },
    ],
  });
  const savedLog = JSON.stringify(state.log);
  const before = journal(state);
  assert.equal(before.length, 3);
  state.log_index = 1;
  assert.deepEqual(journal(state), before.slice(0, 2));
  state.log_index = 0;
  assert.deepEqual(journal(state), before.slice(0, 1));
  state.log_index = 1;
  assert.deepEqual(journal(state), before.slice(0, 2));
  assert.equal(JSON.stringify(state.log), savedLog);
});

test('naval rolls identify die faces separately from tactics, hits and ship losses', () => {
  const state = game([
    {
      combat_stats: { battleground: 'Sea', attacker: { player: 0 } },
      items: [
        {
          player: 0,
          origin: { Ability: 'Combat' },
          CombatRoll: {
            rolls: [{ value: 3, unit_type: 'Infantry', bonus: false }],
            combat_value: 5,
            hits: 1,
            combat_modifiers: ['High Morale added 2 combat value'],
          },
        },
        {
          player: 3,
          origin: { Ability: 'Combat' },
          CombatRoll: {
            rolls: [{ value: 4, unit_type: 'Elephant', bonus: false }],
            combat_value: 4,
            hits: 0,
          },
        },
        {
          player: 3,
          origin: { Ability: 'Combat' },
          Units: { units: { ships: 1 }, balance: 'Loss', position: 'D3' },
        },
      ],
    },
  ]);
  state.players.push({ id: 3, civilization: 'Pirates' });
  const [attacker, defender] = journal(state);
  assert.deepEqual(attacker.notes, [
    'Roll 3 (infantry face: no bonus) → combat value 5 → 1 hit against defending units',
    'Combat modifiers: High Morale added 2 combat value',
  ]);
  assert.deepEqual(defender.notes, [
    'Roll 4 (elephant face: no bonus) → combat value 4 → 0 hits against attacking units',
  ]);
  assert.deepEqual(
    defender.tokens.map((t) => [t.value, t.label]),
    [['−1', 'ship at D3']],
  );
});

test('unfinished naval battles retain inactive faces on each die', () => {
  // Combat stats are only stored when the entire battle ends.
  const entries = journal(
    game([
      {
        items: [
          {
            player: 0,
            origin: { Ability: 'Combat' },
            CombatRound: {
              round: 1,
              attackers: { ships: 2 },
              defenders: { ships: 1 },
              defending_player: 1,
            },
          },
          {
            player: 0,
            origin: { Ability: 'Combat' },
            CombatRoll: {
              rolls: [
                { value: 4, unit_type: 'Elephant', bonus: false },
                { value: 1, unit_type: 'Leader', bonus: false },
              ],
              combat_value: 5,
              hits: 1,
            },
          },
        ],
      },
    ]),
  );
  const attackerRoll = entries.find((e) => e.player === 0 && e.notes.some((n) => n.startsWith('Roll ')))!;
  assert.deepEqual(attackerRoll.notes, [
    'Roll 4 (elephant face: no bonus), 1 (leader face: no bonus) → combat value 5 → 1 hit against defending units',
  ]);
});

test('land rolls identify activated die symbols and preserve rerolls, bonuses and cancellations', () => {
  const entries = journal(
    game([
      {
        combat_stats: { attacker: { player: 0 } },
        items: [
          {
            player: 0,
            origin: { Ability: 'Combat' },
            CombatRoll: {
              rolls: [
                { value: 1, unit_type: 'Leader', bonus: true },
                { value: 6, unit_type: 'Infantry', bonus: true },
                { value: 4, unit_type: 'Elephant', bonus: true },
                { value: 5, unit_type: 'Cavalry', bonus: false },
              ],
              combat_value: 12,
              hits: 2,
            },
          },
        ],
      },
    ]),
  );
  assert.equal(
    entries[0].notes.join(', '),
    'Roll 1 (leader face: re-roll), 6 (infantry face: +1 combat value), 4 (elephant face: -1 hits, no combat value), 5 (cavalry face: no bonus) → combat value 12 → 2 hits against defending units',
  );
});

test('combat wording preserves no-dice rolls and unknown rule details', () => {
  const [entry] = journal(
    game([
      {
        combat_stats: { attacker: { player: 0 } },
        items: [
          {
            player: 0,
            origin: { Ability: 'Combat' },
            CombatRoll: { rolls: [], combat_value: 0, hits: 0 },
          },
          { player: 0, origin: { Ability: 'Combat' }, Text: 'Custom combat effect' },
        ],
      },
    ]),
  );
  assert.deepEqual(entry.notes, [
    'Roll no dice → combat value 0 → 0 hits against defending units',
    'Custom combat effect',
  ]);
});

test('journal combines research and its card draw without revealing hidden card identities', () => {
  const entries = journal(
    game([
      {
        action: { Playing: { Advance: { advance: 'Engineering' } } },
        items: [
          { player: 0, origin: { Ability: 'Advance' }, Action: { balance: 'Pay', amount: 1 } },
          { player: 0, origin: { Ability: 'Advance' }, Resources: { balance: 'Pay', resources: { food: 2 } } },
          {
            player: 0,
            origin: { Ability: 'Advance' },
            Advance: { advance: 'Engineering', balance: 'Gain', incident_token: { Take: 2 } },
          },
          {
            player: 0,
            origin: { Advance: 'Engineering' },
            HandCard: { card: { Wonder: 'Hidden' }, to: { Hand: 0 } },
          },
        ],
      },
    ]),
  );
  assert.equal(entries.length, 1);
  assert.equal(entries[0].civilization, 'Vikings');
  assert.equal(entries[0].title, 'Advance');
  assert.deepEqual(
    entries[0].tokens.map((t) => [t.icon, t.value]),
    [
      ['action', '−1'],
      ['food', '−2'],
      ['research', '+1'],
      ['event', undefined],
      ['wonder', '+1'],
    ],
  );
  assert.ok(entries[0].text.includes('Take an event token · 2'));
  assert.ok(!entries[0].text.includes('Leif'));
  assert.ok(!entries[0].text.includes('Hidden'));
});

test('journal preserves signs for three-resource piles, separate payments, and city mood changes', () => {
  const [entry] = journal(
    game([
      {
        player: 0,
        action: { Playing: { Collect: { city_position: 'D2', collections: [] } } },
        items: [
          { player: 0, origin: { Ability: 'Collect' }, Action: { balance: 'Pay', amount: 1 } },
          {
            player: 0,
            origin: { Ability: 'Collect' },
            Resources: { balance: 'Gain', resources: { food: 1, ore: 2, wood: 3 } },
          },
          {
            player: 0,
            origin: { Ability: 'Collect' },
            Resources: { balance: 'Pay', resources: { culture_tokens: 1 } },
          },
          { player: 0, origin: { Ability: 'Collect' }, MoodChange: { city: 'D2', mood: 'Neutral' } },
        ],
      },
    ]),
  );
  assert.equal(entry.title, 'Collect · D2');
  assert.deepEqual(
    entry.tokens.map((t) => [t.icon, t.value]),
    [
      ['action', '−1'],
      ['food', '+1'],
      ['ore', '+2'],
      ['wood', '+3'],
      ['culture_tokens', '−1'],
      ['neutral', undefined],
    ],
  );
  assert.deepEqual(entry.notes, []);
});

test('journal keeps chronology and unknown rule details, and distinguishes factions', () => {
  const entries = journal(
    game([
      {
        action: { Playing: { ActionCard: {} } },
        items: [
          { player: 0, origin: { Ability: 'Trade' }, Text: 'Gain 1 food from Aurelia' },
          { player: 1, origin: { Ability: 'Trade' }, Resources: { balance: 'Loss', resources: { food: 1 } } },
          { player: 0, origin: { Ability: 'Trade' }, Text: 'Complete Legacy using an objective card' },
        ],
      },
    ]),
  );
  assert.deepEqual(
    entries.map((e) => e.civilization),
    ['Vikings', 'Rome', 'Vikings'],
  );
  assert.ok(entries[0].text.includes('Gain 1 food from Rome'));
  assert.ok(entries[2].text.includes('Complete Legacy using an objective card'));
  assert.equal(new Set(entries.map((e) => e.id)).size, entries.length);
});

test('objective resource formatting preserves condition text and amounts', () => {
  const text = 'You have at least 3 food, 3 ore, and 3 wood.';
  const parts = journalParts(text);
  assert.equal(parts.map((p) => p.text).join(''), text);
  assert.deepEqual(
    parts.filter((p) => p.resource).map((p) => p.resource),
    ['food', 'ore', 'wood'],
  );
});

test('card payment announcements, including repeated starts, never count as culture spent', () => {
  const announcement: LoggedAction = {
    player: 0,
    action: { Playing: { ActionCard: 27 } },
    items: [
      { player: 0, HandCard: { to: 'PlayToDiscard' }, origin: { Ability: 'Action Card' } },
      { player: 0, origin: { Ability: 'Assassination' }, Text: 'Pay 1 culture token' },
    ],
  };
  const payment: LoggedAction = {
    action: { Response: { Payment: [{ culture_tokens: 1 }] } },
    items: [
      {
        player: 0,
        Resources: { resources: { culture_tokens: 1 }, balance: 'Loss' },
        origin: { Ability: 'Assassination' },
      },
      { player: 0, origin: { Ability: 'Assassination' }, Text: 'Assassinated Aurelia' },
    ],
  };
  assert.equal(journal(game([announcement])).flatMap((e) => e.tokens).length, 0);
  const entries = journal(game([announcement, structuredClone(announcement), payment]));
  assert.deepEqual(
    entries.flatMap((e) => e.tokens).map((t) => [t.icon, t.value]),
    [['culture_tokens', '−1']],
  );
  assert.equal(entries.filter((e) => e.title === 'Assassination').length, 1);
  assert.ok(entries.some((e) => e.notes.includes('Assassinated Aurelia')));
});

test('shared happiness fees and substituted custom-action payments use actual resource losses', () => {
  const state = game([
    {
      action: { Playing: { IncreaseHappiness: { action_type: { Custom: 'VotingIncreaseHappiness' } } } },
      items: [
        { player: 0, origin: { Advance: 'Voting' }, Text: 'Pay 1 mood token' },
        { player: 0, origin: { Advance: 'Voting' }, Resources: { resources: { mood_tokens: 5 }, balance: 'Pay' } },
        { player: 0, origin: { Advance: 'Voting' }, MoodChange: { city: 'D2', mood: 'Happy' } },
        { player: 0, origin: { Advance: 'Voting' }, MoodChange: { city: 'E4', mood: 'Happy' } },
      ],
    },
    {
      action: { Playing: { Custom: { action: 'TheArtOfWar' } } },
      items: [{ player: 0, origin: { Ability: 'The Art of War' }, Text: 'Pay 1 mood token' }],
    },
    {
      action: { Response: { Payment: [{ culture_tokens: 1 }] } },
      items: [
        {
          player: 0,
          origin: { Ability: 'The Art of War' },
          Resources: { resources: { culture_tokens: 1 }, balance: 'Pay' },
        },
      ],
    },
  ]);
  const entries = journal(state);
  assert.deepEqual(
    entries
      .flatMap((e) => e.tokens)
      .filter((t) => t.tone === 'loss')
      .map((t) => [t.icon, t.value]),
    [
      ['mood_tokens', '−5'],
      ['culture_tokens', '−1'],
    ],
  );
  assert.equal(entries.flatMap((e) => e.tokens).filter((t) => t.icon === 'happy').length, 2);
});

test('compact replay resource names retain typed icons for ideas, tokens and captives', () => {
  const text = 'gained 1 idea, 2 ideas, 1 mood, 2 culture, 1 captive, 3 captives';
  const parts = journalParts(text);
  assert.equal(parts.map((p) => p.text).join(''), text);
  assert.deepEqual(
    parts.filter((p) => p.resource).map((p) => p.resource),
    ['ideas', 'ideas', 'mood_tokens', 'culture_tokens', 'captives', 'captives'],
  );
});

test('Nomads city movement collapses duplicate origins but keeps rewards, units and separate moves', () => {
  const action: LoggedAction = {
    items: [
      { player: 0, origin: { SpecialAdvance: 'Nomads' }, Text: 'Moved city D2 to D1' },
      { player: 0, origin: { SpecialAdvance: 'Nomads' }, Resources: { balance: 'Gain', resources: { food: 1 } } },
      { player: 0, origin: { Ability: 'Move' }, Text: 'Move city D2 to D1' },
      { player: 0, origin: { Ability: 'Move' }, Move: { units: { infantry: 1 }, start: 'D2', destination: 'D1' } },
      { player: 0, origin: { Ability: 'Move' }, Action: { balance: 'Pay', amount: 1 } },
    ],
  };
  const state = game([action, action]);
  const before = JSON.stringify(state);
  const entries = journal(state);
  assert.equal(entries.length, 2, 'separate moves remain separate');
  for (const entry of entries) {
    assert.equal(entry.title, 'Nomads');
    assert.deepEqual(entry.notes, ['Moved city D2 to D1', 'Move 1 infantry from D2 to D1']);
    assert.ok(entry.tokens.some((token) => token.icon === 'food' && token.value === '+1'));
    assert.ok(entry.tokens.some((token) => token.icon === 'action' && token.value === '−1'));
  }
  assert.equal(JSON.stringify(state), before);
  const other = journal(
    game([
      {
        items: [
          { player: 0, origin: { SpecialAdvance: 'Nomads' }, Text: 'Moved city D2 to D1' },
          { player: 1, origin: { Ability: 'Move' }, Text: 'Move city D2 to D1' },
          { player: 0, origin: { Ability: 'Move' }, Text: 'Move city C2 to C1' },
        ],
      },
    ]),
  );
  assert.equal(other.length, 3, 'different actors and routes are not duplicates');
});

test('split action rows collapse without merging different actions or actors', () => {
  const action: LoggedAction = {
    action: { Playing: { Recruit: {} } },
    items: [
      { player: 0, origin: { Ability: 'Recruit' }, Units: { units: { infantry: 1 }, balance: 'Gain', position: 'A1' } },
      { player: 0, origin: { Advance: 'Draft' }, Text: 'Used Draft for 1 Infantry' },
      { player: 0, origin: { Ability: 'Recruit' }, Action: { balance: 'Pay', amount: 1 } },
      { player: 0, origin: { Ability: 'Recruit' }, Resources: { balance: 'Pay', resources: { mood_tokens: 1 } } },
      { player: 0, origin: { Advance: 'Medicine' }, Resources: { balance: 'Gain', resources: { food: 1 } } },
      { player: 1, origin: { Ability: 'Recruit' }, Units: { units: { infantry: 1 }, balance: 'Gain', position: 'B2' } },
    ],
  };
  const rows = journal(game([action, action]));
  const own = rows.filter((row) => row.title === 'Recruit' && row.player === 0);
  assert.equal(own.length, 2);
  assert(own.every((row) => row.notes.includes('Used Draft for 1 Infantry')));
  assert(own.every((row) => row.tokens.some((t) => t.icon === 'mood_tokens' && t.value === '−1')));
  assert.equal(rows.filter((row) => row.title === 'Medicine').length, 2);
  assert.equal(rows.filter((row) => row.title === 'Recruit' && row.player === 1).length, 2);
});

test('Roll to End journal entries avoid duplicating the prefix', () => {
  const entries = journal(
    game([
      {
        action: 'StartTurn',
        items: [{ player: 0, origin: { Ability: 'Roll to End' }, Text: 'Roll to End: 6 (end on 6)' }],
      },
      {
        action: 'StartTurn',
        items: [{ player: 0, origin: { Ability: 'Roll to End' }, Text: 'Roll to End: 3 (end on 5–6)' }],
      },
    ]),
  );
  assert.equal(entries.length, 2);
  assert.equal(entries[0].title, 'Roll to End');
  assert.deepEqual(entries[0].notes, ['6 (end on 6)']);
  assert.equal(entries[0].text, 'Vikings · Roll to End · 6 (end on 6)');
  assert.deepEqual(entries[1].notes, ['3 (end on 5–6)']);
});

test('journal groups consecutive Move actions separately and consolidates Diplomatic Relations per actor', () => {
  const entries = journal(
    game([
      {
        player: 0,
        action: { Movement: { Move: { units: [0], destination: 'B1' } } },
        items: [
          { player: 0, origin: { Ability: 'Move' }, Action: { balance: 'Pay', amount: 1 } },
          { player: 0, origin: { Ability: 'Move' }, Text: 'Move 1 infantry from A1 to B1' },
        ],
      },
      {
        player: 0,
        action: { Movement: { Move: { units: [1], destination: 'C1' } } },
        items: [{ player: 0, origin: { Ability: 'Move' }, Text: 'Move 1 infantry from B1 to C1' }],
      },
      {
        player: 0,
        action: { Movement: 'Stop' },
        items: [{ player: 0, origin: { Ability: 'Move' }, Text: 'End the movement action' }],
      },
      {
        player: 0,
        action: { Playing: { Custom: { action: 'NewColonies' } } },
        combat_stats: { attacker: { player: 0 }, defender: { player: 1 } },
        items: [
          { player: 0, origin: { Ability: 'New Colonies' }, Text: 'Move 2 infantry from C6 to D6' },
          {
            player: 0,
            origin: { Ability: 'Diplomatic Relations' },
            Resources: { balance: 'Pay', resources: { culture_tokens: 2 } },
          },
          {
            player: 1,
            origin: { Ability: 'Diplomatic Relations' },
            Resources: { balance: 'Gain', resources: { culture_tokens: 2 } },
          },
          {
            player: 0,
            origin: { Ability: 'Diplomatic Relations' },
            Text: 'Diplomatic relations with Rome ended with a surprise attack.',
          },
          {
            player: 1,
            origin: { Ability: 'Diplomatic Relations' },
            Text: 'Discard Great Diplomat',
          },
        ],
      },
      {
        player: 0,
        action: { Movement: { Move: { units: [2], destination: 'D2' } } },
        items: [
          { player: 0, origin: { Ability: 'Move' }, Action: { balance: 'Pay', amount: 1 } },
          { player: 0, origin: { Ability: 'Move' }, Text: 'Move 1 cavalry from C2 to D2' },
        ],
      },
    ]),
  );

  // Redundant standalone "End the movement action" row is omitted.
  assert.ok(!entries.some((e) => e.notes.includes('End the movement action')));

  // First Move action's two steps share Action 1 · Move.
  const firstMove = entries.filter((e) => e.title === 'Move').slice(0, 2);
  assert.equal(firstMove[0].actionGroup?.number, 1);
  assert.equal(firstMove[0].actionGroup?.label, 'Move');
  assert.equal(firstMove[1].actionGroup?.id, firstMove[0].actionGroup?.id);

  // Free action New Colonies sits in its own free group and consolidates Diplomatic Relations to 2 rows (1 per actor).
  const diplomacy = entries.filter((e) => e.title === 'Diplomatic Relations');
  assert.equal(diplomacy.length, 2);
  assert.equal(diplomacy[0].player, 0);
  assert.equal(diplomacy[0].tokens.find((t) => t.icon === 'culture_tokens')?.value, '−2');
  assert.match(diplomacy[0].notes.join(' '), /surprise attack/);
  assert.equal(diplomacy[1].player, 1);
  assert.equal(diplomacy[1].tokens.find((t) => t.icon === 'culture_tokens')?.value, '+2');
  assert.match(diplomacy[1].notes.join(' '), /Discard Great Diplomat/);
  assert.equal(diplomacy[0].actionGroup?.free, true);
  assert.equal(diplomacy[0].actionGroup?.label, 'New Colonies');
  assert.equal(diplomacy[1].actionGroup?.id, diplomacy[0].actionGroup?.id);

  // Second Move action gets Action 2 · Move with a distinct group id.
  const secondMove = entries.at(-1)!;
  assert.equal(secondMove.actionGroup?.number, 2);
  assert.equal(secondMove.actionGroup?.label, 'Move');
  assert.notEqual(secondMove.actionGroup?.id, firstMove[0].actionGroup?.id);

  // journalBlocks orders actions newest-first while preserving chronological order *within* each action.
  const blocks = journalBlocks(entries);
  assert.equal(blocks.length, 3);
  assert.equal(blocks[0].group?.number, 2);
  assert.equal(blocks[1].group?.label, 'New Colonies');
  assert.deepEqual(
    blocks[1].entries.map((e) => e.title),
    ['New Colonies', 'Diplomatic Relations', 'Diplomatic Relations'],
  );
  assert.equal(blocks[2].group?.number, 1);
  assert.equal(blocks[2].entries.length, 1);
  assert.deepEqual(blocks[2].entries[0].notes, [
    'Move 1 infantry from A1 to B1',
    'Move 1 infantry from B1 to C1',
  ]);
});

test('journalBlocks condenses cultural influence rolls, steel weapons, husbandry and split action rows', () => {
  const mk = (
    id: string,
    title: string,
    notes: string[],
    group: NonNullable<ReturnType<typeof journal>[number]['actionGroup']>,
    tokens: ReturnType<typeof journal>[number]['tokens'] = [],
    player = 0,
    civilization = 'Vikings',
  ): ReturnType<typeof journal>[number] => ({
    id,
    age: 6,
    round: 2,
    player,
    civilization,
    kind: 'research',
    title,
    tokens,
    notes,
    text: `${civilization} · ${title}`,
    actionGroup: group,
  });

  const ciGroup = { id: 'g-ci', label: 'Cultural influence', free: true, player: 0, civilization: 'Vikings' };
  const moveGroup = { id: 'g-mv', label: 'Move', number: 1, player: 0, civilization: 'Vikings' };
  const cardGroup = { id: 'g-tc', label: 'Tech Exchange', free: true, player: 0, civilization: 'Babylonia' };

  const blocks = journalBlocks([
    mk('6-2-0-1', 'Arts', ['Influence Fortress at B5 from B7'], ciGroup, [
      { icon: 'culture_tokens', label: 'culture tokens', value: '−1', tone: 'loss', compact: true, description: '−1 culture tokens' },
    ]),
    mk(
      '6-2-0-2',
      'Influence Culture',
      ['rolls a 4 and now has the option to pay 1 culture token to increase the dice roll and proceed with the cultural influence'],
      ciGroup,
    ),
    mk('6-2-0-3', 'Arts', ['Declined to pay to increase the dice roll'], ciGroup),
    mk('6-2-0-4', 'Steel Weapons', ['Declined to use Steel Weapons'], moveGroup),
    mk('6-2-0-5', 'Retreat', ['Vikings can retreat'], moveGroup),
    mk('6-2-0-6', 'Retreat', ['Do not retreat'], moveGroup),
    mk('6-2-0-7', 'Action card · Tech Exchange', ['Selected arwaker as trade partner'], cardGroup, [
      { icon: 'card', label: 'Action card', value: '−1', tone: 'loss', compact: false, description: '−1 Action card' },
    ], 0, 'Babylonia'),
    mk('6-2-0-8', 'Philosophy', [], cardGroup, [
      { icon: 'ideas', label: 'ideas', value: '+1', tone: 'gain', compact: true, description: '+1 ideas' },
    ], 0, 'Babylonia'),
    mk('6-2-0-9', 'Action card · Tech Exchange', [], cardGroup, [
      { icon: 'research', label: 'Philosophy', value: '+1', tone: 'gain', compact: false, description: '+1 Philosophy' },
    ], 0, 'Babylonia'),
  ]);

  // Newest-first blocks: Tech Exchange, Move, Cultural influence.
  assert.equal(blocks.length, 3);
  assert.equal(blocks[0].entries.length, 2);
  assert.deepEqual(
    blocks[0].entries[0].tokens.map((t) => t.label),
    ['Action card', 'Philosophy'],
  );
  assert.equal(blocks[1].entries.length, 2);
  assert.deepEqual(blocks[1].entries[0].notes, ['Declined']);
  assert.deepEqual(blocks[1].entries[1].notes, ['Do not retreat']);
  assert.equal(blocks[2].entries.length, 1);
  assert.deepEqual(blocks[2].entries[0].notes, [
    'Influence Fortress at B5 from B7',
    'Rolled 4: failed (declined 1 culture token boost)',
  ]);
});
