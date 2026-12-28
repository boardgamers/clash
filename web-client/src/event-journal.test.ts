import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { readFileSync, readdirSync } from 'node:fs';
import { journal } from './journal.ts';
import { readableHistory } from './structured-log.ts';
import { journalParts } from './model.ts';
import { localizedParts } from './localized-parts.ts';
import { createTranslator } from './localization/runtime.js';
import type { EventInfo, Game, LoggedAction, View } from './types.ts';

const engine = createRequire(import.meta.url)('../.engine/server.js');
const fixture = (name: string) =>
  readFileSync(new URL(`../../server/tests/test_games/incidents/${name}.json`, import.meta.url), 'utf8');
const advance = { Playing: { Advance: { advance: 'Storage', payment: { gold: 2 } } } };
const run = (state: string, move: unknown, seat = 0): string =>
  engine.tryMove(state, JSON.stringify(move), seat);
const view = (state: string): View => JSON.parse(engine.webView(engine.stripSecret(state)));
const entries = (state: string) => journal(JSON.parse(engine.stripSecret(state)), view(state));

test('events expose engine rules and protections to spectators without revealing private cards', () => {
  const state = fixture('famine/epidemics');
  const catalog = view(state).eventCatalog!;
  assert.equal(new Set(catalog.map((e) => e.id)).size, catalog.length);
  const epidemic = catalog.find((e) => e.name === 'Epidemics')!;
  assert.ok(epidemic.rules.some((rule) => rule.includes('2 or more units')));
  assert.deepEqual(epidemic.targets, ['all']);
  assert.equal(epidemic.protectionAdvance, 'Sanitation');
  assert.ok(!epidemic.rules.includes('No base effect.'));
  const famine = catalog.find((e) => e.name === 'Famine')!;
  assert.ok(famine.rules.includes('Barbarians move.'));
  assert.deepEqual(famine.targets, ['active']);
  assert.equal(famine.protectionAdvance, 'Irrigation');
  assert.equal(view(state).objectiveCards.length, 0);
});

test('Earthquake targets only its triggering player; Heavy Earthquake targets everyone', () => {
  const catalog = view(fixture('earthquake/earthquake')).eventCatalog!;
  assert.deepEqual(catalog.find(e => e.id === 30)!.targets, ['active']);
  assert.deepEqual(catalog.find(e => e.id === 31)!.targets, ['all']);
});

test('Fire keeps its own title and forest rules while explaining and recording its gold and wood effects', () => {
  const raw = JSON.parse(fixture('pandemics/fire'));
  const cityPositions = new Set(raw.players[0].cities.map((c: { position: string }) => c.position));
  raw.map.tiles = raw.map.tiles.map(([position, terrain]: [string, unknown]) => [
    position,
    cityPositions.has(position) ? 'Fertile' : terrain,
  ]);
  raw.players[0].resources.wood = 4;
  const state = run(JSON.stringify(raw), advance);
  assert.equal(JSON.parse(state).players[0].resources.wood, 3);
  const event = entries(state).find((entry) => entry.event)!;
  assert.equal(event.title, 'Fire');
  assert.equal(event.event!.info!.id, 53);
  assert.equal(event.event!.info!.name, event.title);
  assert.ok(event.event!.info!.rules.includes('Gold deposits: Gain 2 gold.'));
  assert.match(event.event!.info!.rules.at(-1)!, /If you have no cities on a Forest, lose 1 wood/);
  assert.deepEqual(
    event.event!.outcomes.map((o) => [o.title, o.tokens.map((t) => [t.icon, t.value])]),
    [
      ['Gold deposits', [['gold', '+2']]],
      ['Fire', [['wood', '−1']]],
    ],
  );
  assert.equal(event.event!.pending, undefined);
  for (const info of view(state).eventCatalog!.filter((e) => e.baseEffect === 'Gold deposits.')) {
    assert.ok(info.rules.includes('Gold deposits: Gain 2 gold.'), `${info.name} explains its gold icon`);
  }
});

test('Gold deposits rules retain the gold resource icon in every locale', () => {
  const source = 'Gold deposits: Gain 2 gold.';
  const directory = new URL('./localization/', import.meta.url);
  for (const file of readdirSync(directory).filter((name) => name.endsWith('.json'))) {
    const locale = file.slice(0, -5);
    const catalog = JSON.parse(readFileSync(new URL(file, directory), 'utf8'));
    const translator = createTranslator({ [locale]: catalog }, locale);
    const parts = localizedParts(source, journalParts(source), (text) => translator.translate(text));
    assert.equal(parts.map((part) => part.text).join(''), catalog[source], locale);
    assert.deepEqual(
      parts.filter((part) => 'resource' in part),
      [{ text: translator.translate('2 gold'), resource: 'gold' }],
      locale,
    );
  }
});

