import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { readFileSync } from 'node:fs';
import { ActionQueue } from './action-queue.ts';
const engine = createRequire(import.meta.url)('../.engine/server.js');
function fixture() {
  const g=JSON.parse(readFileSync(new URL('../scripts/async-preview-fixture.json',import.meta.url),'utf8'));
  g.events=[];g.state='Playing';g.actions_left=3;
  g.board_history={id:'queue-test',frames:[]};
  g.players[0].resources.food=2;
  for(const c of g.players[0].cities){c.activations=0;c.mood_state='Happy';}
  return JSON.stringify(g);
}
const collect={Playing:{Collect:{city_position:'A1',collections:[{position:'A1',pile:{food:1},times:1}],action_type:'Collect'}}};
test('projects without mutating the base, then replays on the resolved board',()=>{
  const base=fixture(),q=new ActionQueue(engine,0,base);
  assert.equal(q.append(collect).ok,true);
  assert.equal(JSON.parse(base).players[0].resources.food,2);
  assert.equal(JSON.parse(q.projected).players[0].resources.food,3);
  const authoritative=JSON.parse(base);
  authoritative.events=JSON.parse(readFileSync(new URL('../scripts/async-preview-fixture.json',import.meta.url),'utf8')).events;
  const resolved=engine.tryMove(JSON.stringify(authoritative),JSON.stringify({Response:{SelectPositions:['B2']}}),1);
  const replay=q.replay(resolved);
  assert.equal(replay.applied,1);
  assert.equal(replay.remaining.length,0);
  assert.equal(JSON.parse(replay.raw).players[0].resources.food,3);
  assert.deepEqual(JSON.parse(replay.raw).players[1].units,JSON.parse(resolved).players[1].units);
});
test('invalid replay stops and retains its suffix, without ending the turn',()=>{
  const base=fixture(),q=new ActionQueue(engine,0,base);
  assert.equal(q.append(collect).ok,true);
  assert.equal(q.append({Playing:'EndTurn'}).ok,true);
  const changed=JSON.parse(base);changed.actions_left=0;
  const result=q.replay(JSON.stringify(changed));
  assert.equal(result.applied,0);assert.equal(result.remaining.length,2);
  assert.equal(engine.currentPlayer(result.raw),0);
});
test('end turn is terminal, undoable and executes only during replay',()=>{
  const base=fixture(),q=new ActionQueue(engine,0,base);
  assert.equal(q.append({Playing:'EndTurn'}).ok,true);
  assert.equal(q.append(collect).ok,false);
  assert.equal(engine.currentPlayer(q.projected),0);
  q.undo();assert.equal(q.ended,false);
  assert.equal(q.append(collect).ok,true);
  assert.equal(q.append({Playing:'EndTurn'}).ok,true);
  const result=q.replay(base);assert.equal(result.applied,2);
  assert.equal(engine.currentPlayer(result.raw),1);
});
test('invalid actions never enter the queue',()=>{
  const q=new ActionQueue(engine,0,fixture());
  assert.equal(q.append({Playing:{Collect:{...collect.Playing.Collect,collections:[{position:'Z9',pile:{food:1},times:1}]}}}).ok,false);
  assert.equal(q.entries.length,0);
});

test('real Explorer 21/22: server rejects a hidden region; explicit skip and settler replay', () => {
  const base = JSON.parse(readFileSync(new URL('../../server/tests/test_games/action_cards/explorer.json', import.meta.url), 'utf8'));
  const interruption = JSON.parse(readFileSync(new URL('../scripts/async-preview-fixture.json', import.meta.url), 'utf8'));
  base.events = interruption.events;
  base.events[0].player = 0;
  base.events[0].handler.request.SelectPositions.choices = ['D1'];
  for (const id of [21, 22]) {
    base.players[1].action_cards = [id];
    const raw = JSON.stringify(base);
    const plan = JSON.parse(engine.webPlanning(engine.stripSecret(raw, 1), 1));
    const play = { Playing: { ActionCard: id } };
    const payment = { Response: { Payment: [{ culture_tokens: 1 }] } };
    const prefix = [play, payment];
    const q = new ActionQueue(engine, 1, plan.base);
    for (const move of prefix) assert.deepEqual(q.append(move), {ok:true});
    const decision = JSON.parse(engine.webView(q.projected, 1)).decision;
    assert.equal(decision.description, 'Choose a region to explore');
    assert.equal(decision.origin.CivilCard, id);
    const region = decision.options[0].position;
    const selected = { Response: { SelectPositions: [region] } };
    assert.equal(q.append(selected).ok, false);
    assert.equal(q.entries.length, 2, 'no region selection entered the plan');
    assert.throws(() => engine.tryMove(raw, JSON.stringify({QueueMoves:{key:plan.key,actions:[...prefix, selected],waiting:false}}), 1), /exploring a hidden region/);
    assert.ok(!JSON.stringify(q.projected).includes('ExploreResolution'));
    const skip = { Response: { SelectPositions: [] } };
    assert.deepEqual(q.append(skip), {ok:true});
    assert.equal(JSON.parse(engine.webView(q.projected, 1)).decision.description, 'Gain a free settler');
    const settler = { Response: { SelectPositions: ['D8'] } };
    assert.deepEqual(q.append(settler), {ok:true});
    const actions = [...prefix, skip, settler];
    const saved = engine.tryMove(raw, JSON.stringify({QueueMoves:{key:plan.key,actions,waiting:false}}), 1);
    const restored = JSON.parse(engine.webPlanning(engine.stripSecret(saved, 1), 1));
    assert.deepEqual(restored.actions, actions);
    assert.ok(!JSON.stringify(restored.projected).includes('ExploreResolution'));
    const resolved = engine.tryMove(saved, JSON.stringify({Response:{SelectPositions:['D1']}}), 0);
    assert.equal(JSON.parse(resolved).action_plan, undefined);
    assert.ok(!JSON.stringify(resolved).includes('ExploreResolution'));
    assert.equal(JSON.parse(resolved).map.unexplored_blocks.length, base.map.unexplored_blocks.length);
  }
});

