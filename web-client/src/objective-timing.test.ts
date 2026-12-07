import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname } from 'node:path';
import { build } from 'esbuild';
import { compile } from 'svelte/compiler';
import type { View } from './types.ts';

// Exercise the actual hand and decision components without a browser or engine fixture.
const bundle = await build({
  stdin: {
    contents: `import ObjectiveCondition from './ObjectiveCondition.svelte';
      import DecisionOptionContent from './DecisionOptionContent.svelte';
      import { render } from 'svelte/server';
      export const hand = (objective) => render(ObjectiveCondition, { props: { objective } }).body;
      export const decision = (objective) => render(DecisionOptionContent, { props: {
        id: 'objective-choice', option: {
          value: { ObjectiveCard: 12 }, name: objective.name, description: '',
          card: { kind: 'objective', objectives: [objective] }
        }
      }}).body;`,
    resolveDir: fileURLToPath(new URL('.', import.meta.url)),
  },
  bundle: true,
  write: false,
  platform: 'node',
  format: 'esm',
  loader: { '.png': 'dataurl', '.svg': 'dataurl' },
  plugins: [
    {
      name: 'svelte-test',
      setup(builder) {
        builder.onLoad({ filter: /\.svelte$/ }, ({ path }) => ({
          contents: compile(readFileSync(path, 'utf8'), { filename: path, generate: 'server' }).js.code,
          loader: 'js',
        }));
        // The browser entry loads font URLs and locale catalogs with Vite's import.meta.glob.
        // Keep SSR in English; catalog coverage is checked separately below.
        builder.onLoad({ filter: /localization\/index\.js$/ }, ({ path }) => ({
          contents: `import { writable } from 'svelte/store';
          export const currentLocale = writable('en');
          export const translateText = (text) => text;`,
          resolveDir: dirname(path),
          loader: 'js',
        }));
      },
    },
  ],
});
const renderers = await import(
  `data:text/javascript;base64,${Buffer.from(bundle.outputFiles[0].text).toString('base64')}`
);
const description =
  'On your turn if you are the only player to have constructed a Wonder this game, or during the Status Phase if you were the only player to construct Wonders this Age.';
type Objective = View['objectiveCards'][number]['objectives'][number];
const timings: [Objective['timing'], string[]][] = [
  ['Instant', ['During play']],
  ['Status phase', ['End of age']],
  ['Instant or Status phase', ['During play', 'or', 'End of age']],
];
const text = (html: string) =>
  html
    .replace(/<[^>]*>/g, '')
    .replace(/\s+/g, ' ')
    .trim();
const timingLabels = (html: string) =>
  [
    ...html.matchAll(
      /<span\b[^>]*class="(?:objective-timing|decision-face-timing)(?:\s[^\"]*)?"[^>]*>([\s\S]*?)<\/span>/g,
    ),
  ].map((match) => text(match[1]));

for (const component of ['hand', 'decision']) {
  for (const [timing, labels] of timings) {
    test(`${component}: ${timing} shows its timing windows and only its status condition badge`, () => {
      for (const conditionMet of [false, true]) {
        const objective: Objective = {
          name: 'Magnificent Culture',
          description,
          timing,
          conditionMet,
          scoringAge: 2,
        };
        const html: string = renderers[component](objective);
        assert.deepEqual(timingLabels(html), labels);
        assert.equal(html.includes('lucide-zap'), timing !== 'Status phase');
        assert.equal(html.includes('lucide-hourglass'), timing !== 'Instant');
        assert.equal(html.includes('objective-ready'), conditionMet && timing !== 'Instant');
        assert.ok(text(html).includes(description));
        if (conditionMet && timing !== 'Instant') {
          assert.ok(text(html).includes(`Condition met · End of age${component === 'hand' ? ' 2' : ''}`));
        }
        if (component === 'hand') {
          assert.equal(
            html.includes('Offered when its condition is met during play.'),
            timing !== 'Status phase',
          );
          assert.equal(
            html.includes('Objectives are checked before the free advance.'),
            timing !== 'Instant',
          );
        }
      }
    });
  }
}

test('all viewer and native locales include Wonderful’s new rule and dual timing', () => {
  for (const directory of ['localization', '../../client/js/src/localization']) {
    const path = new URL(`${directory}/`, import.meta.url);
    const files = readdirSync(path).filter((file) => file.endsWith('.json'));
    assert.equal(files.length, 17);
    for (const file of files) {
      const catalog = JSON.parse(readFileSync(new URL(file, path), 'utf8'));
      for (const key of [description, 'Instant or Status phase']) {
        assert.ok(catalog[key], `${directory}/${file}: ${key}`);
        if (file === 'en.json') assert.equal(catalog[key], key);
        else assert.notEqual(catalog[key], key, `${directory}/${file}: translated rule`);
      }
      assert.ok(
        !Object.keys(catalog).some((key) =>
          key.startsWith('Immediately after constructing the first Wonder'),
        ),
      );
    }
  }
});
