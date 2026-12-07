import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';
import { build } from 'esbuild';
import type { Controller as ControllerType } from './controller';
import type { Session, View } from './types';
import {
  defaultDecisionSelection,
  mapDecisionOptions,
  tradeRouteMarketOutcome,
} from './decision-controls.ts';

const engine = createRequire(import.meta.url)('../.engine/server.js');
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

function createController() {
  const sent: string[] = [];
  let session!: Session;
  const controller = new Controller(
    {
      move: (move: string) => {
        sent.push(move);
        return true;
      },
      replaceLog: () => {},
      fetchState: () => {},
      setReplayInfo: () => {},
      updateSetting: () => true,
      updatePreference: () => true,
    } as never,
    new URL('http://localhost/'),
  );
  controller.session.subscribe((s) => (session = s));
  return { controller, sent, session: () => session };
}

async function setupThreePlayerMarketChoice() {
  const g = JSON.parse(await engine.init(3, [], {}, 'trm-web-test', {}));
  for (const tile of g.map.tiles) tile[1] = 'Fertile';
  for (let i = 0; i < 3; i++) {
    g.players[i].units = [];
    g.players[i].cities = [];
    g.players[i].resources = {};
    g.players[i].resource_limit = { food: 2, wood: 7, ore: 7, ideas: 7, gold: 7 };
  }
  g.players[0].cities = [{ position: 'C4', mood_state: 'Happy', city_pieces: { market: 0 } }];
  g.players[1].cities = [{ position: 'D4', mood_state: 'Happy', city_pieces: { market: 1 } }];
  g.players[2].cities = [{ position: 'C6', mood_state: 'Happy' }];
  g.players[2].advances = ['TradeRoutes'];
  g.players[2].units = [{ id: 1, position: 'C5', unit_type: 'Settler' }];
  g.players[2].next_unit_id = 2;
  g.current_player_index = 1;
  g.actions_left = 0;
  return engine.tryMove(JSON.stringify(g), JSON.stringify({ Playing: 'EndTurn' }), 1);
}

test('Trade Routes market choice preselects default recipient, previews live routes, and submits exact response', async () => {
  const state = await setupThreePlayerMarketChoice();
  const view: View = JSON.parse(engine.webView(engine.stripSecret(state, 2), 2));
  const decision = view.decision!;
  assert.equal(decision.name, 'Trade Routes');
  assert.ok(decision.tradeRouteMarkets);
  assert.equal(decision.options.length, 2);
  assert.deepEqual(mapDecisionOptions(decision), [], 'market choices stay in the panel list');
  assert.deepEqual(decision.options[0].marketCities, ['C4']);
  assert.deepEqual(decision.options[1].marketCities, ['D4']);

  const initial = defaultDecisionSelection(decision);
  assert.equal(initial.length, 1);

  const app = createController();
  app.controller.setPlayer(2);
  await app.controller.load(engine.stripSecret(state, 2));
  assert.deepEqual(app.session().decisionSelection, initial);

  // Also verify metadata/seat arriving after initial state load still applies default selection.
  const lateSeat = createController();
  await lateSeat.controller.load(engine.stripSecret(state, 2));
  lateSeat.controller.setPlayer(2);
  assert.deepEqual(lateSeat.session().decisionSelection, initial);

  // Switch from default opponent to the other opponent and verify live routes switch on the map.
  const firstIdx = initial[0];
  const otherIdx = 1 - firstIdx;
  const firstOutcome = tradeRouteMarketOutcome(decision, [firstIdx])!;
  assert.equal(firstOutcome.routes.length, 1);
  assert.deepEqual(firstOutcome.marketGold, [decision.options[firstIdx].value]);

  app.controller.selectDecisionOption(firstIdx);
  assert.deepEqual(app.session().decisionSelection, []);
  const skipOutcome = tradeRouteMarketOutcome(decision, [])!;
  assert.equal(skipOutcome.routes.length, 0);
  assert.deepEqual(skipOutcome.marketGold, []);

  app.controller.selectDecisionOption(otherIdx);
  assert.deepEqual(app.session().decisionSelection, [otherIdx]);
  const otherOutcome = tradeRouteMarketOutcome(decision, [otherIdx])!;
  assert.equal(otherOutcome.routes.length, 1);
  assert.deepEqual(otherOutcome.marketGold, [decision.options[otherIdx].value]);

  // Querying and submitting produces a valid SelectPlayers response.
  const query = app.controller.query<{ action: unknown }>({
    kind: 'decision',
    values: [decision.options[otherIdx].value],
    payments: [],
  });
  assert.deepEqual(query.action, { Response: { SelectPlayers: [decision.options[otherIdx].value] } });

  const resolved = JSON.parse(engine.tryMove(state, JSON.stringify(query.action), 2));
  const chosenPlayer = decision.options[otherIdx].value as number;
  const unchosenPlayer = decision.options[firstIdx].value as number;
  assert.equal(resolved.players[chosenPlayer].resources?.gold, 1);
  assert.equal(resolved.players[unchosenPlayer].resources?.gold ?? 0, 0);
  assert.equal(resolved.players[2].resources?.food, 1);

  // Waiting players see a clear public status.
  const waitingView: View = JSON.parse(engine.webView(engine.stripSecret(state, 0), 0));
  assert.equal(waitingView.waitingFor?.action, 'Choose trade route markets');
  assert.equal(waitingView.waitingFor?.source, 'Trade Routes');
});

