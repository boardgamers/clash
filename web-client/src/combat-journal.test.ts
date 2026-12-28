import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { journal } from './model.ts';
import { combatJournal } from './combat-journal.ts';
import { activeCombat } from './active-combat.ts';
import type { Game, JournalEntry } from './types.ts';

const engine = createRequire(import.meta.url)('../.engine/server.js');

function fixture(name: string): Game {
  return JSON.parse(
    readFileSync(new URL(`../../server/tests/test_games/combat/${name}.json`, import.meta.url), 'utf8'),
  );
}
const rounds = (entries: JournalEntry[]) =>
  combatJournal(entries).flatMap((entry) => (entry.combat ? [entry.combat] : []));

test('unfinished combat compares both armies and uses engine hits, including the enemy unit cap', () => {
  const game = fixture('remove_casualties_attacker.outcome');
  const entries = journal(game),
    snapshot = JSON.stringify(entries);
  const [combat] = rounds(entries);
  assert.equal(combat.attacker.civilization, 'Rome');
  assert.deepEqual(
    combat.attacker.units?.map((unit) => [unit.type, unit.count]),
    [
      ['Infantry', 2],
      ['Cavalry', 1],
      ['Elephant', 1],
    ],
  );
  assert.deepEqual(
    combat.attacker.dice?.map((die) => die.value),
    [6, 6, 6, 6],
  );
  assert.equal(combat.attacker.value, 26);
  assert.equal(combat.attacker.hits, 2); // Capped by two defending fighters, not floor(26/5).
  assert.equal(combat.defender.value, 14);
  assert.equal(combat.defender.hits, 2);
  assert.equal(combat.attacker.cancelledHits, undefined, 'The enemy unit cap is not a cancelled hit');
  assert.equal(combat.result, undefined);
  assert.equal(JSON.stringify(entries), snapshot);
});

test('Sun Shield shows the original enemy hit beside the already-cancelled result', () => {
  const game = fixture('remove_casualties_attacker.outcome');
  game.log![0].rounds[0].turns[0].actions = [
    {
      items: [
        {
          player: 0,
          origin: { Ability: 'Combat' },
          CombatRound: {
            round: 1,
            attackers: { infantry: 1 },
            defenders: { leader: 'Pakal' },
            defending_player: 1,
          },
        },
        {
          player: 0,
          origin: { Ability: 'Combat' },
          CombatRoll: {
            rolls: [{ value: 5, unit_type: 'Infantry', bonus: true }],
            combat_value: 6,
            hits: 0,
          },
        },
        {
          player: 1,
          origin: { Ability: 'Combat' },
          CombatRoll: {
            rolls: [{ value: 6, unit_type: 'Infantry', bonus: false }],
            combat_value: 6,
            hits: 1,
            combat_modifiers: ['Sun Shield cancels 1 hit'],
          },
        },
        { player: 1, origin: { Ability: 'Combat' }, Text: 'wins the battle' },
      ],
    },
  ];
  game.log_index = 1;
  const entries = journal(game),
    original = JSON.stringify(entries);
  const [combat] = rounds(entries);
  assert.equal(combat.attacker.hits, 0, 'Keep the authoritative result; do not apply Sun Shield twice');
  assert.deepEqual(combat.attacker.cancelledHits, { before: 1, reasons: ['Sun Shield cancels 1 hit'] });
  assert.equal(combat.defender.hits, 1, 'Maya still deals its hit');
  assert.equal(combat.defender.cancelledHits, undefined);
  assert.deepEqual(combat.defender.modifiers, ['Sun Shield cancels 1 hit']);
  assert.equal(JSON.stringify(entries), original);

  const withoutRoster = entries.filter((e) => !e.notes.some((n) => n.includes('Defending with')));
  assert.equal(
    rounds(withoutRoster)[0].attacker.cancelledHits,
    undefined,
    'Unknown unit caps are not guessed',
  );
});

