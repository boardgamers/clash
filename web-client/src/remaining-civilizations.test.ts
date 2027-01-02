import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { readFileSync } from 'node:fs';
import { hydrateBoardFrames } from './board-history.ts';
import { pendingActionCard, pendingActionCardContext } from './card-reference.ts';
import { frameDetails } from './playback.ts';
import { journal } from './journal.ts';
import { manGodAbility } from './research-links.ts';
import { leaderModifierAbilities } from './abilities.ts';
const engine = createRequire(import.meta.url)(process.env.CLASH_TEST_ENGINE ?? '../.engine/server.js');
const serialize = (g: any) => (typeof g === 'string' ? g : JSON.stringify(g));
const seat = (g: any) => engine.currentPlayer(serialize(g));
const view = (g: any, p = seat(g)): any => JSON.parse(engine.webView(engine.stripSecret(serialize(g), p), p));
const move = (g: any, a: unknown): any =>
  JSON.parse(engine.tryMove(serialize(g), JSON.stringify(a), seat(g)));
const query = (g: any, input: unknown): any =>
  JSON.parse(engine.webQuery(engine.stripSecret(serialize(g), seat(g)), seat(g), JSON.stringify(input)));
const addAdvance = (p: any, ...advances: string[]) =>
  (p.advances = [...new Set([...p.advances, ...advances])]);
async function setup(civ: string, leader?: string) {
  let g = await engine.init(
    2,
    [],
    { civilization: 'ChooseCivilization' },
    'remaining-civilizations',
    {},
  );
  g = move(g, { ChooseCivilization: civ });
  g = move(g, { ChooseCivilization: civ === 'Rome' ? 'India' : 'Rome' });
  const p = g.players[seat(g)];
  p.resources = { food: 7, wood: 7, ore: 7, ideas: 7, gold: 7, mood_tokens: 8, culture_tokens: 8 };
  p.resource_limit.food = 7;
  if (leader)
    p.units.push({ id: p.next_unit_id++, position: p.cities[0].position, unit_type: { Leader: leader } });
  return g;
}
async function fixture(name: string, civ: string, leader?: string) {
  const g = JSON.parse(
    readFileSync(new URL(`../../server/tests/test_games/${name}.json`, import.meta.url), 'utf8'),
  );
  const npcs = JSON.parse(
    await engine.init(2, [], { civilization: 'Random' }, 'remaining-npcs', {}),
  ).players.slice(2);
  g.players = [...g.players.slice(0, 2), ...npcs];
  g.players[0].civilization = civ;
  if (leader) g.players[0].units[0].unit_type = { Leader: leader };
  return g;
}

test('Tributes only enables collection with an eligible city containing Acamapichtli', async () => {
  const g = await setup('Aztecs', 'Acamapichtli');
  const p = g.players[seat(g)], city = p.cities[0];
  const leader = p.units.find((u: any) => u.unit_type?.Leader === 'Acamapichtli');
  g.actions_left = 0;
  const offers = () => view(g).collectActions;
  assert.ok(offers().some((a: any) => a.name === 'Tributes'));
  leader.position = g.map.tiles.find(([pos]: [string]) => !p.cities.some((c: any) => c.position === pos))[0];
  assert.deepEqual(offers(), []);
  assert.ok(view(g).cities.every((c: any) => c.reason), 'no city should enable the Collect toolbar button');
  g.actions_left = 1;
  assert.ok(offers().some((a: any) => a.value === 'Collect'));
  assert.ok(!offers().some((a: any) => a.name === 'Tributes'));
  g.actions_left = 0;
  leader.position = city.position;
  city.city_pieces = { academy: seat(g), fortress: seat(g), temple: seat(g) };
  assert.deepEqual(offers(), []);
  city.city_pieces = {};
  city.angry_activation = true;
  assert.deepEqual(offers(), []);
  city.angry_activation = false;
  assert.ok(offers().some((a: any) => a.name === 'Tributes'));

  // Surface Tributes in Abilities (including when funded via Human Sacrifice captives).
  p.advances.push('Rituals', 'Tactics');
  p.resources = { mood_tokens: 1, captives: 2 };
  p.captives = [
    { owner: 1 - seat(g), unit_type: 'Infantry', id: 0 },
    { owner: 1 - seat(g), unit_type: 'Infantry', id: 1 },
  ];
  const shortcuts = leaderModifierAbilities({
    game: g,
    view: view(g),
    seat: seat(g),
  } as any);
  assert.equal(shortcuts.length, 1);
  assert.equal(shortcuts[0].kind, 'collect');
  assert.equal(shortcuts[0].name, 'Tributes');
  assert.equal(shortcuts[0].city, city.position);
  assert.deepEqual(shortcuts[0].cost, { captives: 1, mood_tokens: 1 });
});

test('Egypt and Phoenicia offer four advances and three leaders', async () => {
  const g = await engine.init(2, [], { civilization: 'ChooseCivilization' }, 'remaining-picker', {});
  for (const name of ['Egypt', 'Phoenicia']) {
    const c = view(g).civilizations.find((c: any) => c.name === name);
    assert.equal(c.advances.length, 4);
    assert.equal(c.leaders.length, 3);
  }
});
test('Flood Plains enables Barren founding and food or wood collection', async () => {
  const g = await setup('Egypt'),
    p = g.players[seat(g)];
  addAdvance(p, 'Irrigation');
  const city = p.cities[0].position;
  g.map.tiles.find(([pos]: string[]) => pos === city)[1] = 'Barren';
  const q = view(g).cities.find((c: any) => c.position === city);
  assert.match(JSON.stringify(q), /food/);
  assert.match(JSON.stringify(q), /wood/);
  const barren = g.map.tiles.find(([pos, t]: string[]) => t === 'Barren' && pos !== city)[0];
  p.units[0].position = barren;
  assert.ok(view(g).settlers.some((u: any) => u.position === barren && u.foundAction));
});
test('Man God grants abilities without adding government advances', async () => {
  const g = await setup('Egypt'),
    p = g.players[seat(g)];
  addAdvance(p, 'Myths', 'Priesthood', 'Dogma', 'Devotion', 'Conversion', 'Fanaticism');
  assert.ok(view(g).specialActions.some((a: any) => a.name === 'Absolute Power'));
  const after = move(g, { Playing: 'EndTurn' });
  assert.ok(!after.players[seat(g)].advances.includes('AbsolutePower'));
});
test('research marks only currently granted Man God abilities, without ownership or actions', async () => {
  const g = await setup('Egypt');
  const index = seat(g), p = g.players[index];
  addAdvance(p, 'Myths', 'Priesthood');
  const pairs = [
    ['Dogma', 'Nationalism'], ['Devotion', 'Totalitarianism'],
    ['Conversion', 'AbsolutePower'], ['Fanaticism', 'ForcedLabor'],
  ];
  const marked = () => {
    const v = view(g);
    const abilities = v.players.find((player: any) => player.index === index).advances;
    return v.advances.filter((a: any) => manGodAbility(a, abilities)).map((a: any) => a.id).sort();
  };
  assert.deepEqual(marked(), []);
  for (const [source, granted] of pairs) {
    addAdvance(p, source);
    const v = view(g), advance = v.advances.find((a: any) => a.id === granted);
    assert.ok(marked().includes(granted));
    assert.equal(advance.owned, false);
    assert.equal(advance.action, null);
    assert.ok(!p.advances.includes(granted));
  }
  assert.deepEqual(marked(), pairs.map(([, id]) => id).sort());
  p.advances = p.advances.filter((id: string) => id !== 'Conversion');
  assert.deepEqual(marked(), ['ForcedLabor', 'Nationalism', 'Totalitarianism']);
  p.advances = p.advances.filter((id: string) => !pairs.some(([source]) => source === id));
  assert.deepEqual(marked(), []);
});

test('Beloved charges once and records protected city tokens', async () => {
  const g = await setup('Egypt', 'Cleopatra'),
    index = seat(g),
    city = g.players[index].cities[0].position;
  let after = move(g, view(g).specialActions.find((a: any) => a.name === 'Beloved').action);
  if (view(after).decision?.fields.length)
    after = move(after, { Response: { Payment: [{ culture_tokens: 1 }] } });
  assert.equal(after.players[index].resources.culture_tokens, 7);
  assert.equal(after.players[index].custom_data[`Beloved:${city}`].Number, 1);
  assert.ok(!view(after).specialActions.some((a: any) => a.name === 'Beloved'));
  assert.ok(view(after).unavailableSpecialActions.some((a: any) => a.name === 'Beloved' && /already played/.test(a.reason)));
});
test('Imhotep discounts an Academy and Innovator pays once on activation', async () => {
  const g = await setup('Egypt', 'Imhotep'),
    p = g.players[seat(g)],
    city = p.cities[0].position;
  addAdvance(p, 'Writing');
  p.resources.ideas = 0;
  p.cities.push({
    position: g.map.tiles.find(([pos, t]: string[]) => t === 'Barren' && pos !== city)[0],
    mood_state: 'Happy',
  });
  const offer = view(g)
    .cityActions.find((c: any) => c.position === city)
    .buildings.find((b: any) => b.name === 'Academy');
  assert.equal(offer.payment.food ?? 0, 0);
  assert.equal(offer.payment.wood ?? 0, 0);
  const after = move(g, offer.choices[0].action);
  assert.equal(after.players[seat(g)].resources.ideas, 3);
});
test('Architecture permits mood tokens in construction payments', async () => {
  const g = await setup('Egypt'),
    p = g.players[seat(g)],
    city = p.cities[0].position;
  addAdvance(p, 'Engineering', 'Writing');
  p.cities.push({
    position: g.map.tiles.find(([pos, t]: string[]) => t === 'Barren' && pos !== city)[0],
    mood_state: 'Happy',
  });
  const after = move(g, {
    Playing: {
      Construct: {
        city_position: city,
        city_piece: 'Academy',
        payment: { mood_tokens: 3 },
        port_position: null,
      },
    },
  });
  assert.equal(after.players[seat(g)].resources.mood_tokens, 5);
});
test('Embalming rewards battles only at four or fewer culture', async () => {
  for (const culture of [4, 5]) {
    const g = await fixture('civilizations/china/fast_war', 'Egypt', 'Ramses');
    addAdvance(g.players[0], 'Myths', 'Rituals');
    g.players[0].resources.culture_tokens = culture;
    const after = move(g, { Movement: { Move: { units: [0], destination: 'D8', payment: {} } } });
    assert.equal(after.players[0].resources.culture_tokens, 5);
  }
});
test('Alphabet offers and grants two ideas for a single trade route', async () => {
  const g = await fixture('advances/trade_routes', 'Rome'),
    p = g.players[1];
  p.civilization = 'Phoenicia';
  addAdvance(p, 'Writing', 'Currency');
  p.units = [{ id: 0, position: 'D8', unit_type: 'Settler' }];
  p.next_unit_id = 1;
  g.map.tiles.find(([pos]: string[]) => pos === 'D7')[1] = 'Fertile';
  g.players[0].cities = [{ position: 'D6', mood_state: 'Happy' }];
  p.resources.ideas = 0;
  const after = move(g, { Playing: 'EndTurn' }),
    choices = view(after).choiceDecision.choices,
    ideas = choices.find((c: any) => c.pile.ideas === 2);
  assert.ok(ideas, 'one route must offer two ideas through Alphabet');
  assert.equal(choices.length, 4);
  for (const resource of ['food', 'gold', 'culture_tokens']) {
    assert.ok(choices.some((c: any) => c.pile[resource] === 1));
  }
  assert.equal(move(after, ideas.action).players[1].resources.ideas, 2);
});
test('Alphabet shares a two-route allowance between culture and double ideas', async () => {
  const g = await fixture('advances/trade_routes', 'Rome'),
    p = g.players[1];
  p.civilization = 'Phoenicia';
  addAdvance(p, 'Writing', 'Currency');
  p.units = [0, 1, 2].map((id) => ({ id, position: 'D8', unit_type: 'Settler' }));
  p.next_unit_id = 3;
  g.map.tiles.find(([pos]: string[]) => pos === 'D7')[1] = 'Fertile';
  g.players[0].cities = ['D6', 'E8', 'F8'].map((position) => ({ position, mood_state: 'Happy' }));
  const after = move(g, { Playing: 'EndTurn' }),
    choices = view(after).decision.fields[0].choices;
  assert.ok(choices.some((c: any) => c.ideas === 4 && c.food === 1));
  assert.ok(choices.some((c: any) => c.ideas === 2 && c.culture_tokens === 1 && c.gold === 1));
  assert.ok(!choices.some((c: any) => (c.ideas ?? 0) / 2 + (c.culture_tokens ?? 0) > 2));
});
test('City Independence protects Ports from influence', async () => {
  const g = await fixture('base/cultural_influence_instant', 'Rome');
  g.current_player_index = 0;
  g.players[1].civilization = 'Phoenicia';
  addAdvance(g.players[1], 'Fishing');
  g.players[1].cities[0].city_pieces = { port: 1, temple: 1 };
  const targets = view(g).influence;
  assert.ok(targets.some((t: any) => t.name === 'Temple'));
  assert.ok(!targets.some((t: any) => t.name === 'Port'));
});

