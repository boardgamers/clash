import fs from 'node:fs/promises';
import path from 'node:path';
import os from 'node:os';
import { createHash, randomUUID } from 'node:crypto';
import { fileURLToPath } from 'node:url';
import { adminApi, assertExistingGuide, guide, previewIds } from './publish-community-map-guide.mjs';

const endpoint = 'https://admin.boardgamers.space/api/admin/gameinfo/clash';
const sha256 = (bytes) => createHash('sha256').update(bytes).digest('hex');

/** Header decoding suffices for dimensions; no dependency or network needed. */
export function imageDimensions(bytes) {
  if (
    bytes.length >= 24 &&
    bytes.subarray(0, 8).equals(Buffer.from([137, 80, 78, 71, 13, 10, 26, 10])) &&
    bytes.toString('ascii', 12, 16) === 'IHDR'
  )
    return { width: bytes.readUInt32BE(16), height: bytes.readUInt32BE(20), type: 'image/png' };
  if (
    bytes.length >= 30 &&
    bytes.toString('ascii', 0, 4) === 'RIFF' &&
    bytes.toString('ascii', 8, 12) === 'WEBP'
  ) {
    for (let offset = 12; offset + 8 <= bytes.length;) {
      const type = bytes.toString('ascii', offset, offset + 4);
      const size = bytes.readUInt32LE(offset + 4);
      const data = offset + 8;
      if (data + size > bytes.length) break;
      if (type === 'VP8X' && size >= 10)
        return {
          width: 1 + bytes.readUIntLE(data + 4, 3),
          height: 1 + bytes.readUIntLE(data + 7, 3),
          type: 'image/webp',
        };
      if (
        type === 'VP8 ' &&
        size >= 10 &&
        bytes.subarray(data + 3, data + 6).equals(Buffer.from([157, 1, 42]))
      )
        return {
          width: bytes.readUInt16LE(data + 6) & 0x3fff,
          height: bytes.readUInt16LE(data + 8) & 0x3fff,
          type: 'image/webp',
        };
      if (type === 'VP8L' && size >= 5 && bytes[data] === 47) {
        const bits = bytes.readUInt32LE(data + 1);
        return { width: (bits & 0x3fff) + 1, height: ((bits >>> 14) & 0x3fff) + 1, type: 'image/webp' };
      }
      offset = data + size + (size % 2);
    }
  }
  throw new Error('Unsupported or invalid preview image');
}

export function validatePreviews(manifest, files) {
  if (
    !Array.isArray(manifest?.previews) ||
    JSON.stringify(manifest.previews.map((item) => item.id).sort()) !== JSON.stringify([...previewIds].sort())
  )
    throw new Error('Expected exactly six canonical preview images');
  return manifest.previews.map((item) => {
    const [map, players] = item.id.split('_');
    const base = `map-${map === 'Standard' ? 'standard' : 'community'}-${players}p`;
    if (item.file !== `${base}.png`) throw new Error('Unexpected preview filename');
    const bytes = files[item.id];
    if (!Buffer.isBuffer(bytes) || !bytes.length || bytes.length > 10 * 1024 * 1024)
      throw new Error('Invalid PNG preview size');
    const hash = sha256(bytes);
    if (item.sha256 !== hash || item.key !== `screenshot-${base}-${hash.slice(0, 20)}`)
      throw new Error('Preview hash/key mismatch');
    const dimensions = imageDimensions(bytes);
    if (
      dimensions.type !== 'image/png' ||
      dimensions.width !== item.width ||
      dimensions.height !== item.height ||
      item.width <= 0 ||
      item.width > 1200 ||
      item.height <= 0 ||
      item.height > 1200
    )
      throw new Error('Unexpected preview dimensions');
    return { ...item, bytes, name: `Clash map preview ${item.id}; PNG SHA-256 ${hash}` };
  });
}

function assertKnownAsset(asset, item) {
  if (
    !asset ||
    asset.name !== item.name ||
    asset.contentType !== 'image/webp' ||
    !Number.isInteger(asset.size) ||
    asset.size <= 0
  )
    throw new Error('Refusing to replace or reuse an unrecognized map preview asset');
  const url = new URL(asset.url);
  if (
    url.protocol !== 'https:' ||
    url.username ||
    url.password ||
    url.search ||
    url.hash ||
    !url.pathname.includes(`/assets/clash/${item.key}/`) ||
    !url.pathname.endsWith(`/${item.key}.webp`)
  )
    throw new Error('Unexpected map preview asset URL');
}

export function verifyHostedPreview(asset, item, bytes, contentType) {
  assertKnownAsset(asset, item);
  const dimensions = imageDimensions(bytes);
  if (
    contentType.split(';')[0] !== 'image/webp' ||
    dimensions.type !== 'image/webp' ||
    bytes.length !== asset.size ||
    dimensions.width !== item.width ||
    dimensions.height !== item.height ||
    !new URL(asset.url).pathname.endsWith(`/${sha256(bytes).slice(0, 16)}/${item.key}.webp`)
  )
    throw new Error('Hosted preview verification failed');
}

