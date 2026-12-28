import assert from 'node:assert/strict';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { build } from 'esbuild';

const WASM_URL = 'https://assets.example.test/games/clash/2/viewer/server_bg.wasm';

interface BridgeHarness {
  loadBridge: () => Promise<Record<string, unknown>>;
  initCalls: Array<{ module_or_path: unknown }>;
  setInitImpl: (impl: (arg: { module_or_path: unknown }) => Promise<void>) => void;
}

async function createBridgeHarness(): Promise<BridgeHarness> {
  const initCalls: Array<{ module_or_path: unknown }> = [];
  let initImpl: (arg: { module_or_path: unknown }) => Promise<void> = async () => {};
  const key = `__testBridge_${Math.random().toString(36).slice(2)}`;
  (globalThis as Record<string, unknown>)[key] = {
    initWasm: async (arg: { module_or_path: unknown }) => {
      initCalls.push(arg);
      return initImpl(arg);
    },
  };

  const bundled = await build({
    entryPoints: [fileURLToPath(new URL('./bridge.ts', import.meta.url))],
    bundle: true,
    write: false,
    platform: 'node',
    format: 'esm',
    logLevel: 'silent',
    plugins: [
      {
        name: 'bridge-test-stubs',
        setup(plugin) {
          plugin.onResolve({ filter: /^\.\.\/\.bridge\/server\.js$/ }, () => ({
            path: 'server',
            namespace: 'bridge-test',
          }));
          plugin.onLoad({ filter: /^server$/, namespace: 'bridge-test' }, () => ({
            contents: `
              const stub = () => '';
              export const webView = stub;
              export const webPlanning = stub;
              export const currentPlayer = stub;
              export const webCollectPreview = stub;
              export const webRecruitPreview = stub;
              export const webQuery = stub;
              export const tryMove = stub;
              export const stripSecret = stub;
              export default (arg) => globalThis[${JSON.stringify(key)}].initWasm(arg);
            `,
          }));
          plugin.onResolve({ filter: /server_bg\.wasm\?url&no-inline$/ }, () => ({
            path: 'wasm-url',
            namespace: 'bridge-test',
          }));
          plugin.onLoad({ filter: /^wasm-url$/, namespace: 'bridge-test' }, () => ({
            contents: `export default ${JSON.stringify(WASM_URL)};`,
          }));
        },
      },
    ],
  });

  const mod = (await import(
    `data:text/javascript;base64,${Buffer.from(bundled.outputFiles[0].text).toString('base64')}`
  )) as { loadBridge: () => Promise<Record<string, unknown>> };

  return {
    loadBridge: mod.loadBridge,
    initCalls,
    setInitImpl(impl) {
      initImpl = impl;
    },
  };
}

function withRestoredGlobals(fn: () => Promise<void>) {
  return async () => {
    const g = globalThis as Record<string, unknown>;
    const prevFetch = g.fetch;
    const prevBgsFetchAsset = g.__bgsFetchAsset;
    try {
      await fn();
    } finally {
      g.fetch = prevFetch;
      if (prevBgsFetchAsset === undefined) delete g.__bgsFetchAsset;
      else g.__bgsFetchAsset = prevBgsFetchAsset;
    }
  };
}

test(
  'loadBridge uses __bgsFetchAsset with progress and passes bytes to initWasm without fetch',
  withRestoredGlobals(async () => {
    const harness = await createBridgeHarness();
    const wasmBytes = new Uint8Array([0x00, 0x61, 0x73, 0x6d]);
    const fetchAssetCalls: Array<{ url: string; opts: unknown }> = [];
    let fetchCalled = false;

    const g = globalThis as Record<string, unknown>;
    g.fetch = async () => {
      fetchCalled = true;
      throw new Error('fetch should not be called when __bgsFetchAsset is available');
    };
    g.__bgsFetchAsset = async (url: string, opts: unknown) => {
      fetchAssetCalls.push({ url, opts });
      return wasmBytes;
    };

    const [first, second] = await Promise.all([harness.loadBridge(), harness.loadBridge()]);
    assert.equal(first, second);
    assert.equal(fetchCalled, false);
    assert.deepEqual(fetchAssetCalls, [{ url: WASM_URL, opts: { progress: true } }]);
    assert.equal(harness.initCalls.length, 1);
    assert.equal(harness.initCalls[0].module_or_path, wasmBytes);
  }),
);

