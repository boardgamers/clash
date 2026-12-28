import { test } from 'node:test';
import assert from 'node:assert/strict';
import { fileURLToPath } from 'node:url';
import { build } from 'esbuild';
import type { Bridge } from './types';

const TEST_WASM_URL = 'https://cdn.example/games/clash/1/viewer/assets-test/server_bg.wasm';

const bridgeBundle = await build({
  entryPoints: [fileURLToPath(new URL('./bridge.ts', import.meta.url))],
  bundle: true,
  write: false,
  platform: 'node',
  format: 'esm',
  logLevel: 'silent',
  plugins: [
    {
      name: 'mock-wasm-bridge',
      setup(plugin) {
        plugin.onResolve({ filter: /server_bg\.wasm\?url&no-inline$/ }, () => ({
          path: 'wasm-url',
          namespace: 'mock-wasm',
        }));
        plugin.onLoad({ filter: /.*/, namespace: 'mock-wasm' }, () => ({
          contents: `export default ${JSON.stringify(TEST_WASM_URL)};`,
        }));
        plugin.onResolve({ filter: /\.\.\/\.bridge\/server\.js$/ }, () => ({
          path: 'server-js',
          namespace: 'mock-server',
        }));
        plugin.onLoad({ filter: /.*/, namespace: 'mock-server' }, () => ({
          contents: `
            const stub = (name) => () => name;
            export const webView = stub('webView');
            export const webPlanning = stub('webPlanning');
            export const currentPlayer = stub('currentPlayer');
            export const webCollectPreview = stub('webCollectPreview');
            export const webRecruitPreview = stub('webRecruitPreview');
            export const webQuery = stub('webQuery');
            export const tryMove = stub('tryMove');
            export const stripSecret = stub('stripSecret');
            export default async function initWasm(arg) {
              return await globalThis.__testInitWasm(arg);
            }
          `,
        }));
      },
    },
  ],
});

const bridgeSource = bridgeBundle.outputFiles[0].text;
let instanceCounter = 0;

async function importFreshBridge() {
  instanceCounter += 1;
  const source = `${bridgeSource}\n// instance ${instanceCounter}`;
  return (await import(
    `data:text/javascript;base64,${Buffer.from(source).toString('base64')}`
  )) as {
    loadBridge: () => Promise<Bridge>;
    loadTutorialEngine: () => Promise<Record<string, unknown>>;
  };
}

function withGlobals(fn: () => Promise<void>) {
  return async () => {
    const prevFetch = globalThis.fetch;
    const prevBgsFetchAsset = globalThis.__bgsFetchAsset;
    const prevTestInit = (globalThis as Record<string, unknown>).__testInitWasm;
    try {
      await fn();
    } finally {
      globalThis.fetch = prevFetch;
      if (prevBgsFetchAsset === undefined) delete globalThis.__bgsFetchAsset;
      else globalThis.__bgsFetchAsset = prevBgsFetchAsset;
      if (prevTestInit === undefined) delete (globalThis as Record<string, unknown>).__testInitWasm;
      else (globalThis as Record<string, unknown>).__testInitWasm = prevTestInit;
    }
  };
}

test(
  'loadBridge uses __bgsFetchAsset with progress:true, passes bytes to initWasm, and caches success',
  withGlobals(async () => {
    const expectedBytes = new Uint8Array([0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00]);
    const fetchAssetCalls: Array<{ url: string; opts?: { progress?: boolean; totalBytes?: number } }> = [];
    const initCalls: unknown[] = [];

    globalThis.fetch = async () => {
      throw new Error('fetch must not be called when __bgsFetchAsset is available');
    };
    globalThis.__bgsFetchAsset = async (url, opts) => {
      fetchAssetCalls.push({ url, opts });
      return expectedBytes;
    };
    (globalThis as Record<string, unknown>).__testInitWasm = async (arg: { module_or_path: unknown }) => {
      initCalls.push(arg.module_or_path);
    };

    const { loadBridge, loadTutorialEngine } = await importFreshBridge();
    const first = await loadBridge();
    const second = await loadBridge();
    const tutorial = await loadTutorialEngine();

    assert.equal(first, second);
    assert.equal(typeof first.webView, 'function');
    assert.equal(typeof tutorial.tryMove, 'function');
    assert.deepEqual(fetchAssetCalls, [{ url: TEST_WASM_URL, opts: { progress: true } }]);
    assert.equal(initCalls.length, 1);
    assert.equal(initCalls[0], expectedBytes);
  }),
);