test('Great Seer explains the pirate raid and exposes the later card price before spending a bribe', () => {
  const raw = JSON.parse(fixture('great_persons/great_seer'));
  raw.map.tiles = raw.map.tiles.map(([position, terrain]: [string, unknown]) => [
    position,
    ['B1', 'B2'].includes(position) ? 'Water' : terrain,
  ]);
  raw.players[0].resources.culture_tokens = 1;
  let state = run(JSON.stringify(raw), {
    Playing: { Advance: { advance: 'Storage', payment: { food: 2 } } },
  });
  let placements = 0;
  let sawBribe = false;
  let sawPurchase = false;
  for (let step = 0; step < 10; step++) {
    const seat = engine.currentPlayer(state);
    const v: View = JSON.parse(engine.webView(engine.stripSecret(state, seat), seat));
    const decision = v.decision;
    if (!decision) break;
    const context = decision.eventContext!;
    assert.equal(context.name, 'Great Seer');
    if (!sawPurchase) {
      assert.deepEqual(context.card!.cost, { culture_tokens: seat === 0 ? 1 : 2 });
      assert.match(context.card!.description, /Draw 1 objective card per player/);
    } else {
      assert.equal(context.card, null, 'claimed cards are not offered to later raid victims');
    }
    if (decision.options.length) {
      placements++;
      assert.equal(decision.name, 'Place pirates');
      assert.match(decision.description, /Ship 2 of 2/); // The only legal first sea space is automatic.
      assert.match(context.raid!, /^After placement:/);
      assert.ok(context.card!.later);
      assert.match(context.placement!, /Place 2 pirate ships/);
    } else if (decision.fields.some((f) => f.name.includes('bribe'))) {
      sawBribe = true;
      if (!sawPurchase) assert.ok(context.card!.later);
      assert.equal(decision.name, 'Pirate raid');
      assert.match(decision.description, /Pay 1 resource or token total/);
      assert.equal(context.raid, null);
    } else {
      sawPurchase = true;
      assert.equal(context.card!.later, false);
      assert.equal(context.raid, null);
      assert.equal(seat, 0);
    }
    const input = {
      kind: 'decision',
      values: decision.options.slice(0, decision.min).map((o) => o.value),
      payments: decision.fields.map((f) => (f.name.includes('bribe') ? { food: 1 } : { culture_tokens: 1 })),
    };
    const action = JSON.parse(
      engine.webQuery(engine.stripSecret(state, seat), seat, JSON.stringify(input)),
    ).action;
    state = run(state, action, seat);
  }
  assert.equal(placements, 1);
  assert.ok(sawBribe && sawPurchase);
  assert.ok(JSON.parse(state).players[0].action_cards.includes(158));
  assert.equal(JSON.parse(state).players[0].resources.culture_tokens ?? 0, 0);
});

test('pirate supply, first placement, second placement and raid have distinct instructions', () => {
  for (const [suffix, name, instruction] of [
    ['', 'Return pirate ships', /Return 1 to the supply/],
    ['1', 'Place pirates', /Ship 1 of 2/],
    ['2', 'Place pirates', /Ship 2 of 2/],
    ['3', 'Pirate raid', /Pay 1 resource or token total/],
  ] as const) {
    const state = fixture(`pirates_spawn.outcome${suffix}`);
    const seat = engine.currentPlayer(state);
    const decision = JSON.parse(engine.webView(engine.stripSecret(state, seat), seat)).decision;
    assert.equal(decision.name, name);
    assert.match(decision.description, instruction);
    if (suffix === '3') assert.equal(decision.eventContext.raid, null);
    else assert.match(decision.eventContext.raid, /^After placement:/);
  }
});

test('Epidemics explains a whiff for each civilization with fewer than two units', () => {
  const raw = JSON.parse(fixture('famine/epidemics'));
  raw.players[0].units = raw.players[0].units.slice(0, 1);
  raw.players[1].units = [];
  const state = run(JSON.stringify(raw), advance);
  const event = entries(state).find((e) => e.event)!;
  assert.equal(event.title, 'Epidemics');
  assert.deepEqual(
    event.event!.explanations.map((e) => [e.player, e.text]),
    [
      [0, '1 unit · requires 2+'],
      [1, '0 units · requires 2+'],
    ],
  );
  assert.equal(event.event!.pending, undefined);
  assert.equal(event.event!.outcomes.length, 0);
});

