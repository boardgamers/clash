import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';
import { build } from 'esbuild';
import type { Controller as ControllerType } from './controller';
import type { Session } from './types';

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

function createTestController() {
  let openChatCalls = 0;
  let session: Session;
  const controller = new Controller(
    {
      move: () => true,
      replaceLog: () => true,
      fetchState: () => true,
      setReplayInfo: () => true,
      updateSetting: () => true,
      updatePreference: () => true,
      openPlayer: () => true,
      hoverPlayer: () => true,
      leavePlayer: () => true,
      openBoardgame: () => true,
      openChat: () => {
        openChatCalls += 1;
        return true;
      },
      fetchLog: () => true,
      addLog: () => true,
      undo: () => true,
    } as unknown as ControllerType['commands'],
    new URL('http://localhost/'),
  );
  const off = controller.session.subscribe((s) => {
    session = s;
  });
  return {
    controller,
    session: () => session,
    openChatCalls: () => openChatCalls,
    destroy: () => {
      off();
      controller.destroy();
    },
  };
}

test('WASM engine exports teams(), team rankings(), and team webView data', async () => {
  const ffaRaw = await engine.init(4, [], {}, 'ffa-seed', null);
  assert.equal(engine.teams(ffaRaw), undefined);
  const ffaView = JSON.parse(engine.webView(ffaRaw, 0));
  assert.equal(ffaView.teams, null);
  assert.equal(ffaView.players[0].team, null);

  const teamRaw = await engine.init(4, [], { teams: 'opposite' }, 'team-seed', null);
  assert.deepEqual(engine.teams(teamRaw), ['A', 'A', 'B', 'B']);
  const teamView = JSON.parse(engine.webView(teamRaw, 0));
  assert.deepEqual(
    teamView.players.map((p: { team: string }) => p.team),
    ['A', 'A', 'B', 'B'],
  );
  assert.deepEqual(teamView.turnOrder, [0, 2, 1, 3]);
  assert.equal(teamView.teams.length, 2);
  assert.equal(teamView.teams[0].id, 'A');
  assert.deepEqual(teamView.teams[0].players, [0, 1]);
  assert.equal(teamView.teams[1].id, 'B');
  assert.deepEqual(teamView.teams[1].players, [2, 3]);

  const ageOneDrop = await engine.dropPlayer(teamRaw, 2);
  assert.equal(engine.ended(ageOneDrop), true);
  assert.equal(engine.cancelled(ageOneDrop), true);

  // After Age I, dropping both seats of Team B (2 & 3) finishes immediately and ranks Team A.
  const later = JSON.parse(teamRaw);
  later.age = 2;
  const afterDrop1 = await engine.dropPlayer(JSON.stringify(later), 2);
  assert.equal(engine.ended(afterDrop1), false);
  assert.equal(engine.cancelled(afterDrop1), false);
  const afterDrop2 = await engine.dropPlayer(afterDrop1, 3);
  assert.equal(engine.ended(afterDrop2), true);
  assert.equal(engine.cancelled(afterDrop2), false);
  assert.deepEqual(engine.rankings(afterDrop2), [1, 1, 3, 3]);
});

test('Controller routes chat to BGS platform chat only in team games when platformChat is enabled', async () => {
  const teamRaw = await engine.init(4, [], { teams: 'opposite' }, 'chat-team', null);
  const ffaRaw = await engine.init(4, [], {}, 'chat-ffa', null);

  const app = createTestController();
  try {
    app.controller.setPlayer(0);
    app.controller.setPreferences({ platformChat: true });
    await app.controller.load(teamRaw);

    assert.equal(app.controller.usesPlatformChat(), true);
    app.controller.openChat();
    assert.equal(app.openChatCalls(), 1);
    assert.equal(app.session().activityOpen, false);

    app.controller.setTab('chat');
    assert.equal(app.openChatCalls(), 2);
    assert.equal(app.session().activityOpen, false);

    // Without platformChat (e.g., local preview), inline chat remains available.
    app.controller.setPreferences({ platformChat: false });
    assert.equal(app.controller.usesPlatformChat(), false);
    app.controller.openChat();
    assert.equal(app.openChatCalls(), 2);
    assert.equal(app.session().activityOpen, true);
    assert.equal(app.session().tab, 'chat');

    // Non-team game keeps inline chat even when platformChat is true.
    app.controller.closeActivity();
    app.controller.setPreferences({ platformChat: true });
    await app.controller.load(ffaRaw);
    assert.equal(app.controller.usesPlatformChat(), false);
    app.controller.openChat();
    assert.equal(app.openChatCalls(), 2);
    assert.equal(app.session().activityOpen, true);
    assert.equal(app.session().tab, 'chat');
  } finally {
    app.destroy();
  }
});