test('A Port city can trade with a coastal city three spaces away', async () => {
  const g = await fixture('advances/trade_routes', 'Rome'),
    p = g.players[1];
  p.civilization = 'Phoenicia';
  p.units = [];
  for (const t of g.map.tiles) t[1] = 'Fertile';
  for (const pos of ['D7', 'D4']) g.map.tiles.find(([p]: string[]) => p === pos)[1] = 'Water';
  p.cities = [{ position: 'D8', mood_state: 'Happy', city_pieces: { port: 1 }, port_position: 'D7' }];
  g.players[0].cities = [{ position: 'D5', mood_state: 'Happy' }];
  p.resources.food = 0;
  const after = move(g, { Playing: 'EndTurn' });
  assert.equal(after.players[1].resources.food, 1);
  assert.match(JSON.stringify(after.log), /Port city at D8 traded with city D5/);
});
test('Only Hiram can provide a fifth route', async () => {
  for (const leader of ['Hiram', 'Ithobaal']) {
    const g = await fixture('advances/trade_routes', 'Rome'),
      p = g.players[1];
    p.civilization = 'Phoenicia';
    for (const t of g.map.tiles) t[1] = 'Fertile';
    p.units = [0, 1, 2, 3, 4].map((id) => ({ id, position: 'D8', unit_type: 'Settler' }));
    p.units.push({ id: 5, position: 'D8', unit_type: { Leader: leader } });
    p.next_unit_id = 6;
    g.players[0].cities = ['C8', 'D6', 'D7', 'E8', 'F7'].map((position) => ({
      position,
      mood_state: 'Happy',
    }));
    p.resources.food = 0;
    p.resource_limit.food = 7;
    const after = move(g, { Playing: 'EndTurn' });
    assert.equal(after.players[1].resources.food, leader === 'Hiram' ? 5 : 4);
  }
});
test('Ballcourts explicitly buys an extra collection tile; Terracing offers three Mountain yields', async () => {
  const g = await setup('Maya'),
    p = g.players[seat(g)],
    city = p.cities[0].position;
  addAdvance(p, 'Arts', 'Sports', 'Irrigation');
  p.cities[0].mood_state = 'Neutral';
  const choices = view(g).cities[0].choices,
    mountain = choices.filter(
      (c: any) => g.map.tiles.find(([pos]: string[]) => pos === c.position)[1] === 'Mountain',
    );
  assert.ok(mountain.some((c: any) => c.pile.wood === 1));
  assert.ok(mountain.some((c: any) => c.pile.food === 1));
  const selections = [
    choices.find((c: any) => c.position === city),
    choices.find((c: any) => c.position !== city),
  ].map((c: any) => ({ position: c.position, pile: c.pile, times: 1 }));
  const params = { kind: 'collect', city, selections, variant: 'Collect' };
  assert.throws(() => query(g, params));
  const after = move(g, query(g, { ...params, ballcourts: true }).action);
  assert.equal(after.players[seat(g)].resources.mood_tokens, 7);
  assert.equal(after.actions_left, g.actions_left - 1);
  p.cities[0].mood_state = 'Angry';
  assert.throws(() => query(g, { ...params, ballcourts: true }));
});
test('Ballcourts recruits extra units for one mood and the ordinary action', async () => {
  const g = await setup('Maya'),
    p = g.players[seat(g)],
    city = p.cities[0].position;
  addAdvance(p, 'Arts', 'Sports');
  p.cities[0].mood_state = 'Neutral';
  const params = { kind: 'recruit', city, units: { infantry: 2 }, replaced: [] };
  assert.throws(() => query(g, params));
  const offer = query(g, { ...params, ballcourts: true });
  assert.equal(offer.payment.mood_tokens, 1);
  const after = move(g, offer.action);
  assert.equal(after.players[seat(g)].resources.mood_tokens, 7);
  assert.equal(after.actions_left, g.actions_left - 1);
});
test('Ballcourts discounts Spirituality once per turn, without consuming it on previews', async () => {
  const g = await setup('Maya'),
    p = g.players[seat(g)];
  addAdvance(p, 'Arts', 'Sports');
  p.incident_tokens = 3;
  const offer = view(g).advances.find((a: any) => a.id === 'Myths');
  assert.ok(offer.payments.some((p: any) => p.payment.food === 1));
  const after = move(g, offer.payments.find((p: any) => p.payment.food === 1).action);
  assert.ok(
    view(after)
      .advances.find((a: any) => a.id === 'Rituals')
      .payments.every((p: any) => Object.values(p.payment).reduce((a: any, b: any) => a + b, 0) === 2),
  );
});
test('Calendar reveals the next event privately and optionally buries it for one culture', async () => {
  const g = await setup('Maya'),
    p = g.players[seat(g)],
    index = seat(g);
  addAdvance(p, 'Fishing', 'Navigation', 'Cartography', 'Astronomy');
  const first = g.incidents_left[0];
  const start = move(g, view(g).specialActions.find((a: any) => a.name === 'Calendar').action);
  assert.match(view(start).decision.fields[0].name, /bottom/);
  const hidden = JSON.parse(engine.stripSecret(serialize(start), 1 - index));
  const serialized = JSON.stringify(hidden.events);
  assert.match(serialized, /Calendar · Inspecting the next event/);
  assert.doesNotMatch(serialized, /Pay 1 culture to put this event/);
  const kept = move(start, { Response: { Payment: [{}] } });
  assert.equal(kept.incidents_left[0], first);
  assert.equal(kept.players[index].resources.culture_tokens, 8);
  const buried = move(start, { Response: { Payment: [{ culture_tokens: 1 }] } });
  assert.equal(buried.incidents_left.at(-1), first);
  assert.equal(buried.players[index].resources.culture_tokens, 7);
  p.resources.culture_tokens = 0;
  const noTokens = move(g, view(g).specialActions.find((a: any) => a.name === 'Calendar').action);
  assert.deepEqual(view(noTokens).decision.fields[0].choices, [{}]);
});
test('Cultural Influx offers free influence after construction', async () => {
  const g = await fixture('base/cultural_influence_instant', 'Maya');
  g.current_player_index = 0;
  const p = g.players[0];
  p.cities = [
    { position: 'A1', mood_state: 'Happy' },
    { position: 'B3', mood_state: 'Happy' },
  ];
  p.units = [{ id: 0, position: 'A1', unit_type: { Leader: 'SiyajKak' } }];
  p.next_unit_id = 1;
  p.resources = { food: 7, wood: 7, ore: 7, culture_tokens: 7 };
  addAdvance(p, 'Writing');
  g.players[1].cities[0].city_pieces = { temple: 1 };
  g.dice_roll_outcomes = [10];
  const offer = view(g)
    .cityActions.find((c: any) => c.position === 'A1')
    .buildings.find((b: any) => b.name === 'Academy');
  const built = move(g, offer.choices[0].action);
  assert.match(view(built).decision.description, /Cultural Influx/);
  const target = view(built).decision.options.find((o: any) => o.position === 'C1' && o.mapTarget?.structure?.Building === 'Temple').mapTarget;
  assert.equal(target.cityOwner, 1, 'city owner is not the acting player');
  assert.deepEqual(target.owner, { player: 1, civilization: g.players[1].civilization });
  const after = move(built, {
    Response: { SelectStructures: [{ position: 'C1', structure: { Building: 'Temple' } }] },
  });
  assert.equal(after.players[1].cities[0].city_pieces.temple, 0);
  assert.equal(after.actions_left, g.actions_left - 1);
});
test('Reconstruction replaces a building after movement and keeps the city Angry', async () => {
  const g = await fixture('civilizations/china/fast_war', 'Maya', 'WakChanilAjaw');
  g.players[0].advances = ['Farming', 'Mining', 'Writing', 'Tactics'];
  g.players[1].cities[0].city_pieces = { temple: 1 };
  let after = move(g, { Movement: { Move: { units: [0], destination: 'D8', payment: {} } } });
  if (!view(after).decision) after = move(after, { Movement: 'Stop' });
  assert.match(view(after).decision.description, /Reconstruction/);
  after = move(after, {
    Response: { SelectStructures: [{ position: 'D8', structure: { Building: 'Temple' } }] },
  });
  after = move(after, {
    Response: { SelectStructures: [{ position: 'D8', structure: { Building: 'Academy' } }] },
  });
  const city = after.players[0].cities.find((c: any) => c.position === 'D8');
  assert.equal(city.mood_state, 'Angry');
  assert.equal(city.city_pieces.academy, 0);
  assert.ok(city.city_pieces.temple == null);
});

test('Persian Elephants recruit beside Barren land without a Market', async () => {
  const g = await setup('Persia'),
    p = g.players[seat(g)];
  addAdvance(p, 'Husbandry');
  assert.equal(view(g).cityActions[0].recruits.find((r: any) => r.type === 'Elephant').reason, null);
  for (const t of g.map.tiles) if (t[1] === 'Barren') t[1] = 'Forest';
  assert.match(view(g).cityActions[0].recruits.find((r: any) => r.type === 'Elephant').reason, /market/i);
});
test('Zoroastrianism converts an army unit through the influence controls and shares the success limit', async () => {
  const g = await fixture('base/cultural_influence_instant', 'Persia');
  g.current_player_index = 0;
  const p = g.players[0];
  addAdvance(p, 'Myths', 'Priesthood');
  p.resources.culture_tokens = 7;
  p.units = [];
  g.players[1].units = [{ id: 0, position: 'B3', unit_type: 'Infantry' }];
  g.players[1].next_unit_id = 1;
  g.dice_roll_outcomes = [10];
  const offer = view(g).influence.find((i: any) => i.variant === 'Zoroastrianism');
  assert.ok(offer);
  const after = move(g, offer.action);
  assert.ok(after.players[0].units.some((u: any) => u.position === 'B3' && u.unit_type === 'Infantry'));
  assert.equal((after.players[1].units ?? []).length, 0);
  assert.equal(view(after).influence.length, 0);
  assert.equal(after.actions_left, g.actions_left - 1);
  g.players[1].civilization = 'Rome';
  g.players[1].units[0].unit_type = { Leader: 'Caesar' };
  assert.ok(!view(g).influence.some((i: any) => i.variant === 'Zoroastrianism'));
});
test('Darius gains mood when influence from his city succeeds', async () => {
  const g = await fixture('base/cultural_influence_instant', 'Persia');
  g.current_player_index = 0;
  const p = g.players[0];
  p.units = [{ id: 0, position: 'A1', unit_type: { Leader: 'Darius' } }];
  p.resources.mood_tokens = 0;
  g.players[1].cities[0].city_pieces = { temple: 1 };
  g.dice_roll_outcomes = [10];
  const offer = view(g).influence.find((i: any) => i.name === 'Temple');
  assert.ok(offer);
  const from = offer.origins.find((o: any) => o.position === 'A1');
  let after = move(g, from.action);
  if (view(after).decision?.fields.length)
    after = move(after, { Response: { Payment: [{ culture_tokens: 1 }] } });
  assert.equal(after.players[0].resources.mood_tokens, 1);
});
test('Architect purchases a building for two culture and normal resources, without an action', async () => {
  const g = await setup('Persia', 'Darius'),
    p = g.players[seat(g)],
    city = p.cities[0].position;
  addAdvance(p, 'Writing');
  const extra = g.map.tiles.find(([pos, t]: string[]) => t === 'Forest' && pos !== city)[0];
  p.cities.push({ position: extra, mood_state: 'Happy' });
  g.actions_left = 0;
  const offer = view(g).specialActions.find((a: any) => a.name === 'Architect');
  assert.ok(offer);
  let after = move(g, offer.action);
  if (view(after).decision?.fields.length)
    after = move(after, { Response: { Payment: [{ culture_tokens: 2 }] } });
  if (view(after).decision?.options.length)
    after = move(after, {
      Response: { SelectStructures: [{ position: city, structure: { Building: 'Academy' } }] },
    });
  after = move(after, { Response: { Payment: [{ food: 1, wood: 1, ore: 1 }] } });
  assert.equal(after.actions_left, 0);
  assert.equal(after.players[seat(g)].resources.culture_tokens, 6);
  assert.equal(after.players[seat(g)].cities[0].city_pieces.academy, seat(g));
  assert.ok(!view(after).specialActions.some((a: any) => a.name === 'Architect'));
});
test('Banking resolves before Trade Routes and requires existing gold', async () => {
  const g = await fixture('advances/trade_routes', 'Rome'),
    p = g.players[1];
  p.civilization = 'Persia';
  addAdvance(p, 'Currency');
  p.resources.gold = 1;
  g.map.tiles.find(([pos]: string[]) => pos === 'D7')[1] = 'Fertile';
  let after = move(g, { Playing: 'EndTurn' });
  assert.match((view(after).decision ?? view(after).choiceDecision).name, /Banking/);
  after = move(after, { Response: { ResourceReward: { culture_tokens: 1 } } });
  assert.match((view(after).decision ?? view(after).choiceDecision).name, /trade routes/i);
  p.resources.gold = 0;
  assert.match(
    (view(move(g, { Playing: 'EndTurn' })).decision ?? view(move(g, { Playing: 'EndTurn' })).choiceDecision)
      .name,
    /trade routes/i,
  );
});
test('Immortals offers a bounded payment each combat round', async () => {
  const g = await fixture('civilizations/china/fast_war', 'Persia', 'Cyrus'),
    p = g.players[0];
  addAdvance(p, 'Draft');
  p.resources.culture_tokens = 7;
  const before = move(g, { Movement: { Move: { units: [0], destination: 'D8', payment: {} } } });
  const field = view(before).decision.fields[0];
  assert.equal(view(before).decision.name, 'Immortals');
  assert.deepEqual(field.choices.map((c: any) => c.culture_tokens ?? 0).sort(), [0, 1, 2, 3, 4]);
  const after = move(before, { Response: { Payment: [{ culture_tokens: 3 }] } });
  assert.match(JSON.stringify(after.log), /Immortals adds \+3/);
  assert.equal(after.players[0].resources.culture_tokens, 4);
});
test('Xerxes moves with four other army units, while normal stacks remain limited to four', async () => {
  const g = await fixture('civilizations/china/fast_war', 'Persia', 'Xerxes'),
    p = g.players[0];
  p.units = [
    { id: 0, position: 'E8', unit_type: { Leader: 'Xerxes' } },
    ...[1, 2, 3, 4].map((id) => ({ id, position: 'E8', unit_type: 'Infantry' })),
  ];
  p.next_unit_id = 5;
  const after = move(g, { Movement: { Move: { units: [0, 1, 2, 3, 4], destination: 'D7', payment: {} } } });
  assert.equal(after.players[0].units.filter((u: any) => u.position === 'D7').length, 5);
  p.units[0].unit_type = { Leader: 'Cyrus' };
  assert.throws(() =>
    move(g, { Movement: { Move: { units: [0, 1, 2, 3, 4], destination: 'D7', payment: {} } } }),
  );
});