test('Trade Routes market outcome reports storage waste when active player food is full', async () => {
  const g = JSON.parse(await engine.init(2, [], {}, 'trm-waste-test', {}));
  for (const tile of g.map.tiles) tile[1] = 'Fertile';
  for (let i = 0; i < 2; i++) {
    g.players[i].units = [];
    g.players[i].cities = [];
    g.players[i].resources = {};
    g.players[i].resource_limit = { food: 2, wood: 7, ore: 7, ideas: 7, gold: 7 };
  }
  g.players[0].cities = [{ position: 'C4', mood_state: 'Happy', city_pieces: { market: 0 } }];
  g.players[1].cities = [{ position: 'C6', mood_state: 'Happy' }];
  g.players[1].advances = ['TradeRoutes'];
  g.players[1].resources = { food: 2 };
  g.players[1].units = [{ id: 1, position: 'C5', unit_type: 'Settler' }];
  g.players[1].next_unit_id = 2;
  g.current_player_index = 0;
  g.actions_left = 0;

  const state = engine.tryMove(JSON.stringify(g), JSON.stringify({ Playing: 'EndTurn' }), 0);
  const view: View = JSON.parse(engine.webView(engine.stripSecret(state, 1), 1));
  const decision = view.decision!;
  assert.deepEqual(tradeRouteMarketOutcome(decision, [0])?.waste, { food: 1 });
  assert.equal(tradeRouteMarketOutcome(decision, [])?.waste, null);
});

test('3-player alliance Market stays unchecked by default but gives gold when opted in', async () => {
  const g = JSON.parse(await engine.init(3, [], {}, 'trm-alliance-web', {}));
  for (const tile of g.map.tiles) tile[1] = 'Fertile';
  for (let i = 0; i < 3; i++) {
    g.players[i].units = [];
    g.players[i].cities = [];
    g.players[i].resources = {};
    g.players[i].resource_limit = { food: 2, wood: 7, ore: 7, ideas: 7, gold: 7 };
  }
  g.players[0].cities = [{ position: 'C4', mood_state: 'Happy', city_pieces: { market: 0 } }];
  g.players[1].cities = [{ position: 'D4', mood_state: 'Happy' }];
  g.players[2].cities = [{ position: 'C6', mood_state: 'Happy' }];
  g.players[2].advances = ['TradeRoutes'];
  g.players[2].units = [{ id: 1, position: 'C5', unit_type: 'Settler' }];
  g.players[2].next_unit_id = 2;
  g.current_player_index = 1;
  g.actions_left = 0;

  const state = engine.tryMove(JSON.stringify(g), JSON.stringify({ Playing: 'EndTurn' }), 1);
  const view: View = JSON.parse(engine.webView(engine.stripSecret(state, 2), 2));
  const decision = view.decision!;
  assert.deepEqual(defaultDecisionSelection(decision), []);
  assert.deepEqual(tradeRouteMarketOutcome(decision, [])?.marketGold, []);
  assert.deepEqual(tradeRouteMarketOutcome(decision, [])?.routes.map((r) => r.to), ['D4']);
  assert.deepEqual(tradeRouteMarketOutcome(decision, [0])?.marketGold, [0]);
  assert.deepEqual(tradeRouteMarketOutcome(decision, [0])?.routes.map((r) => r.to), ['C4']);

  const gifted = JSON.parse(engine.tryMove(state, JSON.stringify({ Response: { SelectPlayers: [0] } }), 2));
  assert.equal(gifted.players[0].resources?.gold, 1);
  assert.equal(gifted.players[2].resources?.food, 1);
});