test('rosters, tactics and rolls combine across payment prompts without treating captures as modifiers', () => {
  const entries = journal(fixture('combat_all_modifiers.outcome5'));
  const output = combatJournal(entries),
    [combat] = rounds(entries);
  assert.equal(combat.attacker.tactics, 'Peltasts');
  assert.equal(combat.attacker.tacticsEffect, 'Peltasts rolled a 6 and ignored a hit');
  assert.equal(combat.defender.tactics, 'Encircled');
  assert.deepEqual(combat.attacker.modifiers, [
    'steel weapons added 1 combat value',
    'Peltasts rolls a 6 and ignored a hit',
  ]);
  assert.equal(combat.attacker.value, 22);
  assert.equal(combat.result, 'Rome wins');
  assert.ok(combat.outcomes.some((entry) => entry.notes.includes('Gain Fortress at C1')));
  assert.ok(combat.outcomes.some((entry) => entry.tokens.some((token) => token.label === 'City C1')));
  assert.equal(output.filter((entry) => entry.title === 'Steel Weapons').length, 2);
  assert.equal(combat.defender.tacticsEffect, 'Cannot do damage - opponent has fewer losses');
  assert.ok(output.every((entry) => entry.title !== 'Encircled'));
});

test('elephant blocks, leader rerolls and unknown loss text survive formatting', () => {
  const [combat] = rounds(journal(fixture('direct_capture_city_metallurgy.outcome')));
  assert.deepEqual(combat.attacker.dice?.[0], {
    value: 2,
    symbol: 'Elephant',
    effect: '-1 hits, no combat value',
  });
  assert.deepEqual(combat.defender.dice?.[0], { value: 1, symbol: 'Leader', effect: 're-roll' });
  assert.deepEqual(combat.defender.units?.[0].type, { Leader: 'Caesar' });
  assert.equal(combat.defender.hits, 0);
  assert.ok(combat.outcomes.some((entry) => entry.notes.includes('Lose Caesar at C1')));
});

test('each round and each separate battle retains its own casualties and result', () => {
  const battle = rounds(journal(fixture('retreat_no.outcome1')));
  assert.deepEqual(
    battle.map((round) => round.round),
    [1, 2],
  );
  assert.deepEqual(
    battle.map((round) => round.attacker.value),
    [1, 7],
  );
  assert.equal(battle[0].result, undefined);
  assert.equal(battle[1].result, 'Greece wins');
  assert.equal(
    battle[1].outcomes.flatMap((entry) => entry.tokens).filter((token) => token.icon === 'unit').length,
    2,
  );
  const pirates = rounds(journal(fixture('recruit_combat.outcome6')));
  assert.equal(pirates.length, 2);
  assert.deepEqual(
    pirates.map((round) => round.round),
    [1, 1],
  );
  assert.deepEqual(
    pirates.map((round) => round.attacker.value),
    [24, 12],
  );
});

test('actual casualty prompts stay below their round dice charts while results and losses aggregate', () => {
  for (const [name, expectedLosses, expectedResult] of [
    ['retreat_no.outcome1', 2, 'Greece wins'],
    ['combat_all_modifiers.outcome5', 1, 'Rome wins'],
  ] as const) {
    const source = journal(fixture(name));
    const output = combatJournal(source);
    const choice = output.findIndex((entry) => entry.title === 'Choose Casualties');
    const battle = output.findIndex((entry) => entry.combat?.result === expectedResult);
    assert.ok(choice >= 0 && battle >= 0 && battle < choice, `${name}: dice chart precedes casualty choice`);
    const combat = output[battle].combat!;
    assert.equal(
      combat.outcomes
        .flatMap((entry) => entry.tokens)
        .filter((token) => token.icon === 'unit' && token.tone === 'loss').length,
      expectedLosses,
    );
    assert.equal(combat.result, expectedResult);
  }
  const output = combatJournal(journal(fixture('combat_all_modifiers.outcome5')));
  const battle = output.findIndex((entry) => entry.combat?.result === 'Rome wins');
  assert.ok(battle > output.findIndex((entry) => entry.title === 'Steel Weapons'));
  assert.ok(battle > output.findIndex((entry) => entry.title === 'Tactics'));
  assert.ok(output[battle].combat!.outcomes.some((entry) => entry.notes.includes('Gain Fortress at C1')));
});