test('Japan offers Pottery, cavalry recruitment at Fortresses, and three leaders', async () => {
  const g = await setup('Japan'),
    p = g.players[seat(g)];
  addAdvance(p, 'Storage', 'Husbandry', 'Tactics');
  p.cities[0].city_pieces = { fortress: seat(g) };
  assert.equal(view(g).cityActions[0].recruits.find((r: any) => r.type === 'Cavalry').reason, null);
  p.cities[0].city_pieces = {};
  assert.match(view(g).cityActions[0].recruits.find((r: any) => r.type === 'Cavalry').reason, /market/i);
});
test('Shogunate Draft may recruit a card alone and does not trigger Nationalism', async () => {
  const g = await setup('Japan'),
    p = g.players[seat(g)],
    index = seat(g),
    city = p.cities[0].position;
  addAdvance(p, 'Tactics', 'Draft', 'Nationalism');
  p.cities[0].mood_state = 'Neutral';
  const before = p.action_cards.length,
    offer = query(g, { kind: 'recruit', city, units: {}, replaced: [], draftCard: true });
  assert.equal(offer.payment.mood_tokens, 1);
  const after = move(g, offer.action);
  assert.equal(after.players[index].action_cards.length, before + 1);
  assert.equal(after.players[index].resources.mood_tokens, 7);
  assert.equal(after.actions_left, g.actions_left - 1);
  assert.equal(view(after).decision, null);
  assert.ok(!view(after).cities[0].shogunateDraft);
  assert.throws(() => query(after, { kind: 'recruit', city, units: {}, replaced: [], draftCard: true }));
});
test('Shogunate Draft combines a card and regular units without a second Draft discount', async () => {
  const g = await setup('Japan'),
    p = g.players[seat(g)],
    city = p.cities[0].position;
  addAdvance(p, 'Tactics', 'Draft', 'Nationalism');
  const offer = query(g, { kind: 'recruit', city, units: { infantry: 1 }, replaced: [], draftCard: true });
  assert.deepEqual(offer.payment, { food: 1, ore: 1, mood_tokens: 1 });
  const after = move(g, offer.action);
  assert.equal(after.players[seat(g)].action_cards.length, p.action_cards.length + 1);
});
test('Japanese Buddhism reclaims a building and State Religion removes only the action cost', async () => {
  for (const free of [false, true]) {
    const g = await setup('Japan', 'Suiko'),
      p = g.players[seat(g)],
      index = seat(g),
      city = p.cities[0].position;
    p.cities[0].city_pieces = { academy: 1 - index };
    if (free) addAdvance(p, 'Dogma', 'StateReligion');
    const offer = view(g).specialActions.find((a: any) => a.name === 'Japanese Buddhism');
    assert.ok(offer);
    let after = move(g, offer.action);
    if (view(after).decision?.fields.length)
      after = move(after, { Response: { Payment: [{ culture_tokens: 1 }] } });
    if (view(after).decision)
      after = move(after, {
        Response: { SelectStructures: [{ position: city, structure: { Building: 'Academy' } }] },
      });
    assert.equal(after.players[index].cities[0].city_pieces.academy, index);
    assert.equal(after.players[index].resources.culture_tokens, 7);
    assert.equal(after.actions_left, g.actions_left - Number(!free));
  }
});
test('Subterfuge discards both cards while leaving the cancelled card costs unpaid', async () => {
  const g = await setup('Greece'),
    index = seat(g),
    p = g.players[index],
    opponent = g.players[1 - index];
  opponent.civilization = 'Japan';
  addAdvance(opponent, 'Tactics');
  opponent.units[0].position = p.cities[0].position;
  opponent.units[0].unit_type = 'Infantry';
  p.action_cards = [27];
  opponent.action_cards = [9];
  const declared = move(g, { Playing: { ActionCard: 27 } });
  assert.equal(seat(declared), 1 - index);
  assert.match(view(declared).decision.description, /Subterfuge/);
  const after = move(declared, { Response: { SelectHandCards: [{ ActionCard: 9 }] } });
  assert.equal(after.players[index].resources.culture_tokens, 8);
  assert.equal(after.actions_left, g.actions_left);
  assert.equal((after.players[index].action_cards ?? []).length, 0);
  assert.equal((after.players[1 - index].action_cards ?? []).length, 0);
  assert.ok(!JSON.stringify(after.permanent_effects ?? []).includes('Assassination'));
});
for (const id of [3, 4]) test(`Subterfuge exposes exact Inspiration ${id} rules, not the opponent hand, and can cancel or allow`, async () => {
  const g = await setup('Greece');
  const index = seat(g), opponentIndex = 1 - index;
  const p = g.players[index], opponent = g.players[opponentIndex];
  opponent.civilization = 'Japan';
  addAdvance(opponent, 'Tactics', 'Writing', 'Husbandry');
  opponent.units[0].position = p.cities[0].position;
  opponent.units[0].unit_type = 'Infantry';
  p.action_cards = [id, 27, 11];
  opponent.action_cards = [9];
  const declared = move(g, { Playing: { ActionCard: id } });
  const stripped = JSON.parse(engine.stripSecret(serialize(declared), opponentIndex));
  const reaction = view(declared, opponentIndex);
  assert.equal(reaction.decision.pendingActionCard, id);
  assert.equal(reaction.decision.pendingActionCardPlayer, index);
  assert.equal(reaction.decision.pendingActionCardTarget, undefined);
  assert.equal(reaction.decision.pendingActionCardCost, undefined);
  assert.equal(view(declared, index).waitingFor?.action, 'Decide whether to cancel the card');
  assert.equal(view(declared, index).waitingFor?.source, 'Subterfuge');
  const context = pendingActionCardContext(reaction, reaction.decision)!;
  assert.equal(context.player?.index, index);
  assert.equal(context.player?.civilization, 'Greece');
  assert.equal(context.target, null);
  assert.equal(context.cost, null);
  const card = pendingActionCard(reaction, reaction.decision)!;
  assert.equal(card.id, id);
  assert.equal(card.name, 'Inspiration');
  assert.match(card.description, /Gain 1 advance for free/);
  assert.match(card.description, /Normal advance prerequisites apply/);
  assert.equal(card.tactics!.name, id === 3 ? 'Encircled' : 'Peltasts');
  assert.ok(stripped.events.some((event: any) => event.event_type?.DeclareActionCard?.card === id));
  assert.ok(!stripped.players[index].action_cards.some((c: number) => [id, 27, 11].includes(c)));
  assert.deepEqual(reaction.actionCards.map((c: any) => c.id), [9]);
  assert.deepEqual(reaction.decision.options.map((o: any) => o.value), [{ ActionCard: 9 }]);
  assert.equal(pendingActionCard(reaction, { ...reaction.decision, pendingActionCard: undefined }), null);
  assert.equal(pendingActionCard(reaction, { ...reaction.decision, pendingActionCard: 255 }), null);

  const cancelled = move(declared, { Response: { SelectHandCards: [{ ActionCard: 9 }] } });
  assert.deepEqual(cancelled.players[index].action_cards, [27, 11]);
  assert.deepEqual(cancelled.players[index].advances, p.advances);
  assert.deepEqual(cancelled.players[index].resources, p.resources);
  assert.equal(cancelled.actions_left, g.actions_left);
  assert.ok(cancelled.action_cards_discarded.includes(id));
  assert.ok(cancelled.action_cards_discarded.includes(9));
  assert.equal(view(cancelled).decision?.pendingActionCard, undefined);

  const allowed = move(declared, { Response: { SelectHandCards: [] } });
  assert.equal(seat(allowed), index);
  assert.equal(view(allowed).decision.pendingActionCard, undefined);
  assert.ok(view(allowed).decision.advanceSelection);
  const advance = view(allowed).decision.options[0].value;
  const resolved = move(allowed, { Response: { SelectAdvance: advance } });
  assert.ok(resolved.players[index].advances.includes(advance));
  assert.deepEqual(resolved.players[index].action_cards, [27, 11]);
  assert.deepEqual(resolved.players[opponentIndex].action_cards, [9]);
  // Acquiring an advance may grant its printed token bonus, but Inspiration costs nothing.
  for (const [resource, amount] of Object.entries(p.resources))
    assert.ok(resolved.players[index].resources[resource] >= (amount as number));
  assert.equal(resolved.actions_left, g.actions_left);
});
test('Shogunate offers an optional free action and uses the allowance only after the card is accepted', async () => {
  const g = await setup('Japan'),
    p = g.players[seat(g)];
  addAdvance(p, 'Nationalism', 'Writing');
  p.action_cards = [17];
  p.cities.push({ position: 'C3', mood_state: 'Happy' });
  const declared = move(g, { Playing: { ActionCard: 17 } });
  assert.match(view(declared).choiceDecision.name, /Shogunate/);
  let after = move(declared, { Response: { Bool: true } });
  if (view(after).decision?.fields.length)
    after = move(after, { Response: { Payment: [{ culture_tokens: 1 }] } });
  assert.equal(after.players[seat(g)].event_info['Shogunate card'], 'used');
  assert.equal(after.actions_left, g.actions_left + 1); // City Development reserves the later building action.
});

test('Nomads moves a city with units, pays one action, activates it, and gives the terrain resource', async () => {
  const g = await setup('Huns'),
    p = g.players[seat(g)],
    index = seat(g),
    city = p.cities[0].position;
  addAdvance(p, 'Storage');
  p.resources.wood = 0;
  const offer = query(g, { kind: 'movement', city, units: [p.units[0].id] }).destinations.find(
    (d: any) => d.terrain === 'Forest',
  );
  assert.ok(offer);
  const after = move(g, offer.action);
  assert.equal(after.players[index].cities[0].position, offer.position);
  assert.equal(after.players[index].units[0].position, offer.position);
  assert.equal(after.players[index].cities[0].activations, 1);
  assert.equal(after.players[index].resources.wood, 1);
  const relocation = journal(after).filter((entry) => entry.notes.some((note) =>
    new RegExp(`^Move(?:d)? city ${city} to ${offer.position}$`).test(note)));
  assert.equal(relocation.length, 1, 'Nomads and Move produce one journal relocation');
  assert.ok(relocation[0].tokens.some((token) => token.icon === 'wood' && token.value === '+1'));

  assert.equal(after.actions_left, g.actions_left - 1);
  if (view(after).stopMovement)
    assert.equal(query(after, { kind: 'movement', city: offer.position, units: [] }).destinations.length, 0);
  else assert.equal(after.state, 'Playing');
});
test('Nomads cities can move alone, explore, and obey Mountain restrictions across Move actions', async () => {
  const g = await setup('Huns'),
    p = g.players[seat(g)],
    index = seat(g),
    city = p.cities[0].position;
  addAdvance(p, 'Storage');
  p.units = [];
  const offer = query(g, { kind: 'movement', city, units: [] }).destinations.find(
    (d: any) => d.terrain === 'Mountain',
  );
  assert.ok(offer);
  let after = move(g, offer.action);
  assert.equal(after.players[index].cities[0].nomad_mountain, true);
  if (view(after).stopMovement) after = move(after, { Movement: 'Stop' });
  if (view(after).stopMovement)
    assert.equal(query(after, { kind: 'movement', city: offer.position, units: [] }).destinations.length, 0);
  else assert.equal(after.state, 'Playing');
  const explore = query(g, { kind: 'movement', city, units: [] }).destinations.find(
    (d: any) => d.terrain === 'Unexplored',
  );
  // Reveal a neighboring map block using a city as the only mover.
  if (explore) {
    let revealed = move(g, explore.action);
    if (view(revealed).explorationDecision) {
      const choice = view(revealed).explorationDecision;
      assert.ok(choice);
    } else assert.equal(revealed.players[index].cities[0].position, explore.position);
  }
});
test('Mounted Archers grants movement only to new Cavalry and cannot move cities', async () => {
  const g = await setup('Huns'),
    p = g.players[seat(g)],
    city = p.cities[0].position;
  addAdvance(p, 'Husbandry', 'Storage', 'Tactics');
  const offer = query(g, { kind: 'recruit', city, units: { cavalry: 1 }, replaced: [] });
  const after = move(g, offer.action);
  assert.ok(after.state.Movement.unit_only);
  assert.equal(view(after).nomadCities.length, 0);
  assert.equal(query(after, { kind: 'movement', units: [p.units[0].id] }).destinations.length, 0);
});
test('Attila increases size-one capacity; Bleda can choose one Happy activation without changing mood', async () => {
  const g = await setup('Huns', 'Attila');
  assert.equal(view(g).cities[0].capacity, 3);
  const b = await setup('Huns', 'Bleda'),
    p = b.players[seat(b)];
  p.cities[0].mood_state = 'Angry';
  const offer = view(b).specialActions.find((a: any) => a.name === 'Enforcer');
  assert.ok(offer);
  const ready = move(b, offer.action);
  assert.equal(view(ready).cities[0].capacity, 2);
  const city = ready.players[seat(b)].cities[0].position;
  const recruited = move(
    ready,
    query(ready, { kind: 'recruit', city, units: { infantry: 2 }, replaced: [] }).action,
  );
  assert.equal(recruited.players[seat(b)].cities[0].mood_state, 'Angry');
  assert.equal(recruited.players[seat(b)].cities[0].angry_activation, true);
});
test('Raiders blocks unprotected enemy settlers from founding, but an escort restores founding', async () => {
  const g = await setup('Greece'),
    p = g.players[seat(g)],
    enemy = g.players[1 - seat(g)];
  enemy.civilization = 'Huns';
  addAdvance(enemy, 'Tactics');
  const target = g.map.tiles.find(([pos, t]: string[]) => t === 'Forest' && pos !== p.cities[0].position)[0];
  p.units[0].position = target;
  enemy.units = [{ id: 0, position: p.cities[0].position, unit_type: 'Infantry' }];
  assert.ok(!view(g).settlers[0].foundAction);
  p.units.push({ id: p.next_unit_id++, position: target, unit_type: 'Infantry' });
  assert.ok(view(g).settlers[0].foundAction);
});

