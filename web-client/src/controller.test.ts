import { eventNotices } from './event-notices.ts';
import { ViewerEmitter, attachChat } from '@boardgamers/protocol/viewer';
import { installChatStateCompatibility } from './chat-state-compat.ts';
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';
import { readFileSync } from 'node:fs';
import { build } from 'esbuild';
import type { Controller as ControllerType } from './controller';
import type { Session } from './types';
import { explorationPreview } from './exploration-preview.ts';
import { contextualCards, activeCollectionCard } from './contextual-cards.ts';
import { requiredRecruitDiscards } from './recruit-discards.ts';
import { happinessPreview, happinessCities } from './happiness.ts';
import { hydrateBoardFrames } from './board-history.ts';
import { frameDetails } from './playback.ts';
import { frameResources } from './resource-playback.ts';
import { activeInfluence, influenceKey } from './influence.ts';

const engine = createRequire(import.meta.url)('../.engine/server.js');
// Bundle the actual controller so Node can run its browser TypeScript imports.
// Only the WASM loader changes: the tests use the same engine's Node bridge.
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

function paymentController() {
  const sent: string[] = [];
  const preferences: { name: string; value: unknown }[] = [];
  const settings: { name: string; value: unknown }[] = [];
  let accept = true;
  let session: Session;
  const controller = new Controller(
    {
      move: (move: string) => {
        sent.push(move);
        return accept;
      },
      replaceLog: () => {},
      fetchState: () => {},
      setReplayInfo: () => {},
      clearReplayInfo: () => {},
      updateSetting: (name: string, value: unknown) => {
        settings.push({ name, value });
        return accept;
      },
      updatePreference: (name: string, value: unknown) => {
        preferences.push({ name, value });
        return true;
      },
    } as unknown as ControllerType['commands'],
    new URL('http://localhost/'),
  );
  const off = controller.session.subscribe((s) => {
    session = s;
  });
  return {
    controller,
    sent,
    preferences,
    settings,
    session: () => session,
    reject: () => {
      accept = false;
    },
    close: () => {
      off();
      controller.destroy();
    },
  };
}
const npcs = JSON.parse(await engine.init(2, [], {}, 'payment-fixtures', {})).players.slice(2);
const fixture = (name: string) => {
  const game = JSON.parse(
    readFileSync(new URL(`../../server/tests/test_games/${name}.json`, import.meta.url), 'utf8'),
  );
  for (const npc of npcs)
    if (!game.players.some((p: { civilization: string }) => p.civilization === npc.civilization))
      game.players.push({ ...npc, id: game.players.length });
  return JSON.stringify(game);
};

test('host unread reaches the chat button and clears on the next chat state', () => {
  const app = paymentController();
  try {
    installChatStateCompatibility();
    const emitter = new ViewerEmitter();
    const detachChat = attachChat(emitter, app.controller.chat);
    assert.equal(app.session().unread, 0);
    // Exercise the real downlink validator as well as ChatController; protocol
    // 0.11 would otherwise strip unread before the wrapper receives it.
    assert.equal(emitter.receive('chat:state', { canSend: true, unread: 2 }), true);
    assert.equal(app.session().unread, 2);
    emitter.receive('chat:state', { canSend: true, unread: 0 });
    assert.equal(app.session().unread, 0);
    emitter.receive('chat:state', { canSend: true, unread: 2 });
    emitter.receive('chat:state', { canSend: true });
    assert.equal(app.session().unread, 0);
    detachChat();
    emitter.destroy();
  } finally {
    app.close();
  }
});

test('chat badge uses the authoritative total and falls back only when the host omits unread', () => {
  const app = paymentController();
  try {
    const chat = app.controller.chat;
    chat.setState({ canSend: true, unread: 2 } as Parameters<typeof chat.setState>[0]);
    chat.append([{ _id: 'team-polish-primary', type: 'text', author: 'Ally', text: 'Hello', playerIndex: 1 }]);
    assert.equal(app.session().unread, 2, 'primary messages are already included in the host total');
    chat.setState({ canSend: true, unread: 0 } as Parameters<typeof chat.setState>[0]);
    assert.equal(app.session().unread, 0, 'authoritative zero clears even with locally unread messages');
    chat.setState({ canSend: true });
    assert.equal(app.session().unread, 1, 'older hosts fall back to primary unread IDs');
    // Simulate a protocol upgrade exposing the host total on snapshots.
    Object.assign(chat.snapshot, { unread: 4 });
    chat.setState({ canSend: true, unread: 2 } as Parameters<typeof chat.setState>[0]);
    assert.equal(app.session().unread, 4, 'native snapshot total takes precedence');
    Object.assign(chat.snapshot, { unread: 0 });
    chat.setState({ canSend: true, unread: 2 } as Parameters<typeof chat.setState>[0]);
    assert.equal(app.session().unread, 0, 'explicit snapshot zero also overrides the fallback');
  } finally {
    app.close();
  }
});

test('finishing movement from another snapshot clears its controls before selecting a city', async () => {
  const app = paymentController(),
    c = app.controller;
  try {
    const game = JSON.parse(fixture('movement/movement'));
    game.players[0].civilization = 'Maya';
    game.players[0].advances.push('Tactics');
    game.players[0].units = [{ id: 9, position: 'C2', unit_type: { Leader: 'Pakal' } }];
    game.players[0].recruited_leaders = ['Pakal'];
    game.players[0].cities.find((city: any) => city.position === 'C2').activations = 0;
    game.actions_left = 2;
    let raw = JSON.stringify(game);
    c.setPlayer(0);
    await c.load(engine.stripSecret(raw, 0));
    c.openUnits([9]);
    assert.equal(app.session().mode, 'settlers');
    assert.equal(app.session().unitPosition, 'C2');
    // No local pending flag: the move can finish in another tab or after reconnecting.
    raw = engine.tryMove(raw, JSON.stringify({ Movement: 'Stop' }), 0);
    await c.load(engine.stripSecret(raw, 0));
    assert.equal(app.session().mode, 'overview');
    assert.equal(app.session().unitPosition, null);
    assert.deepEqual(app.session().selectedUnits, []);
    assert.deepEqual(app.session().moveDestinations, []);
    c.selectTile('C2', { kind: 'city', player: 0 });
    assert.equal(app.session().mode, 'overview');
    assert.equal(app.session().tilePanel, true);
    assert.equal(app.session().city, 'C2');
    c.openCities('C2', 'build');
    assert.equal(app.session().mode, 'city');
    assert.deepEqual(app.sent, []);
  } finally {
    app.close();
  }
});

test('a new turn clears a previously opened movement panel', async () => {
  const app = paymentController(),
    c = app.controller;
  try {
    const game = JSON.parse(fixture('movement/movement'));
    game.state = 'Playing';
    game.players[0].advances.push('Tactics');
    c.setPlayer(0);
    await c.load(engine.stripSecret(JSON.stringify(game), 0));
    c.openUnits([0]);
    game.round += 1;
    await c.load(engine.stripSecret(JSON.stringify(game), 0));
    assert.equal(app.session().mode, 'overview');
    assert.deepEqual(app.session().selectedUnits, []);
    c.selectTile('C2');
    assert.equal(app.session().tilePanel, true);
  } finally {
    app.close();
  }
});

test('movement origins and next group select the whole compatible group without submitting', async () => {
  const app = paymentController(),
    c = app.controller;
  try {
    const g = JSON.parse(fixture('movement/movement'));
    g.players[0].advances.push('Tactics');
    g.players[0].units.push({ id: 8, position: 'B2', unit_type: 'Settler' });
    g.players[0].next_unit_id = 9;
    c.setPlayer(0);
    await c.load(engine.stripSecret(JSON.stringify(g), 0));
    c.patch({ focus: 'C2', selectedUnits: [] });
    c.openSettlers();
    assert.deepEqual(app.session().selectedUnits, [0, 1, 2, 3, 5, 6, 7]);
    c.focusUnitPosition('B2');
    assert.deepEqual(app.session().selectedUnits, [4, 8]);
    c.selectUnits([4]);
    assert.deepEqual(app.session().selectedUnits, [4], 'individual deselection still works');
    c.selectTile('B2');
    assert.deepEqual(app.session().selectedUnits, [4, 8], 'selecting the same origin reselects everyone');
    c.selectUnits([]);
    c.selectTile('C2', { kind: 'unit', player: 0, unit: 0 });
    assert.deepEqual(app.session().selectedUnits, [0, 1, 2, 3, 5, 6, 7]);
    c.patch({ pending: true });
    c.focusUnitPosition('B2');
    assert.equal(app.session().unitPosition, 'C2');
    assert.deepEqual(app.sent, []);
  } finally {
    app.close();
  }
});

test('movement group defaults exclude blocked units and keep ship passengers aboard', async () => {
  const app = paymentController(),
    c = app.controller;
  try {
    const g = JSON.parse(fixture('movement/movement'));
    g.players[0].advances.push('Tactics');
    g.state.Movement.moved_units = [0];
    g.players[0].units.push(
      { id: 8, position: 'C3', unit_type: 'Ship' },
      { id: 9, position: 'C3', unit_type: 'Infantry', carrier_id: 8 },
      { id: 10, position: 'C3', unit_type: 'Ship' },
    );
    g.players[0].next_unit_id = 11;
    c.setPlayer(0);
    await c.load(engine.stripSecret(JSON.stringify(g), 0));
    c.openUnits([]);
    c.focusUnitPosition('C2');
    assert.deepEqual(app.session().selectedUnits, [1, 2, 3, 5, 6, 7]);
    c.focusUnitPosition('C3');
    assert.deepEqual(app.session().selectedUnits, [8, 10, 9]);
    assert.deepEqual(app.sent, []);
  } finally {
    app.close();
  }
});

test('clicking another movable group switches selection, while legal destinations keep their move', async () => {
  const app = paymentController(),
    c = app.controller;
  try {
    const g = JSON.parse(fixture('movement/movement'));
    g.players[0].advances.push('Tactics');
    g.map.tiles.push(['E2', 'Fertile'], ['E3', 'Fertile']);
    g.players[0].units.push({ id: 8, position: 'E2', unit_type: 'Infantry' });
    g.players[0].next_unit_id = 9;
    c.setPlayer(0);
    await c.load(engine.stripSecret(JSON.stringify(g), 0));
    c.openUnits([4]);
    assert.ok(app.session().moveDestinations.some((d) => d.position === 'C2'));
    assert.ok(!app.session().moveDestinations.some((d) => d.position === 'E2'));
    c.selectTile('E2', { kind: 'unit', player: 0, unit: 8 });
    assert.deepEqual(app.session().selectedUnits, [8], 'Not a destination: select its own units instead');
    assert.equal(app.session().unitPosition, 'E2');
    assert.equal(app.session().mode, 'settlers');
    assert.ok(app.session().moveDestinations.length, 'The new group shows its own destinations');
    c.selectTile('B2');
    assert.deepEqual(app.session().selectedUnits, [4]);
    c.selectTile('C2', { kind: 'units', player: 0 });
    assert.equal(
      app.session().view!.units!.find((u) => u.id === 4)!.position,
      'C2',
      'The legal destination moves the original group immediately',
    );
    assert.equal(app.sent.length, 1, 'clicking a legal destination submits the move immediately');
  } finally {
    app.close();
  }
});

test('ordinary moves submit immediately while attacks preview before a second click', async () => {
  for (const [ids, target] of [
    [[4], 'C2'],
    [[0, 1, 2, 3], 'C1'],
  ] as const) {
    const app = paymentController(),
      c = app.controller;
    try {
      const g = JSON.parse(fixture('movement/movement'));
      g.players[0].advances.push('Tactics');
      c.setPlayer(0);
      await c.load(engine.stripSecret(JSON.stringify(g), 0));
      c.setPreferences({ confirmMoves: true });
      c.openUnits([...ids]);
      const destination = app.session().moveDestinations.find((d) => d.position === target)!;
      assert.ok(destination);
      assert.deepEqual(app.sent, [], 'selecting units does not move them');
      c.selectTile(target);
      if (destination.attack) {
        assert.deepEqual(app.sent, [], 'battle destination is inspected before committing');
        assert.equal(app.session().moveTarget, target);
        c.selectUnits([...ids], target);
        c.selectTile(target);
        assert.deepEqual(app.sent, [], 'changing the group requires a fresh preview');
        c.selectTile(target);
      }
      assert.deepEqual(
        app.sent.map((m) => JSON.parse(m)),
        [destination.action],
      );
    } finally {
      app.close();
    }
  }
});

test('diplomatic attacks preview their cost before confirmation', async () => {
  const app = paymentController(),
    c = app.controller;
  try {
    const game = JSON.parse(fixture('movement/movement'));
    game.players[0].advances.push('Tactics');
    game.players[1].units = [];
    game.players[1].action_cards = [157];
    game.permanent_effects = [{ DiplomaticRelations: { active_player: 1, passive_player: 0 } }];
    c.setPlayer(0);
    await c.load(engine.stripSecret(JSON.stringify(game), 0));
    c.openUnits([0]);
    const destination = app.session().moveDestinations.find((d) => d.position === 'C1')!;
    assert.equal(destination.breaksDiplomacy, true);
    assert.deepEqual(destination.payment, { culture_tokens: 2 });
    c.selectTile('C1');
    assert.deepEqual(app.sent, [], 'preview does not pay or end diplomacy');
    c.selectTile('C1');
    assert.deepEqual(
      app.sent.map((m) => JSON.parse(m)),
      [destination.action],
    );
  } finally {
    app.close();
  }
});

test('action entry points default to available free collection and happiness variants', async () => {
  const app = paymentController(),
    c = app.controller;
  try {
    c.setPlayer(0);
    await c.load(engine.stripSecret(fixture('advances/collect_free_economy'), 0));
    c.beginCollect();
    const economy = app.session().view!.collectActions!.find((offer) => offer.name === 'Free Economy')!;
    assert.deepEqual(app.session().collectVariant, economy.value);
    c.patch({
      view: {
        ...app.session().view!,
        collectActions: app.session().view!.collectActions!.filter((offer) => !offer.free),
      },
    });
    c.beginCollect();
    assert.deepEqual(app.session().collectVariant, app.session().view!.collectActions![0].value);
    await c.load(engine.stripSecret(fixture('advances/increase_happiness_voting'), 0));
    c.beginHappiness();
    assert.equal(app.session().view!.happinessActions![app.session().happinessVariant!].name, 'Voting');
    const city = app.session().view!.cities.find((city) => city.mood !== 'Happy')!.position;
    c.openCities(city, 'happiness');
    assert.equal(app.session().view!.happinessActions![app.session().happinessVariant!].name, 'Voting');
    c.switchHappinessVariant(0);
    assert.equal(app.session().happinessVariant, 0, 'explicit paid selection is retained');
    c.patch({
      view: {
        ...app.session().view!,
        happinessActions: app.session().view!.happinessActions!.filter((offer) => !offer.free),
      },
    });
    c.beginHappiness();
    assert.equal(app.session().happinessVariant, 0);
    assert.deepEqual(app.sent, [], 'opening an action never submits it');
  } finally {
    app.close();
  }
});
test('map happiness selects multiple cities, preserves them across variants, and confirms together', async () => {
  const app = paymentController(),
    c = app.controller;
  try {
    const raw = fixture('advances/increase_happiness_voting');
    c.setPlayer(0);
    await c.load(engine.stripSecret(raw, 0));
    c.beginHappiness('C2', false);
    assert.equal(app.session().mode, 'happiness');
    assert.deepEqual(app.session().happinessSteps, { C2: 1 });
    assert(!happinessCities(app.session()).includes('A1'), 'happy cities are not targets');
    c.selectTile('A1');
    c.selectTile('C1'); // Another player's city.
    assert.deepEqual(app.session().happinessSteps, { C2: 1 });
    c.selectTile('B3', { kind: 'unit', player: 0, unit: 3 });
    c.setHappinessCity('C2', 2);
    assert.deepEqual(app.session().happinessSteps, { C2: 2, B3: 1 });
    const quote = () => happinessPreview(app.session(), (input) => c.query(input));
    assert.deepEqual(quote().payment, { mood_tokens: 7 });
    const voting = app.session().view!.happinessActions!.findIndex((v) => v.name === 'Voting');
    assert(voting >= 0);
    c.switchHappinessVariant(voting);
    assert.deepEqual(app.session().happinessSteps, { C2: 2, B3: 1 });
    assert.deepEqual(quote().payment, { mood_tokens: 8 });
    c.selectTile('B3');
    assert.deepEqual(app.session().happinessSteps, { C2: 2 });
    c.selectTile('B3');
    c.patch({ pending: true });
    c.selectTile('C2');
    assert.deepEqual(app.session().happinessSteps, { C2: 2, B3: 1 });
    c.patch({ pending: false });
    await c.load(engine.stripSecret(raw, 0));
    assert.deepEqual(
      app.session().happinessSteps,
      { C2: 2, B3: 1 },
      'duplicate snapshots preserve selections',
    );
    assert.equal(app.sent.length, 0, 'map choices do not submit actions');
    c.submit(quote().action!);
    const after = engine.tryMove(raw, app.sent[0], 0);
    const game = JSON.parse(after);
    assert.equal(game.players[0].cities.find((city: any) => city.position === 'C2').mood_state, 'Happy');
    assert.equal(game.players[0].cities.find((city: any) => city.position === 'B3').mood_state, 'Neutral');
    assert.equal(game.players[0].resources.mood_tokens, 1);
    assert.equal(game.actions_left, JSON.parse(raw).actions_left, 'Voting remains a free action');
    await c.load(engine.stripSecret(after, 0));
    assert.deepEqual(app.session().happinessSteps, {});
    assert.equal(app.session().mode, 'overview');
  } finally {
    app.close();
  }
});

test('map happiness keeps Lawgiver distinct and blocks unaffordable selections', async () => {
  const app = paymentController(),
    c = app.controller;
  try {
    const game = JSON.parse(fixture('advances/increase_happiness_voting'));
    const p = game.players[0];
    p.civilization = 'Babylonia';
    p.units = [{ id: 1, position: 'C2', unit_type: { Leader: 'Hammurabi' } }];
    p.resources = { mood_tokens: 1, culture_tokens: 1 };
    c.setPlayer(0);
    await c.load(engine.stripSecret(JSON.stringify(game), 0));
    c.beginHappiness(undefined, false);
    c.selectTile('C2');
    assert.deepEqual(app.session().happinessSteps, { C2: 2 });
    assert.equal(app.session().happinessLawgiver, 'C2');
    c.selectTile('B3');
    assert.deepEqual(app.session().happinessSteps, { C2: 2, B3: 1 });
    c.selectTile('B1');
    assert.deepEqual(app.session().happinessSteps, { C2: 2, B3: 1 });
    const quoted = happinessPreview(app.session(), (input) => c.query(input));
    assert.deepEqual(quoted.payment, { culture_tokens: 1, mood_tokens: 1 });
    assert(quoted.action);
    c.selectTile('C2');
    assert.equal(app.session().happinessLawgiver, null);
    assert.deepEqual(app.session().happinessSteps, { B3: 1 });
    c.setPlayer(1);
    assert.deepEqual(app.session().happinessSteps, {});
    assert.equal(app.sent.length, 0);
  } finally {
    app.close();
  }
});

test('recruitment asks for only the missing pieces, clears stale discards and pays the full cost', async () => {
  const app = paymentController(),
    c = app.controller;
  try {
    const game = JSON.parse(await engine.init(2, [], {}, 'recruit-discards', {}));
    const seat = game.current_player_index,
      p = game.players[seat],
      city = p.cities[0].position;
    const initialView = JSON.parse(engine.webView(engine.stripSecret(JSON.stringify(game), seat), seat));
    const limit = initialView.cityActions[0].recruits.find(
      (r: { type: string }) => r.type === 'Settler',
    ).limit;
    p.resources = { food: 7, ore: 7, mood_tokens: 7, culture_tokens: 7 };
    p.units = Array.from({ length: limit - 1 }, (_, id) => ({ id, position: city, unit_type: 'Settler' }));
    p.units.push({ id: 50, position: city, unit_type: 'Infantry' });
    p.next_unit_id = 51;
    const raw = JSON.stringify(game);
    c.setPlayer(seat);
    await c.load(engine.stripSecret(raw, seat));
    c.openCities(city, 'recruit');
    c.setRecruits({ settlers: 1 });
    assert.deepEqual(requiredRecruitDiscards(app.session().view, city, app.session().recruits), []);
    assert.ok(app.session().recruitPreview);
    c.setRecruits({ settlers: 2 });
    const groups = requiredRecruitDiscards(app.session().view, city, app.session().recruits);
    assert.deepEqual(
      groups.map((g) => [g.type, g.count]),
      [['Settler', 1]],
    );
    assert.ok(groups[0].units.every((u) => u.type === 'Settler'));
    assert.equal(app.session().recruitPreview, null);
    assert.equal(app.session().error, '', 'the inline choice replaces an Invalid replacement error');
    c.toggleRecruitDiscard(50);
    assert.deepEqual(app.session().replacements, [], 'unrelated types cannot be discarded');
    c.toggleRecruitDiscard(0);
    assert.ok(app.session().recruitPreview);
    c.toggleRecruitDiscard(1);
    assert.deepEqual(app.session().replacements, [0], 'cannot discard more than necessary');
    c.setRecruits({ settlers: 1 });
    assert.deepEqual(app.session().replacements, []);
    assert.ok(app.session().recruitPreview);
    c.setRecruits({ settlers: 2 });
    assert.equal(app.session().recruitPreview, null);
    c.toggleRecruitDiscard(1);
    c.setRecruits({});
    assert.deepEqual(app.session().replacements, []);
    c.setRecruits({ settlers: 2 });
    c.toggleRecruitDiscard(0);
    assert.deepEqual(app.sent, [], 'selecting a discard does not submit recruitment');
    c.submit(app.session().recruitPreview!.action);
    const after = JSON.parse(engine.tryMove(raw, app.sent[0], seat));
    assert.equal(after.players[seat].resources.food, 3, 'both new settlers cost food');
    assert.equal(
      after.players[seat].units.filter((u: { unit_type: string }) => u.unit_type === 'Settler').length,
      limit,
    );
    assert.ok(!after.players[seat].units.some((u: { id: number }) => u.id === 0));
  } finally {
    app.close();
  }
});

test('Carthage recruitment rejects allied pirate replacement clicks and preserves the normal ship supply', async () => {
  const app = paymentController(),
    c = app.controller;
  try {
    const game = JSON.parse(fixture('combat/recruit_combat'));
    const p = game.players[0];
    p.civilization = 'Carthage';
    p.special_advances = ['PirateAllies'];
    p.cities.find((city: any) => city.position === 'C2').activations = 0;
    for (const other of game.players.slice(1)) other.units = [];
    p.units = Array.from({ length: 4 }, (_, id) => ({ id, position: 'C3', unit_type: 'Ship' }));
    p.units.push({ id: 10, position: 'C4', unit_type: 'Ship', pirate: true });
    p.next_unit_id = 11;
    const raw = JSON.stringify(game);
    c.setPlayer(0);
    await c.load(engine.stripSecret(raw, 0));
    c.openCities('C2', 'recruit');
    c.setRecruits({ ships: 1 });
    const groups = requiredRecruitDiscards(app.session().view, 'C2', app.session().recruits);
    assert.deepEqual(groups.map(group => [group.type, group.count]), [['Ship', 1]]);
    assert.deepEqual(groups[0].units.map(unit => unit.id), [0, 1, 2, 3]);
    c.toggleRecruitDiscard(10);
    assert.deepEqual(app.session().replacements, [], 'allied pirates cannot refill the ordinary ship supply');
    assert.equal(app.session().recruitPreview, null);
    assert.equal(app.session().error, '');
    // Also scrub a stale selection restored from an older client state.
    c.session.update(session => ({ ...session, replacements: [10] }));
    c.setRecruits({ ships: 1 });
    assert.deepEqual(app.session().replacements, []);
    assert.equal(app.session().recruitPreview, null);
    c.toggleRecruitDiscard(0);
    assert.deepEqual(app.session().replacements, [0]);
    assert.ok(app.session().recruitPreview?.action, app.session().error);
    assert.deepEqual(app.sent, [], 'replacement selection alone does not submit recruitment');
    c.submit(app.session().recruitPreview!.action);
    const after = JSON.parse(engine.tryMove(raw, app.sent[0], 0));
    assert.equal(after.players[0].units.filter((unit: any) => unit.unit_type === 'Ship' && !unit.pirate).length, 4);
    assert.ok(after.players[0].units.some((unit: any) => unit.id === 10 && unit.pirate));
    assert.ok(!after.players[0].units.some((unit: any) => unit.id === 0));
  } finally {
    app.close();
  }
});