test('automatic unit losses lock the chart without a casualty prompt, including later results', () => {
  const source = journal(fixture('retreat_no.outcome1')).filter((entry) => entry.title !== 'Choose Casualties');
  const firstLoss = source.findIndex((entry) => entry.tokens.some((token) => token.icon === 'unit' && token.tone === 'loss'));
  assert.ok(firstLoss >= 0);
  const separator = { ...source[firstLoss], id: '0-0-0-1-between-losses', title: 'After losses', tokens: [], notes: ['Resolution continues'] };
  source.splice(firstLoss + 1, 0, separator);
  const output = combatJournal(source);
  const battle = output.findIndex((entry) => entry.combat?.result === 'Greece wins');
  assert.ok(battle < output.indexOf(separator));
  assert.equal(output[battle].combat!.outcomes.flatMap((entry) => entry.tokens).filter((token) => token.icon === 'unit').length, 2);

  const leaderLoss = journal(fixture('direct_capture_city_metallurgy.outcome')).filter((entry) => entry.title !== 'Choose Casualties');
  const leader = leaderLoss.findIndex((entry) => entry.notes.includes('Lose Caesar at C1'));
  const afterLeader = { ...leaderLoss[leader], id: '0-0-0-0-after-loss', title: 'After losses', notes: ['Resolution continues'] };
  leaderLoss.splice(leader + 1, 0, afterLeader);
  const leaderOutput = combatJournal(leaderLoss);
  const leaderBattle = leaderOutput.findIndex((entry) => entry.combat?.result === 'Rome wins');
  assert.ok(leaderBattle < leaderOutput.indexOf(afterLeader));
  assert.ok(leaderOutput[leaderBattle].combat!.outcomes.some((entry) => entry.notes.includes('Lose Caesar at C1')));
});

test('a pre-roll casualty entry does not pin the later dice chart before intervening prompts', () => {
  const source = journal(fixture('retreat_no.outcome1'));
  const firstRound = source.findIndex((entry) => entry.notes.includes('Combat round 1'));
  assert.ok(firstRound >= 0);
  const preRoll = { ...source[firstRound], id: '0-0-0-0-pre-roll', title: 'Choose Casualties', notes: [] };
  source.splice(firstRound + 1, 0, preRoll);
  const output = combatJournal(source);
  assert.ok(output.findIndex((entry) => entry.combat?.round === 1) > output.indexOf(preRoll));
});

test('a later round can reposition before its own casualties after an earlier round locked', () => {
  const source = journal(fixture('retreat_no.outcome1'));
  const nextRound = source.findIndex((entry) => entry.notes.includes('Combat round 2'));
  source.splice(nextRound, 0, { ...source[nextRound], id: '0-0-0-0-choice', title: 'Choose Casualties', notes: ['Remove all attacking units'] });
  const secondRoll = source.findIndex((entry) => entry.notes.some((note) => note.includes('combat value 7')));
  const payment = { ...source[secondRoll], id: '0-0-0-1-payment', title: 'Steel Weapons', notes: ['Paid for steel weapons'] };
  source.splice(secondRoll, 0, payment);
  const output = combatJournal(source);
  const secondBattle = output.findIndex((entry) => entry.combat?.round === 2);
  assert.ok(secondBattle > output.indexOf(payment));
  assert.ok(secondBattle < output.findIndex((entry) => entry.title === 'Choose Casualties' && entry.id.includes('-1-6')));
});

test('naval rolls retain inactive die faces and fortress-only defense can roll without units', () => {
  const [naval] = rounds(journal(fixture('ship_combat.outcome')));
  assert.deepEqual(naval.attacker.dice, [
    { value: 6, symbol: 'Infantry' },
    { value: 6, symbol: 'Infantry' },
  ]);
  const [fortress] = rounds(journal(fixture('direct_capture_city_only_fortress.outcome')));
  assert.deepEqual(fortress.defender.units, []);
  assert.equal(fortress.defender.dice?.length, 1);
  assert.ok(fortress.defender.modifiers.includes('fortress added one extra die'));
});