test('pending events never claim to have whiffed and casualties attach to the event after resolution', () => {
  let state = run(fixture('famine/epidemics'), advance);
  let event = entries(state).find((e) => e.event)!;
  assert.match(event.event!.pending!, /Waiting for Rome/);
  assert.equal(event.event!.explanations.length, 0);
  state = run(state, { Response: { SelectUnits: [7] } });
  event = entries(state).find((e) => e.event)!;
  assert.match(event.event!.pending!, /Waiting for Greece/);
  assert.equal(event.event!.explanations.length, 0);

  // Older engines incorrectly completed the event without asking the two-unit player.
  const legacy = JSON.parse(state);
  legacy.events = [];
  assert.ok(
    entries(JSON.stringify(legacy))
      .find((e) => e.event)!
      .event!.explanations.some((e) => e.player === 1 && e.text === '2 units · no loss recorded'),
    'Historical skipped losses must not be presented as a legitimate exemption',
  );

  state = run(state, { Response: { SelectUnits: [0] } }, 1);
  const log = entries(state);
  event = log.find((e) => e.event)!;
  assert.equal(event.event!.pending, undefined);
  assert.equal(log.filter((e) => e.title === 'Epidemics').length, 1);
  assert.ok(
    event.event!.outcomes.some(
      (e) =>
        e.civilization === 'Rome' &&
        e.tokens.some((t) => t.icon === 'unit' && t.value === '−1' && t.label.includes('C2')),
    ),
  );
  assert.ok(
    event.event!.outcomes.some(
      (e) => e.civilization === 'Greece' && e.tokens.some((t) => t.icon === 'unit' && t.value === '−1'),
    ),
  );
  assert.equal(event.event!.explanations.length, 0);
});

test('Irrigation protection is explicit while barbarian side effects remain visible', () => {
  const state = run(fixture('famine/famine_protected'), advance);
  const event = entries(state).find((e) => e.event)!;
  assert.equal(event.title, 'Severe famine');
  assert.ok(
    event.event!.explanations.some((e) => e.player === 0 && e.protected && e.text.includes('Irrigation')),
  );
  assert.ok(event.event!.outcomes.some((e) => e.notes.some((n) => /Barbarian/i.test(n))));
  assert.ok(event.event!.info!.rules.includes('Barbarians move.'));
  assert.ok(!event.event!.explanations.some((e) => e.player === 1), 'Only the targeted player is protected');
});

test('Vermin explains why an opponent without Storage is unaffected', () => {
  const raw = JSON.parse(fixture('pandemics/vermin'));
  raw.players[0].advances.push('Irrigation');
  raw.players[1].advances = raw.players[1].advances.filter((a: string) => a !== 'Storage');
  const state = run(JSON.stringify(raw), advance);
  const event = entries(state).find((e) => e.event)!;
  assert.equal(event.event!.pending, undefined);
  assert.deepEqual(event.event!.explanations, [
    { player: 0, text: 'Protected by Irrigation', protected: true },
    { player: 1, text: 'Unaffected · no Storage' },
  ]);
  // Learning Storage later must not rewrite the old event's eligibility.
  const game = JSON.parse(engine.stripSecret(state));
  game.players[1].advances.push('Storage');
  game.log[0].rounds[0].turns.push({
    turn_type: { Player: 1 },
    actions: [
      {
        action: { Playing: { Advance: {} } },
        items: [{ player: 1, origin: { Ability: 'Advance' }, Advance: { advance: 'Storage', balance: 'Gain' } }],
      },
    ],
  });
  assert.ok(
    journal(game, view(state))
      .find((e) => e.event)!
      .event!.explanations.some((e) => e.player === 1 && e.text === 'Unaffected · no Storage'),
  );
});

test('Vermin immediately charges an opponent with Storage even when its triggerer is protected', () => {
  const raw = JSON.parse(fixture('pandemics/vermin'));
  raw.players[0].advances.push('Irrigation');
  raw.players[1].resources.food = 1;
  const state = run(JSON.stringify(raw), advance);
  assert.equal(JSON.parse(state).players[1].resources.food ?? 0, 0);
  const event = entries(state).find((e) => e.event)!;
  assert.equal(event.event!.pending, undefined);
  assert.ok(
    event.event!.outcomes.some(
      (e) => e.player === 1 && e.tokens.some((t) => t.icon === 'food' && t.value === '−1'),
    ),
  );
  assert.ok(!event.event!.explanations.some((e) => e.player === 1));
});