for (const convert of [false, true]) test(`Egypt's five-tile collection queues and replays with Metallurgy ${convert ? 'accepted' : 'declined'}`, () => {
  // Public Play-clash-38047cc1da snapshot: names removed and history reset.
  // D2 is size 4 / Happy / capacity 5 with Public Education, Flood Plains,
  // Husbandry and Metallurgy. Greece is still placing its replacement settler.
  const raw = readFileSync(new URL('../scripts/egypt-collect-queue-fixture.json', import.meta.url), 'utf8');
  const plan = JSON.parse(engine.webPlanning(raw, 0));
  assert.equal(plan.label, 'Placing a settler');
  const q = new ActionQueue(engine, 0, plan.base);
  const stop = { Movement: 'Stop' };
  assert.deepEqual(q.append(stop), { ok: true });
  const city = JSON.parse(engine.webView(q.projected, 0)).cities.find((c: any) => c.position === 'D2');
  assert.deepEqual([city.size, city.mood, city.capacity], [4, 'Happy', 5]);
  const selections = [
    ['D2', 'food'], ['B3', 'ore'], ['E2', 'ore'], ['C2', 'wood'], ['D1', 'wood'],
  ].map(([position, resource]) => ({ position, pile: { [resource]: 1 }, times: 1 }));
  const preview = JSON.parse(engine.webCollectPreview(q.projected, 0, 'D2', JSON.stringify(selections)));
  assert.deepEqual(preview.total, { food: 1, ideas: 1, ore: 2, wood: 2 });
  assert.ok(preview.effects.some((effect: any) => effect.source === 'Public Education' && effect.description === 'Gain 1 idea'));
  assert.deepEqual(q.append(preview.action), { ok: true });
  const collected = JSON.parse(q.projected);
  assert.equal(collected.events[0].handler.origin.Advance, 'Metallurgy');
  // The follow-up retains unordered alternatives, not selected-resource order.
  assert.deepEqual(new Set(collected.events[0].event_type.Collect.choices.C2.map((pile: any) => JSON.stringify(pile))),
    new Set(['{"food":1}', '{"wood":1}']));
  const response = { Response: { Bool: convert } };
  assert.deepEqual(q.append(response), { ok: true });
  assert.equal(q.count, 2, 'Metallurgy stays in the collection undo group');
  const expected = { food: 5, wood: 2, ore: convert ? 1 : 2, ideas: 2, gold: convert ? 4 : 3, mood_tokens: 1, culture_tokens: 3 };
  assert.deepEqual(JSON.parse(q.projected).players[0].resources, expected);
  const actions = q.entries.map(entry => entry.move);
  q.undo();
  assert.equal(q.count, 1);
  assert.deepEqual(JSON.parse(q.projected).players[0].resources, JSON.parse(raw).players[0].resources);
  assert.deepEqual(q.append(preview.action), { ok: true });
  assert.deepEqual(q.append(response), { ok: true });

  const settle = JSON.stringify({ Response: { SelectPositions: ['B6'] } });
  const resolved = engine.tryMove(raw, settle, 1);
  const replay = q.replay(resolved);
  assert.equal(replay.applied, 3, replay.error);
  assert.deepEqual(replay.remaining, []);
  assert.deepEqual(JSON.parse(replay.raw).players[0].resources, expected);
  assert.deepEqual(JSON.parse(replay.raw).players[1].units, JSON.parse(resolved).players[1].units);

  // Exercise the authoritative safe_step guard and persisted server replay too.
  const saved = engine.tryMove(raw, JSON.stringify({ QueueMoves: { key: plan.key, actions, waiting: false } }), 0);
  assert.deepEqual(JSON.parse(saved).players[0].resources, JSON.parse(raw).players[0].resources);
  const restored = JSON.parse(engine.webPlanning(engine.stripSecret(saved, 0), 0));
  assert.deepEqual(restored.actions, actions);
  const resumed = JSON.parse(engine.tryMove(saved, settle, 1));
  assert.equal(resumed.action_plan, undefined);
  assert.deepEqual(resumed.players[0].resources, expected);
  assert.deepEqual(resumed.players[1].units, JSON.parse(resolved).players[1].units);
  assert.equal(resumed.players[0].cities.find((c: any) => c.position === 'D2').activations, 1);
  assert.equal(resumed.players[0].event_info.PublicEducation, 'used');
});