test('identical numbers preserve different faces and distinguish used abilities from inactive faces', () => {
  const game = fixture('remove_casualties_attacker.outcome');
  game.log![0].rounds[0].turns[0].actions = [
    {
      combat_stats: { attacker: { player: 0 } },
      items: [
        {
          player: 0,
          origin: { Ability: 'Combat' },
          CombatRoll: {
            rolls: [
              { value: 4, unit_type: 'Cavalry', bonus: true },
              { value: 4, unit_type: 'Elephant', bonus: true },
              { value: 4, unit_type: 'Cavalry', bonus: false },
            ],
            combat_value: 10,
            hits: 1,
          },
        },
      ],
    },
  ];
  game.log_index = 1;
  const [combat] = rounds(journal(game));
  assert.deepEqual(combat.attacker.dice, [
    { value: 4, symbol: 'Cavalry', effect: '+2 combat value' },
    { value: 4, symbol: 'Elephant', effect: '-1 hits, no combat value' },
    { value: 4, symbol: 'Cavalry' },
  ]);
});

test('older numeric-only logs remain readable without guessing a face from the number', () => {
  const entry: JournalEntry = {
    id: '0-0-0-0-0',
    age: 1,
    round: 1,
    kind: 'combat',
    title: 'Combat',
    player: 0,
    civilization: 'Rome',
    tokens: [],
    notes: ['Roll 4 → combat value 4 → 0 hits against defending units'],
    text: '',
  };
  const [combat] = rounds([entry]);
  assert.deepEqual(combat.attacker.dice, [{ value: 4 }]);
});

test('undo truncation is reflected without keeping later results in the projection', () => {
  const game = fixture('combat_all_modifiers.outcome5');
  game.log_index = 1;
  const [combat] = rounds(journal(game));
  assert.equal(combat.attacker.units?.length, 4);
  assert.equal(combat.attacker.value, undefined);
  assert.equal(combat.attacker.tactics, undefined);
  assert.equal(combat.result, undefined);
});

test('unfamiliar rolls stay visible, including when no round marker is available', () => {
  const entry: JournalEntry = {
    id: '0-0-0-0-0',
    age: 1,
    round: 1,
    kind: 'combat',
    title: 'Combat',
    player: 0,
    civilization: 'Rome',
    tokens: [],
    notes: ['Roll unusual dice → combat value 4 → 0 hits against defending units'],
    text: '',
  };
  const output = combatJournal([entry]);
  assert.deepEqual(output, [entry]);
});

test('active combat is found below nested decisions and disappears after combat ends', () => {
  const game = fixture('remove_casualties_attacker.outcome');
  const original = JSON.stringify(game);
  const combat = activeCombat(game)!;
  assert.deepEqual(combat.attacker.position, 'C2');
  assert.deepEqual(combat.defender.position, 'C1');
  assert.equal(JSON.stringify(game), original);
  assert.equal(activeCombat({ events: [...game.events!, { event_type: { Ability: {} } }] }), combat);
  assert.equal(activeCombat({ events: [...game.events!, { event_type: { CombatEnd: combat } }] }), null);
  assert.equal(activeCombat({ events: [] }), null);
  assert.equal(
    activeCombat({ events: [{ event_type: 'TurnStart' }, { event_type: 'ChooseActionCard' }] }),
    null,
  );
  assert.equal(activeCombat({}), null);
  assert.equal(activeCombat({ events: [{ event_type: { CombatStart: { stats: combat } } }] }), combat);
  assert.equal(
    activeCombat({ events: [{ event_type: { CombatRoundStart: { combat: { stats: combat } } } }] }),
    combat,
  );
});

test('a failed Peltasts check is explained next to tactics, independently of combat dice', () => {
  const entries = journal(fixture('combat_all_modifiers.outcome5'));
  for (const entry of entries)
    entry.notes = entry.notes.map((note) =>
      note.replace('Peltasts rolls a 6 and ignored a hit', 'Pelts rolls no 5 or 6'),
    );
  const [combat] = rounds(entries);
  assert.equal(combat.attacker.tactics, 'Peltasts');
  assert.equal(combat.attacker.tacticsEffect, 'Separate roll: no 5 or 6. No hit cancelled.');
  assert.ok(combat.attacker.dice!.some((die) => die.value >= 5));
  assert.ok(combat.attacker.modifiers.every((m) => !m.includes('Pelt')));
  assert.ok(combat.outcomes.every((e) => e.notes.every((n) => !n.includes('Pelts'))));
});