const info: EventInfo = {
  id: 2,
  name: 'Epidemics',
  rules: ['Every player with 2 or more units loses a unit.'],
  baseEffect: null,
  protectionAdvance: 'Sanitation',
  protectionSpecialAdvance: null,
  targets: ['all'],
};
function history(actions: LoggedAction[]): Game {
  return {
    state: 'Playing',
    players: [
      { id: 0, civilization: 'Rome', units: [{ id: 0, unit_type: 'Settler', position: 'D2' }], advances: [] },
    ],
    map: { tiles: [] },
    current_player_index: 0,
    age: 1,
    round: 1,
    actions_left: 1,
    log_index: actions.length,
    log: [{ age: 1, rounds: [{ round: 1, turns: [{ turn_type: { Player: 0 }, actions }] }] }],
  };
}
const publicView = (eventCatalog = [info]) => ({
  eventCatalog,
  players: [{ index: 0, civilizationAdvances: [] }] as unknown as View['players'],
});

test('later recruitment and research do not rewrite the explanation of earlier events', () => {
  const game = history([
    { items: [{ player: 0, Text: 'triggers the event Epidemics' }] },
    {
      action: { Playing: { Recruit: {} } },
      items: [{ player: 0, origin: { Ability: 'Recruit' }, Units: { units: { settlers: 1 }, balance: 'Gain', position: 'D2' } }],
    },
    {
      action: { Playing: { Advance: {} } },
      items: [{ player: 0, origin: { Ability: 'Advance' }, Advance: { advance: 'Sanitation', balance: 'Gain' } }],
    },
  ]);
  game.players[0].units!.push({ id: 1, unit_type: 'Settler', position: 'D2' });
  game.players[0].advances = ['Sanitation'];
  const before = JSON.stringify(game);
  const event = journal(game, publicView()).find((e) => e.event)!;
  assert.deepEqual(event.event!.explanations, [{ player: 0, text: '1 unit · requires 2+' }]);
  assert.equal(JSON.stringify(game), before, 'Formatting does not mutate the game');
});

test('later loss of an advance does not erase historical protection', () => {
  const game = history([
    { items: [{ player: 0, Text: 'triggers the event Epidemics' }] },
    {
      action: { Playing: 'EndTurn' },
      items: [{ player: 0, origin: { Ability: 'Anarchy' }, Advance: { advance: 'Sanitation', balance: 'Loss' } }],
    },
  ]);
  assert.equal(journal(game, publicView())[0].event!.explanations[0].text, 'Protected by Sanitation');
});

test('events with the same name use their recorded card ID rather than arbitrary rules', () => {
  const catalog = [9, 10].map((id) => ({ ...info, id, name: 'A good year', rules: [`Variant ${id}`] }));
  const game = history([
    {
      items: [
        { player: 0, Text: 'triggers the event A good year' },
        { player: 0, origin: { Incident: 10 }, Resources: { balance: 'Gain', resources: { food: 1 } } },
      ],
    },
  ]);
  assert.equal(journal(game, publicView(catalog))[0].event!.info?.id, 10);
  game.log![0].rounds[0].turns[0].actions![0].items = [
    { player: 0, Text: 'triggers the event A good year' },
  ];
  assert.equal(journal(game, publicView(catalog))[0].event!.info, undefined);
});

test('later activations of lasting effects remain at their own place in the journal', () => {
  const game = history([
    { items: [{ player: 0, Text: 'triggers the event Trojan Horse' }] },
    {
      action: { Playing: { MoveUnits: {} } },
      items: [
        { player: 0, origin: { Ability: 'Move' }, Action: { balance: 'Pay', amount: 1 } },
        {
          player: 0,
          origin: { Ability: 'Trojan Horse' },
          Text: 'Activated the Trojan Horse and gained 1 victory point',
        },
      ],
    },
  ]);
  const log = journal(game);
  assert.equal(log.length, 3);
  assert.equal(log[0].event!.outcomes.length, 0);
  assert.match(log[2].text, /gained 1 victory point/);
});