test('selecting a new leader accounts for the current one without asking for unrelated discards', async () => {
  const app = paymentController(),
    c = app.controller;
  try {
    let raw = await engine.init(2, [], {}, 'recruit-leader-discard', {});
    const game = JSON.parse(raw),
      seat = game.current_player_index,
      p = game.players[seat],
      city = p.cities[0].position;
    p.resources = { food: 7, ore: 7, mood_tokens: 7, culture_tokens: 7 };
    raw = JSON.stringify(game);
    c.setPlayer(seat);
    await c.load(engine.stripSecret(raw, seat));
    c.openCities(city, 'recruit');
    const first = app.session().view!.cityActions[0].leaders![0].id;
    c.setRecruits({ leader: first });
    assert.deepEqual(app.session().replacements, []);
    raw = engine.tryMove(raw, JSON.stringify(app.session().recruitPreview!.action), seat);
    await c.load(engine.stripSecret(raw, seat));
    c.openCities(city, 'recruit');
    const existing = app.session().view!.units!.find((u) => typeof u.type === 'object')!;
    const next = app.session().view!.cityActions[0].leaders!.find((leader) => !leader.reason)!.id;
    c.setRecruits({ leader: next });
    assert.deepEqual(app.session().replacements, [existing.id]);
    assert.ok(app.session().recruitPreview);
    assert.deepEqual(requiredRecruitDiscards(app.session().view, city, app.session().recruits), []);
    assert.deepEqual(app.sent, []);
    c.setRecruits({ infantry: 1 });
    assert.deepEqual(app.session().replacements, []);
    assert.ok(app.session().recruitPreview);
  } finally {
    app.close();
  }
});

test('inspecting journal research keeps the current decision, selection, seat and preferences', async () => {
  const app = paymentController(),
    c = app.controller;
  try {
    c.setPlayer(0);
    const raw = await engine.init(2, [], {}, 'journal-research-reference', {});
    await c.load(engine.stripSecret(raw, 0));
    c.patch({ mode: 'collect', activityOpen: true, selectedAdvance: 'Storage', availableOnly: true });
    const before = app.session();
    const view = c.researchReferenceView(1)!;
    assert.equal(view.advances.length, 48);
    assert.ok(view.advances.some((a) => a.id === 'PublicEducation'));
    assert.equal(app.session(), before);
    assert.deepEqual(app.sent, []);
    assert.deepEqual(app.preferences, []);
  } finally {
    app.close();
  }
});

test('spectator references and submit stay public and read-only without querying a player view', async () => {
  const app = paymentController(), c = app.controller;
  try {
    const raw = fixture('movement/movement');
    await c.load(engine.stripSecret(raw, undefined));
    const before = app.session();
    assert.equal(before.seat, undefined);
    // Trap any attempt to generate a participant view or execute a move.
    const bridge = (c as any).engine;
    (c as any).engine = new Proxy(bridge, {
      get(target, key) {
        if (['webView', 'webQuery', 'tryMove'].includes(String(key)))
          return () => { throw new Error(`Unexpected spectator call: ${String(key)}`); };
        return target[key];
      },
    });
    assert.equal(c.researchReferenceView(), before.view);
    assert.equal(c.researchReferenceView(0), before.view);
    assert.equal(c.researchReferenceView(1), before.view);
    assert.throws(() => c.query({ kind: 'happiness' }), /Choose a player/);
    for (const move of ['Undo', 'Redo', { Playing: 'EndTurn' }, { Response: { SelectPositions: [] } }])
      c.submit(move);
    assert.equal(app.session(), before);
    assert.deepEqual(app.sent, []);
    assert.deepEqual(app.preferences, []);
  } finally { app.close(); }
});

test('Mass Production from Collect adds two tiles and keeps the chosen city, tiles and Free Economy', async () => {
  const app = paymentController(),
    c = app.controller;
  try {
    const game = JSON.parse(fixture('advances/collect_free_economy'));
    game.players[0].action_cards = [29, 19];
    let raw = JSON.stringify(game);
    c.setPlayer(0);
    await c.load(engine.stripSecret(raw, 0));
    c.beginCollect();
    const economy = app.session().view!.collectActions!.find((a) => a.name === 'Free Economy')!;
    c.switchCollectVariant(economy.value);
    const city = app.session().view!.cities.find((city) => city.position === app.session().city)!;
    c.toggleChoice(city.choices[0]);
    const selection = structuredClone(app.session().selection);
    assert.ok(contextualCards(app.session().view, 'collect').some((o) => o.card.name === 'Mass Production'));
    c.playContextualCard(29, 'collect');
    c.playContextualCard(29, 'collect');
    assert.equal(app.sent.length, 1, 'a card cannot be sent twice');
    c.setPlayer(0);
    await c.load(engine.stripSecret(raw, 0));
    assert.deepEqual(app.session().selection, selection, 'unchanged snapshots keep the local choices');
    raw = engine.tryMove(raw, app.sent[0], 0);
    await c.load(engine.stripSecret(raw, 0));
    assert.equal(app.session().mode, 'collect');
    assert.equal(app.session().city, city.position);
    assert.deepEqual(app.session().selection, selection);
    assert.deepEqual(app.session().collectVariant, economy.value);
    assert.ok(app.session().preview?.action);
    assert.equal(
      app.session().view!.cities.find((c) => c.position === city.position)!.capacity,
      city.capacity + 2,
    );
    assert.equal(activeCollectionCard(app.session().game), 'Mass Production · +2 tiles');
    assert.deepEqual(
      contextualCards(app.session().view, 'collect'),
      [],
      'Production Focus cannot stack with Mass Production',
    );
    c.collect();
    raw = engine.tryMove(raw, app.sent[1], 0);
    await c.load(engine.stripSecret(raw, 0));
    // The displayed Free Economy fee may be a separate engine continuation.
    if (app.sent.length > 2) raw = engine.tryMove(raw, app.sent[2], 0);
    assert.equal(activeCollectionCard(JSON.parse(raw)), null, 'boost is consumed by collection');
  } finally {
    app.close();
  }
});

test('a rejected contextual card leaves the collection draft intact', async () => {
  const app = paymentController(),
    c = app.controller;
  try {
    const game = JSON.parse(fixture('advances/collect_free_economy'));
    game.players[0].action_cards = [19];
    c.setPlayer(0);
    await c.load(engine.stripSecret(JSON.stringify(game), 0));
    c.beginCollect();
    c.toggleChoice(
      app.session().view!.cities.find((city) => city.position === app.session().city)!.choices[0],
    );
    const selection = structuredClone(app.session().selection);
    app.reject();
    c.playContextualCard(19, 'collect');
    assert.equal(app.session().pending, false);
    assert.equal(app.session().mode, 'collect');
    assert.deepEqual(app.session().selection, selection);
    assert.ok(app.session().error);
  } finally {
    app.close();
  }
});

test('research card shortcut keeps the card’s advance choice instead of returning to normal research', async () => {
  const app = paymentController(),
    c = app.controller;
  try {
    const game = JSON.parse(await engine.init(2, [], { civilization: 'Random' }, 'contextual-research', {}));
    const seat = game.current_player_index;
    game.players[seat].action_cards = [1];
    game.players[seat].resources.culture_tokens = 2;
    let raw = JSON.stringify(game);
    c.setPlayer(seat);
    await c.load(engine.stripSecret(raw, seat));
    c.patch({ mode: 'research' });
    c.playContextualCard(1, 'research');
    raw = engine.tryMove(raw, app.sent[0], seat);
    await c.load(engine.stripSecret(raw, seat));
    if (app.sent.length > 1) {
      raw = engine.tryMove(raw, app.sent[1], seat);
      await c.load(engine.stripSecret(raw, seat));
    }
    assert.equal(app.session().mode, 'research');
    assert.equal(app.session().view!.decision!.advanceSelection, true);
    assert.equal(app.session().view!.decision!.advanceMode, 'free');
    assert.deepEqual(contextualCards(app.session().view, 'research'), []);
  } finally {
    app.close();
  }
});

async function victoriousDefender() {
  const game = JSON.parse(await engine.init(2, [], {}, 'after-battle-cards', {}));
  const seat = game.current_player_index;
  const player = game.players[seat];
  player.action_cards = [11, 5]; // Great Ideas and Hero General
  player.resources.ideas = 0;
  player.cities[0].mood_state = 'Neutral';
  game.actions_left = 0; // Both are free actions, even after the last main action.
  const turn = game.log.at(-1).rounds.at(-1).turns.at(-1);
  const stats = {
    round: 1,
    battleground: 'Land',
    attacker: { position: 'B2', player: 2, present: { infantry: 1 }, losses: { infantry: 1 } },
    defender: { position: player.cities[0].position, player: seat, present: { infantry: 2 } },
    result: 'DefenderWins',
  };
  turn.actions = [{ action: 'StartTurn', player: seat, combat_stats: stats }];
  game.log_index = 1;
  return { game, seat, stats, turn };
}

test('post-battle cards are suggested for a barbarian defensive victory and stay optional', async () => {
  const app = paymentController(),
    c = app.controller;
  try {
    const { game, seat } = await victoriousDefender();
    let raw = JSON.stringify(game);
    c.setPlayer(seat);
    await c.load(engine.stripSecret(raw, seat));
    assert.deepEqual(
      contextualCards(app.session().view, 'after-battle').map((o) => o.card.name),
      ['Great Ideas', 'Hero General'],
    );
    assert.deepEqual(app.sent, [], 'a suggestion must not play or discard the card automatically');
    c.playContextualCard(11, 'after-battle');
    c.playContextualCard(11, 'after-battle');
    assert.equal(app.sent.length, 1);
    raw = engine.tryMove(raw, app.sent[0], seat);
    await c.load(engine.stripSecret(raw, seat));
    assert.equal(JSON.parse(raw).players[seat].resources.ideas, 2);
    assert.equal(JSON.parse(raw).actions_left, 0);
    assert.ok(!contextualCards(app.session().view, 'after-battle').some((o) => o.card.id === 11));
  } finally {
    app.close();
  }
});

test('post-battle suggestions follow engine eligibility, turn timing and undo', async () => {
  const original = await victoriousDefender();
  const offers = (game: typeof original.game, seat: number | undefined = original.seat) =>
    contextualCards(
      JSON.parse(engine.webView(engine.stripSecret(JSON.stringify(game), seat), seat)),
      'after-battle',
    );
  for (const [label, mutate] of [
    [
      'loss',
      (g: typeof original.game) => {
        g.log.at(-1).rounds.at(-1).turns.at(-1).actions[0].combat_stats.result = 'AttackerWins';
      },
    ],
    [
      'draw',
      (g: typeof original.game) => {
        g.log.at(-1).rounds.at(-1).turns.at(-1).actions[0].combat_stats.result = 'Draw';
      },
    ],
    [
      'naval battle',
      (g: typeof original.game) => {
        g.log.at(-1).rounds.at(-1).turns.at(-1).actions[0].combat_stats.battleground = 'Sea';
      },
    ],
    [
      'unfinished Move action',
      (g: typeof original.game) => {
        g.state = { Movement: { movement_actions_left: 1 } };
      },
    ],
    [
      'undone battle',
      (g: typeof original.game) => {
        g.log_index = 0;
      },
    ],
    [
      'previous turn',
      (g: typeof original.game) => {
        g.log
          .at(-1)
          .rounds.at(-1)
          .turns.push({ turn_type: { Player: original.seat } });
        g.log_index = 0;
      },
    ],
    [
      'opponent’s turn',
      (g: typeof original.game) => {
        g.current_player_index = 1 - original.seat;
      },
    ],
    [
      'another player’s victory',
      (g: typeof original.game) => {
        g.log.at(-1).rounds.at(-1).turns.at(-1).actions[0].combat_stats.defender.player = 1 - original.seat;
      },
    ],
  ] as const) {
    const game = structuredClone(original.game);
    mutate(game);
    assert.deepEqual(offers(game), [], label);
  }
  const full = structuredClone(original.game);
  full.players[original.seat].resources.ideas = full.players[original.seat].resource_limit.ideas;
  assert.ok(!offers(full).some((o) => o.card.name === 'Great Ideas'), 'no suggestion at the ideas limit');
  const spectator = JSON.parse(engine.webView(engine.stripSecret(JSON.stringify(original.game))));
  assert.deepEqual(contextualCards(spectator, 'after-battle'), []);
});

test('Free Economy pays the displayed fee once, with no second click or duplicate snapshot submission', async () => {
  const app = paymentController(),
    c = app.controller;
  let state = fixture('advances/collect_free_economy');
  try {
    c.setPlayer(0);
    await c.load(engine.stripSecret(state, 0));
    const fee = app.session().view!.collectActions!.find((a) => a.name === 'Free Economy')!;
    c.beginCollect(undefined, true);
    assert.deepEqual(app.session().collectVariant, fee.value);
    c.toggleChoice(
      app.session().view!.cities.find((city) => city.position === app.session().city)!.choices[0],
    );
    assert.ok(app.session().preview);
    const before = JSON.parse(state);
    c.collect();
    // Even the first recorded move and its already accepted fee predict locally.
    assert.equal(app.sent.length, 1);
    assert.equal(app.session().pending, false);
    await c.load(engine.stripSecret(state, 0));
    assert.equal(app.sent.length, 1);
    state = engine.tryMove(state, app.sent[0], 0);
    await c.load(engine.stripSecret(state, 0));
    assert.equal(app.sent.length, 2);
    // The automatic fee is shown as paid immediately.
    assert.equal(app.session().pending, false);
    assert.equal(app.session().automaticPayment, false);
    assert.equal(
      app.session().game!.players[0].resources!.mood_tokens,
      before.players[0].resources.mood_tokens - 1,
    );
    assert.deepEqual(JSON.parse(app.sent[1]), { Response: { Payment: [{ mood_tokens: 1 }] } });
    await c.load(engine.stripSecret(state, 0));
    assert.equal(app.sent.length, 2);
    state = engine.tryMove(state, app.sent[1], 0);
    await c.load(engine.stripSecret(state, 0));
    assert.equal(app.sent.length, 2);
    assert.equal(app.session().automaticPayment, false);
    assert.equal(app.session().pending, false);
    assert.equal(
      JSON.parse(state).players[0].resources.mood_tokens,
      before.players[0].resources.mood_tokens - 1,
    );
    assert.equal(JSON.parse(state).actions_left, before.actions_left);
  } finally {
    app.close();
  }
});

test('Advance pays the quoted culture and opens research without a payment click', async () => {
  const app = paymentController(),
    c = app.controller;
  const game = JSON.parse(fixture('action_cards/spy'));
  game.players[0].action_cards = [1];
  let state = JSON.stringify(game);
  try {
    c.setPlayer(0);
    await c.load(engine.stripSecret(state, 0));
    const card = app.session().view!.actionCards!.find((card) => card.id === 1)!;
    c.submit(card.action!, card.cost);
    assert.equal(app.session().view!.decision!.advanceSelection, true);
    assert.equal(app.session().pending, false);
    assert.equal(app.sent.length, 1);
    state = engine.tryMove(state, app.sent[0], 0);
    await c.load(engine.stripSecret(state, 0));
    assert.equal(app.sent.length, 2);
    assert.deepEqual(JSON.parse(app.sent[1]), { Response: { Payment: [{ culture_tokens: 1 }] } });
    assert.equal(app.session().view!.decision!.advanceSelection, true);
    state = engine.tryMove(state, app.sent[1], 0);
    await c.load(engine.stripSecret(state, 0));
    assert.equal(app.sent.length, 2);
    assert.equal(app.session().view!.decision!.advanceSelection, true);
  } finally {
    app.close();
  }
});

test('only an accepted matching quote continues payment, and a send failure restores the controls', async () => {
  for (const mode of ['unquoted', 'changed', 'reconnect', 'rejected']) {
    const app = paymentController(),
      c = app.controller;
    let state = fixture('action_cards/spy');
    try {
      c.setPlayer(0);
      await c.load(engine.stripSecret(state, 0));
      const card = app.session().view!.actionCards!.find((card) => card.id === 7)!;
      if (mode !== 'reconnect')
        c.submit(
          card.action!,
          mode === 'unquoted' ? undefined : mode === 'changed' ? { culture_tokens: 2 } : card.cost,
        );
      if (mode === 'rejected') app.reject();
      state = engine.tryMove(state, JSON.stringify(card.action), 0);
      await c.load(engine.stripSecret(state, 0));
      assert.equal(app.sent.length, mode === 'rejected' ? 2 : mode === 'reconnect' ? 0 : 1);
      assert.equal(app.session().automaticPayment, false);
      assert.equal(app.session().pending, false);
      assert.equal(app.session().view!.decision!.name, 'Pay for action');
      if (mode === 'rejected') assert.match(app.session().error, /could not be sent/);
    } finally {
      app.close();
    }
  }
});

test('Sun Tzu still offers mood or culture when both payments are possible', async () => {
  const app = paymentController(),
    c = app.controller;
  try {
    let state = await engine.init(2, [], { civilization: 'ChooseCivilization' }, 'sun-tzu-payment', {});
    for (const civilization of ['China', 'Rome'])
      state = engine.tryMove(
        state,
        JSON.stringify({ ChooseCivilization: civilization }),
        engine.currentPlayer(state),
      );
    const game = JSON.parse(state),
      seat = engine.currentPlayer(state),
      player = game.players[seat];
    player.units.push({ id: 99, unit_type: { Leader: 'SunTzu' }, position: player.cities[0].position });
    player.resources.mood_tokens = 1;
    player.resources.culture_tokens = 1;
    state = JSON.stringify(game);
    c.setPlayer(seat);
    await c.load(engine.stripSecret(state, seat));
    const ability = app.session().view!.specialActions!.find((a) => a.name === 'The Art of War')!;
    c.submit(ability.action, ability.cost);
    state = engine.tryMove(state, app.sent[0], seat);
    await c.load(engine.stripSecret(state, seat));
    assert.equal(app.sent.length, 1);
    assert.equal(app.session().automaticPayment, false);
    assert.equal(app.session().pending, false);
    assert.equal(app.session().view!.decision!.fields[0].choices!.length, 2);
    assert.equal(JSON.parse(state).players[seat].resources.mood_tokens, 1);
    assert.equal(JSON.parse(state).players[seat].resources.culture_tokens, 1);
  } finally {
    app.close();
  }
});

test('Expansion keeps its new settler and destination selected across repeated platform metadata and snapshots', async () => {
  let submitted = '';
  const controller = new Controller(
    {
      move: (move: string) => {
        submitted = move;
        return true;
      },
      replaceLog: () => {},
      fetchState: () => {},
    } as unknown as ControllerType['commands'],
    new URL('http://localhost/'),
  );
  let session: Session;
  const off = controller.session.subscribe((s) => {
    session = s;
  });
  try {
    const raw = JSON.parse(
      await engine.init(2, [], { civilization: 'Random' }, 'clash-preview-20260927', {}),
    );
    const seat = engine.currentPlayer(JSON.stringify(raw));
    raw.players[seat].civilization = 'China';
    raw.players[seat].advances.push('Husbandry');
    raw.players[seat].special_advances = ['Expansion'];
    let state = JSON.stringify(raw);
    const load = () => controller.load(engine.stripSecret(state, seat));
    controller.setPlayer(seat);
    await load();
    const city = session!.city!;
    const oldIds = session!.view!.units!.map((u) => u.id);
    controller.openCities(city, 'recruit');
    controller.setRecruits({ settlers: 1 });
    assert.ok(session!.recruitPreview?.action);
    controller.submit(session!.recruitPreview!.action);
    state = engine.tryMove(state, submitted, seat);
    await load();
    const newSettler = session!.view!.units!.find((u) => !oldIds.includes(u.id))!;
    assert.equal(session!.mode, 'settlers');
    assert.deepEqual(session!.selectedUnits, [newSettler.id]);
    assert.ok(session!.moveDestinations.length);
    const target = session!.moveDestinations[0].position;
    controller.selectUnits([newSettler.id], target);
    const selection = session!.moveDestination;
    controller.setPlayer(seat);
    await load();
    assert.equal(session!.mode, 'settlers');
    assert.deepEqual(session!.selectedUnits, [newSettler.id]);
    assert.equal(session!.moveTarget, target);
    assert.equal(session!.moveDestination, selection);
    // Inspecting pieces never resumes movement until Move is explicitly opened.
    controller.patch({ mode: 'overview', tilePanel: false });
    controller.selectTile(city, { kind: 'city', player: seat });
    assert.equal(session!.mode, 'overview');
    assert.equal(session!.tilePanel, true);
    controller.selectTile(city, { kind: 'unit', player: seat, unit: newSettler.id });
    assert.equal(session!.mode, 'overview');
    controller.openSettlers();
    controller.selectTile(city, { kind: 'unit', player: seat, unit: newSettler.id });
    assert.equal(session!.mode, 'settlers');
    assert.ok(session!.moveDestinations.length);
    // Duplicate snapshots must not acknowledge an action the server has not applied.
    const destination = session!.moveDestinations.find((d) => d.terrain !== 'Unexplored')!;
    controller.selectTile(destination.position);
    const shown = session!;
    await load();
    assert.equal(session!, shown, 'a stale snapshot preserves the immediate move result');
  } finally {
    off();
    controller.destroy();
  }
});

test('unit decisions open a hex, pick only the clicked unit model and lock while a move is pending', async () => {
  const app = paymentController(),
    c = app.controller;
  const state = fixture('incidents/pandemics/black_death.outcome');
  try {
    c.setPlayer(0);
    await c.load(engine.stripSecret(state, 0));
    c.selectTile('C2', { kind: 'units', player: 0 });
    assert.deepEqual(app.session().decisionSelection, []);
    assert.equal(app.session().decisionPosition, 'C2');
    c.selectTile('C2', { kind: 'unit', player: 0, unit: 3 });
    const clicked = app
      .session()
      .view!.decision!.options.findIndex((o) => o.mapTarget?.kind === 'unit' && o.mapTarget.unit === 3);
    assert.ok(clicked >= 0);
    assert.deepEqual(
      app.session().decisionSelection,
      [clicked],
      'the clicked model is chosen, not confirmed',
    );
    assert.deepEqual(app.sent, []);
    c.selectTile('C2', { kind: 'unit', player: 0, unit: 3 });
    assert.deepEqual(app.session().decisionSelection, [], 'clicking it again deselects');
    c.selectDecisionOption(2);
    assert.deepEqual(app.session().decisionSelection, [2]);
    assert.deepEqual(app.sent, []);
    c.selectTile('C2', { kind: 'unit', player: 1, unit: 0 });
    assert.deepEqual(app.session().decisionSelection, [2]);
    c.patch({ pending: true });
    c.selectTile('C2', { kind: 'decision', decisionIndex: 0 });
    assert.deepEqual(app.session().decisionSelection, [2]);
    c.patch({ pending: false });
    c.setPlayer(1);
    await c.load(engine.stripSecret(state, 1));
    assert.deepEqual(app.session().decisionSelection, []);
    c.selectTile('C2', { kind: 'decision', decisionIndex: 0 });
    assert.deepEqual(app.session().decisionSelection, []);
    assert.deepEqual(app.sent, []);
  } finally {
    app.close();
  }
});