test(
  'loadBridge clears cached rejected promise so subsequent retries succeed',
  withRestoredGlobals(async () => {
    const harness = await createBridgeHarness();
    const wasmBytes = new Uint8Array([0x00, 0x61, 0x73, 0x6d]);
    let attempt = 0;

    const g = globalThis as Record<string, unknown>;
    g.__bgsFetchAsset = async () => {
      attempt += 1;
      if (attempt === 1) throw new Error('network stalled');
      return wasmBytes;
    };

    await assert.rejects(harness.loadBridge(), /network stalled/);

    const bridge = await harness.loadBridge();
    assert.equal(typeof bridge.webView, 'function');
    assert.equal(attempt, 2);
    assert.equal(harness.initCalls.length, 1);
    assert.equal(harness.initCalls[0].module_or_path, wasmBytes);
  }),
);

test(
  'loadBridge uses streaming Response when Content-Type is application/wasm',
  withRestoredGlobals(async () => {
    const harness = await createBridgeHarness();
    const wasmBytes = new Uint8Array([0x00, 0x61, 0x73, 0x6d]);

    const g = globalThis as Record<string, unknown>;
    delete g.__bgsFetchAsset;
    g.fetch = async (url: string) => {
      assert.equal(url, WASM_URL);
      return new Response(wasmBytes, {
        status: 200,
        headers: { 'content-type': 'application/wasm' },
      });
    };

    await harness.loadBridge();
    assert.equal(harness.initCalls.length, 1);
    assert.ok(harness.initCalls[0].module_or_path instanceof Response);
  }),
);

test(
  'loadBridge falls back to arrayBuffer when streaming initWasm fails on application/wasm response',
  withRestoredGlobals(async () => {
    const harness = await createBridgeHarness();
    const wasmBytes = new Uint8Array([0x00, 0x61, 0x73, 0x6d]);

    harness.setInitImpl(async ({ module_or_path }) => {
      if (module_or_path instanceof Response) {
        throw new Error('streaming compile failed');
      }
    });

    const g = globalThis as Record<string, unknown>;
    delete g.__bgsFetchAsset;
    g.fetch = async () =>
      new Response(wasmBytes, {
        status: 200,
        headers: { 'content-type': 'application/wasm' },
      });

    await harness.loadBridge();
    assert.equal(harness.initCalls.length, 2);
    assert.ok(harness.initCalls[0].module_or_path instanceof Response);
    assert.ok(harness.initCalls[1].module_or_path instanceof ArrayBuffer);
    assert.deepEqual(new Uint8Array(harness.initCalls[1].module_or_path as ArrayBuffer), wasmBytes);
  }),
);

test(
  'loadBridge uses arrayBuffer directly when Content-Type is not application/wasm',
  withRestoredGlobals(async () => {
    const harness = await createBridgeHarness();
    const wasmBytes = new Uint8Array([0x00, 0x61, 0x73, 0x6d]);

    const g = globalThis as Record<string, unknown>;
    delete g.__bgsFetchAsset;
    g.fetch = async () =>
      new Response(wasmBytes, {
        status: 200,
        headers: { 'content-type': 'application/octet-stream' },
      });

    await harness.loadBridge();
    assert.equal(harness.initCalls.length, 1);
    assert.ok(harness.initCalls[0].module_or_path instanceof ArrayBuffer);
    assert.deepEqual(new Uint8Array(harness.initCalls[0].module_or_path as ArrayBuffer), wasmBytes);
  }),
);

