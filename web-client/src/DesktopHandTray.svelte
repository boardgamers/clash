<script lang="ts">
  import { Layers, Target, Landmark, Pin, X, ChevronDown, ChevronUp, Swords, Zap } from 'lucide-svelte';
  import { onMount, tick } from 'svelte';
  import WonderCard from './WonderCard.svelte';
  import type { Controller } from './controller';
  import { printedCardName, printedCardText } from './card-names';
  import { handCardDescription } from './card-text';
  import ResourceText from './ResourceText.svelte';
  import ResourceAmount from './ResourceAmount.svelte';
  import ObjectiveCondition from './ObjectiveCondition.svelte';

  let { controller }: { controller: Controller } = $props();
  // Use only the private, seat-filtered hand, never an inspection/reference catalog.
  const session = $derived(controller.session);
  const actions = $derived($session.view?.actionCards ?? []);
  const objectives = $derived($session.view?.objectiveCards ?? []);
  const wonders = $derived($session.view?.wonderCards ?? []);
  const cardCount = $derived(actions.length + objectives.length + wonders.length);
  let selected = $state<string | null>(null);
  let pinned = $state(false);
  const collapsed = $derived(!$session.showHandTray);
  let tray: HTMLElement;
  const action = $derived(actions.find(card => selected === `action:${card.id}`));
  const objective = $derived(objectives.find(card => selected === `objective:${card.id}`));
  const wonder = $derived(wonders.find(card => selected === `wonder:${card.id}`));
  const visible = $derived(!collapsed && !!(action || objective || wonder));
  $effect(() => { if (selected && !action && !objective && !wonder) close(); });

  let laneLeft = $state(16), laneRight = $state(16), laneBottom = $state(18);
  let overlap = $state(0), previewMaxHeight = $state(400), overflowing = $state(false);
  function updateLayout() {
    const host = tray?.parentElement;
    if (!host) return;
    const bounds = host.getBoundingClientRect();
    const controls = [...host.querySelectorAll<HTMLElement>('.city-dock, .map-controls, .tile-inspector')]
      .map(node => node.getBoundingClientRect()).filter(rect => rect.width && rect.height && rect.bottom > bounds.bottom - 80 && rect.top < bounds.bottom - 18);
    let left = 16, right = bounds.width - 16, bottom = 18;
    for (const rect of controls) {
      if (rect.left + rect.width / 2 < bounds.left + bounds.width / 2) left = Math.max(left, rect.right - bounds.left + 12);
      else right = Math.min(right, rect.left - bounds.left - 12);
    }
    // Keep a reachable edge on each full-width card. If controls fill the row,
    // lift the hand above them rather than covering controls or narrowing cards.
    if (right - left < 220 + Math.max(0, cardCount - 1) * 32) {
      left = 16; right = bounds.width - 16;
      bottom = Math.max(18, ...controls.map(rect => bounds.bottom - rect.top + 12));
    }
    laneLeft = left; laneRight = bounds.width - right; laneBottom = bottom;
    const neededOverlap = cardCount > 1 ? Math.max(0, (cardCount * 180 + (cardCount - 1) * 6 - (right - left - 42)) / (cardCount - 1)) : 0;
    // Exceptionally large hands remain keyboard/scroll reachable instead of
    // shrinking exposed card edges to nothing or spilling outside the viewport.
    overflowing = neededOverlap > 154;
    overlap = Math.min(154, neededOverlap);
    previewMaxHeight = Math.max(120, bounds.height - bottom - 90);
    void tick().then(repositionPreview);
  }
  onMount(() => {
    const host = tray.parentElement!;
    let frame = 0;
    const observed = new Set<Element>();
    const schedule = () => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => {
        for (const node of host.querySelectorAll('.city-dock, .map-controls, .tile-inspector')) {
          if (!observed.has(node)) { observer.observe(node); observed.add(node); }
        }
        updateLayout();
      });
    };
    const observer = new ResizeObserver(schedule);
    observer.observe(host);
    const mutations = new MutationObserver(schedule);
    mutations.observe(host, {childList:true, subtree:true});
    schedule();
    return () => { observer.disconnect(); mutations.disconnect(); cancelAnimationFrame(frame); };
  });

  let previewLeft = $state(0);
  function positionPreview(node: HTMLElement) {
    const bounds = tray.getBoundingClientRect();
    const card = node.getBoundingClientRect();
    const host = tray.parentElement!.getBoundingClientRect();
    const width = Math.min(410, host.width - 24);
    previewLeft = Math.max(host.left + 12, Math.min(card.left + card.width / 2 - width / 2, host.right - width - 12)) - bounds.left;
  }
  function repositionPreview() {
    const node = tray?.querySelector<HTMLElement>(`.hand-chip[data-card-key="${selected}"]`);
    if (node?.isConnected) positionPreview(node);
  }
  function preview(key: string, node: HTMLElement) { if (!pinned) { selected = key; positionPreview(node); } }
  function pin(key: string, node: HTMLElement) { selected = key; pinned = true; positionPreview(node); }
  function close() { selected = null; pinned = false; }
  function leave() {
    const focused = document.activeElement;
    if (!pinned && focused?.getAttribute('data-card-key') !== selected && !tray?.querySelector('.hand-preview')?.contains(focused)) selected = null;
  }
  function blur(event: FocusEvent) {
    if (!pinned && !(event.relatedTarget instanceof Node && tray.contains(event.relatedTarget))) selected = null;
  }
  function escape(event: KeyboardEvent) {
    if (event.key === 'Escape' && visible && !document.querySelector('dialog[open]')) close();
  }
  function openObjectives() { close(); controller.patch({ objectivesOpen: true }); }
  function openCards() { close(); controller.patch({ cardsOpen: true }); }
  function openWonders() { close(); controller.patch({ wondersOpen: true, cardDraws: [] }); }
  function play() {
    if (!action?.action || $session.pending) return;
    const card = action;
    close();
    controller.submit(card.action!, card.cost);
  }
