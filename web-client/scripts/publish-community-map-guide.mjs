import fs from 'node:fs/promises';
import path from 'node:path';
import os from 'node:os';
import { createHash, randomUUID } from 'node:crypto';
import { isDeepStrictEqual } from 'node:util';
import { fileURLToPath } from 'node:url';

export const guide = Object.freeze({
  name: 'clash:alternative-maps',
  lang: 'en',
  title: '# Clash of Cultures: community map layouts',
  marker: '<!-- clash-community-map-guide:v1 -->',
  url: 'https://boardgamers.space/page/clash/alternative-maps',
  endpoint: 'https://admin.boardgamers.space/api/admin/page/clash%3Aalternative-maps/en',
  publicEndpoint: 'https://boardgamers.space/api/page/clash%3Aalternative-maps/en',
});
export const previewIds = Object.freeze([
  'Standard_2',
  'CommunityV1_2',
  'Standard_3',
  'CommunityV1_3',
  'Standard_4',
  'CommunityV1_4',
]);

export function renderGuide(source, images = {}) {
  if (!source.startsWith(`${guide.title}\n`) || !source.includes(guide.marker))
    throw new Error('Unrecognized community-map guide source');
  let content = source;
  for (const id of previewIds) {
    const placeholder = `PENDING_LOCAL_PREVIEW_${id}`;
    if (!content.includes(placeholder)) throw new Error(`Missing preview slot: ${id}`);
    if (!images[id]) continue;
    const url = new URL(images[id]);
    if (url.protocol !== 'https:' || url.username || url.password || /[\s()<>]/.test(images[id]))
      throw new Error(`Invalid preview URL: ${id}`);
    content = content.replaceAll(placeholder, url.href);
  }
  return content;
}

export function assertExistingGuide(page) {
  if (page === null) return;
  if (
    page?._id?.name !== guide.name ||
    page?._id?.lang !== guide.lang ||
    page.private === true ||
    typeof page.content !== 'string' ||
    !page.content.startsWith(`${guide.title}\n`) ||
    !page.content.includes(guide.marker)
  )
    throw new Error('Refusing to overwrite an unrecognized or private page');
}

/** No fetch, credential reads, backups, or other side effects in the default path. */
export async function publishGuide({ source, images, apply = false, api, backup }) {
  const content = renderGuide(source, images);
  const pending = previewIds.filter((id) => content.includes(`PENDING_LOCAL_PREVIEW_${id}`));
  const plan = {
    page: guide.name,
    language: guide.lang,
    url: guide.url,
    dryRun: !apply,
    sha256: createHash('sha256').update(content).digest('hex'),
    pendingPreviews: pending,
  };
  if (!apply) return plan;
  if (pending.length || /PENDING_LOCAL/.test(content))
    throw new Error('Generate and publish all six original previews before publishing the guide');
  if (typeof api !== 'function' || typeof backup !== 'function')
    throw new Error('Publication requires API and backup adapters');
  const previous = await api(guide.endpoint, { allowMissing: true });
  assertExistingGuide(previous);
  if (previous?.content === content && previous.private === false) return { ...plan, unchanged: true };
  await backup(previous);
  const current = await api(guide.endpoint, { allowMissing: true });
  if (!isDeepStrictEqual(current, previous))
    throw new Error('The guide changed while preparing publication; nothing was overwritten');
  await api(guide.endpoint, { method: 'PUT', body: { content, private: false } });
  const saved = await api(guide.endpoint);
  assertExistingGuide(saved);
  if (saved.content !== content || saved.private !== false)
    throw new Error('Saved guide verification failed; inspect the backup');
  return { ...plan, unchanged: false };
}

/** Fixed-origin admin transport; no response bodies or credentials in errors. */
export function adminApi(token, fetchImpl = fetch) {
  return async (
    url,
    { method = 'GET', body, allowMissing = false, contentType = 'application/json' } = {},
  ) => {
    if (new URL(url).origin !== 'https://admin.boardgamers.space')
      throw new Error('Unexpected admin API origin');
    let response;
    try {
      response = await fetchImpl(url, {
        method,
        redirect: 'error',
        signal: AbortSignal.timeout(60000),
        headers: {
          Authorization: `Bearer ${token}`,
          ...(body !== undefined ? { 'Content-Type': contentType } : {}),
        },
        ...(body !== undefined
          ? { body: contentType === 'application/json' ? JSON.stringify(body) : body }
          : {}),
      });
    } catch {
      throw new Error('BGS request failed (transport or redirect)');
    }
    if (allowMissing && response.status === 404) return null;
    if (!response.ok) throw new Error(`BGS request failed (HTTP ${response.status})`);
    try {
      return await response.json();
    } catch {
      throw new Error('BGS returned an invalid JSON response');
    }
  };
}

export async function runCli(args = process.argv.slice(2)) {
  if (
    args.some((arg) => !['--apply', '--dry-run'].includes(arg) && !arg.startsWith('--images=')) ||
    (args.includes('--apply') && args.includes('--dry-run'))
  )
    throw new Error('Use [--dry-run | --apply] [--images=<verified-image-manifest.json>]');
  const root = fileURLToPath(new URL('..', import.meta.url));
  const source = await fs.readFile(path.join(root, '../docs/community-maps.md'), 'utf8');
  const manifest = args.find((arg) => arg.startsWith('--images='))?.slice('--images='.length);
  const images = manifest ? JSON.parse(await fs.readFile(manifest, 'utf8')) : {};
  const apply = args.includes('--apply');
  // Deliberately do not consult credentials on an offline dry run.
  const token = apply
    ? (process.env.BGS_ADMIN_TOKEN ?? (await fs.readFile(path.join(os.homedir(), '.bgs'), 'utf8')).trim())
    : null;
  const result = await publishGuide({
    source,
    images,
    apply,
    api: apply ? adminApi(token) : undefined,
    backup: async (previous) => {
      const directory = path.join(root, '.engine/releases/community-map-guide');
      await fs.mkdir(directory, { recursive: true, mode: 0o700 });
      await fs.writeFile(
        path.join(directory, `${Date.now()}-${randomUUID()}.json`),
        JSON.stringify({ page: guide.name, language: guide.lang, previous }, null, 2),
        { flag: 'wx', mode: 0o600 },
      );
    },
  });
  console.log(JSON.stringify(result, null, 2));
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  runCli().catch((error) => {
    console.error(error.message);
    process.exitCode = 1;
  });
}