test('named famine variants retain their full name and food loss', () => {
  const famine = { ...info, id: 52, name: 'Famine: Draught', protectionAdvance: 'Irrigation' };
  const game = history([
    {
      items: [
        { player: 0, Text: 'triggers the event Famine: Draught' },
        { player: 0, origin: { Incident: 52 }, Resources: { balance: 'Loss', resources: { food: 1 } } },
      ],
    },
  ]);
  const event = journal(game, publicView([famine]))[0];
  assert.equal(event.event!.outcomes[0].civilization, 'Rome');
  assert.deepEqual(
    event.event!.outcomes[0].tokens.map((t) => [t.icon, t.value]),
    [['food', '−1']],
  );
  assert.equal(event.event!.explanations.length, 0);
});

test('temporary Great Library protection is taken from that turn, not the current turn', () => {
  const game = history([
    { items: [{ player: 0, origin: { Ability: 'Great Library' }, Text: 'Use Sanitation for the turn' }] },
    { items: [{ player: 0, Text: 'triggers the event Epidemics' }] },
  ]);
  assert.equal(journal(game, publicView())[1].event!.explanations[0].text, 'Protected by Sanitation');
  game.log![0].rounds[0].turns[0].actions!.reverse();
  assert.equal(journal(game, publicView())[0].event!.explanations[0].text, '1 unit · requires 2+');
});

test('Aqueduct protection uses its historical civilization prerequisite', () => {
  const famine = {
    ...info,
    name: 'Famine',
    targets: ['active'] as EventInfo['targets'],
    protectionAdvance: 'Irrigation',
    protectionSpecialAdvance: 'Aqueduct',
  };
  const game = history([{ items: [{ player: 0, Text: 'triggers the event Famine' }] }]);
  const v = publicView([famine]);
  v.players[0].civilizationAdvances = [
    { id: 'Aqueduct', name: 'Aqueduct', prerequisites: [{ id: 'Engineering', name: 'Engineering' }] },
  ] as View['players'][number]['civilizationAdvances'];
  game.players[0].advances = ['Engineering'];
  assert.equal(journal(game, v)[0].event!.explanations[0].text, 'Protected by Aqueduct');
  game.players[0].advances = [];
  assert.equal(
    journal(game, v)[0].event!.explanations.some((e) => e.protected),
    false,
  );
});

test('city thresholds explain an ineligible civilization without mislabelling pending disasters', () => {
  const disaster = { ...info, name: 'Vulcan', protectionAdvance: null, minimumCities: 4 };
  const game = history([{ items: [{ player: 0, Text: 'triggers the event Vulcan' }] }]);
  game.players[0].cities = [{ position: 'D2', mood_state: 'Happy' }];
  assert.equal(journal(game, publicView([disaster]))[0].event!.explanations[0].text, '1 city · requires 4+');
});

test('automatic exploration explains why the block rotation was forced', () => {
  const state = readFileSync(
    new URL('../../server/tests/test_games/movement/explore_auto_adjacent_water.json', import.meta.url),
    'utf8',
  );
  const after = run(state, {
    Movement: { Move: { units: [0], destination: 'C7', embark_carrier_id: null, payment: {} } },
  });
  assert.match(
    JSON.stringify(entries(after)),
    /Rotation forced: the revealed water must connect to existing water/,
  );
});

test('Major Earthquake does not mislabel a participant who destroyed cities as below the threshold', () => {
  const game = JSON.parse(fixture('earthquake/earthquake'));
  game.players[0].civilization = 'India';
  game.players[0].cities = game.players[0].cities.slice(0, 3);
  let state = run(JSON.stringify(game), advance);
  const request = JSON.parse(state).events.at(-1).handler.request.SelectStructures;
  const center = request.choices.find((choice: any) => choice.structure === 'CityCenter');
  state = run(state, { Response: { SelectStructures: [center] } });
  assert.equal(JSON.parse(state).players[0].cities.length, 2);
  const event = entries(state).find((entry) => entry.event)!.event!;
  assert.equal(event.info!.id, 31);
  assert.deepEqual(event.explanations, [], 'starting with 3 cities satisfied the requirement before destruction');
  assert.ok(event.outcomes.some((outcome) => outcome.notes.some((note) => note.includes('permanently destroyed'))));
});