test('Heavy Earthquake structures toggle from building and city clicks and wait for confirmation', async () => {
  const app = paymentController(),
    c = app.controller;
  const state = engine.tryMove(
    fixture('incidents/earthquake/earthquake'),
    JSON.stringify({ Playing: { Advance: { advance: 'Storage', payment: { gold: 2 } } } }),
    0,
  );
  try {
    c.setPlayer(0);
    await c.load(engine.stripSecret(state, 0));
    const options = app.session().view!.decision!.options;
    const at = (position: string, name: string) =>
      options.findIndex((o) => o.name === `${name} · ${position}`);
    c.selectTile('C2', { kind: 'city', player: 0 });
    assert.equal(app.session().decisionPosition, 'C2');
    assert.deepEqual(
      app.session().decisionSelection,
      [],
      'a city with several structures only opens its list',
    );
    c.selectTile('C2', { kind: 'city', player: 0, structure: 'Building:Temple' });
    c.selectTile('B2', { kind: 'city', player: 0 });
    assert.equal(app.session().decisionPosition, 'B2');
    assert.deepEqual(app.session().decisionSelection, [at('C2', 'Temple'), at('B2', 'City center')]);
    c.selectTile('C2', { kind: 'city', player: 0, structure: 'Building:Temple' });
    assert.deepEqual(app.session().decisionSelection, [at('B2', 'City center')], 'a second click deselects');
    c.selectTile('A1', { kind: 'city', player: 1, structure: 'CityCenter' });
    assert.deepEqual(app.session().decisionSelection, [at('B2', 'City center')]);
    assert.deepEqual(app.sent, []);
  } finally {
    app.close();
  }
});

test('cultural influence opens a map mode where clicking the target building chooses it', async () => {
  const app = paymentController(),
    c = app.controller;
  try {
    const g = JSON.parse(fixture('base/cultural_influence_instant'));
    g.current_player_index = 0;
    g.players[1].cities[0].city_pieces = { temple: 1, academy: 1 };
    g.players[0].cities = [{ position: 'A1', mood_state: 'Happy' }];
    g.players[0].resources.culture_tokens = 7;
    c.setPlayer(0);
    await c.load(engine.stripSecret(JSON.stringify(g), 0));
    c.patch({ abilitiesOpen: true });
    c.chooseInfluence();
    assert.equal(app.session().abilitiesOpen, true);
    assert.equal(app.session().influenceMode, true);
    c.selectTile('C1', { kind: 'city', player: 1 });
    assert.equal(app.session().influencePosition, 'C1');
    assert.equal(app.session().influenceTarget, null, 'Temple and Academy: the city opens its list');
    assert.equal(app.session().tilePanel, false, 'map clicks do not open the tile inspector');
    c.selectTile('C1', { kind: 'city', player: 1, structure: 'Building:Temple' });
    const temple = app.session().view!.influence!.find((o) => o.name === 'Temple')!;
    assert.equal(app.session().influenceTarget, `C1/Temple/${temple.variant}`);
    c.selectTile('A1', { kind: 'city', player: 0 });
    assert.equal(app.session().influenceOrigin, 'A1');
    assert.deepEqual(app.sent, [], 'choosing a target never starts the attempt');
    c.patch({ abilitiesOpen: false });
    assert.equal(app.session().influenceMode, false);
    assert.equal(app.session().influenceTarget, null);
  } finally {
    app.close();
  }
});

test('reselecting an influence target preserves the explicit legal source through map and list paths', async () => {
  for (const multipleBuildings of [false, true]) {
    const app = paymentController(), c = app.controller;
    try {
      const g = JSON.parse(fixture('base/cultural_influence_instant'));
      g.current_player_index = 0;
      const p = g.players[0];
      p.civilization = 'India';
      p.advances.push('Myths', 'StateReligion', 'Dogma', 'Conversion', 'Arts');
      p.cities = ['A1', 'C2'].map(position => ({ position, mood_state: 'Happy', city_pieces: { temple: 0 } }));
      p.units = [{ id: 0, position: 'C2', unit_type: { Leader: 'Ashoka' } }];
      p.next_unit_id = 1;
      g.players[1].cities[0].city_pieces = multipleBuildings ? { market: 1, academy: 1 } : { market: 1 };
      c.setPlayer(0);
      await c.load(engine.stripSecret(JSON.stringify(g), 0));
      c.chooseInfluence();
      c.selectTile('C1', { kind: 'tile' });
      const targets = app.session().view!.influence!;
      const market = targets.find(o => o.name === 'Market')!;
      const arts = targets.find(o => o.name === 'Market' && o.variant === 'Arts')!;
      if (multipleBuildings) {
        assert.equal(app.session().influenceTarget, null, 'a new ambiguous hex still asks for a building');
        c.selectInfluenceTarget(influenceKey(market));
      }
      assert.equal(activeInfluence(app.session())?.source, 'C2');
      for (const source of ['A1', 'C2']) {
        c.selectInfluenceOrigin(source);
        c.selectInfluenceTarget(influenceKey(market));
        assert.equal(app.session().influenceOrigin, source, 'list reselection must respect both reroll and non-reroll sources');
        c.selectTile('C1', { kind: 'city', player: 1, structure: 'Building:Market' });
        assert.equal(app.session().influenceOrigin, source, 'same building on the map preserves the source');
        c.selectTile('C1', { kind: 'tile' });
        assert.equal(app.session().influenceOrigin, source, 'same hex preserves its already selected building and source');
        assert.equal(app.session().influenceTarget, influenceKey(market));
        c.selectInfluenceTarget(influenceKey(arts));
        assert.equal(app.session().influenceOrigin, source, 'changing only the action method preserves a legal source');
        c.selectTile('C1', { kind: 'city', player: 1, structure: 'Building:Market' });
        assert.equal(activeInfluence(app.session())?.source, source);
      }
      if (multipleBuildings) {
        c.selectTile('C1', { kind: 'city', player: 1, structure: 'Building:Academy' });
        assert.equal(app.session().influenceOrigin, null, 'a different building resets the source');
        assert.match(app.session().influenceTarget!, /Academy/);
      }
      c.selectInfluenceTarget(influenceKey(market));
      c.selectInfluenceOrigin('C2');
      const v = app.session().view!;
      c.patch({ view: { ...v, influence: v.influence!.map(o => ({ ...o, origins: o.origins!.filter(from => from.position !== 'C2') })) } });
      c.selectInfluenceTarget(influenceKey(market));
      assert.equal(app.session().influenceOrigin, null, 'do not retain a source that is no longer eligible');
      assert.equal(activeInfluence(app.session())?.source, 'A1');
      c.selectInfluenceOrigin('A1');
      c.selectInfluenceTarget(null);
      assert.equal(app.session().influenceOrigin, null, 'clearing the target still clears the source');
      assert.deepEqual(app.sent, [], 'source selection never submits a move');
    } finally {
      app.close();
    }
  }
});

test('port resource choices replace one another even after selecting another tile or filling capacity', async () => {
  const app = paymentController(),
    c = app.controller;
  try {
    const game = JSON.parse(fixture('advances/collect_port'));
    Object.assign(
      game.players[0].cities.find((city: any) => city.position === 'C2'),
      {
        mood_state: 'Neutral',
        activations: 0,
      },
    );
    const raw = JSON.stringify(game);
    c.setPlayer(0);
    await c.load(engine.stripSecret(raw, 0));
    c.beginCollect('C2');
    for (const choice of [...app.session().selection]) c.toggleChoice(choice);
    const city = app.session().view!.cities.find((city) => city.position === 'C2')!;
    const gold = city.choices.find((choice) => choice.pile.gold)!;
    const mood = city.choices.find((choice) => choice.pile.mood_tokens)!;
    const wood = city.choices.find((choice) => choice.position === 'C2')!;
    assert.equal(gold.position, mood.position);
    c.toggleChoice(gold);
    c.toggleChoice(wood);
    c.toggleChoice(mood);
    assert.deepEqual(app.session().selection, [
      { ...mood, times: 1 },
      { ...wood, times: 1 },
    ]);
    assert.equal(app.session().error, '');
    assert.equal(app.session().preview!.total.gold ?? 0, 0);
    assert.equal(app.session().preview!.total.mood_tokens, 1);
    const third = city.choices.find((choice) => ![gold.position, wood.position].includes(choice.position))!;
    c.toggleChoice(third);
    assert.equal(app.session().selection.length, city.capacity);
    c.toggleChoice(gold);
    assert.equal(app.session().selection.length, city.capacity, 'A replacement needs no extra capacity');
    assert.equal(app.session().selection.filter((choice) => choice.position === gold.position).length, 1);
    assert.equal(app.session().preview!.total.mood_tokens ?? 0, 0);
    assert.equal(app.session().preview!.total.gold, 1);
    assert.equal(app.session().error, '');

    const illegal = [gold, wood, mood].map((choice) => ({ ...choice, times: 1 }));
    assert.throws(
      () =>
        engine.webQuery(
          engine.stripSecret(raw, 0),
          0,
          JSON.stringify({
            kind: 'collect',
            city: 'C2',
            variant: 'Collect',
            selections: illegal,
          }),
        ),
      /each tile/,
    );
    assert.throws(
      () =>
        engine.tryMove(
          raw,
          JSON.stringify({
            Playing: {
              Collect: {
                city_position: 'C2',
                collections: illegal,
                action_type: 'Collect',
              },
            },
          }),
          0,
        ),
      /each tile/,
    );
    c.collect();
    assert.equal(app.sent.length, 1);
    assert.doesNotThrow(() => engine.tryMove(raw, app.sent[0], 0));
  } finally {
    app.close();
  }
});

test('Ballcourts preserves collection choices and invalidates an oversized draft when disabled', async () => {
  const app = paymentController(),
    c = app.controller;
  try {
    const game = JSON.parse(fixture('advances/collect_free_economy'));
    const p = game.players[0];
    p.civilization = 'Maya';
    p.advances = [...new Set([...p.advances, 'Arts', 'Sports'])];
    p.resources.mood_tokens = 8;
    p.cities[0].mood_state = 'Neutral';
    p.cities[0].activations = 0;
    c.setPlayer(0);
    await c.load(engine.stripSecret(JSON.stringify(game), 0));
    c.beginCollect(p.cities[0].position);
    const city = app.session().view!.cities.find((a) => a.position === app.session().city)!;
    assert.ok(city.ballcourts);
    c.toggleChoice(city.choices[0]);
    const selected = structuredClone(app.session().selection);
    const ordinary = app.session().preview!.action;
    c.setBallcourts(true);
    assert.deepEqual(app.session().selection, selected);
    assert.notDeepEqual(app.session().preview!.action, ordinary);
    c.setBallcourts(false);
    assert.deepEqual(app.session().selection, selected);
    assert.deepEqual(app.session().preview!.action, ordinary);
    c.setBallcourts(true);
    c.toggleChoice(city.choices.find((a) => a.position !== selected[0].position)!);
    const extra = structuredClone(app.session().selection);
    assert.equal(
      extra.reduce((n, a) => n + a.times, 0),
      city.capacity + 1,
    );
    const boosted = app.session().preview!.action;
    c.setBallcourts(false);
    assert.deepEqual(app.session().selection, extra);
    assert.equal(app.session().preview, null);
    assert.ok(app.session().error);
    c.collect();
    assert.deepEqual(app.sent, []);
    c.setBallcourts(true);
    assert.deepEqual(app.session().selection, extra);
    assert.deepEqual(app.session().preview!.action, boosted);
    assert.equal(app.session().error, '');
    c.collect();
    assert.deepEqual(JSON.parse(app.sent[0]), boosted);
  } finally {
    app.close();
  }
});

test('changing collection action keeps selected tiles and requotes the submitted action', async () => {
  const app = paymentController(),
    c = app.controller;
  try {
    c.setPlayer(0);
    await c.load(engine.stripSecret(fixture('advances/collect_free_economy'), 0));
    c.beginCollect(undefined, false);
    c.toggleChoice(
      app.session().view!.cities.find((city) => city.position === app.session().city)!.choices[0],
    );
    const selected = structuredClone(app.session().selection);
    const normal = app.session().collectVariant;
    const free = app.session().view!.collectActions!.find((a) => a.name === 'Free Economy')!;
    const ordinaryAction = app.session().preview!.action;
    c.switchCollectVariant(free.value);
    assert.deepEqual(app.session().selection, selected);
    assert.notDeepEqual(app.session().preview!.action, ordinaryAction);
    assert.equal(app.sent.length, 0);
    c.switchCollectVariant(normal);
    assert.deepEqual(app.session().selection, selected);
    assert.deepEqual(app.session().preview!.action, ordinaryAction);
    c.switchCollectVariant(free.value);
    const freeAction = app.session().preview!.action;
    c.patch({ pending: true });
    c.switchCollectVariant(normal);
    assert.deepEqual(app.session().preview!.action, freeAction);
    c.patch({ pending: false });
    c.collect();
    assert.deepEqual(JSON.parse(app.sent[0]), freeAction);
  } finally {
    app.close();
  }
});

test('clicking another owned city on the map switches collection without spending an action', async () => {
  const app = paymentController(),
    c = app.controller;
  try {
    c.setPlayer(0);
    await c.load(engine.stripSecret(fixture('advances/collect_free_economy'), 0));
    c.beginCollect('A1');
    const free = app.session().view!.collectActions!.find((a) => a.name === 'Free Economy')!;
    c.switchCollectVariant(free.value);
    c.selectTile('B1');
    assert.ok(app.session().preview?.action);
    assert.ok(!app.session().view!.cities[0].choices.some((choice) => choice.position === 'C2'));
    c.patch({ collectionTile: 'B1' });
    c.selectTile('C2', { kind: 'city', player: 0 });
    assert.equal(app.session().mode, 'collect');
    assert.equal(app.session().city, 'C2');
    assert.equal(app.session().focus, 'C2');
    assert.equal(app.session().tilePanel, false);
    assert.deepEqual(app.session().collectVariant, free.value);
    assert.deepEqual(app.session().selection, []);
    assert.equal(app.session().preview, null);
    assert.equal(app.session().collectionTile, null);
    c.selectTile('B2');
    assert.ok(app.session().preview?.action, 'The newly selected city supplies the collection choices');
    c.selectTile('C1', { kind: 'city', player: 1 });
    assert.equal(app.session().city, 'C2', 'An opponent city cannot become the collecting city');
    c.patch({ pending: true });
    c.selectTile('A1');
    assert.equal(app.session().city, 'C2', 'Pending actions block city switching');
    c.patch({ pending: false });
    c.selectTile('A1');
    assert.equal(app.session().city, 'A1', 'Clicking the city hex also switches collection');
    assert.deepEqual(app.sent, []);
  } finally {
    app.close();
  }
});

test('Sports chooses only an eligible map city and does not spend an action until confirmed', async () => {
  const { groupAbilities } = await import('./abilities.ts');
  const app = paymentController(),
    c = app.controller;
  try {
    c.setPlayer(0);
    await c.load(engine.stripSecret(fixture('advances/increase_happiness_sports'), 0));
    const groups = groupAbilities(app.session().view!.specialActions);
    const sports = groups.filter((g) => g.offer.name === 'Sports');
    assert.equal(sports.length, 1);
    assert.equal(sports[0].offers.length, 3);
    c.chooseAbility(sports[0].key);
    c.selectTile('A1'); // Happy: ineligible.
    assert.equal(app.session().abilityCity, null);
    c.selectTile('B1', { kind: 'city', player: 0 });
    assert.equal(app.session().abilityCity, 'B1');
    c.selectTile('C2', { kind: 'unit', player: 0, unit: 0 });
    assert.equal(app.session().abilityCity, 'C2', 'Units on a city do not hijack the ability selection');
    assert.equal(app.session().tilePanel, false);
    assert.equal(app.session().mode, 'overview');
    assert.equal(app.sent.length, 0);
    c.patch({ pending: true });
    c.selectTile('B3');
    assert.equal(app.session().abilityCity, 'C2');
    c.patch({ pending: false, abilitiesOpen: false });
    assert.equal(app.session().abilityChoice, null);
    assert.equal(app.session().abilityCity, null);
    c.chooseAbility(sports[0].key);
    c.selectTile('B3');
    c.submit(sports[0].offers.find((o) => o.position === app.session().abilityCity)!.action);
    assert.deepEqual(JSON.parse(app.sent[0]), { Playing: { Custom: { action: 'Sports', city: 'B3' } } });
  } finally {
    app.close();
  }
});

test('opponent recap steps animate and pause, replay stays within its turn, and completion stays open', (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const app = paymentController(),
    c = app.controller;
  try {
    const frames = [
      { cursor: 1, actor: null, title: 'Game setup' },
      { cursor: 2, actor: 0, ended_turn: true },
      { cursor: 3, actor: 1, title: 'Move' },
      { cursor: 4, actor: 1, ended_turn: true },
      { cursor: 5, actor: 0, title: 'Collect' },
    ].map((f) => ({ players: [], tiles: [], age: 1, round: 1, ended_turn: false, title: '', ...f }));
    c.patch({
      game: {
        state: 'Playing',
        players: [],
        map: { tiles: [] },
        current_player_index: 0,
        actions_left: 3,
        age: 1,
        round: 1,
        log_index: 0,
        board_history: { id: 'recap-test', frames },
      },
      seat: 0,
    });
    c.replayLastTurn();
    assert.equal(app.session().playback!.index, 1);
    assert.equal(app.session().playback!.end, 2);
    assert.equal(app.session().playback!.playing, false);
    c.openCities();
    assert.equal(app.session().mode, 'city', 'city reference stays available during replay');
    c.beginHappiness();
    assert.equal(app.session().mode, 'happiness', 'happiness reference stays available during replay');
    c.setTab('journal');
    assert.equal(app.session().activityOpen, true, 'journal can open without ending replay');
    c.submit({ Playing: 'EndTurn' });
    assert.deepEqual(app.sent, [], 'reference panels cannot submit a move during replay');
    c.stepPlayback(1);
    assert.equal(app.session().playback!.index, 2);
    assert.equal(app.session().playback!.animate, true);
    assert.equal(app.session().playback!.playing, false);
    assert.deepEqual(app.preferences.at(-1), { name: 'replayAutoplay', value: false });
    t.mock.timers.tick(10000);
    assert.equal(app.session().playback!.index, 2, 'manual steps wait indefinitely');
    c.stepPlayback(-1);
    c.stepPlayback(-1);
    assert.equal(app.session().playback!.index, 1, 'Back stops at the start of this turn');
    c.togglePlayback();
    assert.equal(app.session().replayAutoplay, true);
    t.mock.timers.tick(2499);
    assert.equal(app.session().playback!.index, 1, 'autoplay leaves time to read');
    t.mock.timers.tick(1);
    assert.equal(app.session().playback!.index, 2);
    t.mock.timers.tick(2500);
    assert.equal(app.session().playback!.index, 2);
    assert.equal(app.session().playback!.playing, false, 'stays open at completion');
    t.mock.timers.tick(10000);
    assert.equal(app.session().playback!.index, 2);
    c.restartPlayback();
    assert.equal(app.session().playback!.index, 1, 'Replay does not restart the whole game');
    c.endPlayback();
    c.startPlayback(true, 1);
    c.setReplayAutoplay(false);
    assert.equal(app.session().playback!.playing, false);
    c.setPreferences({ replayAutoplay: false });
    t.mock.timers.tick(3000);
    assert.equal(app.session().playback!.index, 1, 'delayed preference acknowledgement keeps recap paused');
    c.endPlayback();
    c.setPreferences({ replayAutoplay: false });
    c.startPlayback(true, 1);
    assert.equal(app.session().playback!.playing, false, 'automatic catch-up obeys manual preference');
    c.stepPlayback(1);
    c.patch({ reducedMotion: true });
    c.stepPlayback(1);
    assert.equal(app.session().playback!.animate, false);
    assert.deepEqual(app.sent, [], 'replay never submits a game move');
  } finally {
    app.close();
  }
});

test('journal replay starts before the selected action, keeps activity open, and never reports full replay', (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const app = paymentController(), c = app.controller;
  const report = t.mock.method(c.commands, 'setReplayInfo');
  const cleared = t.mock.method(c.commands as { clearReplayInfo: () => void }, 'clearReplayInfo');
  const seen = t.mock.method(c as unknown as { markSeen: () => void }, 'markSeen', () => {});
  try {
    const frames = [0, 2, 4, 6].map((cursor) => ({
      cursor, actor: 0, title: 'Collect', ended_turn: false, age: 1, round: 1,
      players: [], tiles: [],
    }));
    const actions = Array.from({ length: 6 }, () => ({ action: { Playing: 'Collect' } }));
    c.patch({
      game: {
        state: 'Finished', players: [], map: { tiles: [] }, current_player_index: 0,
        actions_left: 0, age: 1, round: 1, log_index: 4,
        log: [{ age: 1, rounds: [{ round: 1, turns: [
          { turn_type: { Player: 0 }, actions: actions.slice(0, 2) },
          { turn_type: { Player: 1 }, actions: actions.slice(2) },
        ] }] }],
        board_history: { id: 'journal-controller', frames },
      },
      seat: 0, activityOpen: true, tab: 'journal', replayAutoplay: true,
    });
    c.startJournalPlayback('0-0-1-1-0-battle'); // Global action 3, not row ordinal 1.
    assert.equal(app.session().playback!.range, 'journal');
    assert.equal(app.session().playback!.journalEntryId, '0-0-1-1-0-battle');
    assert.equal(app.session().playback!.start, 1);
    assert.equal(app.session().playback!.frame!.cursor, 2);
    assert.equal(app.session().activityOpen, true);
    assert.deepEqual(app.session().playback!.steps, [1, 2, 3]);
    c.togglePlayback();
    assert.equal(app.session().playback!.playing, true);
    c.togglePlayback();
    c.stepPlayback(1);
    assert.equal(app.session().playback!.frame!.cursor, 4, 'first Next contains chosen global action 3');
    c.stepPlayback(1);
    assert.equal(app.session().playback!.frame!.cursor, 6);
    c.stepPlayback(1);
    assert.equal(app.session().playback!.frame!.cursor, 6, 'replay ends at current position');
    c.restartPlayback();
    assert.equal(app.session().playback!.frame!.cursor, 2, 'restart returns to selected row');
    assert.equal(app.session().playback!.playing, false, 'journal restart stays paused');
    assert.equal(app.session().replayAutoplay, true, 'manual journal controls preserve opponent recap preference');
    assert.deepEqual(app.preferences, []);
    c.endPlayback();
    assert.equal(seen.mock.calls.length, 0, 'journal replay does not acknowledge unseen opponent actions');
    assert.equal(app.session().playback, null);
    assert.equal(cleared.mock.calls.length, 0);
    assert.equal(report.mock.calls.length, 0);
    assert.deepEqual(app.sent, [], 'journal replay never submits moves');

    c.startPlayback();
    c.startJournalPlayback('0-0-1-1-0-battle');
    assert.equal(app.session().playback!.range, 'all', 'journal seeks within host full replay instead of replacing it');
    assert.equal(app.session().playback!.journalEntryId, '0-0-1-1-0-battle');
    assert.equal(app.session().playback!.frame!.cursor, 2);
    c.startJournalPlayback('0-0-1-3-0'); // Jump forward to a more recent entry during host full replay.
    assert.equal(app.session().playback!.range, 'all');
    assert.equal(app.session().playback!.journalEntryId, '0-0-1-3-0');
    assert.equal(app.session().playback!.frame!.cursor, 4);
    c.seekPlayback(0);
    assert.equal(app.session().playback!.journalEntryId, undefined, 'host slider seek clears stale journal selection');
    c.endPlayback();
    c.startJournalPlayback('0-0-1-1-0-battle');
    assert.equal(app.session().playback!.start, 1);
    c.startJournalPlayback('0-0-1-3-0'); // Selecting a more recent turn during journal replay jumps forward.
    assert.equal(app.session().playback!.range, 'journal');
    assert.equal(app.session().playback!.start, 2);
    assert.equal(app.session().playback!.frame!.cursor, 4);
    assert.equal(app.session().playback!.journalEntryId, '0-0-1-3-0');
    c.endPlayback();
    c.startJournalPlayback('0-0-1-4-0'); // Undo tail is excluded.
    assert.equal(app.session().playback, null);
    c.patch({ game: { ...app.session().game!, board_history: { id: 'short', frames: frames.slice(-1) } } });
    c.startJournalPlayback('0-0-1-0-0');
    assert.equal(app.session().playback, null, 'no playable range leaves the board untouched');
  } finally { app.close(); }
});

