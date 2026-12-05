<script lang="ts">
  import { onDestroy } from 'svelte';
  import { Undo2, Redo2, ChevronDown } from 'lucide-svelte';
  import {
    isPlatformUndoActive,
    nextCountdownTickMs,
    remainingUndoSeconds,
    type PlatformUndoState,
  } from './platform-undo';

  let {
    canUndo,
    canRedo,
    platformUndo,
    blocked,
    submit,
    onPlatformUndo,
  }: {
    canUndo: boolean;
    canRedo: boolean;
    platformUndo?: PlatformUndoState;
    blocked: boolean;
    submit: (action: 'Undo' | 'Redo') => void;
    onPlatformUndo?: () => void;
  } = $props();

  let open = $state(false), root = $state<HTMLDivElement>();
  let timer: ReturnType<typeof setTimeout> | undefined;
  let held = false;
  let now = $state(Date.now());

  const platformActive = $derived(!canUndo && !blocked && isPlatformUndoActive(platformUndo, now));
  const remaining = $derived(platformActive ? remainingUndoSeconds(platformUndo, now) : null);
  const countdownText = $derived(remaining !== null && remaining > 0 ? String(remaining) + 's' : '');
  const effectiveUndo = $derived(canUndo || platformActive);

  function cancel() { clearTimeout(timer); timer = undefined; }
  function start(event: PointerEvent) {
    held = false; cancel();
    if (!canRedo || blocked || event.button !== 0) return;
    timer = setTimeout(() => { held = true; open = true; }, 500);
  }
  function undo() {
    cancel();
    if (held) { held = false; return; }
    if (canUndo) { open = false; submit('Undo'); }
    else if (platformActive && onPlatformUndo) { open = false; onPlatformUndo(); }
    else if (canRedo) open = !open;
  }

  $effect(() => { if (!canRedo || blocked) open = false; });
  $effect(() => {
    if (canUndo || blocked || !platformUndo?.available || platformUndo.expiresAt === null) return;
    const expiresAt = platformUndo.expiresAt;
    now = Date.now();
    let tickTimer: ReturnType<typeof setTimeout> | undefined;
    const schedule = () => {
      const current = Date.now();
      now = current;
      const delay = nextCountdownTickMs(expiresAt, current);
      if (delay !== null) tickTimer = setTimeout(schedule, delay);
    };
    const firstDelay = nextCountdownTickMs(expiresAt, now);
    if (firstDelay !== null) tickTimer = setTimeout(schedule, firstDelay);
    return () => clearTimeout(tickTimer);
  });
  onDestroy(cancel);
</script>
<svelte:window onpointerdown={event => { if (root && !root.contains(event.target as Node)) open = false; }} onkeydown={event => { if (event.key === 'Escape') open = false; }}/>
<div class="undo-control" bind:this={root}>
  <button
    class:platform-undo={platformActive}
    title={canRedo ? 'Undo last action · Hold or use the menu for Redo' : 'Undo last action'}
    data-tutorial="undo"
    aria-label="Undo last action"
    disabled={blocked || (!effectiveUndo && !canRedo)}
    onpointerdown={start}
    onpointerup={cancel}
    onpointerleave={cancel}
    onpointercancel={cancel}
    oncontextmenu={event => { if (canRedo && !blocked) { event.preventDefault(); held = true; open = true; } }}
    onkeydown={event => { if (canRedo && (event.key === 'ArrowDown' || (event.shiftKey && event.key === 'F10'))) { event.preventDefault(); open = true; } }}
    onclick={undo}
  ><Undo2 size={19}/><span>Undo</span>{#if countdownText}<em class="undo-countdown" aria-hidden="true">{countdownText}</em>{/if}</button>
  {#if canRedo}
    <button class="undo-menu-toggle" title="Undo options" aria-label="Undo options" aria-expanded={open}
      disabled={blocked} onclick={() => open = !open}><ChevronDown size={10}/></button>
  {/if}
  {#if open && canRedo && !blocked}
    <div class="undo-options">
      <button title="Redo last undone action" aria-label="Redo last undone action" onclick={() => { open = false; submit('Redo'); }}><Redo2 size={17}/><span>Redo</span></button>
    </div>
  {/if}
</div>
<style>
  .undo-control { position: relative; min-width: 0; }
  .undo-control > button:first-child { width: 100%; }
  .undo-control .undo-menu-toggle { position: absolute; right: -3px; top: -4px; width: 12px; height: 12px; min-height: 12px; padding: 0; background: var(--paper2); border-radius: 4px; }
  .undo-menu-toggle :global(svg) { width: 10px !important; height: 10px !important; }
  .undo-countdown {
    position: absolute;
    top: 1px;
    right: 1px;
    min-width: 20px;
    padding: 1px 3px;
    border-radius: 3px;
    background: var(--green);
    color: #fff8e8;
    font-style: normal;
    font-size: 8.5px;
    font-weight: 700;
    line-height: 1.1;
    text-align: center;
    font-variant-numeric: tabular-nums;
    pointer-events: none;
  }
  :global(.dark) .undo-countdown {
    background: #d8bc7d;
    color: #263c30;
  }
  @media (max-width: 760px), (max-width: 1000px) and (max-height: 500px) {
    .undo-countdown {
      top: -4px;
      right: -2px;
      min-width: 18px;
      padding: 1px 2px;
      font-size: 8px;
      line-height: 1;
    }
  }
  .undo-options { position: absolute; right: 0; top: 100%; z-index: 30; padding: 5px; border: 1px solid var(--line); border-radius: 6px; background: var(--paper); box-shadow: 0 3px 12px #0003; }
  .undo-options button { display: flex !important; align-items: center; gap: 6px !important; padding: 8px 12px !important; white-space: nowrap; }
  .undo-options button span { display: inline !important; }
</style>