test('Earthquake never labels a non-target player as below its city threshold', () => {
  const catalog = view(fixture('earthquake/earthquake')).eventCatalog!;
  const earthquake = catalog.find(e => e.id === 30)!;
  const game = history([{ items: [{ player: 0, Text: 'triggers the event Earthquake' }] }]);
  game.players[0].cities = [{ position: 'D2', mood_state: 'Happy' }];
  game.players.push({ id: 1, civilization: 'Carthage', advances: [], cities: [{ position: 'E2', mood_state: 'Happy' }] } as Game['players'][number]);
  const v = publicView([earthquake]);
  v.players.push({ index: 1, civilizationAdvances: [] } as unknown as View['players'][number]);
  const event = journal(game, v)[0].event!;
  assert.deepEqual(event.explanations.map(e => e.player), [0]);
  assert.match(event.explanations[0].text, /requires 3/);
});

for (const [name, id] of [['pandemics/drought', 52], ['famine/famine', 7]] as const) {
  test(`${name}: an engine food loss and its explanation produce one badge`, () => {
    const raw = JSON.parse(fixture(name));
    raw.players[0].resources.food = 1;
    const state = run(JSON.stringify(raw), advance);
    assert.equal(JSON.parse(state).players[0].resources.food ?? 0, 0);
    const game = JSON.parse(engine.stripSecret(state));
    const before = JSON.stringify(game);
    const items = game.log.flatMap((a: any) => a.rounds.flatMap((r: any) =>
      r.turns.flatMap((t: any) => t.actions.flatMap((a: LoggedAction) => a.items ?? []))));
    assert.ok(items.some((i: any) => i.origin?.Incident === id && i.Resources?.resources.food === 1));
    assert.ok(items.some((i: any) => i.origin?.Incident === id && i.Text === 'Lost 1 food'));
    const event = journal(game, view(state)).find(e => e.event)!;
    assert.deepEqual(event.event!.outcomes.flatMap(e => e.tokens).filter(t => t.icon === 'food')
      .map(t => t.value), ['−1']);
    assert.equal(JSON.stringify(game), before, 'presentation must not change engine state or records');
  });
}

test('food explanations are suppressed only beside their matching incident resource record', () => {
  const famine = { ...info, id: 52, name: 'Famine: Draught' };
  const loss = { player: 0, origin: { Incident: 52 }, Resources: { balance: 'Loss' as const, resources: { food: 1 } } };
  const text = { player: 0, origin: { Incident: 52 }, Text: 'Lost 1 food' };
  const count = (actions: LoggedAction[]) => {
    const game = history(actions);
    game.players.push({ ...game.players[0], id: 1, civilization: 'Phoenicia' });
    return journal(game, publicView([famine]))
      .flatMap(e => e.event ? e.event.outcomes : [e]).flatMap(e => e.tokens).filter(t => t.icon === 'food').length;
  };
  assert.equal(count([{ items: [loss] }]), 1);
  assert.equal(count([{ items: [text] }]), 1);
  assert.equal(count([{ items: [loss, text] }]), 1);
  assert.equal(count([{ items: [loss, loss] }]), 2);
  assert.equal(count([{ items: [loss, text, loss, text] }]), 2);
  assert.equal(count([{ items: [loss, text, text] }]), 2);
  assert.equal(count([{ items: [loss] }, { items: [text] }]), 2);
  assert.equal(count([{ items: [loss, { ...text, origin: { Incident: 7 } }] }]), 2);
  assert.equal(count([{ items: [loss, { ...text, player: 1 }] }]), 2);
  assert.equal(count([{ items: [loss, { ...text, Text: 'Lost 2 food' }] }]), 2);
  assert.equal(count([{ items: [loss, { ...text, Text: 'A separate effect' }, text] }]), 2);
  assert.equal(count([{ items: [text, loss] }]), 2, 'prose before a loss is not its trailing explanation');
  assert.equal(count([{ items: [{ ...loss, origin: { Advance: 'Storage' } }, { ...text, origin: { Advance: 'Storage' } }] }]), 1);
  assert.equal(count([{ items: [{ ...loss, Resources: { balance: 'Gain', resources: { food: 1 } } }, text] }]), 2);
  assert.equal(count([{ items: [{ ...loss, Resources: { balance: 'Loss', resources: { food: 1, wood: 1 } } }, text] }]), 2);
  for (const origin of [undefined, { Incident: 52 }]) {
    const game = readableHistory(history([{ items: [
      { ...loss, origin }, { ...text, origin, Text: 'Lost 1 food and became angry' },
    ] }]));
    assert.ok(game.log![0].rounds[0].turns[0].actions![0].log!.some(line => line.endsWith('Lost 1 food and became angry')));
  }
});