test('real WASM: webPlanning exposes Warlord immediately, ActionQueue claims it and tryMove replays after Place Settler', () => {
  const g = JSON.parse(readFileSync(new URL('../../server/tests/test_games/tactics_cards/heavy_resistance.json', import.meta.url), 'utf8'));
  g.round = 2;
  g.actions_left = 3;
  g.board_history = { id: 'warlord-queue-test', frames: [] };
  g.dice_roll_outcomes = [5, 5, 5, 11, 11, 11];
  for (const p of g.players) {
    p.objective_cards = [];
    p.action_cards = [];
    p.incident_tokens = 2;
    p.advances = ['Farming', 'Mining', 'Tactics'];
  }
  g.players[0].objective_cards = [5]; // General (printed: Warlord)
  g.players[0].resources = { food: 1 };
  g.players[0].units = [
    { id: 0, position: 'C2', unit_type: 'Infantry' },
    { id: 1, position: 'C2', unit_type: 'Infantry' },
    { id: 2, position: 'C2', unit_type: 'Infantry' },
    { id: 3, position: 'C2', unit_type: 'Infantry' },
    { id: 30, position: 'C2', unit_type: 'Settler' },
  ];
  g.players[0].next_unit_id = 31;
  g.players[1].units = [
    { id: 0, position: 'C1', unit_type: 'Infantry' },
    { id: 1, position: 'C1', unit_type: 'Infantry' },
    { id: 2, position: 'C1', unit_type: 'Infantry' },
  ];
  g.players[1].next_unit_id = 10;
  for (const position of ['B1', 'B3']) g.players[1].cities.push({ position, mood_state: 'Neutral' });

  const afterBattle = engine.tryMove(
    JSON.stringify(g),
    JSON.stringify({ Movement: { Move: { units: [0, 1, 2, 3], destination: 'C1', payment: {} } } }),
    0,
  );
  assert.equal(engine.currentPlayer(afterBattle), 1);

  const plan = JSON.parse(engine.webPlanning(engine.stripSecret(afterBattle, 0), 0));
  assert.equal(plan.label, 'Placing a settler');
  const view = JSON.parse(engine.webView(plan.projected, 0));
  assert.equal(view.objectiveDecision?.name, 'General');
  assert.equal(view.objectiveDecision.cards[0].id, 5);

  const q = new ActionQueue(engine, 0, plan.base);
  assert.equal(q.append({ Playing: 'EndTurn' }).ok, false, 'EndTurn blocked until Warlord is answered');
  const claim = view.objectiveDecision.cards[0].action;
  assert.deepEqual(q.append(claim), { ok: true });
  const stop = { Movement: 'Stop' };
  const end = { Playing: 'EndTurn' };
  assert.deepEqual(q.append(stop), { ok: true });
  assert.deepEqual(q.append(collect), { ok: true });
  assert.deepEqual(q.append(end), { ok: true });

  const actions = q.entries.map(e => e.move);
  const saved = engine.tryMove(
    afterBattle,
    JSON.stringify({ QueueMoves: { key: plan.key, actions, waiting: false } }),
    0,
  );
  const resolved = JSON.parse(
    engine.tryMove(saved, JSON.stringify({ Response: { SelectPositions: ['B1'] } }), 1),
  );
  assert.equal(resolved.action_plan, undefined);
  assert.equal((resolved.events ?? []).length, 0);
  assert.equal(resolved.current_player_index, 1);
  assert.deepEqual(resolved.players[0].completed_objectives, [{ card: 5, name: 'General' }]);
  assert.equal(resolved.players[0].resources.food, 2);
});