</script>

<svelte:window onkeydown={escape} onresize={updateLayout} />
<section class="desktop-hand-tray" class:collapsed aria-label="Your hand" bind:this={tray} onpointerleave={leave} onfocusout={blur}
  style:left={`${laneLeft}px`} style:right={`${laneRight}px`} style:bottom={`${laneBottom}px`}
  style:--hand-overlap={`${overlap}px`} style:--preview-max-height={`${previewMaxHeight}px`}>
  {#if !collapsed}
    <div class="hand-chips" class:overflowing onscroll={repositionPreview}>
          {#each actions as card (card.id)}
            {@const key = `action:${card.id}`}
            <button class="hand-chip" class:previewed={selected === key} class:playable={!!card.action}
              aria-label={`Preview ${printedCardName(card.name)}`} aria-pressed={pinned && selected === key}
              data-card-key={key} onpointerenter={(event) => preview(key, event.currentTarget)} onfocus={(event) => preview(key, event.currentTarget)} onclick={(event) => pin(key, event.currentTarget)}>
              <strong><Layers size={14} aria-label="Action card" /><span class="card-name">{printedCardName(card.name)}</span>{#if pinned && selected === key}<Pin size={12} />{/if}</strong>
              <small>
                <span class="chip-costs">
                  {#if Object.values(card.cost).some(Boolean)}<ResourceAmount pile={card.cost} />{/if}
                  <span class="chip-cost" title={card.free ? 'Free action' : 'Costs 1 action'}><Zap size={11} />{card.free ? 0 : 1}</span>
                </span>
                <span class="chip-availability">{#if card.action}<span class="available-dot"></span>Available{:else}View rules{/if}</span>
              </small>
            </button>
          {/each}
          {#each objectives as card (card.id)}
            {@const key = `objective:${card.id}`}
            <button class="hand-chip objective-chip" class:previewed={selected === key}
              aria-label={`Preview objective card: ${card.objectives.map(o => printedCardName(o.name, 'objective')).join(' / ')}`}
              aria-pressed={pinned && selected === key}
              data-card-key={key} onpointerenter={(event) => preview(key, event.currentTarget)} onfocus={(event) => preview(key, event.currentTarget)} onclick={(event) => pin(key, event.currentTarget)}>
              <Target class="card-type-icon" size={14} aria-label="Objective card" />
              <span class="objective-chip-content">
              {#each card.objectives as condition, i}
                <span class="objective-chip-line"><span>{i ? 'or ' : ''}{printedCardName(condition.name, 'objective')}</span>
                  {#if condition.progress?.[0]}<small>{condition.progress[0].current}/{condition.progress[0].target}</small>{/if}
                </span>
              {/each}
              </span>
            </button>
          {/each}
          {#each wonders as card (card.id)}
            {@const key = `wonder:${card.id}`}
            <button class="hand-chip wonder-chip" class:previewed={selected === key}
              aria-label={`Preview wonder: ${printedCardName(card.name)}`} aria-pressed={pinned && selected === key}
              data-card-key={key} onpointerenter={(event) => preview(key, event.currentTarget)} onfocus={(event) => preview(key, event.currentTarget)} onclick={(event) => pin(key, event.currentTarget)}>
              <strong><Landmark size={14} aria-label="Wonder card" /><span class="card-name">{printedCardName(card.name)}</span></strong>
              <small>Wonder · View rules</small>
            </button>
          {/each}
          {#if !cardCount}<span class="empty-hand">No cards in your hand.</span>{/if}
    </div>
  {/if}
  <button class="hand-toggle icon-button" aria-label={collapsed ? 'Show hand' : 'Hide hand'} aria-expanded={!collapsed}
    title={collapsed ? 'Show hand' : 'Hide hand'}
    onclick={() => { controller.setShowHandTray(collapsed); close(); }}>
    {#if collapsed}<ChevronUp size={18} />{:else}<ChevronDown size={18} />{/if}
  </button>
  {#if visible}
    <div class="hand-preview-anchor" style:left={`${previewLeft}px`}>
    <aside class="hand-preview" class:objective-preview={!!objective} aria-label="Card preview">
      <header class="preview-heading">
        <span>{action ? 'Action card' : wonder ? 'Wonder card' : 'Objective card'} · {pinned ? 'Pinned' : 'Preview'}</span>
        <div>
          {#if !pinned}<button class="icon-button" aria-label="Pin card" onclick={() => pinned = true}><Pin size={15} /></button>{/if}
          <button class="icon-button" aria-label="Close card preview" onclick={close}><X size={17} /></button>
        </div>
      </header>
      <div class="preview-content">
        {#if action}
          <article class="play-card">
            <header class="play-card-header"><h3>{printedCardName(action.name)}</h3></header>
            <p><ResourceText text={handCardDescription(action.description)} /></p>
            {#if action.reason}<small>{printedCardText(action.reason)}</small>{/if}
            {#if action.tactics}<section class="card-battle-use">
              <div class="card-use-label"><Swords size={15} />Or · Battle use</div>
              <h4>{printedCardName(action.tactics.name)}</h4><p><ResourceText text={action.tactics.description} /></p>
            </section>{/if}
          </article>
        {:else if wonder}
          <WonderCard card={wonder} />
          {#if wonder.reason}<small>{printedCardText(wonder.reason)}</small>{/if}
        {:else if objective}
          {#each objective.objectives as condition, i}
            {#if i}<div class="objective-divider">or</div>{/if}
            <ObjectiveCondition objective={condition} />
          {/each}
        {/if}
      </div>
      <footer>
        {#if action}
          <button class="primary" disabled={!action.action || $session.pending} onclick={play}
            aria-label={`Play ${printedCardName(action.name)}`}>
            Play {printedCardName(action.name)}
            {#if Object.values(action.cost).some(Boolean)}<ResourceAmount pile={action.cost} />{/if}
            <span class="chip-cost"><Zap size={13} />{action.free ? 0 : 1}</span>
          </button>
          <button class="secondary" onclick={openCards}>Open hand</button>
        {:else if wonder}<button class="secondary" onclick={openWonders}>Open wonders to construct</button>
        {:else}<button class="secondary" onclick={openObjectives}>Open objectives</button>{/if}
      </footer>
    </aside>
    </div>
  {/if}
</section>

<style>
  /* Browsing must never cover action/decision panels (floating-panel layer 7). */
  .desktop-hand-tray { position: absolute; z-index: 6; display: flex; justify-content: center; align-items: center; gap: 8px; padding: 0; background: transparent; pointer-events: none; }
  .hand-toggle { flex: 0 0 30px; width: 30px; height: 30px; display: grid; place-items: center; border-radius: 50%; background: var(--paper); border: 1px solid var(--line); box-shadow: 0 2px 8px #132f3930; pointer-events: auto; }
  .hand-chips { display: flex; align-items: center; min-width: 0; padding: 4px 2px; pointer-events: auto; }
  .hand-chip { position: relative; flex: 0 0 180px; width: 180px; box-sizing: border-box; text-align: left; padding: 8px 10px; border: 1px solid var(--line); border-radius: 5px; background: var(--paper2); display: grid; gap: 5px; box-shadow: 0 2px 8px #132f3928; }
  .hand-chips.overflowing { overflow-x: auto; padding-top: 14px; }
  .hand-chip + .hand-chip { margin-left: calc(6px - var(--hand-overlap)); }
  .hand-chip:hover, .hand-chip:focus-visible, .hand-chip.previewed { z-index: 2; transform: translateY(-10px); }
  .objective-chip { grid-template-columns: 14px minmax(0, 1fr); align-items: center; column-gap: 7px; }
  .objective-chip-content { display: grid; gap: 5px; min-width: 0; }
  .card-name { flex: 1; }.hand-chip :global(svg) { flex-shrink: 0; }
  .chip-costs { display: inline-flex; align-items: center; gap: 7px; white-space: nowrap; }
  .chip-availability { display: inline-flex; align-items: center; gap: 4px; margin-left: auto; }
  .chip-costs :global(.resource-amount) { font-size: 10px; }
  .hand-chip:hover, .hand-chip.previewed { border-color: var(--gold); }.hand-chip:focus-visible { outline: 2px solid var(--green); outline-offset: -2px; }
  .hand-chip strong { display: flex; justify-content: space-between; gap: 4px; font-size: 12px; font-weight: 600; white-space: nowrap; }
  .hand-chip small { display: flex; align-items: center; gap: 4px; color: var(--muted); font-size: 10px; }.chip-cost { display: inline-flex; align-items: center; gap: 3px; margin-left: auto; }
  .available-dot { height: 5px; width: 5px; background: var(--green); border-radius: 50%; }.objective-chip-line { display: flex; align-items: center; justify-content: space-between; gap: 8px; font-size: 11px; white-space: nowrap; }.empty-hand { align-self: center; font-size: 12px; color: var(--muted); }
  /* The padded anchor bridges the visual gap so pointer travel never leaves the tray. */
  .hand-preview-anchor { position: absolute; bottom: 100%; width: min(410px, calc(100vw - 24px)); padding-bottom: 18px; pointer-events: auto; }
  .hand-preview { max-height: min(530px, var(--preview-max-height)); display: flex; flex-direction: column; border: 1px solid var(--line); border-radius: 8px; background: var(--paper); box-shadow: 0 10px 40px #102f3940; overflow: hidden; }
  .preview-heading { display: flex; justify-content: space-between; align-items: center; padding: 8px 14px; border-bottom: 1px solid var(--line); font-size: 11px; color: var(--muted); }.preview-heading div { display: flex; gap: 4px; }
  .preview-content { padding: 14px 18px; overflow-y: auto; min-height: 0; }.preview-content .play-card { border: 0; padding: 0; }.preview-content :global(h3) { font-size: 20px; }.preview-content :global(.objective-condition h3) { font-size: 17px; }.preview-content :global(.objective-art) { max-width: 48px; }
  .preview-content :global(.wonder-card) { margin: 0; padding: 0; border: 0; border-radius: 0; background: transparent; }
  footer { display: flex; flex-wrap: wrap; gap: 8px; padding: 12px 14px; border-top: 1px solid var(--line); flex-shrink: 0; }footer button { display: flex; align-items: center; gap: 8px; padding: 8px 12px; font-size: 12px; }footer .secondary { border: 1px solid var(--line); border-radius: 4px; }
</style>