test(
  'loadBridge clears cached rejection so a subsequent retry can succeed',
  withGlobals(async () => {
    const expectedBytes = new Uint8Array([0x00, 0x61, 0x73, 0x6d]);
    let attempts = 0;
    const initCalls: unknown[] = [];

    globalThis.__bgsFetchAsset = async () => {
      attempts += 1;
      if (attempts === 1) throw new Error('simulated stall');
      return expectedBytes;
    };
    (globalThis as Record<string, unknown>).__testInitWasm = async (arg: { module_or_path: unknown }) => {
      initCalls.push(arg.module_or_path);
    };

    const { loadBridge } = await importFreshBridge();
    await assert.rejects(() => loadBridge(), /simulated stall/);

    const bridge = await loadBridge();
    assert.equal(typeof bridge.webView, 'function');
    assert.equal(attempts, 2);
    assert.equal(initCalls.length, 1);
    assert.equal(initCalls[0], expectedBytes);
  }),
);

test(
  'loadBridge without __bgsFetchAsset uses streaming Response when MIME is application/wasm and falls back to arrayBuffer on streaming failure',
  withGlobals(async () => {
    delete globalThis.__bgsFetchAsset;
    const wasmBytes = new Uint8Array([0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00]);
    const initInputs: unknown[] = [];

    globalThis.fetch = async (input) => {
      assert.equal(input, TEST_WASM_URL);
      return new Response(wasmBytes, {
        status: 200,
        headers: { 'content-type': 'application/wasm' },
      });
    };
    (globalThis as Record<string, unknown>).__testInitWasm = async (arg: { module_or_path: unknown }) => {
      initInputs.push(arg.module_or_path);
      if (arg.module_or_path instanceof Response) {
        // Consume the cloned response body before throwing to confirm the original stays readable.
        await arg.module_or_path.arrayBuffer();
        throw new Error('instantiateStreaming failed');
      }
    };

    const { loadBridge } = await importFreshBridge();
    const bridge = await loadBridge();
    assert.equal(typeof bridge.webView, 'function');
    assert.equal(initInputs.length, 2);
    assert.ok(initInputs[0] instanceof Response);
    assert.ok(initInputs[1] instanceof ArrayBuffer);
    assert.deepEqual(new Uint8Array(initInputs[1] as ArrayBuffer), wasmBytes);
  }),
);

test(
  'loadBridge without __bgsFetchAsset passes ArrayBuffer directly when Content-Type is not application/wasm',
  withGlobals(async () => {
    delete globalThis.__bgsFetchAsset;
    const wasmBytes = new Uint8Array([0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00]);
    const initInputs: unknown[] = [];

    globalThis.fetch = async () =>
      new Response(wasmBytes, {
        status: 200,
        headers: { 'content-type': 'application/octet-stream' },
      });
    (globalThis as Record<string, unknown>).__testInitWasm = async (arg: { module_or_path: unknown }) => {
      initInputs.push(arg.module_or_path);
    };

    const { loadBridge } = await importFreshBridge();
    await loadBridge();
    assert.equal(initInputs.length, 1);
    assert.ok(initInputs[0] instanceof ArrayBuffer);
    assert.deepEqual(new Uint8Array(initInputs[0] as ArrayBuffer), wasmBytes);
  }),
);

test(
  'loadBridge without __bgsFetchAsset throws on HTTP error and allows retry',
  withGlobals(async () => {
    delete globalThis.__bgsFetchAsset;
    const wasmBytes = new Uint8Array([0x00, 0x61, 0x73, 0x6d]);
    let calls = 0;
    const initInputs: unknown[] = [];

    globalThis.fetch = async () => {
      calls += 1;
      if (calls === 1) return new Response('bad gateway', { status: 502 });
      return new Response(wasmBytes, {
        status: 200,
        headers: { 'content-type': 'application/wasm' },
      });
    };
    (globalThis as Record<string, unknown>).__testInitWasm = async (arg: { module_or_path: unknown }) => {
      initInputs.push(arg.module_or_path);
    };

    const { loadBridge } = await importFreshBridge();
    await assert.rejects(() => loadBridge(), /HTTP 502/);

    await loadBridge();
    assert.equal(calls, 2);
    assert.equal(initInputs.length, 1);
    assert.ok(initInputs[0] instanceof Response);
  }),
);