test('Druidic Influence marks a Barbarian city, awards its point, and leaves ownership unchanged', async () => {
  const g = await fixture('base/cultural_influence_instant', 'Celts');
  g.current_player_index = 0;
  const p = g.players[0];
  addAdvance(p, 'Myths', 'Priesthood');
  g.players[2].cities = [{ position: 'B1', mood_state: 'Neutral' }];
  g.dice_roll_outcomes = [10];
  const offer = view(g).influence.find((i: any) => i.position === 'B1');
  assert.ok(offer);
  const after = move(g, offer.action);
  assert.equal(after.players[2].cities[0].influence_marker, 0);
  assert.ok(!after.players[0].cities.some((c: any) => c.position === 'B1'));
  assert.ok(
    after.players[0].special_victory_points.some(
      (v: any) => v.points === 1 && v.attribution === 'Objectives',
    ),
  );
  after.successful_cultural_influence = false;
  assert.ok(!view(after).influence.some((i: any) => i.position === 'B1'));
});
test('Tribal Trade allows Barbarian routes and Currency cannot turn those rewards into gold', async () => {
  const g = await fixture('advances/trade_routes', 'Rome'),
    p = g.players[1];
  p.civilization = 'Celts';
  addAdvance(p, 'Currency');
  for (const t of g.map.tiles) t[1] = 'Fertile';
  g.players[0].cities = [];
  g.players[2].cities = [{ position: 'D7', mood_state: 'Neutral' }];
  p.units = [{ id: 0, position: 'D8', unit_type: 'Settler' }];
  p.resources.food = 0;
  const after = move(g, { Playing: 'EndTurn' });
  assert.equal(after.players[1].resources.food, 1);
  assert.match(JSON.stringify(after.log), /traded with city D7/);
});
test('Great Numbers retains a Settler after founding for one food', async () => {
  const g = await setup('Celts', 'Boudica'),
    p = g.players[seat(g)],
    index = seat(g);
  const pos = g.map.tiles.find(([pos, t]: string[]) => t === 'Forest' && pos !== p.cities[0].position)[0];
  for (const u of p.units) u.position = pos;
  const start = move(g, { Playing: { FoundCity: { settler: 0 } } });
  assert.match(view(start).decision.fields[0].name, /Great Numbers/);
  const after = move(start, { Response: { Payment: [{ food: 1 }] } });
  assert.ok(after.players[index].units.some((u: any) => u.position === pos && u.unit_type === 'Settler'));
  assert.equal(after.players[index].resources.food, 6);
});
test('Tribal Allies offers the normal Barbarian spawn placement as a once-per-turn action', async () => {
  const g = await setup('Celts'),
    p = g.players[seat(g)];
  addAdvance(p, 'Tactics', 'Draft');
  for (const t of g.map.tiles) t[1] = 'Fertile';
  const offer = view(g).specialActions.find((a: any) => a.name === 'Tribal Allies');
  assert.ok(offer);
  const after = move(g, offer.action);
  assert.match(view(after).decision.description, /Barbarian city/);
  assert.equal(after.actions_left, g.actions_left - 1);
});
test('Rapid Recruitment offers direct deployment of each new land unit', async () => {
  const g = await setup('Celts', 'Vercingetorix'),
    p = g.players[seat(g)],
    city = p.cities[0].position;
  const after = move(g, query(g, { kind: 'recruit', city, units: { infantry: 1 }, replaced: [] }).action);
  assert.match(view(after).decision.description, /Rapid Recruitment/);
  const target = view(after).decision.options[0].position;
  assert.ok(target);
  const deployed = move(after, { Response: { SelectPositions: [target] } });
  assert.ok(
    deployed.players[seat(g)].units.some((u: any) => u.unit_type === 'Infantry' && u.position === target),
  );
});

test('Rapid Recruitment recruits city capacity from a full stack and places without movement penalties', async () => {
  const g = await setup('Celts', 'Vercingetorix'), index = seat(g), p = g.players[index];
  const city = p.cities[0].position;
  addAdvance(p, 'Tactics');
  p.cities[0].city_pieces = { academy: index, fortress: index, temple: index };
  p.cities[0].mood_state = 'Neutral';
  for (const tile of g.map.tiles) tile[1] = 'Fertile';
  // Read the real placement choices before filling the recruiting city's stack.
  const probe = move(g, query(g, { kind: 'recruit', city, units: { infantry: 1 }, replaced: [] }).action);
  const [mountain, forest] = view(probe).decision.options.map((o: any) => o.position);
  assert.ok(mountain && forest);
  g.map.tiles.find(([pos]: string[]) => pos === mountain)[1] = 'Mountain';
  g.map.tiles.find(([pos]: string[]) => pos === forest)[1] = 'Forest';
  for (let i = 0; i < 3; i++) p.units.push({ id: p.next_unit_id++, position: city, unit_type: 'Infantry' });
  const first = p.next_unit_id;
  assert.equal(view(g).cityActions.find((c: any) => c.position === city)
    .recruits.find((r: any) => r.type === 'Infantry').reason, null);
  assert.throws(() => query(g, { kind: 'recruit', city, units: { infantry: 5 }, replaced: [] }), /Too many units/);
  let after = move(g, query(g, { kind: 'recruit', city, units: { infantry: 4 }, replaced: [] }).action);
  for (const target of [mountain, forest, mountain, forest]) {
    const d = view(after).decision;
    assert.equal(d.min, 1);
    assert.ok(d.options.some((o: any) => o.position === target));
    assert.throws(() => query(after, { kind: 'decision', values: [] }));
    after = move(after, query(after, { kind: 'decision', values: [target] }).action);
  }
  assert.ok(!view(after).decision);
  assert.equal(after.state, 'Playing');
  assert.equal(after.actions_left, g.actions_left - 1);
  assert.equal(after.players[index].units.filter((u: any) => u.position === city && u.unit_type !== 'Settler').length, 4);
  for (const id of [first, first + 1, first + 2, first + 3]) {
    assert.deepEqual(after.players[index].units.find((u: any) => u.id === id).movement_restrictions ?? [], []);
    assert.ok(query(after, { kind: 'movement', units: [id] }).destinations.length,
      'a recruit deployed on Mountain/Forest can still move normally');
  }
  const route = query(after, { kind: 'movement', units: [first] }).destinations[0];
  const moved = move(after, route.action);
  assert.equal(moved.players[index].units.find((u: any) => u.id === first).position, route.position);
  assert.equal(moved.actions_left, g.actions_left - 2);
});

function heldCaptives(g: any, index: number, n: number) {
  const p = g.players[index],
    owner = 1 - index;
  p.captives = Array.from({ length: n }, (_, id) => ({ owner, unit_type: 'Infantry', id }));
  p.resources.captives = n;
  g.players[owner].held_units = { infantry: n };
}
test('all fifteen civilizations are selectable with four advances and three leaders', async () => {
  const g = await engine.init(2, [], { civilization: 'ChooseCivilization' }, 'all-fifteen', {});
  const civs = view(g).civilizations;
  assert.equal(civs.length, 15);
  assert.ok(civs.every((c: any) => c.advances.length === 4 && c.leaders.length === 3));
});
test('Aztecs hold defeated army pieces, score them, and reserve the opponents supply', async () => {
  const g = await fixture('civilizations/china/fast_war', 'Aztecs', 'Marqzen');
  let after = move(g, { Movement: { Move: { units: [0], destination: 'D8', payment: {} } } });
  const decision = view(after).decision ?? view(after).choiceDecision;
  assert.match(decision.description, /Captives/);
  after = move(after, query(after, { kind: 'decision', values: [decision.options[0].value] }).action);
  assert.equal(after.players[0].captives.length, 1);
  assert.equal(after.players[0].resources.captives, 1);
  assert.equal(after.players[1].held_units.infantry, 1);
  assert.equal(view(after).players[0].scoreParts.find((v: any) => v.name === 'Objectives').points, 0.5);
});
test('Human Sacrifice allows captives to pay both leader tokens and returns pieces to their owner', async () => {
  const g = await setup('Aztecs'),
    index = seat(g),
    p = g.players[index];
  addAdvance(p, 'Tactics', 'Myths', 'Rituals');
  heldCaptives(g, index, 2);
  p.resources.mood_tokens = 0;
  p.resources.culture_tokens = 0;
  const after = move(g, {
    Playing: {
      Recruit: {
        city_position: p.cities[0].position,
        units: { leader: 'Marqzen' },
        payment: { captives: 2 },
      },
    },
  });
  assert.equal(after.players[index].resources.captives ?? 0, 0);
  assert.equal(after.players[index].captives?.length ?? 0, 0);
  assert.equal(after.players[1 - index].held_units?.infantry ?? 0, 0);
  assert.ok(after.players[index].units.some((u: any) => u.unit_type.Leader === 'Marqzen'));
});
test('Human Sacrifice offers event replacement before any icon or text resolves', async () => {
  const g = await setup('Aztecs'),
    index = seat(g),
    p = g.players[index];
  addAdvance(p, 'Tactics', 'Myths', 'Rituals');
  heldCaptives(g, index, 2);
  p.incident_tokens = 1;
  let after = move(g, view(g).advances.find((a: any) => a.id === 'Storage').action);
  assert.match(view(after).choiceDecision.name, /Human Sacrifice/);
  const before = after.incidents_discarded.length;
  after = move(after, { Response: { Bool: true } });
  assert.equal(after.players[index].resources.captives, 1);
  assert.equal(after.incidents_discarded.length, before + 1);
  assert.match(view(after).choiceDecision.name, /Human Sacrifice/);
  assert.match(JSON.stringify(after.log), /entire event and its icon are cancelled/);
});
test('Tribute Empire offers enemy cities at range two without Husbandry and takes Barbarian captives', async () => {
  const g = await fixture('base/cultural_influence_instant', 'Aztecs'),
    p = g.players[0];
  g.current_player_index = 0;
  addAdvance(p, 'Tactics', 'Voting');
  p.cities = [{ position: 'C2', mood_state: 'Happy' }];
  for (const t of g.map.tiles) t[1] = 'Fertile';
  const barb = g.players.find((p: any) => p.civilization === 'Barbarians');
  barb.cities = [{ position: 'C4', mood_state: 'Angry' }];
  barb.units = [{ id: 0, position: 'C4', unit_type: 'Infantry' }];
  barb.next_unit_id = 1;
  for (const position of ['C3', 'C4']) {
    if (!g.map.tiles.some(([pos]: string[]) => pos === position)) g.map.tiles.push([position, 'Fertile']);
  }
  const middle = g.map.tiles.find(([pos]: string[]) => pos === 'C3');
  middle[1] = 'Unexplored';
  assert(!view(g).cities.find((city: any) => city.position === 'C2').choices.some((choice: any) => choice.position === 'C4'));
  middle[1] = 'Fertile';
  const after = move(g, {
    Playing: {
      Collect: {
        city_position: 'C2',
        collections: [{ position: 'C4', pile: { captives: 1 }, times: 1 }],
        action_type: 'Collect',
      },
    },
  });
  assert.equal(after.players[0].captives.length, 1);
  assert.equal(after.players[barb.id].units?.length ?? 0, 0);
  assert.equal(after.players[barb.id].held_units.infantry, 1);
});
for (const [terrain, resource] of [['Fertile', 'food'], ['Mountain', 'ore'], ['Forest', 'wood']]) {
  for (const roads of [false, true]) {
    test(`Tribute Empire retains captives with Husbandry on ${terrain}, Roads=${roads}`, async () => {
      const g = await fixture('base/cultural_influence_instant', 'Aztecs');
      g.current_player_index = 0;
      const p = g.players[0];
      addAdvance(p, 'Tactics', 'Voting', 'Husbandry');
      if (roads) addAdvance(p, 'Roads');
      p.cities = [{ position: 'C2', mood_state: 'Happy' }];
      for (const t of g.map.tiles) t[1] = 'Fertile';
      for (const position of ['C3', 'C4']) {
        if (!g.map.tiles.some(([pos]: string[]) => pos === position)) g.map.tiles.push([position, 'Fertile']);
      }
      g.map.tiles.find(([pos]: string[]) => pos === 'C4')[1] = terrain;
      const barb = g.players.find((player: any) => player.civilization === 'Barbarians');
      barb.cities = [{ position: 'C4', mood_state: 'Angry' }];
      barb.units = [{ id: 0, position: 'C4', unit_type: 'Infantry' }];
      barb.next_unit_id = 1;

      const choices = view(g).cities.find((city: any) => city.position === 'C2').choices
        .filter((choice: any) => choice.position === 'C4');
      assert(choices.some((choice: any) => choice.pile.captives === 1), 'viewer offers the captive');
      assert(choices.some((choice: any) => choice.pile[resource] === 1), 'terrain resource remains available');
      const after = move(g, {
        Playing: {
          Collect: {
            city_position: 'C2',
            collections: [{ position: 'C4', pile: { captives: 1 }, times: 1 }],
            action_type: 'Collect',
          },
        },
      });
      assert.deepEqual(after.players[0].captives, [{ owner: barb.id, unit_type: 'Infantry', id: 0 }]);
      assert.equal(after.players[barb.id].units?.length ?? 0, 0);
      assert.equal(after.players[barb.id].held_units.infantry, 1);
    });
  }
}

