import assert from 'node:assert/strict';
import { readFileSync, promises as fs } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import test from 'node:test';
import { assertMapOptionReady, replaceMapOption } from './map-option.mjs';

const option = JSON.parse(readFileSync(new URL('../bgs-map-option.json', import.meta.url), 'utf8'));

test('map replacement is idempotent and preserves unrelated metadata and order', () => {
  const previous = [
    { name: 'civilization', custom: { labels: ['keep'] } },
    { name: 'map', default: 'obsolete' },
    { name: 'variant', description: 'admin-edited', default: 'Builder' },
    { name: 'future', items: [{ name: 'Unknown' }] },
  ];
  const before = structuredClone(previous);
  const actual = replaceMapOption(previous, option);
  assert.deepEqual(actual, [previous[0], option, previous[2], previous[3]]);
  assert.deepEqual(previous, before);
  assert.deepEqual(replaceMapOption(actual, option), actual);
  for (const index of [0, 2, 3]) assert.equal(actual[index], previous[index]);
  assert.deepEqual(replaceMapOption([], option), [option]);
  assert.deepEqual(replaceMapOption([option, option], option), [option]);
});

test('canonical publisher retains established declarations and cleanup before adding map', async () => {
  const source = readFileSync(new URL('./publish.mjs', import.meta.url), 'utf8');
  const setup = source.match(/\/\/ Undo always stops[\s\S]*?(?=const declaredPreferences)/)?.[0];
  assert.ok(setup, 'execute the actual canonical option composition without network publication');
  const AsyncFunction = Object.getPrototypeOf(async function () {}).constructor;
  const compose = new AsyncFunction(
    'previous',
    'fs',
    'path',
    'root',
    'replaceMapOption',
    'mapOption',
    `${setup}\nreturn options;`,
  );
  const previous = {
    options: [
      { name: 'future', label: 'Admin maintained', default: 'keep', extra: { preserved: true } },
      { name: 'undo', label: 'Obsolete' },
      { name: 'civilization', label: 'Old' },
      { name: 'length', label: 'Old' },
      { name: 'variant', label: 'Old' },
      { name: 'teams', label: 'Old' },
      { name: 'map', default: 'Old' },
    ],
  };
  const before = structuredClone(previous);
  const actual = await compose(
    previous,
    fs,
    path,
    fileURLToPath(new URL('..', import.meta.url)),
    replaceMapOption,
    option,
  );
  const declarations = ['civilization', 'length', 'variant', 'teams'].map((name) =>
    JSON.parse(readFileSync(new URL(`../bgs-${name}-option.json`, import.meta.url), 'utf8')),
  );
  assert.deepEqual(actual, [previous.options[0], ...declarations, option]);
  assert.deepEqual(previous, before);
  assertMapOptionReady(option);
});

test('draft URLs cannot escape into a publication', () => {
  assert.throws(
    () => assertMapOptionReady({ ...option, label: '[guide](PENDING_LOCAL_COMMUNITY_MAP_GUIDE_URL)' }),
    /Finalize/,
  );
  assert.throws(() => assertMapOptionReady({ ...option, default: 'CommunityV1' }), /Standard/);
});