test('BGS full-game replay clears recap notifications and stays silent while seeking', (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const app = paymentController(),
    c = app.controller;
  const report = t.mock.method(c.commands, 'setReplayInfo');
  try {
    const effect = { player: 1, kind: 'action' as const, label: 'Drew an action card' };
    const frames = [
      { cursor: 100, actor: 0, title: 'End turn', ended_turn: true },
      { cursor: 101, actor: 1, title: 'Research', effects: [effect] },
      { cursor: 102, actor: 1, title: 'Collect' },
    ].map((f) => ({ players: [], tiles: [], age: 1, round: 1, ended_turn: false, ...f }));
    c.patch({
      game: {
        state: 'Finished',
        players: [],
        map: { tiles: [] },
        current_player_index: 0,
        actions_left: 0,
        age: 1,
        round: 1,
        log_index: 0,
        board_history: { id: 'platform-replay', frames },
      },
      seat: 0,
    });
    c.replayLastTurn();
    c.stepPlayback(1);
    assert.equal(app.session().publicEffects?.length, 1, 'last-turn recap still shows card notifications');
    c.togglePlayback();

    // The same calls as the viewer's replay:start and replay:to protocol handlers.
    c.startPlayback();
    assert.deepEqual(app.session().publicEffects, [], 'entering full replay clears any recap notification');
    assert.deepEqual(report.mock.calls.at(-1)?.arguments, [{ start: 100, current: 100, end: 102 }]);
    for (const cursor of [102, 100, 101, 102]) {
      c.seekPlayback(cursor);
      assert.equal(app.session().playback!.frame!.cursor, cursor);
      assert.equal(app.session().playback!.range, 'all');
      assert.deepEqual(app.session().publicEffects, [], 'seeking does not show recap notifications');
      assert.deepEqual(report.mock.calls.at(-1)?.arguments, [{ start: 100, current: cursor, end: 102 }]);
      t.mock.timers.tick(10000);
      assert.equal(
        app.session().playback!.frame!.cursor,
        cursor,
        'old recap timers cannot advance BGS replay',
      );
    }
    c.endPlayback();
    c.replayLastTurn();
    c.stepPlayback(1);
    assert.equal(
      app.session().publicEffects?.length,
      1,
      'leaving full replay restores normal recap behavior',
    );
    assert.deepEqual(app.sent, [], 'replay never submits game moves');
  } finally {
    app.close();
  }
});

test('BGS replay seeks directionally across cursor gaps and reports the landed cursor', async (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const app = paymentController(),
    c = app.controller;
  const report = t.mock.method(c.commands, 'setReplayInfo');
  try {
    const game = JSON.parse(await engine.init(2, [], {}, 'sparse-replay', {}));
    game.state = 'Finished';
    game.board_history = {
      id: 'sparse-replay',
      frames: [0, 282, 287, 402].map((cursor) => ({
        cursor,
        actor: 0,
        title: cursor >= 287 ? 'End turn' : 'Move',
        ended_turn: cursor >= 287,
        players: game.players.map(({ id, civilization, cities = [], units = [] }: any) => ({
          id,
          civilization,
          cities,
          units,
        })),
        tiles: game.map.tiles,
        age: game.age,
        round: game.round,
      })),
    };
    await c.load(JSON.stringify(game));
    const landed = (cursor: number, end = 402) => {
      assert.equal(app.session().playback!.frame!.cursor, cursor);
      assert.equal(app.session().playback!.range, 'all');
      assert.equal(app.session().playback!.playing, false);
      assert.deepEqual(report.mock.calls.at(-1)?.arguments, [{ start: 0, current: cursor, end }]);
    };

    c.seekPlayback(285);
    landed(282); // Without an existing replay position, preserve rounding down.
    assert.deepEqual(app.session().playback!.steps, [0, 1, 2, 3], 'full replay retains quiet frames');
    for (const [requested, expected] of [
      [283, 287], // BGS Next: current + 1.
      [286, 282], // BGS Prev: current - 1.
      [285, 287], // Jump forward into a gap.
      [285, 282], // Jump backward into the same gap.
      [287, 287], // Exact forward hit.
      [287, 287], // Same cursor.
      [282, 282], // Exact backward hit.
      [1000, 402], // Beyond the final (quiet) frame.
      [403, 402],
      [-1, 0],
      [-1, 0],
      [1, 282],
      [285, 287],
    ]) {
      c.seekPlayback(requested);
      landed(expected);
    }

    // A refreshed game must not reintroduce recap filtering or move us backward.
    await c.load(JSON.stringify({ ...game, actions_left: 0 }));
    assert.equal(app.session().playback!.frame!.cursor, 287);
    assert.deepEqual(app.session().playback!.steps, [0, 1, 2, 3]);
    c.seekPlayback(288);
    landed(402);

    c.startPlayback(false, 0, 2);
    c.seekPlayback(1000);
    landed(287, 287); // Respect the active replay's end as well as the frame list.

    c.startPlayback(false, 1, 3, 'last-turn');
    assert.deepEqual(app.session().playback!.steps, [1], 'recaps still filter quiet frames');
    c.seekPlayback(285);
    landed(287); // Switching out of a recap uses its current cursor for direction.
    assert.deepEqual(app.sent, [], 'replay never submits game moves');
  } finally {
    app.close();
  }
});

test('finished games open on the final state and stop an automatic recap already in progress', async (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const game = JSON.parse(await engine.init(2, [], {}, 'finished-recap', {}));
  const snapshot = {
    ended_turn: false,
    age: game.age,
    round: game.round,
    tiles: game.map.tiles,
    players: game.players.map(({ id, civilization, cities = [], units = [] }: any) => ({
      id,
      civilization,
      cities,
      units,
    })),
  };
  game.board_history = {
    id: 'finished-recap',
    frames: [
      { ...snapshot, cursor: 100, actor: 0, title: 'End turn', ended_turn: true },
      {
        ...snapshot,
        cursor: 101,
        actor: 1,
        title: 'Research',
        effects: [{ player: 1, kind: 'action', label: 'Drew an action card' }],
      },
    ],
  };
  const playing = JSON.stringify(game);
  const finished = JSON.stringify({ ...game, state: 'Finished' });
  for (const autoplay of [true, false]) {
    const app = paymentController(),
      c = app.controller;
    try {
      c.setPlayer(0);
      c.setPreferences({ replayAutoplay: autoplay });
      await c.load(finished);
      assert.equal(app.session().game!.state, 'Finished');
      assert.equal(app.session().playback ?? null, null, 'no automatic recap, even if autoplay is disabled');
      c.replayLastTurn();
      assert.equal(app.session().playback!.range, 'last-turn', 'manual replay remains available');
      c.seekPlayback(100);
      assert.equal(app.session().playback!.range, 'all', 'full history remains available');
      await c.load(JSON.stringify({ ...game, state: 'Finished', actions_left: 0 }));
      assert.equal(app.session().playback!.range, 'all', 'refreshing a finished game keeps manual replay');
      assert.deepEqual(app.sent, []);
    } finally {
      app.close();
    }
    const app2 = paymentController(),
      c2 = app2.controller;
    try {
      c2.setPlayer(0);
      c2.setPreferences({ replayAutoplay: autoplay });
      await c2.load(playing);
      assert.equal(app2.session().playback!.automatic, true, 'ongoing games still catch up');
      await c2.load(finished);
      assert.equal(app2.session().playback, null, 'completion closes playing or paused automatic recap');
      t.mock.timers.tick(10000);
      assert.equal(app2.session().playback, null, 'the recap timer cannot restart after completion');
      assert.deepEqual(app2.sent, []);
    } finally {
      app2.close();
    }
  }
});

test('explicit keep-cities choice saves engine settings before answering the current decision', async () => {
  const app = paymentController(),
    c = app.controller;
  try {
    const raw = fixture('status_phase/raze_city_decline');
    c.setPlayer(0);
    await c.load(engine.stripSecret(raw, 0));
    c.setSettings({});
    c.setSkipRazeCity(true);
    assert.deepEqual(app.settings, [{ name: 'skipRazeCity', value: true }]);
    assert.deepEqual(app.preferences, []);
    assert.equal(app.sent.length, 0, 'wait for server acknowledgement');
    c.setSettings({ skipRazeCity: true });
    assert.deepEqual(JSON.parse(app.sent[0]), { Response: { SelectPositions: [] } });
    c.setSettings({ skipRazeCity: true });
    await c.load(engine.stripSecret(raw, 0));
    assert.equal(app.sent.length, 1, 'never auto-submit from repeated settings or state');
  } finally {
    app.close();
  }
});

test('saved engine settings never make the viewer automatically submit game moves', async () => {
  for (const mode of ['play', 'spectator', 'analysis']) {
    const app = paymentController(),
      c = app.controller;
    try {
      c.setPreferences({ analysis: mode === 'analysis' });
      if (mode !== 'spectator') c.setPlayer(0);
      c.setSettings({ skipRazeCity: true });
      await c.load(
        engine.stripSecret(fixture('status_phase/raze_city_decline'), mode === 'spectator' ? undefined : 0),
      );
      c.setPreferences({ sound: false });
      assert.equal(app.session().skipRazeCity, true, 'unrelated preferences leave saved setting alone');
      assert.deepEqual(app.sent, []);
      assert.deepEqual(app.settings, []);
    } finally {
      app.close();
    }
  }
});

test('legacy opt-in migrates once regardless of delivery order, preserving explicit opt-outs', async () => {
  for (const order of [
    'settings-first',
    'preferences-first',
    'state-first',
    'explicit-false',
    'analysis',
    'spectator',
  ]) {
    const app = paymentController(),
      c = app.controller;
    try {
      const prefs = () => c.setPreferences({ skipRazeCity: true, analysis: order === 'analysis' });
      const settings = () => c.setSettings(order === 'explicit-false' ? { skipRazeCity: false } : {});
      const load = async () => {
        if (order !== 'spectator') c.setPlayer(0);
        await c.load(
          engine.stripSecret(
            fixture('status_phase/raze_city_decline'),
            order === 'spectator' ? undefined : 0,
          ),
        );
      };
      if (order === 'state-first') {
        await load();
        settings();
        prefs();
      } else if (order === 'settings-first') {
        settings();
        prefs();
        await load();
      } else {
        prefs();
        settings();
        await load();
      }
      prefs();
      settings();
      assert.equal(
        app.settings.length,
        ['explicit-false', 'analysis', 'spectator'].includes(order) ? 0 : 1,
        order,
      );
      assert.deepEqual(app.sent, []);
    } finally {
      app.close();
    }
  }
});

test('failed setting update leaves the current razing decision available', async () => {
  const app = paymentController(),
    c = app.controller;
  try {
    c.setPlayer(0);
    await c.load(engine.stripSecret(fixture('status_phase/raze_city_decline'), 0));
    app.reject();
    c.setSkipRazeCity(true);
    c.setSettings({ skipRazeCity: true });
    assert.deepEqual(app.sent, []);
    assert.equal(app.session().view!.decision!.name, 'Raze city');
    assert.ok(app.session().error);
  } finally {
    app.close();
  }
});

test('engine skips an offline player’s end-of-age raze choice after another player moves', () => {
  const raw = fixture('status_phase/raze_city_decline');
  assert.deepEqual(engine.playerSettings(raw, 1), {}, 'old saves have no explicit choice');
  const saved = engine.setPlayerSettings(raw, 1, { skipRazeCity: true });
  assert.deepEqual(engine.playerSettings(saved, 1), { skipRazeCity: true });
  assert.equal(
    engine.currentPlayer(saved),
    engine.currentPlayer(raw),
    'settings alone cannot advance the turn',
  );
  const answer = JSON.stringify({ Response: { SelectPositions: [] } });
  const after = engine.tryMove(saved, answer, 0);
  assert.notEqual(JSON.parse(engine.webView(after, engine.currentPlayer(after))).decision?.name, 'Raze city');
  assert.deepEqual(JSON.parse(after).players[1].cities, JSON.parse(raw).players[1].cities);
  assert.deepEqual(JSON.parse(after).players[1].resources, JSON.parse(raw).players[1].resources);
  const frames = hydrateBoardFrames(JSON.parse(after).board_history);
  assert.equal(frames.at(-1)!.actor, 1, 'the offline player’s response is recorded for replay');
  assert.equal(frames.at(-1)!.title, 'Raze city');
  const optedOut = engine.setPlayerSettings(saved, 1, { skipRazeCity: false });
  const manual = engine.tryMove(optedOut, answer, 0);
  assert.equal(engine.currentPlayer(manual), 1);
  assert.equal(JSON.parse(engine.webView(manual, 1)).decision.name, 'Raze city');
  assert.throws(() => engine.setPlayerSettings(raw, 99, { skipRazeCity: true }));
  assert.throws(() => engine.setPlayerSettings(raw, 1, { skipRazeCity: 'true' }));
  const publicState = JSON.parse(engine.stripSecret(saved, 0));
  assert.equal(publicState.players[1].settings, undefined, 'private setting stays private');
  assert.deepEqual(
    engine.playerSettings(engine.createAnalysis(saved, { to: engine.logLength(saved) }), 1),
    {},
  );
});

test('player settings survive undoing and redoing an unrelated game move', () => {
  const raw = fixture('advances/collect_free_economy');
  const action = {
    Playing: {
      Collect: {
        city_position: 'C2',
        collections: [{ position: 'B1', pile: { ore: 1 }, times: 1 }],
        action_type: 'Collect',
      },
    },
  };
  const moved = engine.tryMove(raw, JSON.stringify(action), 0);
  const saved = engine.setPlayerSettings(moved, 0, { skipRazeCity: true });
  const undone = engine.tryMove(saved, JSON.stringify('Undo'), 0);
  assert.deepEqual(engine.playerSettings(undone, 0), { skipRazeCity: true });
  const redone = engine.tryMove(undone, JSON.stringify('Redo'), 0);
  assert.deepEqual(engine.playerSettings(redone, 0), { skipRazeCity: true });
});

test('Huns can start city-only movement and select other Nomad cities directly on the map', async () => {
  const app = paymentController(),
    c = app.controller;
  try {
    let g = JSON.parse(
      await engine.init(2, [], { civilization: 'ChooseCivilization' }, 'nomads-exploration', {}),
    );
    for (const civilization of ['Huns', 'Rome']) {
      g = JSON.parse(
        engine.tryMove(
          JSON.stringify(g),
          JSON.stringify({ ChooseCivilization: civilization }),
          engine.currentPlayer(JSON.stringify(g)),
        ),
      );
    }
    g.players[0].civilization = 'Huns';
    g.players[0].advances.push('Storage');
    g.players[0].units = [];
    g.players[0].cities = ['C2', 'D1'].map((position) => ({ position, mood_state: 'Neutral' }));
    g.actions_left = 2;
    c.setPlayer(0);
    await c.load(engine.stripSecret(JSON.stringify(g), 0));
    assert.equal(app.session().view!.units?.length, 0);
    assert.deepEqual(app.session().view!.nomadCities, ['C2', 'D1']);
    c.openSettlers();
    assert.equal(app.session().movingCity, 'C2');
    assert.ok(app.session().moveDestinations.length);
    c.selectTile('D1', { kind: 'city', player: 0 });
    assert.equal(app.session().movingCity, 'D1');
    assert.ok(app.session().moveDestinations.length);
    const dest = app.session().moveDestinations.find((d) => d.terrain !== 'Unexplored')!;
    assert.ok(dest);
    c.selectTile(dest.position);
    // A legal destination remains a move, rather than selecting the city beneath it.
    assert.ok(app.sent.length || app.session().moveDestination || app.session().moveTarget);
  } finally {
    app.close();
  }
});

test('Huns can move a settler from a city without moving the city, including after deselecting Nomads', async () => {
  const app = paymentController(),
    c = app.controller;
  try {
    let raw = await engine.init(2, [], { civilization: 'ChooseCivilization' }, 'nomads-exploration', {});
    for (const civilization of ['Huns', 'Rome']) {
      raw = engine.tryMove(
        raw,
        JSON.stringify({ ChooseCivilization: civilization }),
        engine.currentPlayer(raw),
      );
    }
    const g = JSON.parse(raw);
    const city = g.players[0].cities[0].position;
    g.players[0].civilization = 'Huns';
    g.players[0].advances.push('Storage');
    g.players[0].units = [{ id: 7, position: city, unit_type: 'Settler' }];
    g.actions_left = 2;
    raw = JSON.stringify(g);
    c.setPlayer(0);
    await c.load(engine.stripSecret(raw, 0));
    c.inspectTile(city);
    c.openSettlers();
    assert.equal(app.session().movingCity, null, 'Move defaults to units on the focused city');
    assert.deepEqual(app.session().selectedUnits, [7]);
    c.openNomadCity(city);
    c.selectUnits([7]);
    assert.equal(app.session().movingCity, city);
    const sharedDestination = app.session().moveDestinations.find((d) => d.terrain !== 'Unexplored')!;
    assert.ok(sharedDestination);
    c.patch({ moveTarget: sharedDestination.position });
    c.toggleNomadCity(city);
    assert.equal(app.session().movingCity, null);
    assert.deepEqual(app.session().selectedUnits, [7], 'deselecting the city keeps its settler selected');
    assert.equal(app.session().moveTarget, sharedDestination.position);
    assert.equal(app.sent.length, 0, 'changing the selection must not submit a move');
    const destination = app.session().moveDestinations.find((d) => d.terrain !== 'Unexplored')!;
    assert.ok(destination);
    c.selectTile(destination.position);
    const after = JSON.parse(engine.tryMove(raw, app.sent.at(-1)!, 0));
    assert.equal(after.players[0].cities[0].position, city);
    assert.equal(
      after.players[0].units.find((u: { id: number }) => u.id === 7).position,
      destination.position,
    );
    await c.load(engine.stripSecret(raw, 0));
    c.openNomadCity(city);
    c.toggleNomadCity(city);
    assert.equal(app.session().movingCity, null);
    assert.deepEqual(app.session().selectedUnits, []);
    assert.deepEqual(app.session().moveDestinations, []);
  } finally {
    app.close();
  }
});

test('Redo restores an undone collection, remains private to the active seat, and clears on a different move', async () => {
  const app = paymentController(),
    c = app.controller;
  try {
    let raw = fixture('advances/collect_free_economy');
    c.setPlayer(0);
    const action = {
      Playing: {
        Collect: {
          city_position: 'C2',
          collections: [{ position: 'B1', pile: { ore: 1 }, times: 1 }],
          action_type: 'Collect',
        },
      },
    };
    raw = engine.tryMove(raw, JSON.stringify(action), 0);
    const collected = JSON.parse(raw);
    raw = engine.tryMove(raw, JSON.stringify('Undo'), 0);
    await c.load(engine.stripSecret(raw, 0));
    assert.equal(app.session().view!.canRedo, true);
    assert.equal(JSON.parse(engine.webView(engine.stripSecret(raw, 1), 1)).canRedo, false);
    c.submit('Redo');
    assert.equal(app.sent.at(-1), '"Redo"');
    raw = engine.tryMove(raw, app.sent.at(-1)!, 0);
    await c.load(engine.stripSecret(raw, 0));
    assert.equal(app.session().view!.canRedo, false);
    assert.deepEqual(JSON.parse(raw).players[0].resources, collected.players[0].resources);
    assert.equal(JSON.parse(raw).board_history.deltas.at(-1).title, 'Collect');
    assert.equal(app.session().view!.canUndo, true);
    raw = engine.tryMove(raw, JSON.stringify('Undo'), 0);
    raw = engine.tryMove(
      raw,
      JSON.stringify({ Playing: { Advance: { advance: 'Storage', payment: { food: 1, ideas: 1 } } } }),
      0,
    );
    assert.equal(JSON.parse(engine.webView(engine.stripSecret(raw, 0), 0)).canRedo, false);
  } finally {
    app.close();
  }
});

async function undoPreviewFixture() {
  const app = paymentController();
  const game = JSON.parse(fixture('advances/collect_free_economy'));
  game.board_history = { id: 'undo-preview-test', frames: [] };
  const action = {
    Playing: {
      Collect: {
        city_position: 'C2',
        collections: [{ position: 'B1', pile: { ore: 1 }, times: 1 }],
        action_type: 'Collect',
      },
    },
  };
  // Seed the fixture's public board history, as a live game already has.
  const before = engine.tryMove(
    engine.tryMove(JSON.stringify(game), JSON.stringify(action), 0),
    JSON.stringify('Undo'),
    0,
  );
  app.controller.setPlayer(0);
  await app.controller.load(engine.stripSecret(before, 0));
  app.controller.submit(action);
  const after = engine.tryMove(before, JSON.stringify(action), 0);
  await app.controller.load(engine.stripSecret(after, 0));
  return { ...app, before, after };
}

test('Undo immediately previews a confirmed earlier state, ignores stale snapshots, then reconciles', async () => {
  const app = await undoPreviewFixture();
  const c = app.controller;
  try {
    const before = JSON.parse(app.before),
      after = JSON.parse(app.after);
    assert.notDeepEqual(before.players[0].resources, after.players[0].resources);
    c.submit('Undo');
    assert.deepEqual(app.session().game!.players[0].resources, before.players[0].resources);
    assert.equal(app.session().game!.actions_left, before.actions_left);
    assert.equal(app.session().pending, false, 'the predicted undo does not wait for the server');
    assert.equal(app.session().view!.canUndo, false);
    assert.equal(app.session().view!.canRedo, true, 'Redo is offered immediately');
    c.submit('Undo');
    assert.equal(app.sent.length, 2, 'one collection and one undo, without duplicate submissions');
    const shown = app.session();
    await c.load(engine.stripSecret(app.after, 0));
    assert.equal(app.session(), shown, 'the old snapshot does not acknowledge or revert Undo');
    const undone = engine.tryMove(app.after, JSON.stringify('Undo'), 0);
    await c.load(engine.stripSecret(undone, 0));
    assert.equal(app.session(), shown, 'a matching confirmation changes nothing on screen');
    assert.equal(app.session().pending, false);
    assert.deepEqual(app.session().game!.players[0].resources, JSON.parse(undone).players[0].resources);
    assert.equal(app.session().view!.canRedo, true);
  } finally {
    app.close();
  }
});