test('blocked tactics name the ability, preserving army counts and explanations', () => {
  for (const [reason, ability] of [
    ['Sparta blocks tactics cards: fighting units — Greece 1; opponent 2', 'Sparta'],
    ['Sparta denies playing tactics cards', 'Sparta'],
    ['Trojan Horse denied playing Tactics Cards', 'Trojan Horse'],
    ['Battering Rams prevents tactics', 'Battering Rams'],
    ['Mighty Army: five units, no tactics or dice-symbol abilities', 'Mighty Army'],
  ]) {
    const game = fixture('remove_casualties_attacker.outcome');
    game.log![0].rounds[0].turns[0].actions = [
      {
        items: [
          {
            player: 0,
            origin: { Ability: 'Combat' },
            CombatRound: {
              round: 1,
              attackers: { infantry: 1 },
              defenders: { infantry: 2 },
              defending_player: 1,
            },
          },
          {
            player: 1,
            origin: { Ability: 'Combat' },
            Text: `Combat modifiers: ${reason}`,
          },
        ],
      },
    ];
    game.log_index = 1;
    const entries = journal(game),
      original = JSON.stringify(entries);
    const [combat] = rounds(entries);
    assert.equal(combat.defender.tactics, `Blocked by ${ability}`);
    assert.equal(combat.defender.tacticsBlocked, reason);
    assert.equal(combat.attacker.tactics, undefined);
    assert.equal(JSON.stringify(entries), original);
  }
});

for (const source of ['High Ground', 'Mighty Army']) test(`${source} marks only dice with an eligible unused unit`, () => {
  const game = fixture('remove_casualties_attacker.outcome');
  game.log![0].rounds[0].turns[0].actions = [{
    items: [
      {
        player: 0,
        origin: { Ability: 'Combat' },
        CombatRound: {
          round: 1,
          attackers: { infantry: 1, leader: 'Caesar' },
          defenders: { infantry: 1 },
          defending_player: 1,
        },
      },
      {
        player: 0,
        origin: { Ability: 'Combat' },
        CombatRoll: {
          rolls: [
            { value: 6, unit_type: 'Infantry', bonus: false },
            { value: 6, unit_type: 'Infantry', bonus: false },
            { value: 5, unit_type: 'Cavalry', bonus: false },
            { value: 1, unit_type: 'Leader', bonus: false },
          ],
          combat_value: 18,
          hits: 1,
          combat_modifiers: [
            source === 'High Ground'
              ? 'High Ground prevents opponent from using dice-symbol abilities'
              : 'Mighty Army: five units, no tactics or dice-symbol abilities',
          ],
        },
      },
    ],
  }];
  game.log_index = 1;
  const [combat] = rounds(journal(game));
  assert.equal(combat.attacker.diceBlockedBy, source);
  assert.deepEqual(combat.attacker.dice?.map(d => d.blockedBy), [source, undefined, undefined, source]);
  assert(combat.attacker.dice?.every(d => !d.effect));
  assert.equal(combat.attacker.value, 18);
  assert.equal(combat.defender.diceBlockedBy, undefined);
});