const viewerBundle = await build({
  entryPoints: [fileURLToPath(new URL('./viewer.ts', import.meta.url))],
  bundle: true,
  write: false,
  platform: 'node',
  format: 'esm',
  logLevel: 'silent',
  plugins: [
    {
      name: 'mock-viewer-deps',
      setup(plugin) {
        plugin.onResolve({ filter: /^svelte$/ }, () => ({ path: 'svelte', namespace: 'mock-viewer' }));
        plugin.onResolve({ filter: /^\.\/App\.svelte$/ }, () => ({ path: 'app', namespace: 'mock-viewer' }));
        plugin.onResolve({ filter: /^\.\/localization$/ }, () => ({ path: 'loc', namespace: 'mock-viewer' }));
        plugin.onResolve({ filter: /^\.\/controller$/ }, () => ({ path: 'ctrl', namespace: 'mock-viewer' }));
        plugin.onResolve({ filter: /^\.\/tutorial\/mount$/ }, () => ({ path: 'tut', namespace: 'mock-viewer' }));
        plugin.onResolve({ filter: /^\.\/style\.css\?inline$/ }, () => ({ path: 'css', namespace: 'mock-viewer' }));
        plugin.onLoad({ filter: /.*/, namespace: 'mock-viewer' }, ({ path: p }) => {
          if (p === 'svelte') {
            return {
              contents: `
                export function mount() { return { renderThumbnail: () => null }; }
                export function unmount() {}
                export async function tick() {}
              `,
            };
          }
          if (p === 'app') return { contents: 'export default {};' };
          if (p === 'css') return { contents: 'export default "";' };
          if (p === 'tut') return { contents: 'export function mountTutorial() {}' };
          if (p === 'loc') {
            return {
              contents: `
                export function mountLocalization() {
                  return { ready: Promise.resolve(), setNames() {}, setLocale: async () => {}, destroy() {} };
                }
              `,
            };
          }
          if (p === 'ctrl') {
            return {
              contents: `
                export class Controller {
                  chat = undefined;
                  audio = { unlock() {}, play() {} };
                  session = { subscribe: () => () => {} };
                  patch() {}
                  setPlatformUndo() {}
                  async load(raw) {
                    return await globalThis.__testControllerLoad(raw);
                  }
                  handleError(error) {
                    globalThis.__testControllerErrors.push(error);
                  }
                  destroy() {}
                }
              `,
            };
          }
          return null;
        });
      },
    },
  ],
});

const viewerSource = viewerBundle.outputFiles[0].text;

