import initWasm, {
  webView,
  webPlanning,
  currentPlayer,
  webCollectPreview,
  webRecruitPreview,
  webQuery,
  tryMove,
  stripSecret,
} from '../.bridge/server.js';
import wasm from '../.bridge/server_bg.wasm?url&no-inline';
import type { Bridge } from './types';

declare global {
  var __bgsFetchAsset:
    | ((url: string, opts?: { progress?: boolean; totalBytes?: number }) => Promise<Uint8Array>)
    | undefined;
}

let ready: Promise<Bridge> | undefined;
export function loadBridge(): Promise<Bridge> {
  return (ready ??= initialize().catch((error) => {
    ready = undefined;
    throw error;
  }));
}
async function initialize(): Promise<Bridge> {
  // The full engine exceeds browsers' synchronous WebAssembly compilation limit.
  if (typeof globalThis.__bgsFetchAsset === 'function') {
    const bytes = await globalThis.__bgsFetchAsset(wasm, { progress: true });
    await initWasm({ module_or_path: bytes });
  } else {
    const response = await fetch(wasm);
    if (!response.ok) throw new Error(`Could not load the game engine (HTTP ${response.status}).`);
    if ((response.headers.get('content-type') || '').toLowerCase().includes('application/wasm')) {
      try {
        await initWasm({ module_or_path: response.clone() });
      } catch {
        await initWasm({ module_or_path: await response.arrayBuffer() });
      }
    } else {
      await initWasm({ module_or_path: await response.arrayBuffer() });
    }
  }
  return { webView, webPlanning, currentPlayer, webCollectPreview, webRecruitPreview, webQuery, tryMove, stripSecret };
}

/** Tutorials run the same initialized engine in an isolated local state. */
export async function loadTutorialEngine() {
  await loadBridge();
  const { tryMove, stripSecret, currentPlayer, webView, webQuery } = await import('../.bridge/server.js');
  return { tryMove, stripSecret, currentPlayer, webView, webQuery };
}