test('Routing (Encircled) folds real engine hit and miss rolls under tactics without duplicate entries', () => {
  const baseRaw = readFileSync(
    new URL('../../server/tests/test_games/tactics_cards/encircled.json', import.meta.url),
    'utf8',
  );
  for (const [outcome, expected] of [
    [8, 'Separate roll: 5 · +1 unignorable hit'],
    [4, 'Separate roll: 3 (no 5 or 6). No extra hit.'],
  ] as const) {
    const setup = JSON.parse(baseRaw);
    setup.dice_roll_outcomes = [outcome, 11, 11, 11];
    let raw = JSON.stringify(setup);
    raw = engine.tryMove(
      raw,
      JSON.stringify({ Movement: { Move: { units: [0], destination: 'C1', payment: {} } } }),
      0,
    );
    raw = engine.tryMove(
      raw,
      JSON.stringify({ Response: { SelectHandCards: [{ ActionCard: 2 }] } }),
      0,
    );
    const after = JSON.parse(raw) as Game;
    const view = JSON.parse(engine.webView(raw, 0));
    for (const entries of [journal(after), journal(after, view)]) {
      const output = combatJournal(entries);
      const [combat] = output.flatMap((entry) => (entry.combat ? [entry.combat] : []));
      assert.equal(combat.attacker.tactics, 'Encircled');
      assert.equal(combat.attacker.tacticsEffect, expected);
      assert.ok(
        output.every((entry) => entry.title !== 'Encircled' && entry.title !== 'Routing'),
        'Routing outcome must not remain as a stray entry outside the Battle table',
      );
      assert.ok(
        combat.outcomes.every((entry) => entry.title !== 'Encircled' && entry.title !== 'Routing'),
      );
    }
  }
});

test('Routing (Encircled) folds legacy roll and condition notes under tactics', () => {
  for (const [title, note, expected] of [
    ['Encircled', 'rolls no 5 or 6', 'Separate roll: no 5 or 6. No extra hit.'],
    [
      'Encircled',
      'rolls a 5 or 6 and added a hit that cannot be ignored',
      'Separate roll: 5 or 6 · +1 unignorable hit',
    ],
    ['Encircled', 'Cannot do damage - all units already die', 'Cannot do damage - all units already die'],
    [
      'Encircled',
      'Cannot do damage - opponent has fewer losses',
      'Cannot do damage - opponent has fewer losses',
    ],
    ['Tactics', 'rolls no 5 or 6', 'Separate roll: no 5 or 6. No extra hit.'],
  ] as const) {
    const entries: JournalEntry[] = [
      {
        id: '0-0-0-0-0',
        age: 1,
        round: 1,
        kind: 'combat',
        title: '',
        tokens: [],
        notes: ['Combat round 1'],
        text: '',
      },
      {
        id: '0-0-0-0-1',
        age: 1,
        round: 1,
        kind: 'combat',
        title: 'Combat',
        player: 0,
        civilization: 'Rome',
        tokens: [],
        notes: ['Attacking with 1 infantry'],
        text: '',
      },
      {
        id: '0-0-0-0-2',
        age: 1,
        round: 1,
        kind: 'combat',
        title: 'Combat',
        player: 1,
        civilization: 'Greece',
        tokens: [],
        notes: ['Defending with 2 infantry'],
        text: '',
      },
      {
        id: '0-0-0-0-3',
        age: 1,
        round: 1,
        kind: 'combat',
        title: 'Tactics',
        player: 0,
        civilization: 'Rome',
        tokens: [],
        notes: ['Reveal Tactics Card Encircled'],
        text: '',
      },
      {
        id: '0-0-0-0-4',
        age: 1,
        round: 1,
        kind: 'combat',
        title,
        player: 0,
        civilization: 'Rome',
        tokens: [],
        notes: [note],
        text: '',
      },
    ];
    const output = combatJournal(entries);
    const [combat] = output.flatMap((entry) => (entry.combat ? [entry.combat] : []));
    assert.equal(combat.attacker.tactics, 'Encircled');
    assert.equal(combat.attacker.tacticsEffect, expected);
    assert.equal(output.length, 1);
  }
});

test('a failed Peltasts check displays rolled die values when logged', () => {
  const entries = journal(fixture('combat_all_modifiers.outcome5'));
  for (const entry of entries)
    entry.notes = entry.notes.map((note) =>
      note.replace('Peltasts rolls a 6 and ignored a hit', 'Peltasts rolls no 5 or 6 (2, 4)'),
    );
  const [combat] = rounds(entries);
  assert.equal(combat.attacker.tactics, 'Peltasts');
  assert.equal(combat.attacker.tacticsEffect, 'Separate roll: 2, 4 (no 5 or 6). No hit cancelled.');
  assert.ok(combat.attacker.modifiers.every((m) => !m.includes('Peltasts')));
});
