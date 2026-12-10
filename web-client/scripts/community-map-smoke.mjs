// Run after building the merged engine bridge and viewer. Reuses the real BGS
// viewer/host-preferences harness; no dev server or remote requests are needed.
import assert from 'node:assert/strict';
import { readFile, mkdir } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { chromium } from 'playwright';
import { hostPreferences } from './host-preferences-fixture.mjs';

const engine = createRequire(import.meta.url)('../.engine/server.js');
const screenshots = new URL('../.engine/community-map-smoke/', import.meta.url);
await mkdir(screenshots, { recursive: true });
const browser = await chromium.launch({
  headless: true,
  args: ['--use-gl=angle', '--use-angle=swiftshader'],
});
let checks = 0;
try {
  for (const count of [2, 3, 4]) {
    const raw = await engine.init(
      count,
      [],
      { map: 'CommunityV1', civilization: 'Random' },
      'community-map-smoke',
      {},
    );
    const game = JSON.parse(raw);
    assert.equal(
      game.options?.map,
      'CommunityV1',
      'Rebuild with the merged map engine; an old engine silently ignores map',
    );
    const homes = game.players.slice(0, count).map((player) => player.cities[0].position);
    for (const [size, viewport] of [
      ['desktop', { width: 1400, height: 900 }],
      ['mobile', { width: 390, height: 844 }],
    ]) {
      for (const mapView of ['3d', 'strategy']) {
        const page = await browser.newPage({ viewport });
        const errors = [];
        page.on('pageerror', (error) => errors.push(error.message));
        await page.route('**/*', async (route) => {
          const pathname = new URL(route.request().url()).pathname;
          if (pathname === '/')
            return route.fulfill({
              contentType: 'text/html',
              body: '<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><div id="app"></div><script src="/viewer.js"></script>',
            });
          if (!['/viewer.js', '/server_bg.wasm'].includes(pathname)) return route.abort();
          return route.fulfill({
            contentType: pathname.endsWith('.wasm') ? 'application/wasm' : 'text/javascript',
            body: await readFile(new URL('../dist' + pathname, import.meta.url)),
          });
        });
        await page.goto('http://clash.test/');
        await page.evaluate(
          ({ state, preferences }) => {
            window.host = clash3d.launch('#app');
            if (!host.emit('preferences', preferences)) throw Error('Host preferences rejected');
            host.emit('player', { index: 0 });
            host.emit('state', state);
          },
          { state: engine.stripSecret(raw, 0), preferences: hostPreferences(mapView, count) },
        );
        await page
          .locator(mapView === 'strategy' ? '.strategy-map-tile' : '.city-map-label')
          .first()
          .waitFor();
        await page.waitForTimeout(600);
        const positions = await page.evaluate(
          ({ homes, mapView }) =>
            homes.map((home) => {
              const node =
                mapView === 'strategy'
                  ? document.querySelector(`.strategy-map-tile[data-position="${home}"]`)
                  : [...document.querySelectorAll('.city-map-label')].find((node) =>
                      node.getAttribute('aria-label')?.includes(`city ${home} ·`),
                    );
              if (!node) throw Error(`Missing home ${home}`);
              const box = node.getBoundingClientRect();
              return {
                home,
                x: box.x + box.width / 2,
                y: box.y + box.height / 2,
                width: box.width,
                height: box.height,
              };
            }),
          { homes, mapView },
        );
        for (const position of positions) {
          assert.ok(position.width > 0 && position.height > 0, 'Home marker has visible dimensions');
          assert.ok(
            position.x >= 0 &&
              position.x <= viewport.width &&
              position.y >= 0 &&
              position.y <= viewport.height,
            `${count}p ${size} ${mapView}: home outside viewport: ${JSON.stringify(position)}`,
          );
        }
        assert.deepEqual(errors, [], `${count}p ${size} ${mapView}`);
        await page.screenshot({
          path: new URL(`community-${count}p-${size}-${mapView}.png`, screenshots).pathname,
        });
        await page.close();
        checks++;
        console.log(`${count}p CommunityV1 ${size} ${mapView}: homes visible, no page errors`);
      }
    }
  }
  console.log(
    `${checks} community-map render/camera-fit checks passed; screenshots: ${screenshots.pathname}`,
  );
} finally {
  await browser.close();
}