test('a rejected optimistic Undo restores the confirmed game without reverting preferences', async (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const app = await undoPreviewFixture();
  try {
    app.controller.submit('Undo');
    app.controller.patch({ dark: true });
    app.controller.handleError('Undo rejected');
    assert.deepEqual(app.session().game!.players[0].resources, JSON.parse(app.after).players[0].resources);
    assert.equal(app.session().pending, false);
    assert.equal(app.session().dark, true);
    t.mock.timers.tick(8000);
    assert.equal(app.session().error, 'Undo rejected', 'the retry timer is cancelled on failure');
  } finally {
    app.close();
  }
});

test('a slow Undo acknowledgement keeps its prediction usable until confirmation', async (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const app = await undoPreviewFixture();
  try {
    app.controller.submit('Undo');
    t.mock.timers.tick(8000);
    assert.deepEqual(app.session().game!.players[0].resources, JSON.parse(app.before).players[0].resources);
    assert.equal(app.session().pending, false);
    const undone = engine.tryMove(app.after, JSON.stringify('Undo'), 0);
    await app.controller.load(engine.stripSecret(undone, 0));
    assert.equal(app.session().pending, false);
    assert.equal(app.session().error, '');
    assert.deepEqual(app.session().game!.players[0].resources, JSON.parse(app.before).players[0].resources);
  } finally {
    app.close();
  }
});

test('Undo waits for the server after a seat change or when its target snapshot was never received', async () => {
  const app = await undoPreviewFixture();
  const fresh = paymentController();
  try {
    app.controller.setPlayer(1);
    app.controller.setPlayer(0);
    fresh.controller.setPlayer(0);
    await fresh.controller.load(engine.stripSecret(app.after, 0));
    for (const current of [app, fresh]) {
      current.controller.submit('Undo');
      assert.equal(current.session().pending, true);
      assert.deepEqual(
        current.session().game!.players[0].resources,
        JSON.parse(app.after).players[0].resources,
      );
      current.controller.handleError('Undo rejected');
    }
  } finally {
    app.close();
    fresh.close();
  }
});

test('Undo uses the new branch after undoing and choosing a different collection', async () => {
  const app = await undoPreviewFixture();
  try {
    app.controller.submit('Undo');
    let raw = engine.tryMove(app.after, JSON.stringify('Undo'), 0);
    await app.controller.load(engine.stripSecret(raw, 0));
    const wood = {
      Playing: {
        Collect: {
          city_position: 'C2',
          collections: [{ position: 'C2', pile: { wood: 1 }, times: 1 }],
          action_type: 'Collect',
        },
      },
    };
    app.controller.submit(wood);
    raw = engine.tryMove(raw, JSON.stringify(wood), 0);
    await app.controller.load(engine.stripSecret(raw, 0));
    app.controller.submit('Undo');
    assert.deepEqual(app.session().game!.players[0].resources, JSON.parse(app.before).players[0].resources);
    await app.controller.load(engine.stripSecret(engine.tryMove(raw, JSON.stringify('Undo'), 0), 0));
    assert.equal(app.session().pending, false);
  } finally {
    app.close();
  }
});

test('battle playback queues rounds, slows autoplay, keeps manual results and cancels on seek or skip', (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const app = paymentController(),
    c = app.controller;
  try {
    const game = JSON.parse(fixture('combat/retreat_no.outcome1'));
    const base = {
      actor: 0,
      ended_turn: false,
      title: 'Battle',
      age: 1,
      round: 1,
      tiles: game.map.tiles,
      players: game.players,
    };
    game.board_history = {
      id: 'battle-controller',
      frames: [0, 1, 2].map((cursor) => ({ ...base, cursor })),
    };
    c.patch({ game, seat: 0 });
    c.startPlayback();
    c.stepPlayback(1);
    assert.equal(app.session().battles![0].combat.round, 1);
    assert.equal(app.session().battleAnimate, true);
    t.mock.timers.tick(10000);
    assert.equal(app.session().battles!.length, 1, 'manual result remains readable');
    assert.equal(app.session().playback!.index, 1);
    c.togglePlayback();
    t.mock.timers.tick(3000);
    assert.equal(app.session().playback!.index, 1, 'battle gets longer than the ordinary 2.5 seconds');
    t.mock.timers.tick(2000);
    assert.equal(app.session().playback!.index, 2);
    assert.equal(app.session().battles![0].combat.result, 'Greece wins');
    c.stepPlayback(-1);
    assert.equal(app.session().battleAnimate, false, 'Back inspects without reroll animation');
    assert.equal(app.session().battles![0].combat.result, undefined, 'no future result');
    c.patch({ reducedMotion: true });
    c.stepPlayback(1);
    assert.equal(app.session().battleAnimate, false);
    c.endPlayback();
    assert.deepEqual(app.session().battles, []);
    t.mock.timers.tick(20000);
    assert.deepEqual(app.session().battles, []);
  } finally {
    app.close();
  }
});

test('the first battle recorded in an older game animates live and stores only public battlefield metadata', async () => {
  const app = paymentController(),
    c = app.controller;
  try {
    let raw = fixture('combat/ship_combat');
    c.setPlayer(0);
    await c.load(engine.stripSecret(raw, 0));
    assert.equal(app.session().battles?.length ?? 0, 0);
    const expected = JSON.parse(fixture('combat/ship_combat.outcome'));
    const action = expected.log[0].rounds[0].turns[0].actions[0].action;
    raw = engine.tryMove(raw, JSON.stringify(action), 0);
    await c.load(engine.stripSecret(raw, 0));
    assert.equal(app.session().battles!.length, 1);
    assert.equal(app.session().battles![0].combat.attacker.value, 12);
    const combat = JSON.parse(raw).board_history.deltas.at(-1).combat;
    assert.deepEqual(combat, {
      round: 1,
      attacker: { player: 0, position: 'C3' },
      defender: { player: 1, position: 'D2' },
    });
    assert.deepEqual(JSON.parse(engine.stripSecret(raw, 1)).board_history.deltas.at(-1).combat, combat);
    await c.load(engine.stripSecret(raw, 0));
    assert.equal(app.session().battles!.length, 1, 'refresh must not enqueue the battle twice');
  } finally {
    app.close();
  }
});

test('real Taxes commands load as one replay action with public resources and per-city markers', async () => {
  const app = paymentController(),
    c = app.controller;
  try {
    const game = JSON.parse(fixture('advances/taxes'));
    game.players[0].resources = { mood_tokens: 3 };
    let raw = JSON.stringify(game);
    for (const action of [
      { Playing: { Custom: { action: 'Taxes' } } },
      { Response: { Payment: [{ mood_tokens: 1 }] } },
      { Response: { ResourceReward: { food: 1, wood: 1, ore: 1, gold: 1 } } },
    ])
      raw = engine.tryMove(raw, JSON.stringify(action), 0);
    assert.equal(JSON.parse(raw).board_history.deltas.length, 4);
    c.setPlayer(1);
    await c.load(engine.stripSecret(raw, 1));
    const visible = app.session().game!,
      frames = visible.board_history!.frames;
    assert.equal(frames.length, 2);
    assert.match(
      frameDetails(frames[0], frames[1], visible).caption,
      /Taxes · gained 1 food, 1 wood, 1 ore, 1 gold/,
    );
    assert.equal(frameResources(visible, frames[0].cursor, frames[1]).markers.length, 4);
    c.startPlayback();
    c.stepPlayback(1);
    assert.equal(app.session().playback!.index, 1);
    assert.equal(app.session().playback!.end, 1);
    assert.deepEqual(app.sent, []);
  } finally {
    app.close();
  }
});

test('engine resolves consecutive offline raze choices and records responses that replay without settings', async () => {
  const game = JSON.parse(await engine.init(3, [], { civilization: 'Random' }, 'auto-multi', {}));
  game.round = 3;
  game.current_player_index = (game.starting_player_index + 2) % 3;
  game.actions_left = 0;
  let raw = JSON.stringify(game);
  for (let seat = 0; seat < 3; seat++) raw = engine.setPlayerSettings(raw, seat, { skipRazeCity: true });
  raw = engine.tryMove(raw, JSON.stringify({ Playing: 'EndTurn' }), engine.currentPlayer(raw));
  for (let i = 0; i < 2; i++) {
    const seat = engine.currentPlayer(raw);
    const decision = JSON.parse(engine.webView(raw, seat)).decision;
    assert.equal(decision.name, 'Free Advance', 'unrelated choices remain manual');
    raw = engine.tryMove(
      raw,
      JSON.stringify({ Response: { SelectAdvance: decision.options[0].value } }),
      seat,
    );
  }
  const seat = engine.currentPlayer(raw);
  const decision = JSON.parse(engine.webView(raw, seat)).decision;
  const advance = JSON.stringify({ Response: { SelectAdvance: decision.options[0].value } });
  const after = engine.tryMove(raw, advance, seat);
  assert.equal(
    JSON.parse(engine.webView(after, engine.currentPlayer(after))).decision.name,
    'Determine First Player',
    'all three raze choices are skipped, while the next choice remains manual',
  );
  const frames = hydrateBoardFrames(JSON.parse(after).board_history).filter((f) => f.title === 'Raze city');
  assert.equal(frames.length, 3);
  let manual = raw;
  for (let seat = 0; seat < 3; seat++)
    manual = engine.setPlayerSettings(manual, seat, { skipRazeCity: false });
  manual = engine.tryMove(manual, advance, seat);
  for (const frame of frames) {
    assert.equal(engine.currentPlayer(manual), frame.actor);
    manual = engine.tryMove(manual, JSON.stringify({ Response: { SelectPositions: [] } }), frame.actor!);
  }
  for (const key of ['age', 'round', 'state', 'events', 'current_player_index', 'actions_left'])
    assert.deepEqual(JSON.parse(manual)[key], JSON.parse(after)[key], key);
});

test('toolbar city actions choose a fresh suitable city, while explicit map/city choices stay selected', async () => {
  const app = paymentController(),
    c = app.controller;
  try {
    const game = JSON.parse(fixture('advances/collect_free_economy'));
    const p = game.players[0];
    p.advances = [
      'Farming',
      'Mining',
      'Storage',
      'Writing',
      'PublicEducation',
      'Bartering',
      'Myths',
      'Tactics',
    ];
    p.resources = { food: 7, wood: 7, ore: 7, ideas: 7, gold: 7, mood_tokens: 7, culture_tokens: 7 };
    p.units = [];
    p.cities = [
      { position: 'A1', mood_state: 'Happy', city_pieces: { market: 0 } },
      { position: 'C2', mood_state: 'Happy', city_pieces: { academy: 0 } },
      {
        position: 'F2',
        mood_state: 'Happy',
        activations: 1,
        city_pieces: { temple: 0, market: 0, fortress: 0 },
      },
      { position: 'F5', mood_state: 'Angry', activations: 1, angry_activation: true },
    ];
    game.map.tiles = [];
    for (const col of 'ABCDEFG')
      for (let row = 1; row <= 6; row++) game.map.tiles.push([`${col}${row}`, 'Fertile']);
    c.setPlayer(0);
    await c.load(engine.stripSecret(JSON.stringify(game), 0));
    c.selectCity('F5');
    c.beginCollect();
    assert.equal(
      app.session().city,
      'C2',
      'unactivated Academy beats the equal-size city and used larger city',
    );
    assert.equal(app.session().focus, 'C2');
    assert.deepEqual(app.session().selection, [], 'do not preselect or spend resources');
    c.beginCollect('A1');
    assert.equal(app.session().city, 'A1', 'explicit city wins');
    c.selectCity('F2');
    c.openCities();
    assert.ok(['A1', 'C2'].includes(app.session().city!), 'building defaults to a usable unactivated city');
    c.openCities('F2', 'recruit');
    assert.equal(app.session().city, 'F2');
    c.openCities(undefined, 'recruit');
    assert.ok(['A1', 'C2'].includes(app.session().city!));
    assert.equal(app.session().focus, app.session().city);
    assert.deepEqual(app.sent, [], 'defaults never submit a move');
  } finally {
    app.close();
  }
});

test('influence confirmation carries through only the accepted upfront payments and stops for optional boosts', async () => {
  for (const drama of [false, true]) {
    const app = paymentController(),
      c = app.controller;
    try {
      const g = JSON.parse(fixture('base/cultural_influence_instant'));
      g.dice_roll_outcomes = [0];
      g.current_player_index = 0;
      g.players[1].cities[0].city_pieces = { temple: 1 };
      g.players[0].cities = [{ position: 'A1', mood_state: 'Happy' }];
      g.players[0].civilization = 'Rome';
      g.players[0].resources.culture_tokens = 7;
      if (drama) g.players[0].advances = [...new Set([...g.players[0].advances, 'Arts', 'Theaters'])];
      c.setPlayer(0);
      let raw = JSON.stringify(g);
      await c.load(engine.stripSecret(raw, 0));
      const target = app
        .session()
        .view!.influence!.find((t) => t.position === 'C1' && t.name === 'Temple' && !!t.free === drama)!;
      const origin = target.origins!.find((o) => o.position === target.origin)!;
      c.startInfluence(origin.action, origin.actionPayment!, origin.payment);
      for (let i = 0; i < app.sent.length; i++) {
        assert.ok(i < 3, 'no optional purchases can follow the upfront quote');
        raw = engine.tryMove(raw, app.sent[i], 0);
        await c.load(engine.stripSecret(raw, 0));
      }
      assert.equal(app.sent.length, drama ? 3 : 2);
      assert.equal(app.session().view!.influenceContext!.stage, 'boost');
      assert.equal(app.session().pending, false);
      const count = app.sent.length;
      const payment = app
        .session()
        .view!.decision!.fields[0].choices!.find((p) => Object.values(p).some(Boolean))!;
      c.submit(c.query<{ action: any }>({ kind: 'decision', values: [], payments: [payment] }).action);
      raw = engine.tryMove(raw, app.sent[count], 0);
      await c.load(engine.stripSecret(raw, 0));
      assert.equal(app.session().toast, 'Cultural influence succeeded');
    } finally {
      app.close();
    }
  }
});

test('Shogunate has a visible card-only draft path independent of its free card-play allowance', async () => {
  let raw = await engine.init(2, [], { civilization: 'ChooseCivilization' }, 'shogunate-feedback', {});
  raw = engine.tryMove(raw, JSON.stringify({ ChooseCivilization: 'Japan' }), engine.currentPlayer(raw));
  raw = engine.tryMove(raw, JSON.stringify({ ChooseCivilization: 'Rome' }), engine.currentPlayer(raw));
  const game = JSON.parse(raw),
    index = engine.currentPlayer(raw),
    p = game.players[index];
  p.advances = [...new Set([...p.advances, 'Tactics', 'Draft', 'Nationalism'])];
  p.resources.mood_tokens = 7;
  p.event_info = { ...p.event_info, 'Shogunate card': 'used' };
  p.cities[0].mood_state = 'Neutral';
  raw = JSON.stringify(game);
  const app = paymentController(),
    c = app.controller;
  try {
    c.setPlayer(index);
    await c.load(engine.stripSecret(raw, index));
    const offer = c.shogunateDraftOffers()[0];
    assert.equal(offer.position, p.cities[0].position);
    assert.deepEqual(offer.payment, { mood_tokens: 1 });
    c.beginShogunateDraft(offer.position);
    assert.equal(app.sent.length, 0, 'entry point prepares the confirmation');
    assert.equal(app.session().mode, 'city');
    assert.equal(app.session().cityTab, 'recruit');
    assert.equal(app.session().draftCard, true);
    assert.deepEqual(app.session().recruits, {});
    const quote = app.session().recruitPreview!;
    assert.ok(quote.action);
    const after = JSON.parse(engine.tryMove(raw, JSON.stringify(quote.action), index));
    assert.equal(after.players[index].event_info['Shogunate Draft'], 'used');
    assert.equal(after.players[index].event_info['Shogunate card'], 'used');
    assert.equal(after.actions_left, game.actions_left - 1);
    await c.load(engine.stripSecret(JSON.stringify(after), index));
    assert.deepEqual(c.shogunateDraftOffers(), []);
    p.advances = p.advances.filter((a: string) => a !== 'Nationalism');
    p.advances.push('Philosophy', 'Voting', 'CivilLiberties');
    await c.load(engine.stripSecret(JSON.stringify(game), index));
    const expensive = c.shogunateDraftOffers()[0];
    assert.deepEqual(expensive.payment, { mood_tokens: 2 });
    assert.equal(app.session().view?.cities[0].shogunateDraftCost, 2);
  } finally {
    app.close();
  }
});

test('pirate map guide switches incident players without moves and clears when collecting', async () => {
  const app = paymentController();
  const c = app.controller;
  try {
    const game = JSON.parse(fixture('incidents/pirates_spawn.outcome1'));
    game.events = [];
    c.setPlayer(0);
    await c.load(engine.stripSecret(JSON.stringify(game), 0));
    c.showSeaRoutes();
    c.showPirateSpawns();
    assert.equal(app.session().seaRoutes, false);
    assert.equal(app.session().pirateSpawns, true);
    c.setPirateSpawnPlayer(1);
    assert.equal(app.session().pirateSpawnPlayer, 1);
    c.setPirateSpawnPlayer(999);
    assert.equal(app.session().pirateSpawnPlayer, 1);
    assert.deepEqual(app.sent, []);
    c.beginCollect('A1');
    assert.equal(app.session().pirateSpawns, false);
  } finally {
    app.close();
  }
});

test('research confirmation always prompts Free Education afterwards instead of auto-submitting', async () => {
  for (const buy of [true, false]) {
    const app = paymentController(),
      c = app.controller;
    try {
      const g = JSON.parse(fixture('advances/free_education'));
      g.players[0].resources.ideas = 6;
      let raw = JSON.stringify(g);
      c.setPlayer(0);
      await c.load(engine.stripSecret(raw, 0));
      const advance = app.session().view!.advances.find((a) => a.id === 'Irrigation')!;
      assert.ok(advance.action);
      const before = raw;
      assert.deepEqual(c.researchPlan(advance.action!), { eligible: true, affordable: true, combined: true });
      assert.equal(raw, before, 'quoting never changes the save');
      c.submit(advance.action!, advance.actionPayment);
      assert.equal(app.sent.length, 1, 'only the research action is submitted upfront');
      raw = engine.tryMove(raw, app.sent[0], 0);
      await c.load(engine.stripSecret(raw, 0));
      assert.equal(app.sent.length, 1, 'Free Education must prompt after research rather than auto-submitting');
      assert.equal(app.session().view!.decision!.origin!.Advance, 'FreeEducation');
      assert.equal(app.session().mode, 'overview');
      const response = c.query<{ action: any }>({
        kind: 'decision',
        values: [],
        payments: [buy ? { ideas: 1 } : {}],
      }).action;
      c.submit(response);
      assert.equal(app.sent.length, 2);
      raw = engine.tryMove(raw, app.sent[1], 0);
      await c.load(engine.stripSecret(raw, 0));
      const p = JSON.parse(raw).players[0];
      assert.equal(
        p.resources.ideas,
        6 - (advance.action as any).Playing.Advance.payment.ideas - Number(buy),
      );
      assert.equal(p.resources.mood_tokens, 12 + Number(buy));
      assert.equal(app.session().view!.decision, null);
    } finally {
      app.close();
    }
  }
});

test('home-at-bottom changes from platform preferences never submit moves or write preferences back', () => {
  const app = paymentController(),
    c = app.controller;
  try {
    assert.equal(app.session().homeAtBottom, false);
    c.setPreferences({ homeAtBottom: true });
    assert.equal(app.session().homeAtBottom, true);
    c.setPreferences({ homeAtBottom: false });
    assert.equal(app.session().homeAtBottom, false);
    c.setPreferences({});
    assert.equal(app.session().homeAtBottom, false);
    assert.deepEqual(app.preferences, []);
    assert.deepEqual(app.sent, []);
  } finally {
    app.close();
  }
});

test('recap navigation skips empty phases across multiple opponents while keeping real actions', () => {
  const app = paymentController(),
    c = app.controller;
  try {
    const frames = [
      { cursor: 0, actor: 0, title: 'End turn', ended_turn: true },
      { cursor: 1, actor: 1, title: 'Move' },
      { cursor: 2, actor: 1, title: 'End turn', ended_turn: true },
      { cursor: 3, actor: 2, title: 'Raze city' },
      { cursor: 4, actor: 2, title: 'Research' },
      { cursor: 5, actor: 2, title: 'End turn', ended_turn: true },
    ].map((frame) => ({ players: [], tiles: [], age: 1, round: 1, ended_turn: false, ...frame }));
    c.patch({
      game: {
        state: 'Playing',
        players: [],
        map: { tiles: [] },
        current_player_index: 0,
        actions_left: 3,
        age: 1,
        round: 1,
        log_index: 0,
        board_history: { id: 'empty-phase-recap', frames },
      },
      seat: 0,
    });
    c.replayLastTurn();
    assert.deepEqual(app.session().playback!.steps, [0, 1, 4]);
    assert.equal(app.session().playback!.end, 4);
    c.stepPlayback(1);
    assert.equal(app.session().playback!.frame!.title, 'Move');
    c.stepPlayback(1);
    assert.equal(app.session().playback!.frame!.title, 'Research');
    c.stepPlayback(-1);
    assert.equal(app.session().playback!.frame!.title, 'Move');
    c.seekPlayback(3);
    assert.equal(
      app.session().playback!.frame!.cursor,
      3,
      'BGS seeking switches to full replay and preserves exact quiet-frame cursors',
    );
    assert.deepEqual(app.sent, []);
  } finally {
    app.close();
  }
});

test('city, tile and unit clicks inspect the same city until Move is opened', async () => {
  const app = paymentController(),
    c = app.controller;
  try {
    const raw = fixture('advances/writing');
    c.setPlayer(0);
    await c.load(engine.stripSecret(raw, 0));
    const unit = app
      .session()
      .view!.units!.find((u) => app.session().view!.cities.some((city) => city.position === u.position))!;
    assert.ok(unit);
    for (const pick of [
      { kind: 'tile' },
      { kind: 'city', player: 0 },
      { kind: 'unit', player: 0, unit: unit.id },
      { kind: 'units', player: 0 },
    ] as const) {
      c.selectTile(unit.position, pick);
      assert.equal(app.session().mode, 'overview');
      assert.equal(app.session().tilePanel, true);
      assert.equal(app.session().focus, unit.position);
      assert.equal(app.session().city, unit.position);
      assert.deepEqual(app.session().selectedUnits, []);
    }
    c.inspectTile(unit.position);
    assert.equal(app.session().tilePanel, true, 'the city dock opens these same tile details');
    c.openSettlers();
    c.selectTile(unit.position, { kind: 'unit', player: 0, unit: unit.id });
    assert.equal(app.session().mode, 'settlers');
    assert.ok(app.session().selectedUnits.includes(unit.id));
    assert.deepEqual(app.sent, [], 'inspection and selection never submit a move');
  } finally {
    app.close();
  }
});

test('automatic next movement group selects all its units after a group finishes moving', async () => {
  const app = paymentController(),
    c = app.controller;
  try {
    const g = JSON.parse(fixture('movement/movement'));
    g.players[0].advances.push('Tactics');
    g.players[0].units.push({ id: 8, position: 'B2', unit_type: 'Settler' });
    g.players[0].next_unit_id = 9;
    c.setPlayer(0);
    await c.load(engine.stripSecret(JSON.stringify(g), 0));
    c.focusUnitPosition('C2');
    g.state.Movement.moved_units = [0, 1, 2, 3, 5, 6, 7];
    await c.load(engine.stripSecret(JSON.stringify(g), 0));
    assert.equal(app.session().unitPosition, 'B2');
    assert.deepEqual(app.session().selectedUnits, [4, 8]);
    assert.deepEqual(app.sent, [], 'preselection does not perform a move');
  } finally {
    app.close();
  }
});