test(
  'loadBridge throws on HTTP error and allows retry',
  withRestoredGlobals(async () => {
    const harness = await createBridgeHarness();
    const wasmBytes = new Uint8Array([0x00, 0x61, 0x73, 0x6d]);
    let attempt = 0;

    const g = globalThis as Record<string, unknown>;
    delete g.__bgsFetchAsset;
    g.fetch = async () => {
      attempt += 1;
      if (attempt === 1) return new Response('unavailable', { status: 503 });
      return new Response(wasmBytes, {
        status: 200,
        headers: { 'content-type': 'application/wasm' },
      });
    };

    await assert.rejects(harness.loadBridge(), /Could not load the game engine \(HTTP 503\)\./);
    await harness.loadBridge();
    assert.equal(attempt, 2);
    assert.equal(harness.initCalls.length, 1);
  }),
);

test('viewer reports pre-ready errors to host and stops reporting after initial render', async () => {
  const g = globalThis as Record<string, unknown>;
  const prevWindow = g.window;
  const prevDocument = g.document;
  const prevLocation = g.location;
  const prevMatchMedia = g.matchMedia;
  const prevConsoleError = console.error;

  const consoleErrors: unknown[] = [];
  const handledErrors: unknown[] = [];
  const reportedErrors: unknown[] = [];
  const postedMessages: Array<{ payload: unknown; origin: string }> = [];
  let loadShouldFail = false;

  const parentWindow = {
    postMessage(payload: unknown, origin: string) {
      postedMessages.push({ payload, origin });
    },
  };
  const mockWindow: Record<string, unknown> = {
    parent: parentWindow,
    addEventListener() {},
    removeEventListener() {},
    __bgsReportViewerError: (error: unknown) => {
      reportedErrors.push(error);
    },
  };

  let mountCallback: ((ctx: Record<string, unknown>) => Record<string, (...args: unknown[]) => unknown>) | undefined;
  const key = `__testViewer_${Math.random().toString(36).slice(2)}`;
  g[key] = {
    registerViewer: (_name: string, mount: typeof mountCallback) => {
      mountCallback = mount;
      return {};
    },
    handleError: (error: unknown) => {
      handledErrors.push(error);
    },
    load: async () => {
      if (loadShouldFail) throw new Error('WASM load failed');
    },
  };

  g.window = mockWindow;
  g.document = {
    currentScript: null,
    head: { append() {} },
    createElement() {
      return { textContent: '', remove() {} };
    },
  };
  g.location = { href: 'https://boardgamers.space/game/test' };
  g.matchMedia = () => ({ matches: false });
  console.error = (...args: unknown[]) => {
    consoleErrors.push(args[0]);
  };

  try {
    const bundled = await build({
      entryPoints: [fileURLToPath(new URL('./viewer.ts', import.meta.url))],
      bundle: true,
      write: false,
      platform: 'node',
      format: 'esm',
      logLevel: 'silent',
      plugins: [
        {
          name: 'viewer-test-stubs',
          setup(plugin) {
            plugin.onResolve({ filter: /^svelte$/ }, () => ({ path: 'svelte', namespace: 'vtest' }));
            plugin.onLoad({ filter: /^svelte$/, namespace: 'vtest' }, () => ({
              contents: `export const mount = () => ({}); export const unmount = async () => {}; export const tick = async () => {};`,
            }));
            plugin.onResolve({ filter: /^@boardgamers\/protocol\/viewer$/ }, () => ({
              path: 'protocol',
              namespace: 'vtest',
            }));
            plugin.onLoad({ filter: /^protocol$/, namespace: 'vtest' }, () => ({
              contents: `export const registerViewer = (...args) => globalThis[${JSON.stringify(key)}].registerViewer(...args);`,
            }));
            plugin.onResolve({ filter: /\.svelte$/ }, () => ({ path: 'app', namespace: 'vtest' }));
            plugin.onLoad({ filter: /^app$/, namespace: 'vtest' }, () => ({ contents: `export default {};` }));
            plugin.onResolve({ filter: /\.css\?inline$/ }, () => ({ path: 'css', namespace: 'vtest' }));
            plugin.onLoad({ filter: /^css$/, namespace: 'vtest' }, () => ({ contents: `export default '';` }));
            plugin.onResolve({ filter: /^\.\/localization$/ }, () => ({ path: 'loc', namespace: 'vtest' }));
            plugin.onLoad({ filter: /^loc$/, namespace: 'vtest' }, () => ({
              contents: `export const mountLocalization = () => ({ ready: Promise.resolve(), setNames() {}, setLocale: async () => {}, destroy() {} });`,
            }));
            plugin.onResolve({ filter: /^\.\/tutorial\/mount$/ }, () => ({ path: 'tut', namespace: 'vtest' }));
            plugin.onLoad({ filter: /^tut$/, namespace: 'vtest' }, () => ({
              contents: `export const mountTutorial = () => {};`,
            }));
            plugin.onResolve({ filter: /^\.\/chat-state-compat$/ }, () => ({ path: 'chat', namespace: 'vtest' }));
            plugin.onLoad({ filter: /^chat$/, namespace: 'vtest' }, () => ({
              contents: `export const installChatStateCompatibility = () => {};`,
            }));
            plugin.onResolve({ filter: /^\.\/platform-undo$/ }, () => ({ path: 'undo', namespace: 'vtest' }));
            plugin.onLoad({ filter: /^undo$/, namespace: 'vtest' }, () => ({
              contents: `export const listenPlatformUndoMessages = () => () => {};`,
            }));
            plugin.onResolve({ filter: /^\.\/controller$/ }, () => ({ path: 'ctrl', namespace: 'vtest' }));
            plugin.onLoad({ filter: /^ctrl$/, namespace: 'vtest' }, () => ({
              contents: `
                export class Controller {
                  chat = {};
                  audio = { unlock() {}, play() {} };
                  session = { subscribe: () => () => {} };
                  patch() {}
                  setPlatformUndo() {}
                  load(...args) { return globalThis[${JSON.stringify(key)}].load(...args); }
                  handleError(error) { return globalThis[${JSON.stringify(key)}].handleError(error); }
                  destroy() {}
                }
              `,
            }));
          },
        },
      ],
    });

    await import(`data:text/javascript;base64,${Buffer.from(bundled.outputFiles[0].text).toString('base64')}`);
    assert.ok(mountCallback);

    const target = {
      ownerDocument: { body: {} },
      addEventListener() {},
      removeEventListener() {},
    };
    const hooks = mountCallback({ target });

    // 1. Pre-ready error with __bgsReportViewerError present
    const err1 = new Error('initial wasm fetch failed');
    hooks.onError(err1);
    assert.deepEqual(handledErrors, [err1]);
    assert.deepEqual(consoleErrors, [err1]);
    assert.deepEqual(reportedErrors, [err1]);
    assert.equal(postedMessages.length, 0);

    // 2. Pre-ready error without __bgsReportViewerError falls back to window.parent.postMessage
    delete mockWindow.__bgsReportViewerError;
    const err2 = new TypeError('mime mismatch');
    hooks.onError(err2);
    assert.equal(handledErrors.length, 2);
    assert.equal(consoleErrors.length, 2);
    assert.equal(postedMessages.length, 1);
    assert.equal(postedMessages[0].origin, '*');
    assert.deepEqual(postedMessages[0].payload, {
      type: 'viewerError',
      name: 'TypeError',
      message: 'mime mismatch',
      stack: err2.stack,
    });

    // 3. Failed onState does NOT mark rendered = true
    loadShouldFail = true;
    await assert.rejects(() => hooks.onState('{}') as Promise<void>, /WASM load failed/);
    const err3 = new Error('still pre-ready');
    hooks.onError(err3);
    assert.equal(postedMessages.length, 2);

    // 4. Successful onState marks rendered = true; subsequent errors are NOT reported as pre-ready
    loadShouldFail = false;
    await hooks.onState('{}');
    const err4 = new Error('post-ready error');
    hooks.onError(err4);
    assert.equal(handledErrors.length, 4);
    assert.equal(consoleErrors.length, 3);
    assert.equal(postedMessages.length, 2);
  } finally {
    delete g[key];
    if (prevWindow === undefined) delete g.window;
    else g.window = prevWindow;
    if (prevDocument === undefined) delete g.document;
    else g.document = prevDocument;
    if (prevLocation === undefined) delete g.location;
    else g.location = prevLocation;
    if (prevMatchMedia === undefined) delete g.matchMedia;
    else g.matchMedia = prevMatchMedia;
    console.error = prevConsoleError;
  }
});