test('Growth can spend a captive as two construction resources', async () => {
  const g = await setup('Aztecs', 'Acamapichtli'),
    index = seat(g),
    p = g.players[index];
  addAdvance(p, 'Tactics', 'Writing');
  heldCaptives(g, index, 1);
  const city = p.cities[0].position;
  p.cities.push({
    position: g.map.tiles.find(([pos, t]: string[]) => pos !== city && t === 'Forest')[0],
    mood_state: 'Happy',
  });
  const after = move(g, {
    Playing: { Construct: { city_position: city, city_piece: 'Academy', payment: { captives: 1, ore: 1 } } },
  });
  assert.equal(after.players[index].cities[0].city_pieces.academy, index);
  assert.equal(after.players[index].captives?.length ?? 0, 0);
});
async function carthageSea(leader?: string) {
  const g = await setup('Carthage', leader),
    index = seat(g),
    p = g.players[index];
  addAdvance(p, 'Fishing', 'Cartography', 'Navigation', 'Tactics');
  for (const t of g.map.tiles) t[1] = 'Water';
  p.cities = [{ position: 'D2', mood_state: 'Happy', city_pieces: { port: index }, port_position: 'D3' }];
  g.map.tiles.find(([pos]: string[]) => pos === 'D2')[1] = 'Fertile';
  p.units = [{ id: 0, position: 'D3', unit_type: 'Ship' }];
  p.next_unit_id = 1;
  if (leader) {
    p.units.push({ id: 1, position: 'D3', unit_type: { Leader: leader }, carrier_id: 0 });
    p.next_unit_id = 2;
  }
  const pirates = g.players.find((p: any) => p.civilization === 'Pirates');
  pirates.units = [{ id: 0, position: 'D4', unit_type: 'Ship' }];
  pirates.next_unit_id = 1;
  return g;
}
async function piratePassengers(ownPassengers = false) {
  const g = await carthageSea(),
    index = seat(g),
    p = g.players[index];
  p.action_cards = [];
  p.units = [
    { id: 0, position: 'D3', unit_type: 'Ship' },
    ...(ownPassengers
      ? [
          { id: 1, position: 'D3', unit_type: 'Settler', carrier_id: 0 },
          { id: 2, position: 'D3', unit_type: 'Infantry', carrier_id: 0 },
        ]
      : []),
    { id: 3, position: 'D3', unit_type: 'Ship', pirate: true },
    { id: 4, position: 'D3', unit_type: 'Infantry', carrier_id: 3 },
    { id: 5, position: 'D3', unit_type: 'Cavalry', carrier_id: 3 },
  ];
  p.next_unit_id = 6;
  const pirates = g.players.find((p: any) => p.civilization === 'Pirates');
  pirates.units = [];
  pirates.held_units = { ships: 1 };
  g.dice_roll_outcomes = [2, 11];
  return g;
}
function settlePirateRewards(g: any) {
  for (let i = 0; i < 4; i++) {
    const reward = g.events?.at(-1)?.handler?.request?.ResourceReward;
    if (!reward) return g;
    g = move(g, { Response: { ResourceReward: reward.reward.default } });
  }
  throw new Error('Pirate rewards did not finish');
}
test('Pirate passengers survive an attack on their carrier from the same sea space', async () => {
  const g = await piratePassengers(),
    index = seat(g);
  const attack = query(g, { kind: 'movement', units: [0] }).destinations.find(
    (d: any) => d.attack && d.position === 'D3',
  );
  assert.ok(attack, 'the map offers attacking an occupied allied pirate carrier');
  const after = settlePirateRewards(move(g, attack.action));
  assert.equal(after.actions_left, g.actions_left - 1);
  assert.deepEqual(
    after.players[index].units
      .filter((u: any) => u.carrier_id === 0)
      .map((u: any) => u.id)
      .sort(),
    [4, 5],
  );
  assert.ok(!after.players[index].units.some((u: any) => u.pirate));
  assert.equal(after.players.find((p: any) => p.civilization === 'Pirates').units?.length ?? 0, 0);
});
test('Pirate passenger overflow lets the player choose losses and survives save/reload', async () => {
  const g = await piratePassengers(true),
    index = seat(g);
  let after = move(
    g,
    query(g, { kind: 'movement', units: [0] }).destinations.find((d: any) => d.attack && d.position === 'D3')
      .action,
  );
  after = settlePirateRewards(after);
  const pending = view(after).decision ?? view(after).choiceDecision;
  assert.match(pending.description, /carried units/i);
  assert.equal(
    pending.options.length,
    4,
    'all friendly passengers can be chosen, including those from the pirates',
  );
  after = structuredClone(after);
  assert.equal(view(after).units.filter((u: any) => [1, 2, 4, 5].includes(u.id)).length, 4);
  const action = query(after, { kind: 'decision', values: [1, 2] }).action;
  assert.ok(action);
  after = move(after, action);
  assert.deepEqual(
    after.players[index].units
      .filter((u: any) => u.carrier_id === 0)
      .map((u: any) => u.id)
      .sort(),
    [4, 5],
  );
  assert.equal(after.players[index].units.length, 3);
});
test('Pirate passengers survive a winning fleet arriving from another sea space', async () => {
  const g = await piratePassengers(),
    index = seat(g);
  g.players[index].units[0].position = 'D4';
  const attack = query(g, { kind: 'movement', units: [0] }).destinations.find(
    (d: any) => d.attack && d.position === 'D3',
  );
  assert.ok(attack);
  const after = settlePirateRewards(move(g, attack.action));
  const ship = after.players[index].units.find((u: any) => u.id === 0);
  assert.equal(ship.position, 'D3');
  assert.equal(after.players[index].units.filter((u: any) => u.carrier_id === ship.id).length, 2);
});
test('Pirate passengers remain owned and visible across an interrupted naval battle', async () => {
  const g = await piratePassengers(),
    index = seat(g);
  g.dice_roll_outcomes = [2, 11, 2, 2];
  const attack = query(g, { kind: 'movement', units: [0] }).destinations.find(
    (d: any) => d.attack && d.position === 'D3',
  );
  const pending = move(g, attack.action);
  assert.equal(pending.events[0].event_type.CombatRoundEnd.combat.retreat, 'CannotRetreat');
  assert.equal(view(pending).units.filter((u: any) => [4, 5].includes(u.id)).length, 2);
  const after = settlePirateRewards(structuredClone(pending));
  assert.deepEqual(
    after.players[index].units
      .filter((u: any) => u.carrier_id === 0)
      .map((u: any) => u.id)
      .sort(),
    [4, 5],
  );
});
test('Pirate passengers are lost if the attacking fleet has no surviving transport', async () => {
  const g = await piratePassengers(),
    index = seat(g);
  g.dice_roll_outcomes = [11, 2];
  const after = settlePirateRewards(
    move(
      g,
      query(g, { kind: 'movement', units: [0] }).destinations.find(
        (d: any) => d.attack && d.position === 'D3',
      ).action,
    ),
  );
  assert.equal(after.players[index].units?.length ?? 0, 0);
  assert.equal(after.players.find((p: any) => p.civilization === 'Pirates').units.length, 1);
  assert.match(JSON.stringify(after.log), /carried units/i);
});
test('Pirate passengers are rescued after recruiting a ship to attack at a Port', async () => {
  const g = await piratePassengers(),
    index = seat(g),
    p = g.players[index];
  p.units = p.units.filter((u: any) => u.pirate || u.carrier_id === 3);
  const offer = query(g, {
    kind: 'recruit',
    city: 'D2',
    units: { ships: 1 },
    replaced: [],
    attackPirates: true,
  });
  assert.ok(offer.action);
  const after = settlePirateRewards(move(g, offer.action));
  const ships = after.players[index].units.filter((u: any) => u.unit_type === 'Ship');
  assert.equal(ships.length, 1);
  assert.equal(after.players[index].units.filter((u: any) => u.carrier_id === ships[0].id).length, 2);
});
test('Pirate passengers are removed after a Port attack loses every ship', async () => {
  const g = await piratePassengers(),
    index = seat(g),
    p = g.players[index];
  p.units = p.units.filter((u: any) => u.pirate || u.carrier_id === 3);
  g.dice_roll_outcomes = [11, 2];
  const offer = query(g, {
    kind: 'recruit',
    city: 'D2',
    units: { ships: 1 },
    replaced: [],
    attackPirates: true,
  });
  const after = settlePirateRewards(move(g, offer.action));
  assert.equal(after.players[index].units?.length ?? 0, 0);
});
test('Warbeasts replaces a resource per Elephant and Mercenaries drafts ships', async () => {
  const g = await setup('Carthage'),
    index = seat(g),
    p = g.players[index];
  addAdvance(p, 'Husbandry');
  const city = p.cities[0].position;
  const before = structuredClone(g);
  assert.throws(() =>
    move(g, {
      Playing: { Recruit: { city_position: city, units: { elephants: 1 }, payment: { food: 2, ore: 1 } } },
    }),
  );
  const elephant = move(before, {
    Playing: {
      Recruit: { city_position: city, units: { elephants: 1 }, payment: { food: 1, culture_tokens: 1 } },
    },
  });
  assert.ok(elephant.players[index].units.some((u: any) => u.unit_type === 'Elephant'));
  const sea = await carthageSea(),
    sp = sea.players[seat(sea)];
  addAdvance(sp, 'Draft');
  const ship = move(sea, {
    Playing: { Recruit: { city_position: 'D2', units: { ships: 1 }, payment: { gold: 1 } } },
  });
  assert.equal(ship.players[seat(sea)].units.filter((u: any) => u.unit_type === 'Ship').length, 2);
});
test('Warbeasts and Mercenaries offer and execute combined Elephant and Ship payments', async () => {
  for (const market of [false, true]) {
    const g = await carthageSea(), index = seat(g), p = g.players[index];
    addAdvance(p, 'Draft', 'Husbandry');
    if (market) p.cities[0].city_pieces.market = index;
    const units = { elephants: 1, ships: 1 };
    const offer = query(g, { kind: 'recruit', city: 'D2', units, replaced: [] });
    const ranks = offer.payments.map((payment: Record<string, number>) => [
      Object.values(payment).reduce((total, amount) => total + amount, 0), payment.gold ?? 0,
    ]);
    assert.deepEqual(ranks, [...ranks].sort((a: number[], b: number[]) => a[0] - b[0] || a[1] - b[1]));
    assert.deepEqual(offer.payments[0], offer.payment, 'Native recommendation wins equal-rank ties');
    for (const payment of offer.payments) {
      const selected = query(g, { kind: 'recruit', city: 'D2', units, replaced: [], payment });
      assert.deepEqual(selected.payment, payment);
      assert.doesNotThrow(() => move(g, selected.action));
    }
    for (const payment of [
      { food: 1, gold: 2 },
      { food: 1, gold: 1, mood_tokens: 1 },
      { food: 1, culture_tokens: 1, gold: 1 },
    ]) {
      assert.ok(offer.payments.some((candidate: any) =>
        Object.entries(payment).every(([key, value]) => candidate[key] === value) &&
        Object.keys(candidate).length === Object.keys(payment).length));
      const selected = query(g, { kind: 'recruit', city: 'D2', units, replaced: [], payment });
      assert.deepEqual(selected.payment, payment);
      const after = move(g, selected.action), ap = after.players[index];
      assert.equal(ap.units.filter((u: any) => u.unit_type === 'Elephant').length, 1);
      assert.equal(ap.units.filter((u: any) => u.unit_type === 'Ship').length, 2);
      for (const [key, value] of Object.entries(p.resources))
        assert.equal(ap.resources[key] ?? 0, Number(value) - ((payment as any)[key] ?? 0));
    }
    if (!market) {
      for (const payment of [{ food: 2, wood: 2 }, { food: 2, mood_tokens: 1 }])
        assert.throws(() => query(g, { kind: 'recruit', city: 'D2', units, replaced: [], payment }));
    }
    const ship = query(g, { kind: 'recruit', city: 'D2', units: { ships: 1 }, replaced: [] });
    assert.deepEqual(ship.payment, { mood_tokens: 1 }, 'Mercenaries minimizes items, then gold');
    const regular = query(g, { kind: 'recruit', city: 'D2', units: { ships: 1 }, replaced: [], payment: { wood: 2 } });
    assert.deepEqual(regular.payment, { wood: 2 }, 'Explicit regular payment remains unchanged');
    assert.doesNotThrow(() => move(g, regular.action));
  }
});
test('Warbeasts and Mercenaries retain Sanitation for a separately recruited Settler', async () => {
  const g = await carthageSea(), index = seat(g), p = g.players[index];
  addAdvance(p, 'Draft', 'Husbandry', 'Sanitation');
  p.cities[0].city_pieces.temple = index;
  const payment = { food: 1, gold: 1, mood_tokens: 2 };
  const offer = query(g, { kind: 'recruit', city: 'D2',
    units: { settlers: 1, ships: 1, elephants: 1 }, replaced: [], payment });
  assert.deepEqual(offer.payment, payment);
  assert.ok(offer.payments.some((candidate: any) => candidate.food === 1 &&
    candidate.gold === 1 && candidate.mood_tokens === 2 && Object.keys(candidate).length === 3));
  const after = move(g, offer.action);
  assert.equal(after.players[index].units.length, p.units.length + 3);
  assert.equal(after.players[index].resources.mood_tokens, p.resources.mood_tokens - 2);
});
test('Pirate Allies offers peaceful entry and attack, holds extra ships, and releases them when unescorted', async () => {
  const g = await carthageSea(),
    index = seat(g);
  const q = query(g, { kind: 'movement', units: [0] });
  const targets = q.destinations.filter((d: any) => d.position === 'D4');
  assert.ok(targets.some((d: any) => d.attack));
  assert.ok(targets.some((d: any) => !d.attack));
  let after = move(g, targets.find((d: any) => !d.attack).action);
  let p = after.players[index];
  assert.equal(p.units.filter((u: any) => u.pirate).length, 1);
  assert.equal(after.players.find((p: any) => p.civilization === 'Pirates').held_units.ships, 1);
  const pirate = p.units.find((u: any) => u.pirate);
  assert.equal(query(after, { kind: 'movement', units: [pirate.id] }).destinations.length, 0);
  const next = query(after, { kind: 'movement', units: [0] }).destinations.find(
    (d: any) => d.position === 'D5' && !d.attack,
  );
  after = move(after, next.action);
  assert.equal(after.players[index].units.filter((u: any) => u.pirate).length, 0);
  assert.equal(after.players.find((p: any) => p.civilization === 'Pirates').units[0].position, 'D4');
});
test('Carthage land units may board a neutral pirate and move it with them', async () => {
  const g = await carthageSea(),
    index = seat(g),
    p = g.players[index];
  p.units = [{ id: 0, position: 'D2', unit_type: 'Settler' }];
  g.players.find((p: any) => p.civilization === 'Pirates').units[0].position = 'D3';
  const boarding = query(g, { kind: 'movement', units: [0] }).destinations.find(
    (d: any) => d.pirateCarrier != null,
  );
  assert.ok(boarding);
  let after = move(g, boarding.action);
  const ship = after.players[index].units.find((u: any) => u.pirate);
  assert.deepEqual(
    after.players[index].units.filter((u: any) => u.carrier_id === ship.id).map((u: any) => u.id),
    [0],
  );
  after = move(after, { Movement: 'Stop' });
  const routes = query(after, { kind: 'movement', units: [ship.id] }).destinations;
  assert.ok(routes.some((d: any) => d.position === 'D4'));
});
test('Hegemony uses a ship to found a city and lets its passengers disembark', async () => {
  const g = await carthageSea(),
    index = seat(g),
    p = g.players[index];
  p.units.push({ id: 1, position: 'D3', unit_type: 'Settler', carrier_id: 0 });
  p.next_unit_id = 2;
  g.map.tiles.find(([pos]: string[]) => pos === 'E3')[1] = 'Fertile';
  let after = move(
    g,
    view(g).specialActions.find((a: any) => a.id === 'Hegemony' || a.name === 'Hegemony').action,
  );
  assert.equal(after.board_history.deltas.at(-1).title, 'Hegemony');
  assert.equal(
    JSON.parse(engine.stripSecret(serialize(after), 1 - index)).board_history.deltas.at(-1).title,
    'Hegemony',
  );
  const publicGame = JSON.parse(engine.stripSecret(serialize(after), 1 - index));
  const frames = hydrateBoardFrames(publicGame.board_history);
  assert.equal(
    frameDetails(frames.at(-2), { ...frames.at(-1)!, title: 'Civilization ability' }, publicGame).caption,
    'Carthage · Hegemony',
    'existing recordings use the ability name from the public journal',
  );
  if (view(after).choiceDecision?.description.includes('new city'))
    after = move(after, { Response: { SelectPositions: ['E3'] } });
  assert.match((view(after).decision ?? view(after).choiceDecision).description, /passengers/);
  after = move(after, { Response: { SelectUnits: [1] } });
  assert.ok(after.players[index].cities.some((c: any) => c.position === 'E3'));
  assert.equal(after.players[index].units[0].position, 'E3');
  assert.ok(after.players[index].units[0].movement_restrictions.length);
  assert.equal(after.actions_left, g.actions_left - 1);
});
test('Dido can found a city at zero actions and Hanno can sail once for free', async () => {
  const g = await setup('Carthage', 'QueenDido'),
    index = seat(g),
    p = g.players[index];
  g.actions_left = 0;
  const destination = g.map.tiles.find(
    ([pos, t]: string[]) => t === 'Forest' && pos !== p.cities[0].position,
  )[0];
  for (const u of p.units) u.position = destination;
  const after = move(g, view(g).specialActions.find((a: any) => a.name === 'Founder').action);
  assert.equal(after.board_history.deltas.at(-1).title, 'Founder');
  assert.equal(after.actions_left, 0);
  assert.equal(after.players[index].cities.length, 2);
  const sea = await carthageSea('Hanno'),
    sp = sea.players[seat(sea)];
  sea.players.find((p: any) => p.civilization === 'Pirates').units = [];
  let sailing = move(sea, view(sea).specialActions.find((a: any) => a.name === 'Navigator').action);
  assert.equal(sailing.board_history.deltas.at(-1).title, 'Navigator');
  sailing = move(
    sailing,
    query(sailing, { kind: 'movement', units: [0] }).destinations.find((d: any) => d.position === 'D4')
      .action,
  );
  sailing = move(sailing, { Movement: 'Stop' });
  assert.equal(sailing.actions_left, sea.actions_left);
  assert.equal(query(sailing, { kind: 'movement', units: [0] }).destinations.length, 0);
});