test('Sri Gupta Golden Age opens the research tree and can be selected through the controller', async () => {
  const app = paymentController(),
    c = app.controller;
  try {
    let game = JSON.parse(await engine.init(2, [], { civilization: 'Random' }, 'golden-age-ui', {}));
    const seat = engine.currentPlayer(JSON.stringify(game)),
      player = game.players[seat];
    player.civilization = 'India';
    player.units.push({
      id: player.next_unit_id++,
      position: player.cities[0].position,
      unit_type: { Leader: 'SriGupta' },
    });
    player.resources = { food: 7, wood: 7, ore: 7, ideas: 7, gold: 7, mood_tokens: 8, culture_tokens: 8 };
    player.resource_limit.food = 7;
    game.actions_left = 0;
    c.setPlayer(seat);
    await c.load(engine.stripSecret(JSON.stringify(game), seat));
    const offer = app.session().view!.specialActions!.find((action) => action.name === 'Golden Age')!;
    assert.ok(offer);
    assert.equal(offer.free, true);
    c.patch({ abilitiesOpen: true });
    c.submit(offer.action, offer.cost);
    let processed = 0;
    while (processed < app.sent.length) {
      game = JSON.parse(engine.tryMove(JSON.stringify(game), app.sent[processed++], seat));
      await c.load(engine.stripSecret(JSON.stringify(game), seat));
    }
    assert.equal(app.session().mode, 'research');
    assert.equal(app.session().view!.decision!.advanceMode, 'paid');
    const writing = app.session().view!.advances.find((advance) => advance.id === 'Writing')!;
    c.submit(writing.action!);
    assert.deepEqual(JSON.parse(app.sent[processed]), { Response: { SelectAdvance: 'Writing' } });
  } finally {
    app.close();
  }
});

test('exploration previews four tiles before a second destination click submits', async () => {
  const app = paymentController(),
    c = app.controller;
  try {
    const raw = await engine.init(2, [], { civilization: 'Random' }, 'exploration-selection', {});
    const seat = engine.currentPlayer(raw);
    c.setPlayer(seat);
    await c.load(engine.stripSecret(raw, seat));
    c.openSettlers();
    const destinations = app.session().moveDestinations.filter((d) => d.terrain === 'Unexplored');
    assert.ok(destinations.length >= 2);
    const [first, second] = destinations;
    c.selectTile(first.position);
    assert.deepEqual(app.sent, []);
    assert.equal(explorationPreview(app.session()).length, 4);
    c.selectTile(second.position);
    assert.deepEqual(app.sent, [], 'changing destination needs another click');
    c.selectUnits(app.session().selectedUnits, second.position);
    c.selectTile(second.position);
    assert.deepEqual(app.sent, [], 'changing units requires a fresh first click');
    c.selectTile(second.position);
    assert.deepEqual(
      app.sent.map((m) => JSON.parse(m)),
      [second.action],
    );
    assert.doesNotThrow(() => engine.tryMove(raw, app.sent[0], seat));
  } finally {
    app.close();
  }
});

test('spectator map guides keep inspection separate from seats, moves and private hands', async () => {
  const app = paymentController(), c = app.controller;
  try {
    c.setPlayer(undefined);
    const raw = JSON.parse(fixture('advances/trade_routes'));
    const dealt = JSON.parse(await engine.init(2, [], {}, 'spectator-private', {}));
    for (const index of [0, 1]) {
      raw.players[index].action_cards = dealt.players[index].action_cards;
      raw.players[index].objective_cards = dealt.players[index].objective_cards;
      assert(raw.players[index].objective_cards.length > 0);
    }
    const publicState = engine.stripSecret(JSON.stringify(raw), undefined);
    await c.load(publicState);
    const game = app.session().game;
    const active = app.session().view!.activePlayer;
    const assertPublic = () => {
      const s = app.session();
      assert.equal(s.seat, undefined);
      assert.equal(s.view!.activePlayer, active);
      assert.equal(s.view!.canPlay, false);
      assert.deepEqual(s.view!.cities, []);
      assert.deepEqual(s.view!.objectiveCards, []);
      assert.deepEqual(s.view!.wonderCards, []);
      assert.equal(s.view!.actionCards?.length ?? 0, 0);
      assert.equal(s.game, game, 'inspection does not reload as the selected player');
      for (const player of s.game!.players.slice(0, 2)) {
        assert(player.objective_cards?.every(id => id === 0), 'private objective identities stay stripped');
      }
    };
    for (const player of app.session().view!.players) {
      c.showTradeRoutes();
      c.patch({ tradeRoutePlayer: player.index, showRegions: true, regionPlayer: player.index });
      assertPublic();
      c.showTradeRoutes(false);
      c.showTradeRoutes();
      assert.equal(app.session().tradeRoutePlayer, player.index, 'explicit inspection survives reopening');
      c.showSeaRoutes();
      c.showPirateSpawns();
      c.setPirateSpawnPlayer(player.index);
      c.showPirateSpawns(true, 'barbarians');
      c.toggleMapView();
      c.selectTile('C2');
      c.submit({ Playing: 'EndTurn' });
      assertPublic();
    }
    assert.deepEqual(app.sent, []);
    assert.deepEqual(app.settings, []);
  } finally { app.close(); }
});

test('trade-route toggle is read-only and exclusive with other map guides', async () => {
  const app = paymentController(),
    c = app.controller;
  try {
    c.setPlayer(0);
    await c.load(engine.stripSecret(fixture('advances/trade_routes'), 0));
    const game = app.session().game;
    c.showTradeRoutes();
    assert.equal(app.session().tradeRoutes, true);
    assert.equal(app.session().tradeRoutePlayer, 0);
    c.showSeaRoutes();
    assert.equal(app.session().tradeRoutes, false);
    c.showTradeRoutes();
    assert.equal(app.session().seaRoutes, false);
    c.showPirateSpawns(true, 'barbarians');
    assert.equal(app.session().tradeRoutes, false);
    c.showTradeRoutes(false);
    assert.equal(app.session().game, game);
    assert.deepEqual(app.sent, []);
  } finally {
    app.close();
  }
});


for (const predictions of [true, false]) test(`boarding across two ships spends one group move (prediction ${predictions})`, async () => {
  const app = paymentController(), c = app.controller;
  try {
    const g = JSON.parse(fixture('movement/ship_embark'));
    g.players[0].advances.push('Tactics');
    g.players[0].units = [
      {id:0,unit_type:'Infantry',position:'B3'},
      {id:1,unit_type:'Infantry',position:'B3'},
      {id:2,unit_type:'Settler',position:'B3'},
      {id:7,unit_type:'Ship',position:'C3'},
      {id:8,unit_type:'Ship',position:'C3'},
    ];
    c.setPlayer(0);
    let raw = JSON.stringify(g);
    await c.load(engine.stripSecret(raw,0));
    (c as any).predictions = predictions;
    c.openUnits([0,1,2]);
    const destination = app.session().moveDestinations.find(d => d.position === 'C3' && d.boarding);
    assert(destination?.boarding);
    assert.equal(destination.boarding.length,2);
    c.chooseMoveDestination('C3');
    assert.equal(app.sent.length,1,'One-click fleet boarding submits atomically without dropdowns');
    raw = engine.tryMove(raw,app.sent[0],0);
    await c.load(engine.stripSecret(raw,0));
    assert.equal(app.sent.length,1,'No queued follow-up with stale carrier IDs');
    const after = JSON.parse(raw);
    assert.equal(after.state.Movement.movement_actions_left,g.state.Movement.movement_actions_left-1);
    const shipIds = new Set(after.players[0].units.filter((u:any) => u.unit_type==='Ship').map((u:any) => u.id));
    assert.equal(after.players[0].units.filter((u:any) => shipIds.has(u.carrier_id)).length, 3);
  } finally {app.close();}
});

test('sea-space transport pool relays cargo onto unmoved ships and submits transport_units', async () => {
  const app = paymentController(), c = app.controller;
  try {
    const g = JSON.parse(fixture('movement/ship_navigation_unit_test'));
    g.current_player_index = 0;
    g.actions_left = 2;
    g.state = { Movement: { movement_actions_left: 2, moved_units: [10, 14] } };
    g.map.tiles = g.map.tiles.map(([p]: [string, unknown]) => [
      p,
      ['E7', 'F7', 'F8', 'G8'].includes(p) ? 'Water' : 'Fertile',
    ]);
    for (const [pos, terrain] of [['F8', 'Water'], ['G8', 'Water'], ['H8', 'Fertile']] as const) {
      if (!g.map.tiles.some(([p]: [string, unknown]) => p === pos)) g.map.tiles.push([pos, terrain]);
    }
    for (const p of g.players) { p.units = []; p.cities = []; }
    g.players[0].civilization = 'Phoenicia';
    g.players[0].advances = ['Tactics', 'Navigation'];
    g.players[0].units = [
      { id: 1, position: 'E7', unit_type: 'Ship' },
      { id: 2, position: 'E7', unit_type: 'Ship' },
      { id: 7, position: 'E7', unit_type: 'Settler', carrier_id: 2 },
      { id: 10, position: 'E7', unit_type: 'Ship' },
      { id: 3, position: 'E7', unit_type: 'Infantry', carrier_id: 10 },
      { id: 5, position: 'E7', unit_type: 'Infantry', carrier_id: 10 },
      { id: 14, position: 'E7', unit_type: 'Ship' },
      { id: 12, position: 'E7', unit_type: 'Infantry', carrier_id: 14 },
      { id: 13, position: 'E7', unit_type: { Leader: 'Pygmalion' }, carrier_id: 14 },
    ];
    c.setPlayer(0);
    let raw = JSON.stringify(g);
    await c.load(engine.stripSecret(raw, 0));

    c.openSettlers();
    const viewUnits = app.session().view?.units ?? [];
    for (const id of [10, 14]) {
      assert.ok(
        viewUnits.find((u) => u.id === id)?.movementNotes?.some((n) => n.startsWith('Already moved')),
        `moved ship #${id} reports Already moved`,
      );
    }
    for (const id of [1, 2]) {
      assert.ok(
        !viewUnits.find((u) => u.id === id)?.movementNotes?.some((n) => n.startsWith('Already moved')),
        `unmoved ship #${id} does not report Already moved`,
      );
    }
    assert.deepEqual([...app.session().selectedUnits].sort((a, b) => a - b), [1, 2, 7]);
    assert.ok(app.session().moveDestinations.some(d => d.position === 'G8'));

    // Swap Settler #7 for the 4 army units arrived on moved ships #10 and #14.
    c.selectUnits([1, 2, 3, 5, 12, 13]);
    assert.ok(app.session().moveDestinations.some(d => d.position === 'G8'));
    c.chooseMoveDestination('G8');
    assert.equal(app.sent.length, 1);
    const move = JSON.parse(app.sent[0]).Movement.Move;
    assert.deepEqual(move.units, [1, 2]);
    assert.equal(move.destination, 'G8');
    assert.deepEqual(move.transport_units, [3, 5, 12, 13]);

    raw = engine.tryMove(raw, app.sent[0], 0);
    const after = JSON.parse(raw);
    const g8Ships = after.players[0].units.filter((u: any) => u.position === 'G8' && u.unit_type === 'Ship');
    assert.deepEqual(g8Ships.map((u: any) => u.id).sort((a: number, b: number) => a - b), [1, 2]);
    const g8ShipIds = new Set(g8Ships.map((u: any) => u.id));
    assert.deepEqual(
      after.players[0].units
        .filter((u: any) => u.position === 'G8' && g8ShipIds.has(u.carrier_id))
        .map((p: any) => p.id)
        .sort((a: number, b: number) => a - b),
      [3, 5, 12, 13],
    );
    const e7ShipIds = new Set(
      after.players[0].units.filter((u: any) => u.position === 'E7' && u.unit_type === 'Ship').map((u: any) => u.id),
    );
    const e7Carried = after.players[0].units
      .filter((u: any) => u.position === 'E7' && e7ShipIds.has(u.carrier_id))
      .map((p: any) => p.id);
    assert.deepEqual(e7Carried, [7]);
    assert.deepEqual(after.state.Movement.moved_units, [10, 14, 1, 2]);
  } finally { app.close(); }
});


test('port construction chooses a legal sea hex on the map and preserves payment', async () => {
  const app=paymentController(), c=app.controller;
  try {
    const raw=fixture('base/construct_port');
    c.setPlayer(0); await c.load(engine.stripSecret(raw,0));
    c.selectCity('C2'); c.patch({mode:'city',cityTab:'build'});
    c.choosePortOnMap({gold:3});
    assert.equal(app.session().mode,'port');
    assert.deepEqual(app.session().portPlacement!.choices.map(c=>c.position).sort(),['C3','D2']);
    c.selectTile('A1'); assert.equal(app.sent.length,0);
    c.selectTile('D2'); assert.equal(app.sent.length,1);
    const after=JSON.parse(engine.tryMove(raw,app.sent[0],0));
    assert.equal(after.players[0].cities.find((c:any)=>c.position==='C2').port_position,'D2');
    assert.deepEqual(JSON.parse(app.sent[0]).Playing.Construct.payment,{gold:3});
    assert.equal(app.session().portPlacement,undefined);
  } finally {app.close();}
});

test('port map choice cancels without building and closes on changed game state', async () => {
  const app=paymentController(),c=app.controller;
  try {
    const raw=fixture('base/construct_port'); c.setPlayer(0); await c.load(engine.stripSecret(raw,0));
    c.selectCity('C2');c.choosePortOnMap({gold:3});c.patch({mode:'city'});
    assert.equal(app.session().portPlacement,undefined);assert.equal(app.sent.length,0);
    c.choosePortOnMap({gold:3});
    const changed=JSON.parse(raw);changed.actions_left=1;
    await c.load(engine.stripSecret(JSON.stringify(changed),0));
    assert.equal(app.session().portPlacement,undefined);
  } finally {app.close();}
});

test('triggered event rules appear live and replay pauses on their historical frame', async () => {
  const app=paymentController(),c=app.controller;
  try {
    const setup=JSON.parse(fixture('incidents/pandemics/fire'));
    setup.map.tiles=setup.map.tiles.map(([position,terrain]:any[])=>[position,terrain==='Forest'?'Fertile':terrain]);
    let raw=JSON.stringify(setup);
    c.setPlayer(0);await c.load(engine.stripSecret(raw,0));
    raw=engine.tryMove(raw,JSON.stringify({Playing:{Advance:{advance:'Storage',payment:{gold:2}}}}),0);
    await c.load(engine.stripSecret(raw,0));
    assert(app.session().eventNotices?.some(n=>n.name==='Fire' && n.rules.length));
    c.patch({eventNotices:[]}); await c.load(engine.stripSecret(raw,0));
    assert.equal(app.session().eventNotices?.length,0);
    raw=engine.tryMove(raw,JSON.stringify({Playing:'EndTurn'}),0);
    await c.load(engine.stripSecret(raw,0));
    c.startPlayback();
    const frames=app.session().game!.board_history!.frames;
    const index=frames.findIndex((f,i)=>i>0 && eventNotices(app.session().game!,app.session().view!,frames[i-1].cursor,f.cursor).length);
    assert(index>0 && index<app.session().playback!.end, 'The event is not the final replay step');
    (c as any).showPlaybackFrame(index,true);
    assert(app.session().playback?.events?.some(n=>n.name==='Fire'));
    assert.equal(app.session().playback?.playing,false);
    c.seekPlayback(frames[0].cursor);
    assert.equal(app.session().playback?.events?.length,0);
  } finally {app.close();}
});

test('adjacent battle with Roads chooses the free route without a payment picker', async () => {
  const app = paymentController(), c = app.controller;
  try {
    const g = JSON.parse(fixture('movement/movement'));
    g.current_player_index = 0;
    g.players[0].advances.push('Tactics', 'Roads');
    g.players[0].resources = { food: 7, ore: 7, gold: 7 };
    c.setPlayer(0);
    await c.load(engine.stripSecret(JSON.stringify(g), 0));
    c.openUnits([0]);
    const offers = app.session().moveDestinations.filter(d => d.position === 'C1');
    assert.equal(offers.length, 1, 'no paid Roads routes for a one-step battle');
    assert.deepEqual(offers[0].payment, {});
    c.chooseMoveDestination('C1');
    assert.equal(app.session().moveDestination, app.session().moveDestinations.indexOf(offers[0]), 'the only route is selected immediately');
    assert.deepEqual(app.sent, [], 'the battle still needs its normal preview');
    c.chooseMoveDestination('C1');
    assert.deepEqual(app.sent.map(a => JSON.parse(a)), [offers[0].action]);
  } finally { app.close(); }
});

test('Roads offers food/gold choices before an attack and submits the selected payment', async () => {
  const app = paymentController(), c = app.controller;
  try {
    const g = JSON.parse(fixture('advances/roads_unit_test'));
    g.current_player_index = 1;
    g.players[1].resources = { food: 1, ore: 1, gold: 2 };
    const target = g.players[1].cities.find((city: any) => city.position === 'F7');
    g.players[1].cities = g.players[1].cities.filter((city: any) => city.position !== 'F7');
    g.players[0].cities.push(target);
    c.setPlayer(1);
    await c.load(engine.stripSecret(JSON.stringify(g), 1));
    c.openUnits([0, 1]);
    const offers = app.session().moveDestinations.filter(d => d.position === 'F7');
    assert.deepEqual(offers.map(d => d.payment), [
      { food: 1, ore: 1 }, { ore: 1, gold: 1 }, { food: 1, gold: 1 }, { gold: 2 },
    ]);
    for (const offer of offers)
      assert.doesNotThrow(() => engine.tryMove(JSON.stringify(g), JSON.stringify(offer.action), 1));
    c.chooseMoveDestination('F7');
    assert.deepEqual(app.sent, []);
    const index = app.session().moveDestinations.findIndex(d => d.position === 'F7' && d.payment.gold === 2);
    c.chooseMoveRoute(index);
    assert.deepEqual(app.sent, [], 'choosing payment previews the battle without starting it');
    const action = app.session().moveDestinations[index].action;
    c.chooseMoveRoute(index);
    assert.deepEqual(app.sent.map(a => JSON.parse(a)), [action]);
    assert.doesNotThrow(() => engine.tryMove(JSON.stringify(g), app.sent[0], 1));
  } finally { app.close(); }
});

test('Roads retains the gold-only fallback when ordinary resources are missing', async () => {
  const app = paymentController(), c = app.controller;
  try {
    const g = JSON.parse(fixture('advances/roads_unit_test'));
    g.current_player_index = 1;
    g.players[1].resources = { gold: 2 };
    c.setPlayer(1);
    await c.load(engine.stripSecret(JSON.stringify(g), 1));
    c.openUnits([0, 1]);
    const offers = app.session().moveDestinations.filter(d => d.position === 'F7');
    assert.deepEqual(offers.map(d => d.payment), [{ gold: 2 }]);
    c.chooseMoveDestination('F7');
    assert.deepEqual(app.sent.map(a => JSON.parse(a)), [offers[0].action]);
    assert.doesNotThrow(() => engine.tryMove(JSON.stringify(g), app.sent[0], 1));
  } finally { app.close(); }
});

test('Collect preselects all tiles only when their count equals capacity', async () => {
  const app = paymentController(), c = app.controller;
  try {
    const raw = await engine.init(2, [], {}, 'collect-all-tiles', {});
    const g = JSON.parse(raw), seat = engine.currentPlayer(raw);
    c.setPlayer(seat);
    await c.load(engine.stripSecret(raw, seat));
    const city = app.session().view!.cities[0];
    const positions = [...new Set(city.choices.map(choice => choice.position))];
    assert(positions.length > city.capacity);
    c.beginCollect(city.position);
    assert.equal(app.session().selection.length, 0);
    const keep = positions.slice(0, city.capacity);
    for (const tile of g.map.tiles) if (positions.includes(tile[0]) && !keep.includes(tile[0])) tile[1] = 'Barren';
    await c.load(engine.stripSecret(JSON.stringify(g), seat));
    c.beginCollect(city.position);
    assert.deepEqual(app.session().selection.map(choice => choice.position).sort(), [...keep].sort());
    assert(app.session().preview?.action);
    assert.deepEqual(app.sent, []);
    c.collectFromTile(city.position, keep[0]);
    assert.equal(app.session().selection.length, city.capacity, 'opening from a preselected tile must not deselect it');
    c.toggleChoice(app.session().selection[0]);
    assert.equal(app.session().selection.length, city.capacity - 1, 'manual deselection remains available');
  } finally { app.close(); }
});

test('Rituals happiness lets the player choose repeated resources or a mixed payment', async () => {
  const app = paymentController(), c = app.controller;
  try {
    const game = JSON.parse(fixture('advances/increase_happiness_voting'));
    game.players[0].advances.push('Myths', 'Rituals');
    game.players[0].resources = { food: 7, wood: 7, ore: 7, ideas: 7, gold: 7, mood_tokens: 7 };
    const raw = JSON.stringify(game);
    c.setPlayer(0);
    await c.load(engine.stripSecret(raw, 0));
    c.beginHappiness('C2', false);
    c.setHappinessCity('C2', 2);
    const base = happinessPreview(app.session(), (input) => c.query(input), undefined, undefined, undefined, true);
    const total = Object.values(base.payment).reduce((sum, n) => sum + (n ?? 0), 0);
    assert(total > 1);
    assert(base.field?.resources.includes('food'));
    for (const payment of [{ food: total }, { food: total - 1, ore: 1 }]) {
      const quote = happinessPreview(app.session(), (input) => c.query(input), undefined, undefined, payment);
      assert(quote.action, JSON.stringify(quote));
      assert.deepEqual(quote.payment, payment);
      const after = JSON.parse(engine.tryMove(raw, JSON.stringify(quote.action), 0));
      assert.equal(after.players[0].resources.food, 7 - payment.food);
      assert.equal(after.players[0].resources.ore, 7 - (payment.ore ?? 0));
    }
    const invalid = happinessPreview(app.session(), (input) => c.query(input), undefined, undefined, { food: 1 });
    assert.equal(invalid.action, null, 'underpayment cannot be submitted');
  } finally {
    app.close();
  }
});

test('Viking ship conversion takes priority over passenger-only landing', async () => {
  const app = paymentController(), c = app.controller;
  try {
    const game = JSON.parse(fixture('civilizations/vikings/ship_construction'));
    game.players[0].units = [
      { id: 3, position: 'D2', unit_type: 'Ship' },
      { id: 4, position: 'D2', unit_type: 'Infantry', carrier_id: 3 },
      { id: 5, position: 'D2', unit_type: 'Infantry', carrier_id: 3 },
    ];
    c.setPlayer(0);
    await c.load(engine.stripSecret(JSON.stringify(game), 0));
    c.openUnits([3]);
    assert.ok(app.session().moveDestinations.some(d => d.position === 'C2'));
    assert.ok(app.session().landingTargets?.includes('C2'));
    c.selectTile('C2');
    assert.equal(app.sent.length, 1);
    const move = JSON.parse(app.sent[0]).Movement.Move;
    assert.deepEqual(move.units, [3]);
    assert.equal(move.destination, 'C2');
    assert.equal(app.session().disembarkCarriers, undefined);
  } finally { app.close(); }
});

