import assert from 'node:assert/strict';
import { test } from 'node:test';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { raidersFixture } from './raiders-fixture.mjs';

const engine = createRequire(import.meta.url)('../.engine/server.js');

test('spectator toolbar data comes from the public overview, never private action offers', async () => {
  const game = await raidersFixture(engine);
  game.players[0].action_cards = [122];
  game.players[0].objective_cards = [16];
  game.players[0].wonder_cards = ['GreatLibrary'];
  for (const active of [0, 1]) {
    game.current_player_index = active;
    const raw = engine.stripSecret(JSON.stringify(game), undefined);
    const view = JSON.parse(engine.webView(raw, undefined));
    const player = view.players.find(p => p.index === view.activePlayer);
    assert.equal(player.index, active);
    assert.equal(player.civilization, game.players[active].civilization);
    assert.ok(player.cities.length);
    assert.ok(player.advances.length);
    assert.equal(view.canPlay, false);
    assert.equal(view.canEndTurn, false);
    for (const field of ['cities', 'cityActions', 'advances', 'units', 'actionCards', 'objectiveCards', 'wonderCards', 'specialActions'])
      assert.deepEqual(view[field] ?? [], [], field);
    for (const field of ['decision', 'choiceDecision', 'objectiveDecision', 'explorationDecision', 'stopMovement'])
      assert.equal(view[field] ?? null, null, field);
  }
});

test('spectator public resources, caps and authoritative hand counts follow the active player', async () => {
  const game = await raidersFixture(engine);
  for (const [index, player] of game.players.slice(0, 2).entries()) {
    player.resources = { food: index + 1, wood: 2, ore: 3, ideas: 4, gold: 5, mood_tokens: 6, culture_tokens: 7, captives: index };
    player.resource_limit = { food: 7, wood: 7, ore: 7, ideas: 7, gold: 7 };
    player.action_cards = index ? [] : [122, 122];
    player.objective_cards = index ? [16] : [16, 16, 16];
    player.wonder_cards = index ? [] : ['GreatLibrary'];
  }
  for (const active of [0, 1, 0]) {
    game.current_player_index = active;
    const raw = engine.stripSecret(JSON.stringify(game), undefined);
    const publicGame = JSON.parse(raw);
    const view = JSON.parse(engine.webView(raw, undefined));
    const publicPlayer = publicGame.players.find(p => p.id === view.activePlayer);
    const summary = view.players.find(p => p.index === view.activePlayer);
    for (const [resource, value] of Object.entries(game.players[active].resources))
      assert.equal(publicPlayer.resources[resource] ?? 0, value, resource);
    assert.deepEqual(publicPlayer.resource_limit, game.players[active].resource_limit);
    assert.deepEqual(summary.handCounts, active ? { action: 0, objective: 1, wonder: 0 } : { action: 2, objective: 3, wonder: 1 });
    assert.deepEqual(summary.handCounts, JSON.parse(engine.webView(JSON.stringify(game), undefined)).players[active].handCounts,
      'secret stripping must not change the authoritative summary counts');
    assert.ok((publicPlayer.action_cards ?? []).every(id => id === 0));
    assert.ok((publicPlayer.objective_cards ?? []).every(id => id === 0));
    assert.ok((publicPlayer.wonder_cards ?? []).every(id => id === 'Hidden'));
    assert.deepEqual(view.actionCards ?? [], []);
    assert.deepEqual(view.objectiveCards, []);
    assert.deepEqual(view.wonderCards, []);
  }
});

test('spectator HUD follows the public choosing player, not the turn owner', async () => {
  const game = await raidersFixture(engine);
  game.current_player_index = 0;
  game.events = JSON.parse(readFileSync(new URL('../../server/tests/test_games/status_phase/illegal_free_advance.json', import.meta.url), 'utf8')).events;
  game.events[0].player = 1;
  const raw = engine.stripSecret(JSON.stringify(game), undefined);
  const view = JSON.parse(engine.webView(raw, undefined));
  assert.equal(view.activePlayer, 1);
  assert.equal(view.waitingFor.player, 1);
  assert.match(view.waitingFor.action, /advance/i);
  assert.equal(view.decision ?? null, null);
  assert.deepEqual(view.advances, [], 'no private research decision offers');
});

test('spectator header composes translated identity on one line and uses public counts only', () => {
  const source = readFileSync(new URL('../src/App.svelte', import.meta.url), 'utf8');
  assert.match(source, /<strong><span>[^\n]+actionTitle[^\n]+class="spectated-player"[^\n]+<\/strong>/);
  const counts = source.split('{:else if spectatedPlayer?.handCounts}')[1].split('{/if}')[0];
  assert.doesNotMatch(counts, /onclick|webView|action_cards|objective_cards|wonder_cards|<button/);
  assert.match(counts, /handCounts.action/);
  assert.match(counts, /handCounts.objective/);
  assert.match(counts, /handCounts.wonder/);
});

test('public inspection reuses normal panels and never requests a player view', () => {
  const source = readFileSync(new URL('../src/App.svelte', import.meta.url), 'utf8');
  assert.equal((source.match(/<nav class="board-actions"/g) ?? []).length, 1);
  assert.doesNotMatch(source, /PublicInspection|inspection-tabs/);
  const controls = source.split('<nav class="board-actions"')[1].split('</nav>')[0];
  assert.doesNotMatch(controls, /webView|researchReferenceView|setPlayer|CardsDialog/);
  const adapter = readFileSync(new URL('../src/inspection.ts', import.meta.url), 'utf8');
  assert.doesNotMatch(adapter, /webQuery|webView|tryMove|\.submit\(/);
  assert.match(adapter, /action: null/);
  const influence = readFileSync(new URL('../src/InfluencePicker.svelte', import.meta.url), 'utf8');
  assert.match(influence, /disabled=\{influence\?\.readOnly \|\| \$session.pending\}/);
});