test('Human Sacrifice explicitly exchanges chosen captives for mood and culture without an action', async () => {
  const g = await setup('Aztecs'),
    index = seat(g),
    p = g.players[index];
  addAdvance(p, 'Tactics', 'Myths', 'Rituals');
  heldCaptives(g, index, 3);
  g.actions_left = 0;
  let after = move(g, view(g).specialActions.find((a: any) => a.name === 'Human Sacrifice').action);
  after = move(after, { Response: { SelectCaptives: [p.captives[1], p.captives[2]] } });
  after = move(after, { Response: { ResourceReward: { mood_tokens: 1, culture_tokens: 1 } } });
  assert.equal(after.actions_left, 0);
  assert.deepEqual(after.players[index].captives, [p.captives[0]]);
  assert.equal(after.players[index].resources.mood_tokens, 9);
  assert.equal(after.players[index].resources.culture_tokens, 9);
  assert.equal(after.players[1 - index].held_units.infantry, 1);
});
test('Subterfuge sees the target before cancellation and Spy keeps the declared target', async () => {
  let g: any = await engine.init(3, [], { civilization: 'ChooseCivilization' }, 'subterfuge-three', {});
  for (const civ of ['Greece', 'Japan', 'Rome']) g = move(g, { ChooseCivilization: civ });
  g.current_player_index = 0;
  ['Greece', 'Japan', 'Rome'].forEach((c, i) => (g.players[i].civilization = c));
  g.players[0].action_cards = [7];
  g.players[0].resources.culture_tokens = 2;
  g.players[1].action_cards = [9];
  g.players[2].action_cards = [17];
  addAdvance(g.players[1], 'Tactics');
  g.players[1].units = [{ id: 0, unit_type: 'Infantry', position: g.players[0].cities[0].position }];
  let announced = move(g, { Playing: { ActionCard: 7 } });
  assert.equal(seat(announced), 0);
  assert.match((view(announced).decision ?? view(announced).choiceDecision).description, /player/);
  announced = move(announced, { Response: { SelectPlayer: 2 } });
  assert.equal(seat(announced), 1);
  const spyView = view(announced);
  assert.match(spyView.decision.description, /targeting Rome/);
  assert.equal(spyView.decision.pendingActionCardPlayer, 0);
  assert.equal(spyView.decision.pendingActionCardTarget, 2);
  assert.deepEqual(spyView.decision.pendingActionCardCost, { culture_tokens: 1 });
  const spyContext = pendingActionCardContext(spyView, spyView.decision)!;
  assert.equal(spyContext.player?.civilization, 'Greece');
  assert.equal(spyContext.target?.civilization, 'Rome');
  assert.deepEqual(spyContext.cost, { culture_tokens: 1 });
  assert.equal(announced.players[0].resources.culture_tokens, 2);
  const cancelled = move(announced, { Response: { SelectHandCards: [{ ActionCard: 9 }] } });
  assert.equal(cancelled.players[0].resources.culture_tokens, 2);
  assert.equal(cancelled.actions_left, g.actions_left);
  let accepted = move(announced, { Response: { SelectHandCards: [] } });
  if (view(accepted).decision?.fields.length)
    accepted = move(accepted, { Response: { Payment: [{ culture_tokens: 1 }] } });
  assert.equal(seat(accepted), 0);
  assert.equal(accepted.players[0].resources.culture_tokens, 1);
  assert.equal(accepted.events.at(-1).event_type.ActionCard.selected_player, 2);
  assert.match(JSON.stringify(view(accepted).decision), /City Development/);
});
test('Shogunate remains playable with zero actions and uses its free allowance automatically', async () => {
  const g = await setup('Japan'),
    p = g.players[seat(g)];
  addAdvance(p, 'Nationalism', 'Writing');
  p.action_cards = [17];
  p.cities.push({ position: 'C3', mood_state: 'Happy' });
  g.actions_left = 0;
  let after = move(g, { Playing: { ActionCard: 17 } });
  assert.equal(after.players[seat(g)].event_info['Shogunate card'], 'used');
  if (view(after).decision?.fields.length)
    after = move(after, { Response: { Payment: [{ culture_tokens: 1 }] } });
  assert.equal(after.actions_left, 1);
});
test('Loyalty lets the Celtic player direct Barbarian Tactical Retreat', async () => {
  const g = await fixture('civilizations/china/fast_war', 'Celts', 'Viriatus');
  g.current_player_index = 1;
  const celts = g.players[0],
    attacker = g.players[1],
    barb = g.players.find((p: any) => p.civilization === 'Barbarians');
  celts.action_cards = [14, 17, 19, 24];
  celts.units[0].position = 'E7';
  celts.units[0].id = 42; // Must not overlap the Barbarian army's IDs.
  celts.next_unit_id = 43;
  for (const t of g.map.tiles) t[1] = 'Fertile';
  attacker.cities = [{ position: 'D1', mood_state: 'Happy' }];
  attacker.units = [{ id: 0, position: 'E8', unit_type: 'Infantry' }];
  addAdvance(attacker, 'Tactics');
  barb.units = [{ id: 0, position: 'D8', unit_type: 'Infantry' }];
  barb.next_unit_id = 1;
  let after = move(g, { Movement: { Move: { units: [0], destination: 'D8', payment: {} } } });
  assert.equal(seat(after), 0);
  assert.match(view(after).decision.description, /Loyalty/);
  after = move(after, { Response: { SelectHandCards: [{ ActionCard: 17 }] } });
  assert.equal(seat(after), 0);
  const d = view(after).decision ?? view(after).choiceDecision;
  assert.match(d.description, /withdraw/);
  const target = d.options[0];
  after = move(after, query(after, { kind: 'decision', values: [target.value] }).action);
  assert.equal(after.players[barb.id].units[0].position, target.position);
  assert.equal(after.players[0].units[0].position, 'E7');
  assert.deepEqual(after.players[0].action_cards, [14, 19, 24]);
});
test('Nomads can reveal an actual unexplored block using the city alone', async () => {
  const g = await setup('Huns'),
    p = g.players[seat(g)],
    index = seat(g);
  addAdvance(p, 'Storage');
  p.units = [];
  let start: any, offer: any;
  for (const [pos, t] of g.map.tiles) {
    if (t === 'Unexplored') continue;
    p.cities[0].position = pos;
    const routes = query(g, { kind: 'movement', city: pos, units: [] }).destinations;
    offer = routes.find((r: any) => r.terrain === 'Unexplored');
    if (offer) {
      start = pos;
      break;
    }
  }
  assert.ok(offer, 'a home-region edge borders an unexplored map block');
  let after = move(g, offer.action);
  let d = view(after).explorationDecision;
  if (d) after = move(after, d.options?.[0]?.action ?? d.choices?.[0]?.action);
  assert.notEqual(after.map.tiles.find(([pos]: string[]) => pos === offer.position)[1], 'Unexplored');
  assert.ok(after.players[index].cities[0].position !== start || view(after).explorationDecision);
});
test('Hegemony rejects landing more than four armies on the new city', async () => {
  const g = await carthageSea(),
    p = g.players[seat(g)];
  g.map.tiles.find(([pos]: string[]) => pos === 'E3')[1] = 'Fertile';
  p.units.push(
    { id: 1, position: 'D3', unit_type: 'Infantry', carrier_id: 0 },
    { id: 2, position: 'D3', unit_type: 'Infantry', carrier_id: 0 },
  );
  p.units.push(...[3, 4, 5].map((id) => ({ id, unit_type: 'Infantry', position: 'E3' })));
  p.next_unit_id = 6;
  let after = move(g, view(g).specialActions.find((a: any) => a.name === 'Hegemony').action);
  if ((view(after).decision ?? view(after).choiceDecision)?.kind === 'positions')
    after = move(after, { Response: { SelectPositions: ['E3'] } });
  const d = view(after).decision ?? view(after).choiceDecision;
  const values = d.options.map((o: any) => o.value);
  assert.equal(values.length, 2);
  assert.throws(() => query(after, { kind: 'decision', values }));
  after = move(after, query(after, { kind: 'decision', values: [values[0]] }).action);
  assert.equal(after.players[seat(g)].units.filter((u: any) => u.position === 'E3').length, 4);
});
test('Carthage can recruit a ship into its Port to attack pirates', async () => {
  const g = await carthageSea(),
    index = seat(g),
    p = g.players[index];
  p.units = [];
  p.next_unit_id = 0;
  g.players.find((p: any) => p.civilization === 'Pirates').units[0].position = 'D3';
  g.dice_roll_outcomes = [11, 0];
  const offered = query(g, {
    kind: 'recruit',
    city: 'D2',
    units: { ships: 1 },
    replaced: [],
    attackPirates: true,
  });
  let after = move(g, offered.action);
  assert.match(JSON.stringify(after.log), /Combat/);
  assert.equal(after.players[index].units.filter((u: any) => u.pirate).length, 0);
});
test('Storm Master restores a chosen non-leader unit lost to an event', async () => {
  const g = await setup('Aztecs', 'Marqzen'),
    p = g.players[seat(g)],
    index = seat(g),
    pos = p.cities[0].position;
  p.units.push({ id: p.next_unit_id++, position: pos, unit_type: 'Infantry' });
  p.incident_tokens = 1;
  g.incidents_left = [2, ...g.incidents_left.filter((id: number) => id !== 2)];
  let after = move(g, view(g).advances.find((a: any) => a.id === 'Storage').action);
  assert.match((view(after).decision ?? view(after).choiceDecision).description, /units to kill/);
  after = move(after, { Response: { SelectUnits: [0] } });
  assert.match(view(after).choiceDecision.name, /Storm Master/);
  after = move(after, { Response: { Bool: true } });
  assert.equal(after.players[index].units.filter((u: any) => u.unit_type === 'Settler').length, 1);
  assert.match(JSON.stringify(after.log), /Storm Master restored/);
});

test('Dido may sacrifice herself after a surviving round to force retreat without awarding victory points', async () => {
  const g = await fixture('civilizations/china/fast_war', 'Rome');
  const defender = g.players[1];
  defender.civilization = 'Carthage';
  g.dice_roll_outcomes = Array(20).fill(2);
  g.players[0].units = [0, 1].map((id) => ({ id, position: 'E8', unit_type: 'Infantry' }));
  g.players[0].next_unit_id = 2;
  defender.units = [
    { id: 0, position: 'D8', unit_type: { Leader: 'QueenDido' } },
    { id: 1, position: 'D8', unit_type: 'Infantry' },
  ];
  defender.next_unit_id = 2;
  let after = move(g, { Movement: { Move: { units: [0, 1], destination: 'D8', payment: {} } } });
  if (seat(after) === 0) after = move(after, { Response: { Bool: false } });
  assert.equal(seat(after), 1);
  assert.match(view(after).choiceDecision.name, /Sacrifice/);
  after = move(after, { Response: { Bool: true } });
  assert.ok(after.players[1].units.every((u: any) => u.unit_type === 'Infantry'));
  assert.equal(after.players[1].units.length, 2);
  assert.ok(after.players[0].units.every((u: any) => u.position === 'E8'));
  assert.match(JSON.stringify(after.log), /gains no victory points for her sacrifice/);
});
test('Hannibal crosses a Mountain with Elephants and may leave it on the next Move action', async () => {
  const g = await fixture('civilizations/china/fast_war', 'Carthage', 'Hannibal');
  g.players[1].units = [];
  g.players[1].cities = [];
  const p = g.players[0];
  p.units.push({ id: 1, position: 'E8', unit_type: 'Elephant' });
  p.next_unit_id = 2;
  g.map.tiles.find(([pos]: string[]) => pos === 'D7')[1] = 'Mountain';
  let after = move(g, { Movement: { Move: { units: [0, 1], destination: 'D7', payment: {} } } });
  if (view(after).stopMovement) after = move(after, { Movement: 'Stop' });
  const destinations = query(after, { kind: 'movement', units: [0, 1] }).destinations;
  assert.ok(destinations.some((d: any) => d.position === 'E8'));
});
test('An allied pirate is removed before a colored ship in a naval battle', async () => {
  const g = await carthageSea(),
    index = seat(g),
    p = g.players[index],
    pirates = g.players.find((p: any) => p.civilization === 'Pirates');
  let after = move(
    g,
    query(g, { kind: 'movement', units: [0] }).destinations.find((d: any) => d.position === 'D4' && !d.attack)
      .action,
  );
  if (view(after).stopMovement) after = move(after, { Movement: 'Stop' });
  const ally = after.players[index].units.find((u: any) => u.pirate);
  after.players[1 - index].units = [{ id: 0, position: 'D5', unit_type: 'Ship' }];
  after.players[1 - index].next_unit_id = 1;
  after.dice_roll_outcomes = [0, 0, 11, 11, 11, 11];
  after = move(after, { Movement: { Move: { units: [0, ally.id], destination: 'D5', payment: {} } } });
  assert.ok(!after.players[index].units.some((u: any) => u.pirate));
  assert.ok(after.players[index].units.some((u: any) => u.id === 0));
  assert.equal(after.players[pirates.id].held_units?.ships ?? 0, 0);
});

