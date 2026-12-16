import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { build } from 'esbuild';
import type { Controller as ControllerType } from './controller';
import type { Decision, Session, View } from './types';
import {
  captiveCaptureDecision,
  captiveUnitType,
  defaultDecisionSelection,
} from './decision-controls.ts';

const engine = createRequire(import.meta.url)('../.engine/server.js');
const fixture = (name: string) =>
  readFileSync(new URL(`../../server/tests/test_games/${name}.json`, import.meta.url), 'utf8');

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
  controller.session.subscribe((value) => {
    session = value;
  });
  return { controller, sent, session: () => session };
}

test('Aztecs post-battle Captives prompt preselects defeated pieces in the controller while keeping explicit opt-out valid', async () => {
  const g = JSON.parse(fixture('civilizations/china/fast_war'));
  const npcs = JSON.parse(
    await engine.init(2, [], { civilization: 'Random' }, 'captives-npcs', {}),
  ).players.slice(2);
  g.players = [...g.players.slice(0, 2), ...npcs];
  g.players[0].civilization = 'Aztecs';
  g.players[0].units[0].unit_type = { Leader: 'Marqzen' };
  const state = engine.tryMove(
    JSON.stringify(g),
    JSON.stringify({ Movement: { Move: { units: [0], destination: 'D8', payment: {} } } }),
    0,
  );
  const visible = engine.stripSecret(state, 0);
  const view: View = JSON.parse(engine.webView(visible, 0));
  const decision = view.decision!;
  assert.equal(captiveCaptureDecision(decision), true);
  assert.deepEqual(defaultDecisionSelection(decision), [0]);
  assert.equal(captiveUnitType(decision.options[0].value), 'Infantry');

  const app = createController();
  app.controller.setPlayer(0);
  await app.controller.load(visible);
  assert.deepEqual(app.session().decisionSelection, [0]);

  const lateSeat = createController();
  await lateSeat.controller.load(visible);
  lateSeat.controller.setPlayer(0);
  assert.deepEqual(lateSeat.session().decisionSelection, [0]);

  const keep = JSON.parse(
    engine.webQuery(
      visible,
      0,
      JSON.stringify({
        kind: 'decision',
        values: app.session().decisionSelection.map((i) => decision.options[i].value),
        payments: [],
      }),
    ),
  );
  const kept = JSON.parse(engine.tryMove(state, JSON.stringify(keep.action), 0));
  assert.equal(kept.players[0].captives.length, 1);

  const decline = JSON.parse(
    engine.webQuery(visible, 0, JSON.stringify({ kind: 'decision', values: [], payments: [] })),
  );
  const declined = JSON.parse(engine.tryMove(state, JSON.stringify(decline.action), 0));
  assert.equal(declined.players[0].captives?.length ?? 0, 0);
});

test('Captives preselection prioritizes rarer enemy unit types when losses exceed remaining slots', () => {
  const decision: Decision = {
    origin: { SpecialAdvance: 'Captives' },
    name: 'Captives',
    description: 'Captives · Keep defeated army pieces',
    min: 0,
    max: 2,
    reward: false,
    endOfAge: false,
    fields: [],
    options: [
      { value: { owner: 1, unit_type: 'Infantry', id: 0 }, name: 'Rome · infantry', description: '', position: null },
      { value: { owner: 1, unit_type: 'Cavalry', id: 1 }, name: 'Rome · cavalry', description: '', position: null },
      { value: { owner: 1, unit_type: 'Infantry', id: 2 }, name: 'Rome · infantry', description: '', position: null },
      { value: { owner: 1, unit_type: 'Elephant', id: 3 }, name: 'Rome · elephant', description: '', position: null },
    ],
  };
  assert.equal(captiveCaptureDecision(decision), true);
  assert.deepEqual(defaultDecisionSelection(decision), [1, 3]);
});

test('Human Sacrifice captive spending is never preselected', async () => {
  const g = JSON.parse(await engine.init(2, [], { civilization: 'ChooseCivilization' }, 'human-sacrifice-default', {}));
  let state = JSON.stringify(g);
  for (const civ of ['Aztecs', 'Rome']) {
    const seat = engine.currentPlayer(state);
    state = engine.tryMove(state, JSON.stringify({ ChooseCivilization: civ }), seat);
  }
  const game = JSON.parse(state);
  const seat = engine.currentPlayer(state);
  const p = game.players[seat];
  p.advances = [...new Set([...p.advances, 'Tactics', 'Myths', 'Rituals'])];
  p.special_advances = [...new Set([...(p.special_advances ?? []), 'Captives', 'HumanSacrifice'])];
  p.captives = [
    { owner: 1 - seat, unit_type: 'Infantry', id: 0 },
    { owner: 1 - seat, unit_type: 'Cavalry', id: 1 },
  ];
  p.resources.captives = 2;
  game.players[1 - seat].held_units = { infantry: 1, cavalry: 1 };
  const viewBefore: View = JSON.parse(engine.webView(engine.stripSecret(JSON.stringify(game), seat), seat));
  const action = viewBefore.specialActions!.find((a) => a.name === 'Human Sacrifice')!.action;
  const prompted = engine.tryMove(JSON.stringify(game), JSON.stringify(action), seat);
  const decision = JSON.parse(engine.webView(engine.stripSecret(prompted, seat), seat)).decision as Decision;
  assert.equal(captiveCaptureDecision(decision), false);
  assert.deepEqual(defaultDecisionSelection(decision), []);
  assert.equal(captiveUnitType(decision.options[1].value), 'Cavalry');
});
