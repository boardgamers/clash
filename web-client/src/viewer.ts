import { mount, unmount, tick } from 'svelte';
import { mountLocalization } from './localization';
import { registerViewer } from '@boardgamers/protocol/viewer';
import App from './App.svelte';
import { mountTutorial } from './tutorial/mount';
import { Controller } from './controller';
import { installChatStateCompatibility } from './chat-state-compat';
import { listenPlatformUndoMessages } from './platform-undo';
import css from './style.css?inline';
const source = document.currentScript?.getAttribute('src');
const assetBase = new URL(source ? '.' : '/', source ? new URL(source, location.href) : location.href);
installChatStateCompatibility();
export const viewer = registerViewer<string, string>(
  'clash3d',
  ({ target, ...commands }) => {
    const style = document.createElement('style');
    style.textContent = css;
    document.head.append(style);
    const localization = mountLocalization(target.ownerDocument.body);
    const controller = new Controller(
      {
        ...commands,
        clearReplayInfo() {
          // BGS clears its replay toolbar with null. Protocol 0.9 types only the open
          // range, so use the host's existing close message until it exposes this API.
          if (window.parent !== window) window.parent.postMessage({ type: 'replay:info', data: null }, '*');
        },
      },
      assetBase,
    );
    const stopNames = controller.session.subscribe((session) => {
      localization.setNames(session.view?.players.map((player) => player.name) ?? []);
    });
    const app = mount(App, { target, props: { controller, desktopPlanning: true } });
    let thumbnail: HTMLCanvasElement | null = null;
    const unlockAudio = (event: Event) => {
      if (event.isTrusted) controller.audio.unlock();
    };
    const clickAudio = (event: Event) => {
      if (
        event.isTrusted &&
        event.target instanceof Element &&
        event.target.closest('button:not(:disabled)') &&
        !event.target.closest('.city-map-label')
      )
        controller.audio.play('select');
    };
    const hoverAudio = (event: Event) => {
      if (!(event instanceof PointerEvent)) return;
      if (!event.isTrusted || event.pointerType === 'touch' || !(event.target instanceof Element)) return;
      const button = event.target.closest('button:not(:disabled):not(.city-map-label)');
      if (!button || (event.relatedTarget instanceof Node && button.contains(event.relatedTarget))) return;
      controller.audio.play('hover');
    };
    target.addEventListener('pointerdown', unlockAudio, true);
    target.addEventListener('keydown', unlockAudio, true);
    target.addEventListener('click', clickAudio, true);
    target.addEventListener('pointerover', hoverAudio, true);
    const motion = matchMedia('(prefers-reduced-motion: reduce)');
    controller.patch({ reducedMotion: motion.matches });
    const stopUndoMessages = listenPlatformUndoMessages(window, (available, expiresAt) => {
      controller.setPlatformUndo(available, expiresAt);
    });
    let rendered = false;
    return {
      chat: controller.chat,
      async onState(state) {
        await localization.ready;
        // Public thumbnail hosts decode the snapshot JSON; regular game hosts send the serialized string.
        await controller.load(typeof state === 'string' ? state : JSON.stringify(state));
        await tick();
        rendered = true;
      },
      async onThumbnail({ width, height }) {
        await tick();
        thumbnail?.remove();
        thumbnail = app.renderThumbnail(width, height);
        if (!thumbnail) return null;
        thumbnail.style.cssText = `position:fixed;left:0;top:0;width:${width}px;height:${height}px;z-index:2147483647;pointer-events:none`;
        thumbnail.setAttribute('aria-hidden', 'true');
        target.ownerDocument.body.append(thumbnail);
        return thumbnail;
      },
      onReplayStart() {
        controller.startPlayback();
      },
      onReplayTo(index) {
        controller.seekPlayback(index);
      },
      onReplayEnd() {
        controller.endPlayback();
      },
      onMoveResult(result) {
        controller.moveResult(result);
      },
      onPlayer({ index }) {
        controller.setPlayer(index);
      },
      onAvatars(avatars) {
        controller.patch({ avatars });
      },
      onSettings(settings) {
        controller.setSettings(settings);
      },
      async onPreferences(prefs) {
        controller.setPreferences(prefs);
        await localization.setLocale(prefs.locale);
      },
      onTheme({ dark }) {
        controller.patch({ dark });
      },
      onUndoAvailable(available) {
        controller.setPlatformUndo(available);
      },
      onError(error) {
        controller.handleError(error);
        if (!rendered) {
          console.error(error);
          const report = (
            window as Window & {
              __bgsReportViewerError?: (error: unknown, asset?: string) => void;
            }
          ).__bgsReportViewerError;
          if (typeof report === 'function') {
            report(error);
          } else if (window.parent !== window) {
            const err = error instanceof Error ? error : null;
            window.parent.postMessage(
              {
                type: 'viewerError',
                name: err?.name || 'Error',
                message: err?.message ?? String(error),
                stack: err?.stack,
              },
              '*',
            );
          }
        }
      },
      destroy() {
        thumbnail?.remove();
        stopUndoMessages();
        target.removeEventListener('pointerdown', unlockAudio, true);
        target.removeEventListener('keydown', unlockAudio, true);
        target.removeEventListener('click', clickAudio, true);
        target.removeEventListener('pointerover', hoverAudio, true);
        stopNames();
        localization.destroy();
        controller.destroy();
        void unmount(app);
        style.remove();
      },
    };
  },
  { tutorial: mountTutorial },
);