test('spectators and replay viewers can inspect hexes without sending game actions', async () => {
  const app=paymentController(),c=app.controller;
  try {
    const raw=await engine.init(2,[],{},'inspect-replay',{});
    await c.load(engine.stripSecret(raw,-1));
    c.patch({seat:undefined});
    c.selectTile('C2');
    assert.equal(app.session().focus,'C2');
    assert.equal(app.session().tilePanel,true);
    const frame={cursor:0,actor:0,ended_turn:false,title:'Before',age:1,round:1,tiles:[['C2','Water']],players:[]} as any;
    c.patch({tilePanel:false,playback:{frame,index:0,total:1,start:0,end:0,range:'all',automatic:false,playing:false,animate:false}});
    c.selectTile('C2');
    assert.equal(app.session().tilePanel,true);
    assert.equal(app.session().playback?.frame,frame);
    assert.equal(app.sent.length,0);
  } finally {app.close();}
});

test('city collection prefers eligible free actions, including Tributes only in the leader city', async () => {
  const app = paymentController(), c = app.controller;
  try {
    c.setPlayer(0);
    const game = JSON.parse(fixture('advances/collect_free_economy'));
    await c.load(engine.stripSecret(JSON.stringify(game), 0));
    c.beginCollect('A1');
    assert.equal(app.session().view!.collectActions!.find(a => JSON.stringify(a.value) === JSON.stringify(app.session().collectVariant))!.name, 'Free Economy');
    game.players[0].advances = game.players[0].advances.filter((a: string) => a !== 'FreeEconomy');
    game.players[0].civilization = 'Aztecs';
    game.players[0].units[0].unit_type = { Leader: 'Acamapichtli' };
    await c.load(engine.stripSecret(JSON.stringify(game), 0));
    c.beginCollect('C2');
    const tribute = app.session().view!.collectActions!.find(a => a.name === 'Tributes');
    assert(tribute);
    assert.deepEqual(app.session().collectVariant, tribute.value);
    c.beginCollect('A1');
    assert.equal(app.session().collectVariant, 'Collect');
    assert.deepEqual(app.sent, []);
  } finally { app.close(); }
});

test('forced collection preselects single-choice tiles while leaving Port resource choices open', async () => {
  const app = paymentController(), c = app.controller;
  try {
    const raw = await engine.init(2, [], {}, 'collect-port-choices', {});
    const game = JSON.parse(raw), seat = engine.currentPlayer(raw), player = game.players[seat];
    player.advances.push('Fishing');
    const city = player.cities[0];
    city.mood_state = 'Happy';
    city.city_pieces = { port: seat };
    c.setPlayer(seat);
    await c.load(engine.stripSecret(JSON.stringify(game), seat));
    const initial = app.session().view!.cities[0];
    const neighbors = [...new Set(initial.choices.filter(choice => choice.position !== city.position).map(choice => choice.position))];
    const [other, forced] = neighbors;
    for (const tile of game.map.tiles) tile[1] = tile[0] === city.position || tile[0] === forced ? 'Fertile' : tile[0] === other ? 'Water' : 'Barren';
    city.port_position = other;
    await c.load(engine.stripSecret(JSON.stringify(game), seat));
    const options = app.session().view!.cities[0];
    assert.equal(options.capacity, 3);
    assert(options.choices.filter(choice => choice.position === other).length > 1);
    c.beginCollect(city.position);
    assert.deepEqual(app.session().selection.map(choice => choice.position).sort(), [city.position, forced].sort());
    c.selectCollectionTile(other);
    assert.equal(app.session().collectionTile, other);
    c.toggleChoice(options.choices.find(choice => choice.position === other)!);
    assert.equal(app.session().selection.length, 3);
    assert(app.session().preview?.action);
    assert.deepEqual(app.sent, []);
  } finally { app.close(); }
});

test('ordinary collection choices reject extra tiles without losing the valid preview', async () => {
  const app = paymentController(), c = app.controller;
  try {
    const raw = await engine.init(2, [], {}, 'collect-all-tiles', {});
    const seat = engine.currentPlayer(raw);
    c.setPlayer(seat);
    await c.load(engine.stripSecret(raw, seat));
    const city = app.session().view!.cities[0];
    const choices = [...new Map(city.choices.map(choice => [choice.position, choice])).values()];
    assert(choices.length > city.capacity);
    c.beginCollect(city.position);
    for (const choice of choices.slice(0, city.capacity)) c.toggleChoice(choice);
    assert(app.session().preview?.action);
    const extra = choices[city.capacity];
    const preview = app.session().preview;
    c.toggleChoice(extra);
    c.selectCollectionTile(extra.position);
    c.selectTile(extra.position);
    assert(!app.session().selection.some(choice => choice.position === extra.position));
    assert.equal(app.session().selection.length, city.capacity);
    assert.equal(app.session().preview, preview);
    assert.match(app.session().error, /Remove a selection/);
    assert.deepEqual(app.sent, []);
    c.selectTile(choices[0].position);
    assert.equal(app.session().selection.length, city.capacity - 1);
    c.selectTile(extra.position);
    assert.equal(app.session().selection.length, city.capacity);
    assert(app.session().selection.some(choice => choice.position === extra.position));
    assert.equal(app.session().error, '');
    assert(app.session().preview?.action);
    c.collect();
    assert.equal(app.sent.length, 1);
  } finally { app.close(); }
});

test('full collection blocks a dual-choice tile but allows replacement and map deselection', async () => {
  const app = paymentController(), c = app.controller;
  try {
    const raw = await engine.init(2, [], {}, 'collect-port-choices', {});
    const game = JSON.parse(raw), seat = engine.currentPlayer(raw), player = game.players[seat];
    player.advances.push('Fishing');
    const city = player.cities[0];
    city.mood_state = 'Happy';
    city.city_pieces = { port: seat, academy: seat };
    c.setPlayer(seat);
    await c.load(engine.stripSecret(JSON.stringify(game), seat));
    const other = app.session().view!.cities[0].choices.find(choice => choice.position !== city.position)!.position;
    for (const tile of game.map.tiles) tile[1] = tile[0] === other ? 'Water' : 'Fertile';
    city.port_position = other;
    await c.load(engine.stripSecret(JSON.stringify(game), seat));
    const options = app.session().view!.cities[0];
    assert.equal(options.capacity, 4);
    const dual = options.choices.filter(choice => choice.position === other);
    assert(dual.length > 1);
    const ordinary = options.choices.filter(choice => choice.position !== other);
    assert(ordinary.length >= 4);
    c.beginCollect(city.position);
    for (const choice of ordinary.slice(0, 4)) c.toggleChoice(choice);
    const selection = app.session().selection, preview = app.session().preview;
    assert.equal(selection.length, 4);
    assert(preview?.action);
    c.selectTile(other);
    assert.equal(app.session().collectionTile, null, 'a full collection must not open a new tile chooser');
    for (const choice of dual) c.toggleChoice(choice); // List or an already-open chooser.
    assert.equal(app.session().selection, selection);
    assert.equal(app.session().preview, preview);
    assert.match(app.session().error, /Choose up to 4/);
    c.selectTile(ordinary[0].position);
    c.selectTile(other);
    assert.equal(app.session().collectionTile, other);
    c.toggleChoice(dual[0]);
    assert.equal(app.session().selection.length, 4);
    c.toggleChoice(dual[1]); // The list can still change resources at capacity.
    assert.deepEqual(app.session().selection.find(choice => choice.position === other)?.pile, dual[1].pile);
    assert.equal(app.session().selection.length, 4);
    c.selectTile(other);
    assert.equal(app.session().collectionTile, null);
    assert.equal(app.session().selection.length, 3);
    assert(!app.session().selection.some(choice => choice.position === other));
    assert.equal(app.session().error, '');
    assert(app.session().preview?.action);
    assert.deepEqual(app.sent, []);
  } finally { app.close(); }
});

function mismatchState(raw: string, opponent: number) {
  const game = JSON.parse(raw);
  game.players[opponent].resources.wood = (game.players[opponent].resources.wood ?? 0) + 1;
  return JSON.stringify(game);
}

test('prediction mismatch on research still presents the Free Education prompt afterwards', async () => {
  const app = paymentController(),
    c = app.controller;
  try {
    const g = JSON.parse(fixture('advances/free_education'));
    g.players[0].resources.ideas = 6;
    let raw = JSON.stringify(g);
    c.setPlayer(0);
    await c.load(engine.stripSecret(raw, 0));
    const advance = app.session().view!.advances.find((a) => a.id === 'Irrigation')!;
    c.submit(advance.action!, advance.actionPayment);
    assert.equal(app.sent.length, 1);
    // Authoritative state differs from local prediction (forces head.print !== print).
    raw = mismatchState(engine.tryMove(raw, app.sent[0], 0), 1);
    await c.load(engine.stripSecret(raw, 0));
    assert.equal(app.sent.length, 1, 'Free Education must stay visible after mismatch');
    assert.equal(app.session().view!.decision!.origin!.Advance, 'FreeEducation');
    assert.equal(app.session().pending, false);
    assert.equal(app.session().automaticPayment, false);
  } finally {
    app.close();
  }
});

test('prediction mismatch preserves Free Economy auto-payment continuation', async () => {
  const app = paymentController(),
    c = app.controller;
  try {
    let raw = await engine.init(2, [], {}, 'free-economy-mismatch', {});
    const game = JSON.parse(raw),
      seat = engine.currentPlayer(raw),
      opponent = 1 - seat;
    game.players[seat].advances.push('FreeEconomy');
    game.players[seat].resources.mood_tokens = 2;
    raw = JSON.stringify(game);
    c.setPlayer(seat);
    await c.load(engine.stripSecret(raw, seat));
    const freeEconomy = app.session().view!.collectActions!.find((a) => a.free)!;
    c.beginCollect(game.players[seat].cities[0].position);
    c.switchCollectVariant(freeEconomy.value);
    c.toggleChoice(app.session().view!.cities[0].choices[0]);
    c.collect();
    assert.equal(app.sent.length, 1);
    raw = mismatchState(engine.tryMove(raw, app.sent[0], seat), opponent);
    await c.load(engine.stripSecret(raw, seat));
    assert.equal(app.sent.length, 2, 'Free Economy payment must auto-submit after mismatch');
    assert.deepEqual(JSON.parse(app.sent[1]), { Response: { Payment: [{ mood_tokens: 1 }] } });
    raw = engine.tryMove(raw, app.sent[1], seat);
    await c.load(engine.stripSecret(raw, seat));
    assert.equal(app.session().view!.decision, null);
    assert.equal(app.session().pending, false);
    assert.equal(JSON.parse(raw).players[seat].resources.mood_tokens, 1);
  } finally {
    app.close();
  }
});

test('prediction mismatch preserves 3-step Arts + range auto-payment continuation on step 1 and step 2', async () => {
  for (const mismatchStep of [0, 1]) {
    const app = paymentController(),
      c = app.controller;
    try {
      const g = JSON.parse(fixture('base/cultural_influence_instant'));
      g.dice_roll_outcomes = [0];
      g.current_player_index = 0;
      g.players[1].cities[0].city_pieces = { temple: 1 };
      g.players[0].cities = [{ position: 'A1', mood_state: 'Happy' }];
      g.players[0].civilization = 'Rome';
      g.players[0].resources.culture_tokens = 7;
      g.players[0].advances = [...new Set([...g.players[0].advances, 'Arts', 'Theaters'])];
      c.setPlayer(0);
      let raw = JSON.stringify(g);
      await c.load(engine.stripSecret(raw, 0));
      const target = app
        .session()
        .view!.influence!.find((t) => t.position === 'C1' && t.name === 'Temple' && !!t.free)!;
      const origin = target.origins!.find((o) => o.position === target.origin)!;
      c.startInfluence(origin.action, origin.actionPayment!, origin.payment);
      for (let i = 0; i < app.sent.length; i++) {
        assert.ok(i < 3, 'only Arts initiation, action fee, and range fee auto-submit');
        raw = engine.tryMove(raw, app.sent[i], 0);
        if (i === mismatchStep) raw = mismatchState(raw, 1);
        await c.load(engine.stripSecret(raw, 0));
      }
      assert.equal(app.sent.length, 3);
      assert.equal(app.session().view!.influenceContext!.stage, 'boost');
      assert.equal(app.session().pending, false);
      assert.equal(app.session().automaticPayment, false);
    } finally {
      app.close();
    }
  }
});

test('settleToConfirmed while outbox[0] is in flight still fires continuation on reconcile', async () => {
  const app = paymentController(),
    c = app.controller;
  try {
    let raw = await engine.init(2, [], {}, 'settle-continuation', {});
    const game = JSON.parse(raw),
      seat = engine.currentPlayer(raw);
    game.players[seat].advances.push('FreeEconomy');
    game.players[seat].resources.mood_tokens = 2;
    raw = JSON.stringify(game);
    c.setPlayer(seat);
    await c.load(engine.stripSecret(raw, seat));
    const freeEconomy = app.session().view!.collectActions!.find((a) => a.free)!;
    c.beginCollect(game.players[seat].cities[0].position);
    c.switchCollectVariant(freeEconomy.value);
    c.toggleChoice(app.session().view!.cities[0].choices[0]);
    c.collect();
    assert.equal(app.sent.length, 1);
    (c as unknown as { settleToConfirmed(): void }).settleToConfirmed();
    assert.equal(app.session().pending, true);
    raw = engine.tryMove(raw, app.sent[0], seat);
    await c.load(engine.stripSecret(raw, seat));
    assert.equal(app.sent.length, 2, 'continuation must still auto-submit after settleToConfirmed');
    assert.deepEqual(JSON.parse(app.sent[1]), { Response: { Payment: [{ mood_tokens: 1 }] } });
    raw = engine.tryMove(raw, app.sent[1], seat);
    await c.load(engine.stripSecret(raw, seat));
    assert.equal(app.session().view!.decision, null);
    assert.equal(app.session().pending, false);
  } finally {
    app.close();
  }
});

test('continuation is discarded cleanly on rejection, unexpected state, or opponent turn', async () => {
  for (const mode of ['rejected', 'opponent-turn', 'unexpected-state'] as const) {
    const app = paymentController(),
      c = app.controller;
    try {
      let raw = await engine.init(2, [], {}, `discard-continuation-${mode}`, {});
      const game = JSON.parse(raw),
        seat = engine.currentPlayer(raw);
      game.players[seat].advances.push('FreeEconomy');
      game.players[seat].resources.mood_tokens = 2;
      raw = JSON.stringify(game);
      c.setPlayer(seat);
      await c.load(engine.stripSecret(raw, seat));
      const freeEconomy = app.session().view!.collectActions!.find((a) => a.free)!;
      c.beginCollect(game.players[seat].cities[0].position);
      c.switchCollectVariant(freeEconomy.value);
      c.toggleChoice(app.session().view!.cities[0].choices[0]);
      c.collect();
      assert.equal(app.sent.length, 1);
      if (mode === 'rejected') {
        c.moveResult({ move: app.sent[0], ok: false, error: 'Rejected by server' });
        const after = engine.tryMove(raw, app.sent[0], seat);
        await c.load(engine.stripSecret(after, seat));
        assert.equal(app.sent.length, 1);
        assert.equal(app.session().view!.decision!.name, 'Pay for action');
      } else if (mode === 'opponent-turn') {
        const otherTurn = JSON.parse(raw);
        otherTurn.current_player_index = 1 - seat;
        await c.load(engine.stripSecret(JSON.stringify(otherTurn), seat));
        assert.equal(app.sent.length, 1);
        assert.equal(app.session().automaticPayment, false);
      } else {
        const endTurn = engine.tryMove(raw, JSON.stringify({ Playing: 'EndTurn' }), seat);
        await c.load(engine.stripSecret(endTurn, seat));
        assert.equal(app.sent.length, 1);
        assert.equal(app.session().automaticPayment, false);
      }
    } finally {
      app.close();
    }
  }
});

test('Great Arena auto-pays single-option Free Economy and Arts quotes and keeps 2-option choice dialog', async () => {
  // 1. Free Economy + Great Arena + 0 mood + 1 culture -> quotes culture & auto-pays.
  {
    const app = paymentController(),
      c = app.controller;
    try {
      let raw = await engine.init(2, [], {}, 'great-arena-free-econ-single', {});
      const game = JSON.parse(raw),
        seat = engine.currentPlayer(raw);
      game.players[seat].advances.push('FreeEconomy');
      game.players[seat].cities[0].city_pieces = { ...game.players[seat].cities[0].city_pieces, wonders: ['Colosseum'] };
      game.players[seat].wonders_owned = ['Colosseum'];
      game.players[seat].resources.mood_tokens = 0;
      game.players[seat].resources.culture_tokens = 1;
      raw = JSON.stringify(game);
      c.setPlayer(seat);
      await c.load(engine.stripSecret(raw, seat));
      const freeEconomy = app.session().view!.collectActions!.find((a) => a.free)!;
      assert.deepEqual(freeEconomy.payment, { culture_tokens: 1 });
      c.beginCollect(game.players[seat].cities[0].position);
      c.switchCollectVariant(freeEconomy.value);
      c.toggleChoice(app.session().view!.cities[0].choices[0]);
      c.collect();
      for (let i = 0; i < app.sent.length; i++) {
        assert.ok(i < 2);
        raw = engine.tryMove(raw, app.sent[i], seat);
        await c.load(engine.stripSecret(raw, seat));
      }
      assert.equal(app.sent.length, 2);
      assert.deepEqual(JSON.parse(app.sent[1]), { Response: { Payment: [{ culture_tokens: 1 }] } });
      assert.equal(app.session().view!.decision, null);
    } finally {
      app.close();
    }
  }

  // 2. Free Economy + Great Arena + BOTH mood and culture -> keeps 2-option choice dialog.
  {
    const app = paymentController(),
      c = app.controller;
    try {
      let raw = await engine.init(2, [], {}, 'great-arena-free-econ-both', {});
      const game = JSON.parse(raw),
        seat = engine.currentPlayer(raw);
      game.players[seat].advances.push('FreeEconomy');
      game.players[seat].cities[0].city_pieces = { ...game.players[seat].cities[0].city_pieces, wonders: ['Colosseum'] };
      game.players[seat].wonders_owned = ['Colosseum'];
      game.players[seat].resources.mood_tokens = 1;
      game.players[seat].resources.culture_tokens = 1;
      raw = JSON.stringify(game);
      c.setPlayer(seat);
      await c.load(engine.stripSecret(raw, seat));
      const freeEconomy = app.session().view!.collectActions!.find((a) => a.free)!;
      c.beginCollect(game.players[seat].cities[0].position);
      c.switchCollectVariant(freeEconomy.value);
      c.toggleChoice(app.session().view!.cities[0].choices[0]);
      c.collect();
      raw = engine.tryMove(raw, app.sent[0], seat);
      await c.load(engine.stripSecret(raw, seat));
      assert.equal(app.sent.length, 1);
      assert.equal(app.session().view!.decision!.name, 'Pay for action');
      assert.equal(app.session().view!.decision!.fields[0].choices!.length, 2);
      assert.equal(app.session().automaticPayment, false);
    } finally {
      app.close();
    }
  }

  // 3. Arts + Great Arena + 0 culture + mood -> quotes mood & auto-pays.
  {
    const app = paymentController(),
      c = app.controller;
    try {
      const g = JSON.parse(fixture('base/cultural_influence_instant'));
      g.dice_roll_outcomes = [0];
      g.current_player_index = 0;
      g.players[1].cities[0].city_pieces = { temple: 1 };
      g.players[0].cities = [{ position: 'A1', mood_state: 'Happy', city_pieces: { wonders: ['Colosseum'] } }];
      g.players[0].wonders_owned = ['Colosseum'];
      g.players[0].civilization = 'Rome';
      g.players[0].resources.culture_tokens = 0;
      g.players[0].resources.mood_tokens = 7;
      g.players[0].advances = [...new Set([...g.players[0].advances, 'Arts', 'Theaters'])];
      c.setPlayer(0);
      let raw = JSON.stringify(g);
      await c.load(engine.stripSecret(raw, 0));
      const target = app
        .session()
        .view!.influence!.find((t) => t.position === 'C1' && t.name === 'Temple' && !!t.free)!;
      const origin = target.origins!.find((o) => o.position === target.origin)!;
      assert.deepEqual(origin.actionPayment, { mood_tokens: 1 });
      c.startInfluence(origin.action, origin.actionPayment!, origin.payment);
      for (let i = 0; i < app.sent.length; i++) {
        assert.ok(i < 3);
        raw = engine.tryMove(raw, app.sent[i], 0);
        await c.load(engine.stripSecret(raw, 0));
      }
      const expectedSteps = Object.values(origin.payment).some(Boolean) ? 3 : 2;
      assert.equal(app.sent.length, expectedSteps);
      assert.deepEqual(JSON.parse(app.sent[1]), { Response: { Payment: [{ mood_tokens: 1 }] } });
      assert.equal(app.session().view!.influenceContext!.stage, 'boost');
    } finally {
      app.close();
    }
  }

  // 4. Arts + Great Arena + BOTH mood and culture -> keeps 2-option choice dialog.
  {
    const app = paymentController(),
      c = app.controller;
    try {
      const g = JSON.parse(fixture('base/cultural_influence_instant'));
      g.dice_roll_outcomes = [0];
      g.current_player_index = 0;
      g.players[1].cities[0].city_pieces = { temple: 1 };
      g.players[0].cities = [{ position: 'A1', mood_state: 'Happy', city_pieces: { wonders: ['Colosseum'] } }];
      g.players[0].wonders_owned = ['Colosseum'];
      g.players[0].civilization = 'Rome';
      g.players[0].resources.culture_tokens = 2;
      g.players[0].resources.mood_tokens = 2;
      g.players[0].advances = [...new Set([...g.players[0].advances, 'Arts', 'Theaters'])];
      c.setPlayer(0);
      let raw = JSON.stringify(g);
      await c.load(engine.stripSecret(raw, 0));
      const target = app
        .session()
        .view!.influence!.find((t) => t.position === 'C1' && t.name === 'Temple' && !!t.free)!;
      const origin = target.origins!.find((o) => o.position === target.origin)!;
      c.startInfluence(origin.action, origin.actionPayment!, origin.payment);
      raw = engine.tryMove(raw, app.sent[0], 0);
      await c.load(engine.stripSecret(raw, 0));
      assert.equal(app.sent.length, 1);
      assert.equal(app.session().view!.decision!.name, 'Pay for action');
      assert.equal(app.session().view!.decision!.fields[0].choices!.length, 2);
      assert.equal(app.session().automaticPayment, false);
    } finally {
      app.close();
    }
  }
});

function metallurgyCollectSetup(freeEconomy = false) {
  const game = JSON.parse(fixture('base/new_game'));
  game.state = 'Playing';
  game.current_player_index = 0;
  game.starting_player_index = 0;
  game.actions_left = 3;
  game.players[0].civilization = 'Rome';
  game.players[1].civilization = 'Greece';
  const cityPos = game.players[0].cities[0].position;
  game.players[0].cities[0].size = 2;
  game.players[0].cities[0].mood_state = 'Happy';
  game.players[0].advances = ['Farming', 'Mining', 'Metallurgy', ...(freeEconomy ? ['FreeEconomy'] : [])];
  game.players[0].resources = { food: 2, wood: 2, ore: 0, ideas: 0, gold: 0, mood_tokens: freeEconomy ? 1 : 0, culture_tokens: 0 };
  game.map.tiles = game.map.tiles.map(([pos, terrain]: [string, string]) => [
    pos,
    pos === cityPos ? terrain : 'Mountain',
  ]);
  return JSON.stringify(game);
}

