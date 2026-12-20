import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { assertExistingGuide, guide, publishGuide, renderGuide } from './publish-team-variant-guide.mjs';

const root = fileURLToPath(new URL('..', import.meta.url));

test('team-variant guide source, option link, and dry run stay aligned', async () => {
  const source = await fs.readFile(path.join(root, '../docs/team-variant.md'), 'utf8');
  const option = JSON.parse(await fs.readFile(path.join(root, 'bgs-teams-option.json'), 'utf8'));

  assert.equal(option.name, 'teams');
  assert.equal(option.type, 'select');
  assert.equal(option.default, 'none');
  assert.deepEqual(option.requiredPlayers, [4, 6]);
  assert.deepEqual(option.items, [
    { name: 'none', label: 'None' },
    {
      name: 'opposite',
      label: 'Opposite',
      teamLayout: { 4: ['A', 'A', 'B', 'B'], 6: ['A', 'A', 'B', 'B', 'C', 'C'] },
    },
    {
      name: 'adjacent',
      label: 'Side by side',
      teamLayout: { 4: ['A', 'A', 'B', 'B'], 6: ['A', 'A', 'B', 'B', 'C', 'C'] },
    },
  ]);
  assert.match(source, /Both modes use the same alternating turn order: \*?\*?A1 → B1 → A2 → B2\*?\*?/);
  for (const phrase of ['1:1 Teammate Trading', 'Ask now', 'Leave open', 'Tradable cards', 'Captives cannot be traded']) {
    assert.ok(source.includes(phrase), `guide must describe ${phrase}`);
  }
  assert.ok(option.label.includes(guide.url), 'option label must link to the team variant BGS page');
  assert.ok(
    source.includes('https://boardgamers.space/discussions/gameplay-variant-team-games-avk_7KBBy1vT5sgT?p=20'),
    'guide page must link to the community discussion thread',
  );

  assert.match(source, /Trade Routes may be established with any player's cities, including teammates/);
  assert.match(source, /Standard Trade Route abilities such as Viking Raiding apply normally, including to allied cities\./);
  assert.doesNotMatch(source, /Viking Raiding does not raid allied cities/);

  assert.equal(renderGuide(source), source);
  const plan = await publishGuide({ source, apply: false });
  assert.equal(plan.page, guide.name);
  assert.equal(plan.url, guide.url);
  assert.equal(plan.dryRun, true);
  assert.match(plan.sha256, /^[0-9a-f]{64}$/);
});

test('team-variant guide publication refuses unrecognized pages and writes when valid', async () => {
  assert.throws(() => assertExistingGuide({ _id: { name: 'other', lang: 'en' }, private: false, content: '' }));
  assert.throws(() =>
    assertExistingGuide({ _id: { name: guide.name, lang: 'en' }, private: true, content: `${guide.title}\n${guide.marker}` }),
  );
  assert.doesNotThrow(() => assertExistingGuide(null));

  const source = await fs.readFile(path.join(root, '../docs/team-variant.md'), 'utf8');
  let stored = null;
  let backedUp = false;
  const api = async (url, options = {}) => {
    assert.equal(url, guide.endpoint);
    if (options.method === 'PUT') {
      stored = { _id: { name: guide.name, lang: guide.lang }, ...options.body };
      return stored;
    }
    return stored;
  };
  const first = await publishGuide({
    source,
    apply: true,
    api,
    backup: async (previous) => {
      assert.equal(previous, null);
      backedUp = true;
    },
  });
  assert.equal(backedUp, true);
  assert.equal(first.unchanged, false);

  const second = await publishGuide({
    source,
    apply: true,
    api,
    backup: async () => {
      throw new Error('should not back up unchanged page');
    },
  });
  assert.equal(second.unchanged, true);
});
