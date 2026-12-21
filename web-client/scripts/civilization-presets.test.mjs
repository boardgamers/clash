import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { pinCivilizationPresets, publishPresets } from './publish-civilization-presets.mjs';

const option = JSON.parse(readFileSync(new URL('../bgs-civilization-option.json', import.meta.url), 'utf8'));
const config = {
  timing: { keep: 'site settings' },
  presets: [
    { game: 'other', players: 4, options: { civilization: 'unchanged' } },
    { game: 'clash', players: 2, asyncPlayers: 3, featured: true, expansions: [], options: { length: 'Shorter' } },
    { game: 'clash', players: 6, options: { teams: 'opposite' } },
  ],
};

test('pin Clash presets to three choices, or two when six players are possible, preserving other fields', () => {
  const before = structuredClone(config);
  const next = pinCivilizationPresets(config, option);
  assert.deepEqual(config, before);
  assert.deepEqual(next.timing, config.timing);
  assert.deepEqual(next.presets[0], config.presets[0]);
  assert.deepEqual(next.presets[1], { ...config.presets[1], options: { length: 'Shorter', civilization: 'DraftThree' } });
  assert.deepEqual(next.presets[2], { ...config.presets[2], options: { teams: 'opposite', civilization: 'DraftTwo' } });
  assert.deepEqual(pinCivilizationPresets(next, option), next);
  assert.throws(() => pinCivilizationPresets({ presets: [{ game: 'clash', players: 5 }] }, option));
  assert.throws(() => pinCivilizationPresets({ presets: [] }, option), /No Clash preset/);
});

test('dry run reads but never backs up or writes', async () => {
  let calls = 0;
  const result = await publishPresets({
    option, api: async (_url, request) => { assert.equal(request, undefined); calls++; return { config }; },
    backup: () => assert.fail('must not back up a dry run'),
  });
  assert.equal(calls, 1);
  assert.equal(result.dryRun, true);
  assert.equal(result.presets[0].options.civilization, 'DraftThree');
});

test('apply backs up, checks concurrent changes, writes and verifies the entire preserved config', async () => {
  let current = structuredClone(config), backups = 0, writes = 0;
  await publishPresets({
    option, apply: true,
    backup: async (before) => { assert.deepEqual(before, config); backups++; },
    api: async (_url, request) => {
      if (request?.method === 'PUT') { writes++; current = structuredClone(request.body); }
      return { config: current };
    },
  });
  assert.equal(backups, 1);
  assert.equal(writes, 1);
  assert.deepEqual(current, pinCivilizationPresets(config, option));
  let reads = 0;
  await assert.rejects(publishPresets({
    option, apply: true, backup: async () => {},
    api: async (_url, request) => {
      assert.equal(request, undefined);
      return { config: reads++ === 0 ? config : { ...config, timing: { edited: true } } };
    },
  }), /changed; nothing overwritten/);
});
