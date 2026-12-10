import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import test from 'node:test';
import {
  adminApi,
  assertExistingGuide,
  guide,
  previewIds,
  publishGuide,
  renderGuide,
} from './publish-community-map-guide.mjs';

const source = readFileSync(new URL('../../docs/community-maps.md', import.meta.url), 'utf8');
// Synthetic URLs for offline tests only; publication uses returned BGS asset URLs.
const images = Object.fromEntries(previewIds.map((id) => [id, `https://example.invalid/${id}.webp`]));
const page = (content) => ({ _id: { name: guide.name, lang: guide.lang }, content, private: false });

test('default dry run is offline and reports all pending previews', async () => {
  const fail = () => {
    throw new Error('Must not run on dry run');
  };
  const result = await publishGuide({ source, api: fail, backup: fail });
  assert.equal(result.dryRun, true);
  assert.deepEqual(result.pendingPreviews, previewIds);
  const cli = spawnSync(process.execPath, ['scripts/publish-community-map-guide.mjs'], {
    cwd: new URL('../', import.meta.url),
    encoding: 'utf8',
    env: { ...process.env, HOME: '/nonexistent-no-credentials', BGS_ADMIN_TOKEN: '' },
  });
  assert.equal(cli.status, 0, cli.stderr);
  assert.equal(JSON.parse(cli.stdout).dryRun, true);
});

test('rendered guide contains six image links and the source attribution without placeholders', () => {
  const content = renderGuide(source, images);
  assert.equal((content.match(/!\[/g) ?? []).length, 6);
  assert.doesNotMatch(content, /PENDING_LOCAL/);
  assert.match(content, /shared by alexsparhawk/);
  assert.match(
    content,
    /https:\/\/boardgamers\.space\/discussions\/maps-for-6-players-awC_Mf9nYN_yeS45\?p=7/,
  );
  assert.throws(() => renderGuide(source, { ...images, Standard_2: 'javascript:alert(1)' }), /Invalid/);
});

test('apply with incomplete previews refuses before network or backups', async () => {
  await assert.rejects(
    publishGuide({
      source,
      apply: true,
      api: () => assert.fail('network'),
      backup: () => assert.fail('backup'),
    }),
    /all six/,
  );
});

test('new page creation is scoped, minimal, backed up, and verified', async () => {
  const calls = [];
  const backups = [];
  let stored = null;
  const result = await publishGuide({
    source,
    images,
    apply: true,
    backup: async (old) => backups.push(old),
    api: async (url, options = {}) => {
      calls.push({ url, options });
      assert.equal(url, guide.endpoint);
      if (options.method === 'PUT') stored = page(options.body.content);
      return structuredClone(stored);
    },
  });
  assert.equal(result.unchanged, false);
  assert.deepEqual(backups, [null]);
  assert.deepEqual(
    calls.map(({ options }) => options.method ?? 'GET'),
    ['GET', 'GET', 'PUT', 'GET'],
  );
  assert.deepEqual(Object.keys(calls[2].options.body), ['content', 'private']);
  assert.equal(calls[2].options.body.private, false);
});

test('recognized guide updates only after backup, and repeat is idempotent', async () => {
  let stored = page(`${source}\nPrevious content`);
  const before = structuredClone(stored);
  const backups = [];
  let writes = 0;
  const adapters = {
    backup: async (old) => backups.push(old),
    api: async (_url, options = {}) => {
      if (options.method === 'PUT') {
        assert.equal(backups.length, 1);
        writes++;
        stored = page(options.body.content);
      }
      return structuredClone(stored);
    },
  };
  await publishGuide({ source, images, apply: true, ...adapters });
  const again = await publishGuide({ source, images, apply: true, ...adapters });
  assert.equal(again.unchanged, true);
  assert.equal(writes, 1);
  assert.deepEqual(backups, [before]);
});

test('never overwrites another page, language, unmarked content, or a private page', async () => {
  for (const existing of [
    { ...page(source), _id: { name: 'other:alternative-maps', lang: 'en' } },
    { ...page(source), _id: { name: guide.name, lang: 'fr' } },
    page(source.replace(guide.marker, '')),
    page('An unrelated guide'),
    { ...page(source), private: true },
  ]) {
    assert.throws(() => assertExistingGuide(existing), /Refusing/);
    await assert.rejects(
      publishGuide({
        source,
        images,
        apply: true,
        api: async (_url, options = {}) => {
          assert.equal(options.method, undefined);
          return existing;
        },
        backup: () => assert.fail('must not back up or mutate unrelated page'),
      }),
      /Refusing/,
    );
  }
});

test('concurrent changes abort before write', async () => {
  let reads = 0;
  await assert.rejects(
    publishGuide({
      source,
      images,
      apply: true,
      backup: async () => {},
      api: async (_url, options = {}) => {
        assert.equal(options.method, undefined);
        return reads++ ? page('Concurrent edit') : null;
      },
    }),
    /changed while/,
  );
});

test('transport uses confirmed schema, rejects redirects, and never leaks auth or response bodies', async () => {
  const token = 'secret-do-not-log';
  let call;
  const api = adminApi(token, async (url, options) => {
    call = { url, options };
    return { ok: true, status: 200, json: async () => page(source) };
  });
  await api(guide.endpoint, { method: 'PUT', body: { content: source, private: false } });
  assert.equal(call.options.redirect, 'error');
  assert.equal(call.options.headers.Authorization, `Bearer ${token}`);
  assert.deepEqual(JSON.parse(call.options.body), { content: source, private: false });
  await assert.rejects(api('https://example.invalid/'), /Unexpected admin API origin/);
  const broken = adminApi(token, async () => {
    throw new Error(token);
  });
  await assert.rejects(broken(guide.endpoint), (error) => !error.message.includes(token));
  const rejected = adminApi(token, async () => ({ status: 401, ok: false, text: async () => token }));
  await assert.rejects(rejected(guide.endpoint), /^Error: BGS request failed \(HTTP 401\)$/);
  const missing = adminApi(token, async () => ({ status: 404, ok: false }));
  assert.equal(await missing(guide.endpoint, { allowMissing: true }), null);
});
