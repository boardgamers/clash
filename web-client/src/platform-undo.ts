export interface PlatformUndoState {
  available: boolean;
  expiresAt: number | null;
}

export const EMPTY_PLATFORM_UNDO: PlatformUndoState = {
  available: false,
  expiresAt: null,
};

/**
 * Merge a protocol `onUndoAvailable(boolean)` callback or raw `{ type: "undo:available", available, expiresAt }`
 * postMessage payload without losing an already-delivered deadline when both fire in either order.
 */
export function mergePlatformUndo(
  current: PlatformUndoState | undefined,
  available: boolean,
  expiresAt?: number | null,
): PlatformUndoState {
  if (!available) return EMPTY_PLATFORM_UNDO;
  const nextExpiresAt =
    typeof expiresAt === 'number' && Number.isFinite(expiresAt)
      ? expiresAt
      : expiresAt === null
        ? null
        : current?.available
          ? current.expiresAt
          : null;
  return { available: true, expiresAt: nextExpiresAt };
}

/** Parse a `window` `message` payload `{ type: "undo:available", available, expiresAt }`. */
export function parsePlatformUndoMessage(
  data: unknown,
): { available: boolean; expiresAt?: number | null } | null {
  if (!data || typeof data !== 'object') return null;
  const record = data as Record<string, unknown>;
  if (record.type !== 'undo:available' || typeof record.available !== 'boolean') return null;
  if (!record.available) return { available: false, expiresAt: null };
  if ('expiresAt' in record) {
    if (typeof record.expiresAt === 'number' && Number.isFinite(record.expiresAt)) {
      return { available: true, expiresAt: record.expiresAt };
    }
    if (record.expiresAt === null) {
      return { available: true, expiresAt: null };
    }
  }
  return { available: true };
}

/** Whether platform undo is currently enabled and not past `expiresAt`. */
export function isPlatformUndoActive(
  undo: PlatformUndoState | undefined,
  now = Date.now(),
): boolean {
  if (!undo?.available) return false;
  return undo.expiresAt === null || undo.expiresAt > now;
}

/** Whole seconds left (rounded up, clamped >= 0), or null when no deadline is present. */
export function remainingUndoSeconds(
  undo: PlatformUndoState | undefined,
  now = Date.now(),
): number | null {
  if (!undo?.available) return 0;
  if (undo.expiresAt === null) return null;
  const ms = undo.expiresAt - now;
  return ms <= 0 ? 0 : Math.ceil(ms / 1000);
}

/** Delay in ms until the next whole-second boundary (or expiry), with a small margin for timer jitter. */
export function nextCountdownTickMs(expiresAt: number, now = Date.now()): number | null {
  const left = expiresAt - now;
  if (left <= 0) return null;
  const remainder = left % 1000;
  const step = remainder === 0 ? 1000 : remainder;
  return Math.min(step, left) + 20;
}

/** Attach a `window` `message` listener for `{ type: "undo:available", available, expiresAt }`, returning a cleanup callback. */
export function listenPlatformUndoMessages(
  win: Pick<Window, 'addEventListener' | 'removeEventListener' | 'parent'>,
  onUpdate: (available: boolean, expiresAt?: number | null) => void,
): () => void {
  const listener = (event: MessageEvent) => {
    if (win.parent !== win && event.source !== win.parent) return;
    const parsed = parsePlatformUndoMessage(event.data);
    if (parsed) onUpdate(parsed.available, parsed.expiresAt);
  };
  win.addEventListener('message', listener);
  return () => win.removeEventListener('message', listener);
}
