<script lang="ts">
  import { printedCardName } from './card-names';
  import { X, Landmark, Hammer, BookOpen, Layers } from 'lucide-svelte';
  import WonderCard from './WonderCard.svelte';
  import TeammateCards from './TeammateCards.svelte';
  import CardTradeControls from './CardTradeControls.svelte';
  import type { TradeItem } from './team-trade';
  import ResourceText from './ResourceText.svelte';
  import { actionReason } from './model';
  import type { Controller } from './controller';
  let { controller, selected = null, onSelect = () => {} }: { controller: Controller; selected?: TradeItem | null; onSelect?: (item: TradeItem | null) => void } = $props();
  const session = $derived(controller.session);
  const architect = $derived($session.view?.actionCards?.find((card) => card.id === 155));
  let tab = $state<'hand' | 'reference'>('hand');
  const close = () => controller.patch({ wondersOpen: false });
  function show(node: HTMLDialogElement) {
    node.showModal();
  }
</script>

<dialog
  class="field-guide wonders-dialog"
  aria-labelledby="wonders-title"
  use:show
  onclose={close}
  onclick={(e) => {
    if (e.target === e.currentTarget) close();
  }}
  onkeydown={(e) => {
    if (e.key === 'Escape') close();
  }}
>
  <button class="close-guide icon-button" data-panel-close aria-label="Close wonders" onclick={close}><X size={20} /></button>
  <h2 id="wonders-title">Wonders</h2>
  <nav class="civilization-tabs" aria-label="Wonder views">
    <button class:active={tab === 'hand'} aria-pressed={tab === 'hand'} onclick={() => (tab = 'hand')}
      ><Layers size={16} />Your hand <span>{$session.view?.wonderCards.length ?? 0}</span></button
    >
    <button
      class:active={tab === 'reference'}
      aria-pressed={tab === 'reference'}
      onclick={() => (tab = 'reference')}><BookOpen size={16} />All wonders</button
    >
  </nav>
  {#if tab === 'reference'}
    <p class="hand-note">
      Reference · You need the card in hand, a happy city, Engineering, and the required advance to construct
      a wonder.
    </p>
    {#each $session.view?.wonderCatalog ?? [] as card (card.id)}
      <WonderCard {card} />
    {/each}
  {:else}
    <p class="guide-intro">
      Your hand · {$session.view?.wonderCards.length ?? 0}
      {$session.view?.wonderCards.length === 1 ? 'card' : 'cards'}
    </p>
    {#if architect}
      <article class="play-card architect-suggestion">
        <header class="play-card-header">
          <h3>{printedCardName(architect.name)}</h3>
          <button
            class="primary card-play-button"
            disabled={!architect.action || $session.pending || !!$session.playback}
            title={architect.reason ?? 'Choose a wonder to build with Great Architect'}
            onclick={() => architect?.action && controller.submit(architect.action, architect.cost)}
            ><Hammer size={16} />Use Great Architect</button
          >
        </header>
        <p>
          <ResourceText
            text="Save 3 culture tokens and ignore the wonder’s required advance. You still need Engineering."
          />
        </p>
        {#if actionReason(architect.reason)}<small>{actionReason(architect.reason)}</small>{/if}
      </article>
    {/if}
    {#each $session.view?.wonderCards ?? [] as card (card.id)}
      <div class="wonder-hand-entry">
        <WonderCard {card} />
        {#if $session.seat !== undefined}<CardTradeControls {controller} {selected} {onSelect} kind="wonder" id={card.id} owner={$session.seat} />{/if}
        <button
          class="primary wide"
          disabled={!card.action || $session.pending}
          title={card.reason ?? 'Choose a city and pay to construct this wonder'}
          onclick={() => card.action && controller.submit(card.action)}
          ><Hammer size={16} />Construct {printedCardName(card.name)}</button
        >
      </div>
    {:else}
      <div class="hand-empty">
        <Landmark size={32} />
        <p>No wonder cards yet.</p>
        <span>Research Engineering to draw your first wonder card.</span>
      </div>
    {/each}
    {#if $session.view?.wonderCards.length}
      <p class="hand-note">
        A card in hand scores no points. Construct the wonder in a happy city with Engineering and its
        required advance to gain its effects and points.
      </p>
    {/if}
    <TeammateCards {controller} {selected} {onSelect} teammates={$session.view?.teammateCards} kind="wonder" />
  {/if}
  {#if $session.error}<p class="inline-error" role="alert">{$session.error}</p>{/if}
</dialog>
