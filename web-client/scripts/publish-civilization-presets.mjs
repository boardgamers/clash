import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { isDeepStrictEqual } from 'node:util';
import { adminApi } from './publish-community-map-guide.mjs';

const endpoint = 'https://admin.boardgamers.space/api/admin/play-now';

// Pin only Clash civilization choices; retain timing, expansions and other games.
export function pinCivilizationPresets(config, option) {
  if (!Array.isArray(config?.presets) || option?.default !== 'DraftThree')
    throw new Error('Expected Play live configuration and the three-choice draft default');
  if (!config.presets.some((preset) => preset.game === 'clash'))
    throw new Error('No Clash preset found; inspect the configuration before publishing');
  return {
    ...config,
    presets: config.presets.map((preset) => {
      if (preset.game !== 'clash') return preset;
      const counts = [preset.players, preset.asyncPlayers ?? preset.players];
      if (!counts.every((count) => option.requiredPlayers.includes(count)))
        throw new Error('Unsupported Clash preset player count');
      const available = option.items.filter((item) =>
        !item.requiredPlayers || counts.every((count) => item.requiredPlayers.includes(count)));
      const selected = available.find((item) => item.name === option.default) ?? available[0];
      if (!selected || !['DraftTwo', 'DraftThree'].includes(selected.name))
        throw new Error('No supported default draft for Clash preset');
      return { ...preset, options: { ...preset.options, civilization: selected.name } };
    }),
  };
}

export async function publishPresets({ api, option, apply = false, backup }) {
  const { config: previous } = await api(endpoint);
  const next = pinCivilizationPresets(previous, option);
  const result = {
    dryRun: !apply,
    unchanged: isDeepStrictEqual(next, previous),
    presets: next.presets.filter((preset) => preset.game === 'clash'),
  };
  if (!apply || result.unchanged) return result;
  await backup(previous);
  const { config: current } = await api(endpoint);
  if (!isDeepStrictEqual(current, previous)) throw new Error('Play live presets changed; nothing overwritten');
  await api(endpoint, { method: 'PUT', body: next });
  const { config: saved } = await api(endpoint);
  if (!isDeepStrictEqual(saved, next)) throw new Error('Published preset verification failed');
  return result;
}

async function runCli() {
  const args = process.argv.slice(2);
  if (args.some((arg) => !['--apply', '--dry-run'].includes(arg)) || args.length > 1)
    throw new Error('Use --dry-run (default) or --apply');
  const root = fileURLToPath(new URL('..', import.meta.url));
  const option = JSON.parse(await fs.readFile(path.join(root, 'bgs-civilization-option.json'), 'utf8'));
  const token = process.env.BGS_ADMIN_TOKEN ?? (await fs.readFile(path.join(os.homedir(), '.bgs'), 'utf8')).trim();
  const result = await publishPresets({
    api: adminApi(token), option, apply: args.includes('--apply'),
    backup: async (previous) => {
      const directory = path.join(root, '.engine/releases/civilization-presets');
      await fs.mkdir(directory, { recursive: true, mode: 0o700 });
      await fs.writeFile(path.join(directory, `${Date.now()}.json`), JSON.stringify(previous, null, 2),
        { flag: 'wx', mode: 0o600 });
    },
  });
  console.log(JSON.stringify(result, null, 2));
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url))
  runCli().catch((error) => { console.error(error.message); process.exitCode = 1; });