test('all 45 leaders load with full research under each government', async (t) => {
  const picker = view(
    await engine.init(2, [], { civilization: 'ChooseCivilization' }, 'all-leader-abilities', {}),
  );
  for (const name of [
    'Rome',
    'Greece',
    'China',
    'Vikings',
    'Babylonia',
    'India',
    'Aztecs',
    'Carthage',
    'Celts',
    'Egypt',
    'Huns',
    'Japan',
    'Maya',
    'Persia',
    'Phoenicia',
  ]) {
    const g = await setup(name),
      index = seat(g),
      p = g.players[index],
      before = view(g);
    const civilization = picker.civilizations.find((c: any) => c.name === name);
    const requirements = civilization.advances.map((a: any) =>
      /government/i.test(a.requirement)
        ? 'Voting'
        : before.advances.find((base: any) => base.name === a.requirement)?.id,
    );
    assert.ok(requirements.every(Boolean), `${name} unlock requirements are resolvable`);
    const governments = ['Democracy', 'Autocracy', 'Theocracy'];
    for (const government of governments) {
      p.advances = before.advances
        .filter((a: any) => !governments.includes(a.group) || a.group === government)
        .map((a: any) => a.id);
      for (const leader of before.cityActions[0].leaders) {
        const state = structuredClone(g),
          owner = state.players[index];
        owner.units.push({
          id: owner.next_unit_id++,
          position: owner.cities[0].position,
          unit_type: { Leader: leader.id },
        });
        await t.test(`${name} · ${government} · ${leader.name}`, () => {
          const visible = view(state, index);
          assert.equal(visible.players[index].leaders[0].name, leader.name);
          assert.equal(
            visible.players[index].civilizationAdvances.length,
            4,
            `${name}: all civilization advances remain visible`,
          );
        });
      }
    }
  }
});

test('Navigator allows Hanno to have moved and uses any unmoved ships in his sea space', async () => {
  const g = await carthageSea('Hanno'), index = seat(g), p = g.players[index];
  g.players.find((p: any) => p.civilization === 'Pirates').units = [];
  // Hanno is internally stored on a ship that already moved. Another full ship
  // in the same sea space has not moved: the fleet can redistribute passengers.
  p.units.push(
    { id: 2, position: 'D3', unit_type: 'Ship' },
    { id: 3, position: 'D3', unit_type: 'Infantry', carrier_id: 2 },
    { id: 4, position: 'D3', unit_type: 'Infantry', carrier_id: 2 },
  );
  p.next_unit_id = 5;
  p.event_info = {...p.event_info, 'Carthage moved units': JSON.stringify([0,1])};
  g.actions_left = 0;
  const navigator = view(g).specialActions.find((a: any)=>a.name==='Navigator');
  assert(navigator?.action);
  let after = move(g,navigator.action);
  assert.equal(query(after,{kind:'movement',units:[0]}).destinations.length,0,'The already moved ship remains ineligible');
  const route = query(after,{kind:'movement',units:[2]}).destinations.find((d: any)=>d.position==='D4');
  assert(route);
  after=move(after,route.action);
  const units=after.players[index].units;
  assert.equal(units.find((u:any)=>u.id===1)?.carrier_id,2,'Hanno travels with the selected eligible ship');
  assert.equal(units.find((u:any)=>u.id===0).position,'D3');
  assert.equal(units.filter((u:any)=>u.carrier_id!=null).length,3);
  if (after.state?.Movement) after=move(after,{Movement:'Stop'});
  assert.equal(after.actions_left??0,0);
  assert(!view(after).specialActions.some((a:any)=>a.name==='Navigator'));
  after.actions_left = 1;
  assert.equal(query(after,{kind:'movement',units:[2]}).destinations.length,0);
});

test('Navigator remains unavailable when all ships in Hanno’s space already moved', async () => {
  const g=await carthageSea('Hanno'), p=g.players[seat(g)];
  p.event_info={...p.event_info,'Carthage moved units':'[0]'};
  assert(!view(g).specialActions.some((a:any)=>a.name==='Navigator'));
});

for (const infantry of [0, 1]) {
  test(`Rapid Recruitment does not trigger when recruiting Vercingetorix with ${infantry} infantry`, async () => {
    const g = await setup('Celts'), index = seat(g), city = g.players[index].cities[0].position;
    const recruited = move(g, query(g, { kind: 'recruit', city, units: { infantry, leader: 'Vercingetorix' }, replaced: [] }).action);
    assert.ok(!view(recruited).decision);
    assert.equal(recruited.players[index].units.find((u: any) => u.unit_type?.Leader === 'Vercingetorix').position, city);
    assert.equal(recruited.actions_left, g.actions_left - 1);
    if (infantry) assert.equal(recruited.players[index].units.find((u: any) => u.unit_type === 'Infantry').position, city);
    const later = move(recruited, query(recruited, { kind: 'recruit', city, units: { infantry: 1 }, replaced: [] }).action);
    assert.match(view(later).decision.description, /Rapid Recruitment/);
    const target = view(later).decision.options[0].position;
    const done = move(later, { Response: { SelectPositions: [target] } });
    assert.ok(!view(done).decision);
    assert.ok(done.players[index].units.some((u: any) => u.unit_type === 'Infantry' && u.position === target));
    assert.equal(done.players[index].units.find((u: any) => u.unit_type?.Leader === 'Vercingetorix').position, city);
    assert.equal(done.actions_left, g.actions_left - 2);
  });
}

for (const [civ, leader, resource] of [['Greece', 'Leonidas', 'culture_tokens'], ['Egypt', 'Imhotep', 'ideas']]) {
  test(`${leader} city reward starts with the next action, not their own recruitment`, async () => {
    const g = await setup(civ), index = seat(g), city = g.players[index].cities[0].position;
    g.players[index].resources.ideas = 0;
    const offer = query(g, { kind: 'recruit', city, units: { infantry: 1, leader }, replaced: [] });
    assert.ok(offer.action);
    const recruited = move(g, offer.action);
    assert.ok(!view(recruited).decision);
    const paid = offer.action.Playing.Recruit.payment[resource] ?? 0;
    assert.equal(recruited.players[index].resources[resource] ?? 0, g.players[index].resources[resource] - paid);
    const laterOffer = query(recruited, { kind: 'recruit', city, units: { infantry: 1 }, replaced: [] });
    assert.ok(laterOffer.action);
    const later = move(recruited, laterOffer.action);
    const laterPaid = laterOffer.action.Playing.Recruit.payment[resource] ?? 0;
    assert.equal(later.players[index].resources[resource], (recruited.players[index].resources[resource] ?? 0) - laterPaid + 1);
  });
}


for (const terrain of ['Mountain', 'Fertile', 'Mixed']) {
  test(`New Colonies explores adjacent hidden land (${terrain}) without moving the fleet`, async () => {
    const g = await setup('Vikings'), index = seat(g), p = g.players[index];
    addAdvance(p, 'Tactics', 'Fishing');
    for (const block of g.map.unexplored_blocks) block.block.terrain = terrain === 'Mixed' ? ['Water', 'Mountain', 'Forest', 'Fertile'] : [terrain, terrain, terrain, terrain];
    let pending: any, destination: string | undefined, start: string | undefined;
    for (const tile of g.map.tiles) {
      if (tile[1] === 'Unexplored') continue;
      const oldTerrain = tile[1];
      tile[1] = 'Water';
      p.units = [
        { id: 0, position: tile[0], unit_type: 'Ship' },
        { id: 1, position: tile[0], unit_type: { Leader: 'Erik' }, carrier_id: 0 },
        { id: 2, position: tile[0], unit_type: 'Infantry', carrier_id: 0 },
      ];
      p.next_unit_id = 3;
      const action = view(g).specialActions.find((a: any) => a.id === 'NewColonies' || a.name === 'New Colonies')?.action;
      if (action) {
        pending = move(g, action);
        destination = pending.events?.at(-1)?.handler?.request?.SelectPositions?.choices.find(
          (pos: string) => g.map.tiles.some(([x, t]: string[]) => x === pos && t === 'Unexplored'));
        if (destination) {start = tile[0]; break;}
      }
      tile[1] = oldTerrain;
    }
    assert.ok(destination, 'New Colonies offers adjacent unexplored spaces');
    let after = move(pending, {Response: {SelectPositions: [destination]}});
    assert.equal(view(after).canUndo, false, 'cannot undo the hidden region reveal');
    const exploration = view(after).explorationDecision;
    if (exploration) after = move(after, exploration.choices[0].action);
    const landedTerrain = after.map.tiles.find(([pos]: string[]) => pos === destination)[1];
    assert.ok(!['Water', 'Unexplored'].includes(landedTerrain));
    if (terrain !== 'Mixed') assert.equal(landedTerrain, terrain);
    assert.equal(after.actions_left, g.actions_left, 'exploration remains a free action');
    const units = after.players[index].units;
    assert.equal(units.find((u: any) => u.id === 0).position, start);
    for (const id of [1, 2]) {
      const unit = units.find((u: any) => u.id === id);
      assert.equal(unit.position, destination);
      assert.equal(unit.movement_restrictions?.includes('Mountain') ?? false, landedTerrain === 'Mountain');
    }
    if (view(after).canUndo) {
      const undone = move(after, 'Undo');
      assert.ok(view(undone).explorationDecision, 'undo only returns to the revealed orientation choice');
      assert.equal(view(undone).canUndo, false);
    }
  });
}

test('New Colonies enforces 4-army stack limit and requires Erik when 5+ army units are aboard ships', async () => {
  const g = await setup('Vikings'), index = seat(g), p = g.players[index];
  addAdvance(p, 'Tactics', 'Fishing');
  const sea = p.cities[0].position;
  const land = g.map.tiles.find(([pos, t]: [string, string]) =>
    pos !== sea && t !== 'Water' && t !== 'Unexplored' &&
    Math.abs(pos.charCodeAt(0) - sea.charCodeAt(0)) <= 1 &&
    Math.abs(Number(pos.slice(1)) - Number(sea.slice(1))) <= 1,
  )?.[0];
  assert.ok(land, 'adjacent land hex exists');
  g.map.tiles.find(([pos]: [string]) => pos === sea)[1] = 'Water';
  p.cities = [];
  p.units = [
    { id: 10, position: sea, unit_type: 'Ship' },
    { id: 11, position: sea, unit_type: 'Ship' },
    { id: 12, position: sea, unit_type: 'Ship' },
    { id: 20, position: sea, unit_type: { Leader: 'Erik' }, carrier_id: 10 },
    { id: 21, position: sea, unit_type: 'Infantry', carrier_id: 10 },
    { id: 22, position: sea, unit_type: 'Infantry', carrier_id: 11 },
    { id: 23, position: sea, unit_type: 'Cavalry', carrier_id: 11 },
    { id: 24, position: sea, unit_type: 'Elephant', carrier_id: 12 },
  ];
  p.next_unit_id = 30;
  for (const other of g.players) {
    if (other.index === index) continue;
    other.units = (other.units ?? []).filter((u: any) => u.position !== land);
    other.cities = (other.cities ?? []).filter((c: any) => c.position !== land);
  }
  const action = view(g).specialActions.find((a: any) => a.id === 'NewColonies' || a.name === 'New Colonies')?.action;
  assert.ok(action, 'New Colonies custom action is offered');
  const posPrompt = move(g, action);
  const unitPrompt = move(posPrompt, { Response: { SelectPositions: [land] } });
  const dec = view(unitPrompt).decision;
  assert.ok(dec, '5 aboard armies opens a SelectUnits decision');
  assert.throws(
    () => move(unitPrompt, { Response: { SelectUnits: [20, 21, 22, 23, 24] } }),
    /At most 4 army units/,
  );
  assert.throws(
    () => move(unitPrompt, { Response: { SelectUnits: [21, 22, 23, 24] } }),
    /Erik must be included/,
  );
  const landed = move(unitPrompt, { Response: { SelectUnits: [20, 22, 23, 24] } });
  const units = landed.players[index].units;
  for (const id of [20, 22, 23, 24]) {
    assert.equal(units.find((u: any) => u.id === id).position, land);
  }
  const stayed = units.find((u: any) => u.id === 21);
  assert.equal(stayed.position, sea);
  assert.equal(stayed.carrier_id, 10);
});

