import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { createRequire } from 'node:module';
import test from 'node:test';
import { mapLayout, mapLayoutName } from './map-layout.ts';
import { predictUndo } from './prediction.ts';
import type { Game } from './types.ts';

const option = JSON.parse(readFileSync(new URL('../bgs-map-option.json', import.meta.url), 'utf8'));

test('map dropdown exposes exactly the independent 2–4-player geometry choices', () => {
  assert.equal(option.name, 'map');
  assert.equal(option.type, 'select');
  assert.equal(option.default, 'Standard');
  assert.deepEqual(
    option.items.map((item: { name: string }) => item.name),
    ['Standard', 'CommunityV1'],
  );
  assert.deepEqual(option.requiredPlayers, [2, 3, 4]);
  assert.equal(option.description, undefined);
  assert.match(option.label, /\[guide\]\(https:\/\/boardgamers\.space\/page\/clash\/alternative-maps\)/);
  assert.match(
    option.label,
    /https:\/\/boardgamers\.space\/discussions\/maps-for-6-players-awC_Mf9nYN_yeS45\?p=7/,
  );
});

test('old saves and default setup remain Standard without rewriting saved data', () => {
  for (const value of [null, undefined, {}, { options: {} }, { options: { variant: 'Builder' } } as Game]) {
    const before = JSON.stringify(value);
    assert.equal(mapLayout(value), 'Standard');
    assert.equal(mapLayoutName(value), 'Standard map');
    assert.equal(JSON.stringify(value), before);
  }
  for (const home_layout of ['Legacy', 'ClockwiseV1']) {
    const old = { home_layout } as unknown as Game;
    assert.equal(mapLayout(old), 'Standard');
  }
});

test('map selection survives JSON roundtrip alongside unrelated setup choices', () => {
  for (const map of ['Standard', 'CommunityV1'] as const) {
    const game = JSON.parse(
      JSON.stringify({ options: { map, variant: 'Builder', length: 'Epic' }, home_layout: 'ClockwiseV1' }),
    );
    assert.equal(mapLayout(game), map);
    assert.equal(mapLayoutName(game), map === 'Standard' ? 'Standard map' : 'Community map');
    assert.equal(game.options.variant, 'Builder');
    assert.equal(game.options.length, 'Epic');
    assert.equal(game.home_layout, 'ClockwiseV1');
  }
});

test('all map disclosure strings are translated in all 17 locale catalogs', () => {
  const directory = new URL('./localization/', import.meta.url);
  const files = readdirSync(directory).filter((file) => file.endsWith('.json'));
  assert.equal(files.length, 17);
  for (const file of files) {
    const catalog = JSON.parse(readFileSync(new URL(file, directory), 'utf8'));
    for (const key of [
      'Standard map',
      'Community map',
      'Alternative geometry for 2–4 players. Random terrain and rules are unchanged. This community layout is not claimed to be balanced or officially sanctioned.',
    ]) {
      assert.ok(catalog[key], `${file}: ${key}`);
      if (file !== 'en.json') assert.notEqual(catalog[key], key, file);
    }
  }
});

test('predicted undo preserves the current map-region compatibility boundary', () => {
  const previous = { map_regions_from: 2, log_index: 0, log: [{ rounds: [{ turns: [{ actions: [] }] }] }] };
  const current = {
    map_regions_from: 11,
    log_index: 1,
    log: [{ rounds: [{ turns: [{ actions: [{ action: 'EndTurn' }] }] }] }],
  };
  assert.equal(
    JSON.parse(predictUndo(JSON.stringify(previous), JSON.stringify(current))!).map_regions_from,
    11,
  );
  const legacy = { ...current, map_regions_from: undefined };
  assert.equal(
    JSON.parse(predictUndo(JSON.stringify(previous), JSON.stringify(legacy))!).map_regions_from,
    undefined,
  );
});

// Run explicitly against the new engine after the coordinated merge; an older
// bridge silently ignores unknown options, which must not masquerade as coverage.
test(
  'integrated engine accepts both map options and preserves the Standard default',
  { skip: !process.env.CLASH_MAP_TEST_ENGINE },
  async () => {
    const engine = createRequire(import.meta.url)(process.env.CLASH_MAP_TEST_ENGINE!);
    for (const count of [2, 3, 4]) {
      for (const map of ['Standard', 'CommunityV1']) {
        const serialized = await engine.init(
          count,
          [],
          { map, variant: 'Builder', length: 'Epic' },
          'map-option-test',
          {},
        );
        const game = JSON.parse(serialized);
        assert.equal(mapLayout(game), map);
        assert.equal(mapLayout(JSON.parse(JSON.stringify(game))), map);
        assert.equal(game.options.variant, 'Builder');
        assert.equal(game.options.length, 'Epic');
        assert.equal(game.home_layout, 'ClockwiseV1');
        assert.equal(game.options.map, map === 'Standard' ? undefined : 'CommunityV1');
      }
      const oldDefault = JSON.parse(await engine.init(count, [], {}, 'map-option-test', {}));
      assert.equal(mapLayout(oldDefault), 'Standard');
      assert.equal(oldDefault.options?.map, undefined);
    }
  },
);