test('viewer reports pre-ready onError via __bgsReportViewerError and postMessage fallback, but not after initial render', async () => {
  const prevWindow = (globalThis as Record<string, unknown>).window;
  const prevDocument = (globalThis as Record<string, unknown>).document;
  const prevLocation = (globalThis as Record<string, unknown>).location;
  const prevMatchMedia = (globalThis as Record<string, unknown>).matchMedia;
  const prevConsoleError = console.error;
  const prevLoad = (globalThis as Record<string, unknown>).__testControllerLoad;
  const prevErrors = (globalThis as Record<string, unknown>).__testControllerErrors;

  const posted: Array<{ msg: unknown; origin: string }> = [];
  const reported: unknown[] = [];
  const logged: unknown[] = [];
  const controllerErrors: unknown[] = [];
  let shouldFailLoad = true;

  const target = {
    ownerDocument: { body: { append() {} } },
    addEventListener() {},
    removeEventListener() {},
    replaceChildren() {},
  };
  const fakeDocument = {
    currentScript: null,
    head: { append() {} },
    createElement: () => ({ textContent: '', remove() {} }),
    querySelector: (selector: string) => (selector === '#app' ? target : null),
  };
  const parentWindow = {
    postMessage(msg: unknown, origin: string) {
      posted.push({ msg, origin });
    },
  };
  const fakeWindow: Record<string, unknown> = {
    document: fakeDocument,
    parent: parentWindow,
    addEventListener() {},
    removeEventListener() {},
  };

  try {
    (globalThis as Record<string, unknown>).window = fakeWindow;
    (globalThis as Record<string, unknown>).document = fakeDocument;
    (globalThis as Record<string, unknown>).location = { href: 'https://boardgamers.space/game' };
    (globalThis as Record<string, unknown>).matchMedia = () => ({ matches: false });
    console.error = (...args: unknown[]) => logged.push(args[0]);
    (globalThis as Record<string, unknown>).__testControllerErrors = controllerErrors;
    (globalThis as Record<string, unknown>).__testControllerLoad = async () => {
      if (shouldFailLoad) throw new Error('WASM load failed');
    };

    const { viewer } = (await import(
      `data:text/javascript;base64,${Buffer.from(`${viewerSource}\n// viewer test`).toString('base64')}`
    )) as { viewer: { launch: (sel: string) => { receive: (e: string, v: unknown) => boolean }; destroy: () => void } };

    // 1. Pre-ready error with __bgsReportViewerError present.
    fakeWindow.__bgsReportViewerError = (err: unknown) => reported.push(err);
    const emitter = viewer.launch('#app');
    emitter.receive('state', '{}');
    await new Promise((r) => setTimeout(r, 10));
    assert.equal(controllerErrors.length, 1);
    assert.equal(logged.length, 1);
    assert.equal(reported.length, 1);
    assert.match(String(reported[0]), /WASM load failed/);
    assert.equal(posted.length, 0);

    // 2. Pre-ready error without __bgsReportViewerError falls back to window.parent.postMessage.
    delete fakeWindow.__bgsReportViewerError;
    emitter.receive('state', '{}');
    await new Promise((r) => setTimeout(r, 10));
    assert.equal(controllerErrors.length, 2);
    assert.equal(logged.length, 2);
    assert.equal(posted.length, 1);
    assert.equal((posted[0].msg as Record<string, unknown>).type, 'viewerError');
    assert.equal((posted[0].msg as Record<string, unknown>).name, 'Error');
    assert.equal((posted[0].msg as Record<string, unknown>).message, 'WASM load failed');
    assert.equal(posted[0].origin, '*');

    // 3. Initial render succeeds, then a later error must NOT report a pre-ready viewerError.
    shouldFailLoad = false;
    emitter.receive('state', '{}');
    await new Promise((r) => setTimeout(r, 10));

    shouldFailLoad = true;
    fakeWindow.__bgsReportViewerError = (err: unknown) => reported.push(err);
    emitter.receive('state', '{}');
    await new Promise((r) => setTimeout(r, 10));
    assert.equal(controllerErrors.length, 3);
    assert.equal(logged.length, 2);
    assert.equal(reported.length, 1);
    assert.equal(posted.length, 1);

    viewer.destroy();
  } finally {
    console.error = prevConsoleError;
    if (prevWindow === undefined) delete (globalThis as Record<string, unknown>).window;
    else (globalThis as Record<string, unknown>).window = prevWindow;
    if (prevDocument === undefined) delete (globalThis as Record<string, unknown>).document;
    else (globalThis as Record<string, unknown>).document = prevDocument;
    if (prevLocation === undefined) delete (globalThis as Record<string, unknown>).location;
    else (globalThis as Record<string, unknown>).location = prevLocation;
    if (prevMatchMedia === undefined) delete (globalThis as Record<string, unknown>).matchMedia;
    else (globalThis as Record<string, unknown>).matchMedia = prevMatchMedia;
    if (prevLoad === undefined) delete (globalThis as Record<string, unknown>).__testControllerLoad;
    else (globalThis as Record<string, unknown>).__testControllerLoad = prevLoad;
    if (prevErrors === undefined) delete (globalThis as Record<string, unknown>).__testControllerErrors;
    else (globalThis as Record<string, unknown>).__testControllerErrors = prevErrors;
  }
});