test('Mercenaries Draft gold stays separate from a recruited leader and drafts only one unit', async () => {
  const g=await carthageSea(), index=seat(g), p=g.players[index];
  addAdvance(p,'Draft');
  p.cities[0].city_pieces.temple=index;
  for(const units of [{ships:1,leader:'Hanno'},{infantry:1,leader:'Hanno'}]) {
    const payment={gold:1,mood_tokens:1,culture_tokens:1};
    const offer=query(g,{kind:'recruit',city:'D2',units,replaced:[],payment});
    assert(offer.payments.some((v:any)=>JSON.stringify(v)===JSON.stringify(offer.payment)));
    const after=move(g,offer.action);
    assert.equal(after.players[index].resources.gold,p.resources.gold-1);
    assert.equal(after.players[index].resources.mood_tokens,p.resources.mood_tokens-1);
    assert.throws(()=>query(g,{kind:'recruit',city:'D2',units,replaced:[],payment:{gold:2,culture_tokens:1}}));
  }
  assert.throws(()=>query(g,{kind:'recruit',city:'D2',units:{ships:1,infantry:1},replaced:[],payment:{gold:2}}),
    'One ship and one Infantry cannot both be drafted');
  addAdvance(p,'CivilLiberties');
  assert(query(g,{kind:'recruit',city:'D2',units:{ships:1,leader:'Hanno'},replaced:[],payment:{gold:2,mood_tokens:1,culture_tokens:1}}));
});

test('Navigator grants Cartography again after a normal Move at the same action-point count', async () => {
  const g=await carthageSea('Hanno'), index=seat(g),p=g.players[index];
  g.players.find((p:any)=>p.civilization==='Pirates').units=[];
  p.resources.ideas=0;
  p.units.push({id:2,position:'D3',unit_type:'Ship'});
  p.next_unit_id=3;
  let after=move(g,query(g,{kind:'movement',units:[2]}).destinations.find((d:any)=>d.position==='D4').action);
  assert.equal(after.players[index].resources.ideas,1);
  if(after.state?.Movement) after=move(after,{Movement:'Stop'});
  const actions=after.actions_left;
  after=move(after,view(after).specialActions.find((a:any)=>a.name==='Navigator').action);
  after=move(after,query(after,{kind:'movement',units:[0]}).destinations.find((d:any)=>d.position==='D4').action);
  assert.equal(after.actions_left,actions);
  assert.equal(after.players[index].resources.ideas,2);
});

test('Human Sacrifice makes wonders directly buildable and pays their culture cost with captives', async () => {
  const g = await setup('Aztecs'), index = seat(g), p = g.players[index];
  addAdvance(p, 'Engineering', 'Priesthood');
  p.wonder_cards = ['GreatMausoleum'];
  g.wonders_left = g.wonders_left.filter((w: string) => w !== 'GreatMausoleum');
  p.cities[0].mood_state = 'Happy';
  p.cities.push({ position: g.map.tiles.find(([pos, t]: string[]) => pos !== p.cities[0].position && t === 'Forest')[0], mood_state: 'Happy' });
  p.resources = { food: 6, ore: 2, gold: 6, culture_tokens: 3 };
  heldCaptives(g, index, 2);
  assert.equal(view(g).wonderCards[0].action, null, 'captives alone do not enable token payment');
  addAdvance(p, 'Rituals');
  const card = view(g).wonderCards[0];
  assert.ok(card.action, card.reason);
  let after = move(g, card.action);
  if (view(after).decision.options.some((o: any) => o.value === p.cities[0].position))
    after = move(after, { Response: { SelectPositions: [p.cities[0].position] } });
  const payment = { food: 4, ore: 2, gold: 6, culture_tokens: 3, captives: 2 };
  after = move(after, { Response: { Payment: [payment] } });
  assert.ok(after.players[index].cities[0].city_pieces.wonders.includes('GreatMausoleum'));
  assert.equal(after.players[index].captives?.length ?? 0, 0);
  assert.equal(after.players[index].resources.captives ?? 0, 0);
  assert.equal(after.players[index].resources.culture_tokens ?? 0, 0);
  assert.equal(after.actions_left, g.actions_left - 1);
});

test('Explorers records when its free settler is unavailable', async () => {
  for (const count of [3, 4]) {
    const g = await setup('Rome'), index = seat(g), p = g.players[index];
    p.action_cards = [21];
    p.units = Array.from({ length: count }, (_, id) => ({ id, position: p.cities[0].position, unit_type: 'Settler' }));
    p.next_unit_id = count;
    let after = move(g, { Playing: { ActionCard: 21 } });
    after = move(after, { Response: { Payment: [{ culture_tokens: 1 }] } });
    after = move(after, { Response: { SelectPositions: [] } });
    const message = 'No free settler gained: none left in supply.';
    assert.equal(JSON.stringify(after.log).includes(message), count === 4);
    if (count === 3) {
      assert.equal(view(after).decision.description, 'Gain a free settler');
      after = move(after, { Response: { SelectPositions: [p.cities[0].position] } });
      assert.equal(after.players[index].units.length, 4);
    } else {
      assert.equal(view(after).decision, null);
      assert.equal(after.players[index].units.length, 4);
    }
  }
});

test('Great Engineer can grant its advance through Idol or Shogunate without a possible building', async () => {
  for (const civ of ['Greece', 'Japan']) for (const actions of [0, 3]) {
    const g = await setup(civ, civ === 'Greece' ? 'Alexander' : undefined), index = seat(g), p = g.players[index];
    addAdvance(p, 'Nationalism');
    p.action_cards = [126];
    g.actions_left = actions;
    let after;
    if (civ === 'Greece') {
      const idol = view(g).specialActions.find((a: any) => a.name === 'Idol');
      assert.ok(idol?.action, 'Idol offers Great Engineer');
      after = move(g, idol.action);
      if (view(after).decision?.fields.length)
        after = move(after, { Response: { Payment: [{ culture_tokens: 1 }] } });
    } else {
      const card = view(g).actionCards.find((c: any) => c.id === 126);
      assert.ok(card?.action, card?.reason);
      after = move(g, card.action);
      if (view(after).choiceDecision?.name.includes('Shogunate'))
        after = move(after, { Response: { Bool: true } });
    }
    // The only eligible card is selected automatically by Idol.
    assert.equal(view(after).decision.advanceSelection, true);
    after = move(after, { Response: { SelectAdvance: 'Engineering' } });
    if (view(after).choiceDecision?.name.includes('Great Engineer'))
      after = move(after, { Response: { Bool: false } });
    assert.ok(after.players[index].advances.includes('Engineering'));
    assert.equal(after.actions_left, actions);
    assert.ok(!(after.players[index].action_cards ?? []).includes(126));
    if (civ === 'Japan') assert.equal(after.players[index].event_info['Shogunate card'], 'used');
    else {
      assert.equal(after.players[index].resources.culture_tokens, p.resources.culture_tokens - 1);
      assert.equal(after.players[index].cities[0].activations, 1);
    }
  }
});

test('Great Engineer construction works at zero actions through Idol and Shogunate', async () => {
  for (const civ of ['Greece', 'Japan']) {
    const g = await setup(civ, civ === 'Greece' ? 'Alexander' : undefined), index = seat(g), p = g.players[index];
    addAdvance(p, 'Nationalism', 'Writing', 'Engineering', 'Sanitation', 'Roads');
    p.cities.push({ position: g.map.tiles.find(([pos, t]: string[]) => pos !== p.cities[0].position && t === 'Forest')[0], mood_state: 'Happy' });
    p.action_cards = [126];
    g.actions_left = 0;
    let after;
    if (civ === 'Greece') {
      const idol = view(g).specialActions.find((a: any) => a.name === 'Idol');
      assert.ok(idol?.action, 'Idol allows construction follow-up at zero actions');
      after = move(g, idol.action);
      if (view(after).decision?.fields.length)
        after = move(after, { Response: { Payment: [{ culture_tokens: 1 }] } });
    } else {
      after = move(g, { Playing: { ActionCard: 126 } });
    }
    assert.match(view(after).choiceDecision.name, /Construct in one of your cities/);
    after = move(after, { Response: { Bool: true } });
    assert.equal(after.actions_left, 1, 'one allowance for the follow-up construction');
    const city = p.cities[1].position;
    after = move(after, { Playing: { Construct: { city_position: city, city_piece: 'Academy', payment: { food: 1, wood: 1, ore: 1 } } } });
    assert.equal(after.players[index].cities[1].city_pieces.academy, index);
    assert.equal(after.players[index].cities[1].activations ?? 0, 0);
    assert.equal(after.actions_left, 0);
  }
});

test('both Explorers cards independently grant settlers on a fully revealed map', async () => {
  for (const civ of ['Japan', 'Rome']) for (const id of [21, 22]) {
    for (const accept of [false, true]) for (const shogunate of ['none', 'accept', 'decline', 'zero']) {
      if (shogunate !== 'none' && civ !== 'Japan') continue;
      const freeAction = shogunate === 'accept' || shogunate === 'zero';
      const g = await setup(civ), index = seat(g), p = g.players[index];
      p.action_cards = [id];
      g.map.unexplored_blocks = [];
      g.map.tiles = g.map.tiles.map(([pos, terrain]: [string, any]) =>
        [pos, typeof terrain === 'object' || terrain === 'Unexplored' ? 'Fertile' : terrain]);
      if (shogunate !== 'none') addAdvance(p, 'Nationalism');
      if (shogunate === 'zero') g.actions_left = 0;
      const card = view(g).actionCards.find((c: any) => c.id === id);
      assert.ok(card.action, `${civ} ${id}: ${card.reason}`);
      let after = move(g, card.action);
      if (shogunate === 'accept' || shogunate === 'decline') {
        assert.match(view(after).choiceDecision.name, /Shogunate/);
        after = move(after, { Response: { Bool: freeAction } });
      }
      after = move(after, { Response: { Payment: [{ culture_tokens: 1 }] } });
      assert.equal(view(after).decision.description, 'Gain a free settler', 'no phantom exploration choice');
      after = move(after, { Response: { SelectPositions: accept ? [p.cities[0].position] : [] } });
      assert.equal(view(after).decision, null);
      assert.equal(after.players[index].units.length, p.units.length + Number(accept));
      if (accept) {
        const settler = after.players[index].units.at(-1);
        assert.equal(settler.unit_type, 'Settler');
        assert.equal(settler.position, p.cities[0].position);
      }
      assert.equal(after.actions_left, g.actions_left - Number(!freeAction));
      assert.equal(after.players[index].resources.culture_tokens, p.resources.culture_tokens - 1);
      assert.deepEqual(after.players[index].cities, p.cities, 'free settler does not activate or change a city');
      assert.ok(!(after.players[index].action_cards ?? []).includes(id));
      assert.equal(after.players[index].event_info?.['Shogunate card'] === 'used', freeAction);
    }
  }
});

test('Explorers requires at least one available benefit and preserves ordinary costs', async () => {
  for (const civ of ['Japan', 'Rome']) for (const id of [21, 22]) {
    const original = await setup(civ), index = seat(original);
    original.players[index].action_cards = [id];
    for (const scenario of ['explore-only', 'neither', 'no-city', 'no-culture', 'no-actions']) {
      const g = structuredClone(original), p = g.players[index];
      if (scenario !== 'explore-only') {
        g.map.unexplored_blocks = [];
        g.map.tiles = g.map.tiles.map(([pos, terrain]: [string, any]) =>
          [pos, typeof terrain === 'object' || terrain === 'Unexplored' ? 'Fertile' : terrain]);
      }
      if (scenario === 'explore-only' || scenario === 'neither') {
        p.units = Array.from({ length: 4 }, (_, id) => ({ id, position: p.cities[0].position, unit_type: 'Settler' }));
        p.next_unit_id = 4;
      }
      if (scenario === 'no-city') p.cities = [];
      if (scenario === 'no-culture') p.resources.culture_tokens = 0;
      if (scenario === 'no-actions') g.actions_left = 0;
      const card = view(g).actionCards.find((c: any) => c.id === id);
      assert.equal(Boolean(card.action), scenario === 'explore-only', `${civ} ${id}: ${scenario}`);
      if (scenario === 'explore-only') {
        let after = move(g, card.action);
        after = move(after, { Response: { Payment: [{ culture_tokens: 1 }] } });
        assert.match(view(after).decision.description, /explore/i);
        after = move(after, { Response: { SelectPositions: [] } });
        assert.equal(view(after).decision, null);
        assert.equal(after.players[index].units.length, 4);
      } else {
        assert.throws(() => move(g, { Playing: { ActionCard: id } }), 'engine rejects ineligible play, not just UI');
      }
    }
  }
});

test('Great Arena pays Ballcourts with culture for both collection and recruitment', async () => {
  for (const recruit of [false, true]) {
    const g = await setup('Maya'),
      p = g.players[seat(g)],
      city = p.cities[0];
    addAdvance(p, 'Arts', 'Sports');
    city.mood_state = 'Neutral';
    city.city_pieces = { wonders: ['Colosseum'] };
    p.resources.mood_tokens = 0;
    p.resources.culture_tokens = 3;
    p.resources.food = 3;
    p.resources.wood = 3;
    p.resources.ore = 3;
    const choices = view(g).cities[0].choices;
    const selections = [choices[0], choices.find((c: any) => c.position !== choices[0].position)].map(
      (c: any) => ({ position: c.position, pile: c.pile, times: 1 }),
    );
    const params = recruit
      ? { kind: 'recruit', city: city.position, units: { infantry: 2 }, replaced: [], ballcourts: true }
      : { kind: 'collect', city: city.position, selections, variant: 'Collect', ballcourts: true };
    const offer = query(g, params);
    let after = move(g, offer.action);
    const next = after.players[seat(g)];
    assert.equal(next.resources.mood_tokens ?? 0, 0);
    assert.equal(next.resources.culture_tokens, 2);
    assert.equal(after.actions_left, g.actions_left - 1);
    assert.equal(next.cities[0].activations, 1);
    if (recruit) {
      assert.equal(next.units.length, p.units.length + 2);
      assert.equal(next.resources.food, 1);
      assert.equal(next.resources.ore, 1);
    } else {
      for (const resource of ['food', 'wood', 'ore'])
        assert.equal(next.resources[resource], p.resources[resource] + (offer.total[resource] ?? 0));
    }
    city.city_pieces.wonders = [];
    assert.throws(() => query(g, params));
    assert.throws(() => move(g, offer.action));
    city.city_pieces.wonders = ['Colosseum'];
    p.resources.culture_tokens = 0;
    assert.throws(() => query(g, params));
    assert.throws(() => move(g, offer.action));
  }
});
