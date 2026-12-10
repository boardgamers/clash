import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import test from 'node:test';
import { previewIds, guide } from './publish-community-map-guide.mjs';
import {
  imageDimensions,
  publishPreviews,
  validatePreviews,
  verifyHostedPreview,
} from './publish-community-map-previews.mjs';

const hash = (bytes) => createHash('sha256').update(bytes).digest('hex');
// Minimal headers for deterministic offline transport/dimension tests; actual
// build output is rasterized by Chromium, not produced by these fixtures.
function png(width = 1100, height = 700) {
  const bytes = Buffer.alloc(24);
  Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]).copy(bytes);
  bytes.write('IHDR', 12);
  bytes.writeUInt32BE(width, 16);
  bytes.writeUInt32BE(height, 20);
  return bytes;
}
function webp(width = 1100, height = 700) {
  const bytes = Buffer.alloc(30);
  bytes.write('RIFF', 0);
  bytes.writeUInt32LE(22, 4);
  bytes.write('WEBPVP8X', 8);
  bytes.writeUInt32LE(10, 16);
  bytes.writeUIntLE(width - 1, 24, 3);
  bytes.writeUIntLE(height - 1, 27, 3);
  return bytes;
}
function fixture() {
  const files = Object.fromEntries(previewIds.map((id) => [id, png()]));
  const manifest = {
    previews: previewIds.map((id) => {
      const [map, players] = id.split('_');
      const base = `map-${map === 'Standard' ? 'standard' : 'community'}-${players}p`;
      return {
        id,
        file: `${base}.png`,
        key: `${base}-${hash(files[id]).slice(0, 20)}`,
        sha256: hash(files[id]),
        width: 1100,
        height: 700,
      };
    }),
  };
  return { files, manifest };
}
const assetFor = (item) => ({
  name: item.name,
  contentType: 'image/webp',
  size: webp().length,
  url: `https://example.invalid/assets/clash/${item.key}/${hash(webp()).slice(0, 16)}/${item.key}.webp`,
});

test('offline dry run neither calls network nor creates backups', async () => {
  const fail = () => assert.fail('Unexpected side effect');
  const result = await publishPreviews({ ...fixture(), api: fail, backup: fail, download: fail });
  assert.equal(result.dryRun, true);
  assert.equal(result.assets.length, 6);
});

test('preview identity is tied to PNG hash and known filenames', () => {
  const source = fixture();
  assert.equal(validatePreviews(source.manifest, source.files).length, 6);
  source.manifest.previews[0].file = '../../unrelated.png';
  assert.throws(() => validatePreviews(source.manifest, source.files), /filename/);
  const changed = fixture();
  changed.files.Standard_2 = png(1200);
  assert.throws(() => validatePreviews(changed.manifest, changed.files), /hash/);
  const duplicate = fixture();
  duplicate.manifest.previews[0] = duplicate.manifest.previews[1];
  assert.throws(() => validatePreviews(duplicate.manifest, duplicate.files), /exactly six/);
});

test('stored WebP verification uses dimensions, type, size, and stored URL hash, not original PNG bytes', () => {
  const source = fixture();
  const item = validatePreviews(source.manifest, source.files)[0];
  const asset = assetFor(item);
  assert.doesNotThrow(() => verifyHostedPreview(asset, item, webp(), 'image/webp'));
  assert.throws(() => verifyHostedPreview(asset, item, webp(900), 'image/webp'), /verification/);
  assert.throws(() => verifyHostedPreview(asset, item, webp(), 'text/html'), /verification/);
  assert.throws(() => verifyHostedPreview({ ...asset, size: 2 }, item, webp(), 'image/webp'), /verification/);
  assert.throws(
    () => verifyHostedPreview({ ...asset, name: 'unrelated' }, item, webp(), 'image/webp'),
    /unrecognized/,
  );
  assert.deepEqual(imageDimensions(png()), { width: 1100, height: 700, type: 'image/png' });
  assert.throws(() => imageDimensions(Buffer.from('not an image')), /invalid/);
});

test('publication only appends six recognized Clash asset keys and is idempotent', async () => {
  const source = fixture();
  const items = validatePreviews(source.manifest, source.files);
  let metadata = { slug: 'clash', description: 'keep', assets: { unrelated: { url: 'keep-this' } } };
  const backups = [];
  const writes = [];
  const adapters = {
    backup: async (old) => backups.push(structuredClone(old)),
    download: async () => ({ bytes: webp(), contentType: 'image/webp' }),
    api: async (url, options = {}) => {
      if (url === guide.endpoint) {
        assert.equal(options.method, undefined);
        return null;
      }
      if (options.method === 'PUT') {
        const item = items.find((item) => url.includes(`/assets/${item.key}?`));
        assert.ok(item);
        assert.equal(options.contentType, 'image/png');
        assert.equal(new URL(url).searchParams.get('name'), item.name);
        assert.ok(options.body.equals(item.bytes));
        assert.equal(backups.length, 1);
        writes.push(url);
        metadata.assets[item.key] = assetFor(item);
      } else assert.equal(url, 'https://admin.boardgamers.space/api/admin/gameinfo/clash/meta');
      return structuredClone(metadata);
    },
  };
  const result = await publishPreviews({ ...source, apply: true, ...adapters });
  assert.equal(writes.length, 6);
  assert.equal(result.unchanged, false);
  assert.equal(Object.keys(result.images).length, 6);
  assert.equal(metadata.description, 'keep');
  assert.deepEqual(metadata.assets.unrelated, { url: 'keep-this' });
  assert.deepEqual(backups[0].metadata.assets, { unrelated: { url: 'keep-this' } });
  const again = await publishPreviews({ ...source, apply: true, ...adapters });
  assert.equal(again.unchanged, true);
  assert.equal(writes.length, 6);
  assert.equal(backups.length, 1);
});

test('unrecognized page or asset aborts before any upload', async () => {
  const source = fixture();
  const item = validatePreviews(source.manifest, source.files)[0];
  for (const unrelatedPage of [true, false]) {
    await assert.rejects(
      publishPreviews({
        ...source,
        apply: true,
        backup: () => assert.fail('backup'),
        download: () => assert.fail('download'),
        api: async (url, options = {}) => {
          assert.equal(options.method, undefined);
          if (url === guide.endpoint) return unrelatedPage ? { content: 'Other page' } : null;
          return { slug: 'clash', assets: { [item.key]: { name: 'other image' } } };
        },
      }),
      /unrecognized/,
    );
  }
});