export async function publishPreviews({ manifest, files, apply = false, api, backup, download }) {
  const items = validatePreviews(manifest, files);
  const plan = {
    game: 'clash',
    dryRun: !apply,
    assets: items.map(({ id, key, width, height, sha256 }) => ({ id, key, width, height, sha256 })),
  };
  if (!apply) return plan;
  if (![api, backup, download].every((fn) => typeof fn === 'function'))
    throw new Error('Publication requires API, backup, and download adapters');
  const page = await api(guide.endpoint, { allowMissing: true });
  assertExistingGuide(page);
  const previous = await api(`${endpoint}/meta`);
  if (previous?.slug !== 'clash') throw new Error('Unexpected boardgame metadata');
  // Refuse conflicting keys before the first upload. Hash-derived names are
  // immutable by convention: this helper never overwrites an existing key.
  for (const item of items)
    if (previous.assets?.[item.key]) assertKnownAsset(previous.assets[item.key], item);
  const needsUpload = items.some((item) => !previous.assets?.[item.key]);
  if (needsUpload) await backup({ page, metadata: previous });
  const images = {};
  for (const item of items) {
    const current = await api(`${endpoint}/meta`);
    if (current?.slug !== 'clash') throw new Error('Unexpected boardgame metadata');
    let asset = current.assets?.[item.key];
    if (!asset) {
      if (!needsUpload) throw new Error('Preview assets changed during publication');
      const saved = await api(`${endpoint}/assets/${item.key}?name=${encodeURIComponent(item.name)}`, {
        method: 'PUT',
        contentType: 'image/png',
        body: item.bytes,
      });
      if (saved?.slug !== 'clash') throw new Error('Unexpected boardgame upload response');
      asset = saved.assets?.[item.key];
      const confirmed = await api(`${endpoint}/meta`);
      if (JSON.stringify(confirmed.assets?.[item.key]) !== JSON.stringify(asset))
        throw new Error('Saved preview metadata did not match upload');
    }
    assertKnownAsset(asset, item);
    const hosted = await download(asset.url);
    verifyHostedPreview(asset, item, hosted.bytes, hosted.contentType);
    images[item.id] = asset.url;
  }
  return { ...plan, unchanged: !needsUpload, images };
}

export async function runCli(args = process.argv.slice(2)) {
  if (
    args.some(
      (arg) =>
        !['--apply', '--dry-run'].includes(arg) &&
        !arg.startsWith('--directory=') &&
        !arg.startsWith('--layouts='),
    ) ||
    (args.includes('--apply') && args.includes('--dry-run'))
  )
    throw new Error(
      'Use [--dry-run | --apply] [--directory=<preview-directory>] [--layouts=<canonical.json>]',
    );
  const root = fileURLToPath(new URL('..', import.meta.url));
  const directory =
    args.find((arg) => arg.startsWith('--directory='))?.slice(12) ?? path.join(root, 'dist/community-maps');
  const manifest = JSON.parse(await fs.readFile(path.join(directory, 'manifest.json'), 'utf8'));
  const layoutsPath =
    args.find((arg) => arg.startsWith('--layouts='))?.slice(10) ??
    path.join(root, '../docs/community-map-layouts.json');
  if (manifest.sourceSha256 !== sha256(await fs.readFile(layoutsPath)))
    throw new Error('Canonical layouts changed; rebuild the previews before publication');
  const files = {};
  // Do not trust a manifest-provided path, even on an offline run.
  for (const id of previewIds) {
    const [map, players] = id.split('_');
    files[id] = await fs.readFile(
      path.join(directory, `map-${map === 'Standard' ? 'standard' : 'community'}-${players}p.png`),
    );
  }
  const apply = args.includes('--apply');
  const token = apply
    ? (process.env.BGS_ADMIN_TOKEN ?? (await fs.readFile(path.join(os.homedir(), '.bgs'), 'utf8')).trim())
    : null;
  const result = await publishPreviews({
    manifest,
    files,
    apply,
    api: apply ? adminApi(token) : undefined,
    backup: async (previous) => {
      const backups = path.join(root, '.engine/releases/community-map-guide');
      await fs.mkdir(backups, { recursive: true, mode: 0o700 });
      await fs.writeFile(
        path.join(backups, `assets-${Date.now()}-${randomUUID()}.json`),
        JSON.stringify(previous, null, 2),
        { flag: 'wx', mode: 0o600 },
      );
    },
    download: async (url) => {
      let response;
      try {
        response = await fetch(url, { redirect: 'error', signal: AbortSignal.timeout(60000) });
      } catch {
        throw new Error('Preview download failed (transport or redirect)');
      }
      if (!response.ok) throw new Error(`Preview download failed (HTTP ${response.status})`);
      return {
        bytes: Buffer.from(await response.arrayBuffer()),
        contentType: response.headers.get('content-type') ?? '',
      };
    },
  });
  if (apply)
    await fs.writeFile(
      path.join(directory, 'published-images.json'),
      JSON.stringify(result.images, null, 2) + '\n',
    );
  console.log(JSON.stringify(result, null, 2));
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  runCli().catch((error) => {
    console.error(error.message);
    process.exitCode = 1;
  });
}