test('Metallurgy queued Response survives outbox prediction mismatch on Collect and Free Economy Collect', async () => {
  // 1. Normal Collect >= 2 ore with Metallurgy
  {
    const app = paymentController(),
      c = app.controller;
    try {
      let raw = metallurgyCollectSetup(false);
      c.setPlayer(0);
      await c.load(engine.stripSecret(raw, 0));
      c.beginCollect(app.session().view!.cities[0].position);
      const oreChoices = app
        .session()
        .view!.cities[0].choices.filter((ch) => (ch.pile.ore ?? 0) >= 1)
        .slice(0, 2);
      assert.equal(oreChoices.length, 2, 'expected two ore tiles adjacent to capital');
      for (const ch of oreChoices) c.toggleChoice(ch);
      c.collect();
      assert.equal(app.sent.length, 1);
      assert.match(app.session().view!.choiceDecision?.name ?? '', /convert 1 ore to 1 gold/i);
      // User clicks Metallurgy "Yes" ({ Response: { Bool: true } }) while Collect is still in flight.
      const convert = app.session().view!.choiceDecision!.choices.find(
        (ch) => JSON.stringify(ch.action) === JSON.stringify({ Response: { Bool: true } }),
      )!;
      assert.ok(convert);
      c.submit(convert.action);
      assert.equal(app.sent.length, 1, 'Response waits behind in-flight Collect');
      assert.equal(app.session().view!.choiceDecision ?? null, null, 'Metallurgy popup closed locally');

      // Server confirms Collect, but with a mismatched fingerprint while Metallurgy is still pending.
      raw = engine.tryMove(raw, app.sent[0], 0);
      const mismatched = JSON.parse(raw);
      mismatched.players[1].resources.food = (mismatched.players[1].resources.food ?? 0) + 1;
      raw = JSON.stringify(mismatched);
      await c.load(engine.stripSecret(raw, 0));

      assert.equal(app.sent.length, 2, 'queued Metallurgy Response must be automatically re-submitted');
      assert.deepEqual(JSON.parse(app.sent[1]), { Response: { Bool: true } });
      assert.equal(app.session().view!.choiceDecision ?? null, null, 'Metallurgy popup must not reopen');

      // Server confirms the Metallurgy Response.
      raw = engine.tryMove(raw, app.sent[1], 0);
      await c.load(engine.stripSecret(raw, 0));
      assert.equal(app.session().view!.choiceDecision ?? null, null);
      assert.ok((app.session().game!.players[0].resources?.gold ?? 0) >= 1);
    } finally {
      app.close();
    }
  }

  // 2. Free Economy Collect >= 2 ore with Metallurgy
  {
    const app = paymentController(),
      c = app.controller;
    try {
      let raw = metallurgyCollectSetup(true);
      c.setPlayer(0);
      await c.load(engine.stripSecret(raw, 0));
      const freeOffer = app.session().view!.collectActions!.find((a) => a.free)!;
      assert.ok(freeOffer);
      c.beginCollect(app.session().view!.cities[0].position);
      c.switchCollectVariant(freeOffer.value);
      const oreChoices = app
        .session()
        .view!.cities[0].choices.filter((ch) => (ch.pile.ore ?? 0) >= 1)
        .slice(0, 2);
      for (const ch of oreChoices) c.toggleChoice(ch);
      c.collect();
      assert.equal(app.sent.length, 1);
      // Local prediction auto-paid the Free Economy fee and landed on Metallurgy.
      assert.match(app.session().view!.choiceDecision?.name ?? '', /convert 1 ore to 1 gold/i);
      c.submit({ Response: { Bool: true } });
      assert.equal(app.sent.length, 1);
      assert.equal(app.session().view!.choiceDecision ?? null, null);

      // Server confirms Free Economy Collect with a mismatched fingerprint (Pay for action pending).
      raw = engine.tryMove(raw, app.sent[0], 0);
      const mismatched = JSON.parse(raw);
      mismatched.players[1].resources.food = (mismatched.players[1].resources.food ?? 0) + 1;
      raw = JSON.stringify(mismatched);
      await c.load(engine.stripSecret(raw, 0));

      // Automatic payment for Free Economy is sent first, and Metallurgy stays answered (popup stays closed).
      assert.equal(app.sent.length, 2);
      assert.deepEqual(JSON.parse(app.sent[1]), { Response: { Payment: [{ mood_tokens: 1 }] } });
      assert.equal(app.session().view!.choiceDecision ?? null, null, 'Metallurgy popup must not reopen');

      // Server confirms the Free Economy payment -> queued Metallurgy Response is sent next.
      raw = engine.tryMove(raw, app.sent[1], 0);
      await c.load(engine.stripSecret(raw, 0));
      assert.equal(app.sent.length, 3);
      assert.deepEqual(JSON.parse(app.sent[2]), { Response: { Bool: true } });
      assert.equal(app.session().view!.choiceDecision ?? null, null);
    } finally {
      app.close();
    }
  }
});

test('queued Response is discarded on outbox mismatch when server has a different decision or no prompt', async () => {
  // 1. No pending decision / opponent turn
  {
    const app = paymentController(),
      c = app.controller;
    try {
      const raw = metallurgyCollectSetup(false);
      c.setPlayer(0);
      await c.load(engine.stripSecret(raw, 0));
      c.beginCollect(app.session().view!.cities[0].position);
      const oreChoices = app
        .session()
        .view!.cities[0].choices.filter((ch) => (ch.pile.ore ?? 0) >= 1)
        .slice(0, 2);
      for (const ch of oreChoices) c.toggleChoice(ch);
      c.collect();
      assert.match(app.session().view!.choiceDecision?.name ?? '', /convert 1 ore to 1 gold/i);
      c.submit({ Response: { Bool: true } });
      assert.equal(app.sent.length, 1);

      // Authoritative state has moved to opponent's turn with no pending prompt.
      const opponentTurn = JSON.parse(raw);
      opponentTurn.current_player_index = 1;
      await c.load(engine.stripSecret(JSON.stringify(opponentTurn), 0));
      assert.equal(app.sent.length, 1, 'must NOT submit queued Response on opponent turn / no prompt');
    } finally {
      app.close();
    }
  }

  // 2. Different pending decision (same player, but Pay for action instead of Metallurgy)
  {
    const app = paymentController(),
      c = app.controller;
    try {
      const raw = metallurgyCollectSetup(true);
      c.setPlayer(0);
      await c.load(engine.stripSecret(raw, 0));
      c.beginCollect(app.session().view!.cities[0].position);
      // Use normal Collect (not Free Economy) so local prediction lands on Metallurgy.
      const normalOffer = app.session().view!.collectActions!.find((a) => !a.free)!;
      c.switchCollectVariant(normalOffer.value);
      const oreChoices = app
        .session()
        .view!.cities[0].choices.filter((ch) => (ch.pile.ore ?? 0) >= 1)
        .slice(0, 2);
      for (const ch of oreChoices) c.toggleChoice(ch);
      c.collect();
      assert.match(app.session().view!.choiceDecision?.name ?? '', /convert 1 ore to 1 gold/i);
      c.submit({ Response: { Bool: true } });
      assert.equal(app.sent.length, 1);

      // Authoritative state instead presents a Free Economy payment decision (different prompt).
      const freeOffer = JSON.parse(engine.webView(raw, 0)).collectActions.find((a: { free?: boolean }) => a.free);
      const altCollect = structuredClone(JSON.parse(app.sent[0]));
      altCollect.Playing.Collect.action_type = freeOffer.value;
      const diffDecisionRaw = engine.tryMove(raw, JSON.stringify(altCollect), 0);
      await c.load(engine.stripSecret(diffDecisionRaw, 0));
      assert.equal(app.sent.length, 1, 'must NOT submit queued Metallurgy Response to a different decision');
      assert.equal(app.session().view!.decision?.name, 'Pay for action');
    } finally {
      app.close();
    }
  }
});


test('public inspectors share spectator/waiting DTOs without querying or submitting, ignoring available-only', async () => {
  for (const seat of [undefined, 1]) {
    const app = paymentController(), c = app.controller;
    try {
      const game = JSON.parse(fixture('advances/trade_routes'));
      game.current_player_index = 0;
      c.setPlayer(seat);
      await c.load(engine.stripSecret(JSON.stringify(game), seat));
      c.patch({ availableOnly: true });
      const before = app.session();
      const bridge = (c as any).engine;
      (c as any).engine = new Proxy(bridge, {
        get(target, key) {
          if (['webView', 'webQuery', 'tryMove', 'webRecruitPreview', 'webCollectPreview'].includes(String(key)))
            return () => { throw new Error(`Unexpected inspection engine call: ${String(key)}`); };
          return target[key];
        },
      });
      for (const section of ['collect','advances','cities','recruit','happiness','move','influence','abilities'] as const) {
        c.inspect(section);
        assert.deepEqual(app.session().inspection, { subject: seat ?? 0, section });
        assert.equal(app.session().seat, seat);
        assert.equal(app.session().view, before.view);
        assert.equal(app.session().availableOnly, true);
        let display!: Session;
        c.panelSession.subscribe(value => { display = value; })();
        assert.equal(display.seat, seat);
        assert.equal(display.availableOnly, false, 'public rules are not filtered by executable availability');
        assert.equal(display.view!.canPlay, false);
        assert.equal(display.mode, ({collect:'collect', advances:'research', cities:'city', recruit:'city', happiness:'happiness', move:'settlers', influence:'overview', abilities:'overview'} as const)[section]);
        assert(display.view!.advances.every(a => a.action === null && a.payments.length === 0));
        assert(display.view!.cityActions.every(c => c.buildings.every(b => b.choices.length === 0)));
        assert(display.view!.specialActions!.every(a => a.action === null));
        assert.deepEqual(display.view!.actionCards, []);
        assert.deepEqual(display.view!.objectiveCards, []);
        assert.deepEqual(display.view!.wonderCards, []);
        if (section === 'recruit') {
          c.setRecruits({ settlers: 1 });
          assert.equal(app.session().recruitPreview?.action, null);
          assert.equal(app.session().recruitPreview?.payment.food, 2);
        }
        if (section === 'collect') {
          const choice = display.view!.cities.find(c => c.position === display.city)?.choices[0];
          if (choice) { c.toggleChoice(choice); assert.equal(app.session().preview?.action, null); }
        }
        for (const move of ['Undo','Redo',{ Playing: 'EndTurn' },{ Response: { SelectPositions: [] } }]) c.submit(move);
        assert.deepEqual(app.sent, []);
      }
      (c as any).engine = bridge;
      game.current_player_index = 1;
      await c.load(engine.stripSecret(JSON.stringify(game),seat));
      assert.equal(app.session().inspection, null, 'close when spectator subject changes or waiting seat becomes active');
      c.setPlayer(undefined);
      c.inspect('recruit');
      assert.equal(app.session().inspection?.subject, 1);
      c.closeActivity();
      assert.equal(app.session().inspection, null);
      assert.deepEqual(app.sent, []);
    } finally { app.close(); }
  }
});


test('public influence uses normal map selection and payment state without a seat or executable offers', async () => {
  for (const seat of [undefined, 0]) {
    const app = paymentController(), c = app.controller;
    try {
      const g = JSON.parse(fixture('base/cultural_influence_instant'));
      g.current_player_index = seat === undefined ? 0 : 1;
      g.players[1].cities[0].city_pieces = { temple: 1, academy: 1 };
      g.players[0].cities = [{ position: 'A1', mood_state: 'Happy' }];
      g.players[0].resources.culture_tokens = 7;
      c.setPlayer(seat);
      await c.load(engine.stripSecret(JSON.stringify(g), seat));
      const originalView = app.session().view;
      const bridge = (c as any).engine;
      (c as any).engine = new Proxy(bridge, {
        get(target, key) {
          if (['webView', 'webQuery', 'tryMove', 'webRecruitPreview', 'webCollectPreview'].includes(String(key)))
            return () => { throw new Error(`Unexpected public inspection engine call: ${String(key)}`); };
          return target[key];
        },
      });
      c.chooseInfluence();
      assert.equal(app.session().mode, 'overview');
      assert.equal(app.session().influenceMode, true);
      assert.equal(app.session().abilitiesOpen, true);
      assert.equal(app.session().inspection?.subject, 0);
      c.selectTile('C1', { kind: 'city', player: 1 });
      assert.equal(app.session().influencePosition, 'C1');
      assert.equal(app.session().influenceTarget, null, 'choose between the actual structures');
      c.selectTile('C1', { kind: 'city', player: 1, structure: 'Building:Temple' });
      assert.equal(app.session().influenceTarget, 'C1/Temple/Influence');
      c.selectInfluenceOrigin('A1');
      const model = activeInfluence(app.session())!;
      assert.equal(model.readOnly, true);
      assert(model.offers.every(o => o.action === undefined && o.origins?.every(origin => origin.action === undefined)));
      assert.deepEqual(model.target?.mapTarget, {kind:'structure', structure:'Building:Temple'});
      c.patch({ influencePaymentStep: true });
      assert.equal(app.session().influencePaymentStep, true);
      c.startInfluence({Playing: 'EndTurn'}, {}, {});
      c.submit({Playing: 'EndTurn'});
      assert.deepEqual(app.sent, []);
      assert.equal(app.session().seat, seat);
      assert.equal(app.session().view, originalView, 'do not replace authoritative eligibility data');
      assert(c.backInfluence());
      assert.equal(app.session().influencePaymentStep, false);
      assert(c.backInfluence());
      assert.equal(app.session().influenceTarget, null);
      (c as any).engine = bridge;
    } finally { app.close(); }
  }
});

function culturalAweFixture(card = 15, japan = false) {
  const game = JSON.parse(fixture('action_cards/cultural_takeover'));
  for (const p of game.players) { p.objective_cards = []; p.action_cards = []; }
  game.players[0].action_cards = [card];
  game.players[1].civilization = japan ? 'Japan' : 'Egypt';
  if (japan) { game.players[1].advances.push('Tactics'); game.players[1].action_cards = [1]; }
  game.dice_roll_outcomes = [10];
  return JSON.stringify(game);
}

test('Cultural Awe waits for authority, then opens real target selection once without spending or rolling', async () => {
  for (const card of [15, 16]) {
    const app = paymentController(), c = app.controller;
    try {
      let raw = culturalAweFixture(card);
      c.setPlayer(0);
      await c.load(engine.stripSecret(raw, 0));
      const action = { Playing: { ActionCard: card } };
      c.submit(action);
      assert.equal(app.sent.length, 1);
      assert.equal(app.session().influenceMode, false, 'a successful prediction is not authority');
      raw = engine.tryMove(raw, JSON.stringify(action), 0);
      const confirmed = engine.stripSecret(raw, 0);
      await c.load(confirmed);
      assert.equal(app.session().influenceMode, true);
      assert.equal(app.session().abilitiesOpen, true);
      const offer = app.session().view!.influence!.find(o => o.position === 'B3' && o.name === 'City center');
      assert(offer, 'the actual owned city-center target is available');
      c.selectTile('B3', { kind: 'tile' });
      assert.equal(activeInfluence(app.session())?.target?.position, 'B3');
      assert.equal(app.sent.length, 1, 'target selection never pays or rolls automatically');
      assert.equal(app.session().game!.actions_left, 3);
      assert.equal(app.session().game!.players[0].resources?.culture_tokens, 7);
      c.patch({ abilitiesOpen: false });
      await c.load(confirmed);
      await c.load(JSON.stringify({ ...JSON.parse(confirmed), messages: ['A refreshed state'] }));
      assert.equal(app.session().influenceMode, false, 'neither duplicate nor changed refresh reopens a dismissed continuation');
    } finally { app.close(); }
  }
});

test('Cultural Awe cancellation and rejection never open the selector; Japan pass resumes the owner', async () => {
  for (const cancel of [true, false]) {
    const app = paymentController(), c = app.controller;
    try {
      let raw = culturalAweFixture(16, true);
      c.setPlayer(0);
      await c.load(engine.stripSecret(raw, 0));
      const action = { Playing: { ActionCard: 16 } };
      c.submit(action);
      raw = engine.tryMove(raw, JSON.stringify(action), 0);
      assert.equal(engine.currentPlayer(raw), 1, 'Japan is the response actor, not the card owner');
      await c.load(engine.stripSecret(raw, 0));
      assert.equal(app.session().influenceMode, false, 'announcement has not resolved');
      raw = engine.tryMove(raw, JSON.stringify({ Response: { SelectHandCards: cancel ? [{ ActionCard: 1 }] : [] } }), 1);
      await c.load(engine.stripSecret(raw, 0));
      assert.equal(app.session().influenceMode, !cancel);
      assert.equal(app.sent.length, 1, 'no automatic influence action after a reaction');
    } finally { app.close(); }
  }
  const app = paymentController(), c = app.controller;
  try {
    const raw = culturalAweFixture();
    c.setPlayer(0);
    await c.load(engine.stripSecret(raw, 0));
    c.submit({ Playing: { ActionCard: 15 } });
    c.moveResult({ ok: false, error: 'Rejected' });
    assert.equal(app.session().influenceMode, false);
    assert.equal(app.session().game?.permanent_effects?.length ?? 0, 0);
  } finally { app.close(); }
});

test('Cultural Awe continuation is not opened for spectator, opponent, analysis or playback; reconnect can select deliberately', async () => {
  const raw = engine.tryMove(culturalAweFixture(), JSON.stringify({ Playing: { ActionCard: 15 } }), 0);
  for (const seat of [undefined, 1, 0]) {
    const app = paymentController(), c = app.controller;
    try {
      c.setPlayer(seat);
      if (seat === 0) c.setPreferences({ analysis: true });
      await c.load(engine.stripSecret(raw, seat));
      assert.equal(app.session().influenceMode, false);
      assert.deepEqual(app.sent, []);
    } finally { app.close(); }
  }
  const app = paymentController(), c = app.controller;
  try {
    c.setPlayer(0);
    await c.load(engine.stripSecret(raw, 0));
    // A reconnect may first present the existing catch-up replay; selecting
    // influence after returning live is deliberate and never sends a move.
    c.endPlayback();
    c.chooseInfluence();
    c.selectTile('B3', { kind: 'tile' });
    assert.equal(activeInfluence(app.session())?.target?.position, 'B3');
    c.patch({ abilitiesOpen: false });
    c.startPlayback();
    assert(app.session().playback);
    await c.load(JSON.stringify({ ...JSON.parse(engine.stripSecret(raw, 0)), messages: ['Replay refresh'] }));
    assert.equal(app.session().influenceMode, false);
    assert.deepEqual(app.sent, []);
  } finally { app.close(); }
});

test('single free-advance queue closes research after saving and can be reopened to edit', async () => {
  for (const length of ['Standard', 'Epic']) {
    const app = paymentController(), c = app.controller;
    try {
      let raw = await engine.init(2, [], { length }, 'single-advance-queue-controller', {});
      for (let turn = 0; turn < 5; turn++)
        raw = engine.tryMove(raw, JSON.stringify({ Playing: 'EndTurn' }), engine.currentPlayer(raw));
      const player = 1 - engine.currentPlayer(raw);
      c.setPlayer(player);
      await c.load(engine.stripSecret(raw, player));
      for (const advance of ['Math', 'Storage']) {
        c.patch({ mode: 'research', selectedAdvance: advance });
        const offers = app.session().view!.earlyChoices!.filter((o) => o.key.endsWith('/advance'));
        assert.equal(offers.length, 1);
        const response = { SelectAdvance: advance };
        c.submit({ QueueChoice: { key: offers[0].key, response } });
        raw = engine.tryMove(raw, app.sent.at(-1)!, player);
        await c.load(engine.stripSecret(raw, player));
        assert.equal(app.session().mode, 'overview', `${length}: saving the only slot closes research`);
        assert.equal(app.session().pending, false);
        assert.deepEqual(app.session().view!.earlyChoices!.find((o) => o.key === offers[0].key)!.selected, response);
      }
      assert.equal(app.sent.length, 2);
    } finally { app.close(); }
  }
});

test('free-advance queue saves and clears keep research open for editing the other slot', async () => {
  const app = paymentController(), c = app.controller;
  try {
    let raw = await engine.init(2, [], { length: 'Shorter' }, 'early-queue-controller', {});
    for (let turn = 0; turn < 5; turn++)
      raw = engine.tryMove(raw, JSON.stringify({ Playing: 'EndTurn' }), engine.currentPlayer(raw));
    const player = 1 - engine.currentPlayer(raw);
    c.setPlayer(player);
    await c.load(engine.stripSecret(raw, player));
    c.patch({ mode: 'research' });
    for (const [second, advance] of [[false, 'Math'], [true, 'Medicine'], [true, null], [false, null]] as const) {
      const offer = app.session().view!.earlyChoices!.find((o) => o.key.endsWith('/second/advance') === second && o.key.endsWith('/advance'))!;
      c.submit({ QueueChoice: { key: offer.key, response: advance ? { SelectAdvance: advance } : null } });
      raw = engine.tryMove(raw, app.sent.at(-1)!, player);
      await c.load(engine.stripSecret(raw, player));
      assert.equal(app.session().mode, 'research');
      assert.equal(app.session().pending, false);
    }
    assert.equal(JSON.parse(raw).early_choices, undefined);
  } finally { app.close(); }
});

test('tile inspection and map guides remain usable during decisions without submitting moves', async () => {
  const app = paymentController(), c = app.controller;
  try {
    // Map decision: clicking a non-candidate hex or calling inspectTile opens read-only tile details.
    const mapState = engine.tryMove(
      fixture('incidents/earthquake/earthquake'),
      JSON.stringify({ Playing: { Advance: { advance: 'Storage', payment: { gold: 2 } } } }),
      0,
    );
    c.setPlayer(0);
    await c.load(engine.stripSecret(mapState, 0));
    const options = app.session().view!.decision!.options;
    const candidatePositions = new Set(options.map((o) => o.position));
    const otherTile = app.session().game!.map.tiles.find(([pos]) => !candidatePositions.has(pos))![0];
    c.selectTile(otherTile);
    assert.equal(app.session().tilePanel, true, 'non-candidate map click opens tile inspection during a map decision');
    assert.equal(app.session().focus, otherTile);
    assert.deepEqual(app.session().decisionSelection, []);
    c.showTradeRoutes(true);
    assert.equal(app.session().tradeRoutes, true, 'trade routes guide stays available during a decision');
    c.showPirateSpawns(true, 'barbarians');
    assert.equal(app.session().pirateSpawns, true, 'barbarian guide stays available during a decision');
    assert.equal(app.session().tradeRoutes, false);
    const cityPos = options[0].position!;
    c.inspectTile(cityPos);
    assert.equal(app.session().tilePanel, true, 'city dock inspection opens read-only details during a decision');
    assert.equal(app.session().focus, cityPos);
    assert.deepEqual(app.sent, []);

    // Non-map decision (Spy swap): clicking any tile inspects it without interfering with the choice.
    let spyState = engine.tryMove(fixture('action_cards/spy'), JSON.stringify({ Playing: { ActionCard: 7 } }), 0);
    spyState = engine.tryMove(spyState, JSON.stringify({ Response: { Payment: [{ culture_tokens: 1 }] } }), 0);
    await c.load(engine.stripSecret(spyState, 0));
    assert.equal(app.session().view!.decision!.name, 'Spy');
    const anyTile = app.session().game!.map.tiles[0][0];
    c.selectTile(anyTile);
    assert.equal(app.session().tilePanel, true, 'map click opens tile inspection during a non-map decision');
    assert.equal(app.session().focus, anyTile);
    assert.deepEqual(app.sent, []);
  } finally { app.close(); }
});
