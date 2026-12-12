import fs from 'node:fs/promises';
import path from 'node:path';
import os from 'node:os';
import { createHash, randomUUID } from 'node:crypto';
import { isDeepStrictEqual } from 'node:util';
import { fileURLToPath } from 'node:url';
import { adminApi } from './publish-community-map-guide.mjs';

export const guide = Object.freeze({
  name: 'clash:team-variant',
  lang: 'en',
  title: '# Clash of Cultures: Team Variant',
  marker: '<!-- clash-team-variant-guide:v1 -->',
  url: 'https://boardgamers.space/page/clash/team-variant',
  endpoint: 'https://admin.boardgamers.space/api/admin/page/clash%3Ateam-variant/en',
  publicEndpoint: 'https://boardgamers.space/api/page/clash%3Ateam-variant/en',
});

export function renderGuide(source) {
  if (!source.startsWith(`${guide.title}\n`) || !source.includes(guide.marker))
    throw new Error('Unrecognized team-variant guide source');
  return source;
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
export async function publishGuide({ source, apply = false, api, backup }) {
  const content = renderGuide(source);
  const plan = {
    page: guide.name,
    language: guide.lang,
    url: guide.url,
    dryRun: !apply,
    sha256: createHash('sha256').update(content).digest('hex'),
  };
  if (!apply) return plan;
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

export async function runCli(args = process.argv.slice(2)) {
  if (
    args.some((arg) => !['--apply', '--dry-run'].includes(arg)) ||
    (args.includes('--apply') && args.includes('--dry-run'))
  )
    throw new Error('Use [--dry-run | --apply]');
  const root = fileURLToPath(new URL('..', import.meta.url));
  const source = await fs.readFile(path.join(root, '../docs/team-variant.md'), 'utf8');
  const apply = args.includes('--apply');
  const token = apply
    ? (process.env.BGS_ADMIN_TOKEN ?? (await fs.readFile(path.join(os.homedir(), '.bgs'), 'utf8')).trim())
    : null;
  const result = await publishGuide({
    source,
    apply,
    api: apply ? adminApi(token) : undefined,
    backup: async (previous) => {
      const directory = path.join(root, '.engine/releases/team-variant-guide');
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
