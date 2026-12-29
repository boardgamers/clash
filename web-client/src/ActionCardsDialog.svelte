<script lang="ts">
  import { printedCardName, printedCardText } from './card-names';
  import { X, Layers, Zap, Swords, Archive, ScrollText, ChevronDown, BookOpen } from 'lucide-svelte';
  import GreatPersonEffect from './GreatPersonEffect.svelte';
  import CardFace from './CardFace.svelte';
  import CardBand from './CardBand.svelte';
  import WonderCard from './WonderCard.svelte';
  import TeammateCards from './TeammateCards.svelte';
  import CardTradeControls from './CardTradeControls.svelte';
  import GreatPersonAcquisition from './GreatPersonAcquisition.svelte';
  import ResourceText from './ResourceText.svelte';
  import ResourceAmount from './ResourceAmount.svelte';
  import type { Controller } from './controller';
  import { actionReason } from './model';
  import { handCardDescription } from './card-text';
  import { discardedCards, type DiscardTab } from './discard-piles';
  let { controller }: { controller: Controller } = $props();
  const session = $derived(controller.session);
  const offers = $derived(!$session.playback ? $session.view?.earlyChoices?.filter(o => o.key.endsWith('/offer')) ?? [] : []);
  const cancelOnly = $derived(!!offers[0]?.cancelOnly);
  let tab = $state<'hand' | DiscardTab>($session.seat === undefined ? 'actions' : 'hand');
  const piles = $derived(discardedCards($session.game, $session.view));

  const close = () => controller.patch({ cardsOpen: false });
  function show(node: HTMLDialogElement) {
    node.showModal();
  }
</script>

<dialog
  class="field-guide cards-dialog"
  aria-labelledby="action-cards-title"
  use:show
  onclose={close}
  onclick={(e) => {
    if (e.target === e.currentTarget) close();
  }}
  onkeydown={(e) => {
    if (e.key === 'Escape') close();
  }}
>
  <button class="close-guide icon-button" data-panel-close aria-label="Close action cards" onclick={close}
    ><X size={20} /></button
  >
  <h2 id="action-cards-title"><Layers size={23} />Cards</h2>
  <nav class="card-tabs" aria-label="Card piles">
    {#if $session.seat !== undefined}<button class:chosen={tab === 'hand'} aria-pressed={tab === 'hand'} onclick={() => tab = 'hand'}><Layers size={16} />Hand <span>{$session.view?.actionCards?.length ?? 0}</span></button>{/if}
    <button class:chosen={tab === 'actions'} aria-pressed={tab === 'actions'} onclick={() => tab = 'actions'}><Archive size={16} />Discarded actions <span>{piles.actions.length}</span></button>
    <button class:chosen={tab === 'events'} aria-pressed={tab === 'events'} onclick={() => tab = 'events'}><ScrollText size={16} />Discarded events <span>{piles.events.length}</span></button>
    <button class:chosen={tab === 'objectives'} aria-pressed={tab === 'objectives'} onclick={() => tab = 'objectives'}><Archive size={16} />Discarded objectives <span>{piles.objectives.length}</span></button>
    <button class:chosen={tab === 'wonders'} aria-pressed={tab === 'wonders'} onclick={() => tab = 'wonders'}><Archive size={16} />Discarded wonders <span>{piles.wonders.length}</span></button>
  </nav>
  {#if tab === 'hand'}
  {#if $session.view?.teammateCards?.length}<h3>Your hand</h3>{/if}
  {#each offers as offer (offer.key)}
    {@const card = $session.view?.cardCatalog?.find(c => c.name === offer.title)}
    {@const event = $session.view?.eventCatalog?.find(c => c.name === offer.title)}
    <CardFace event={card?.event} label={`Offer: ${printedCardName(offer.title)}`}>
      <header class="play-card-header"><h3>{printedCardName(offer.title)}</h3></header>
      {#if card}<GreatPersonEffect {card} />{/if}
      <details class="event-rules">
        <summary><BookOpen size={13} /> Event rules</summary>
        {#if event?.baseEffect}<p><ResourceText text={event.baseEffect} /></p>{/if}
        <GreatPersonAcquisition />
      </details>
      <div class="queued-person-actions">
        {#each offer.options as option}
          {@const queued = JSON.stringify(offer.selected) === JSON.stringify(option.response)}
          {@const payment = (option.response as {Payment: Record<string, number>[]}).Payment[0]}
          {@const take = Object.values(payment).some(Boolean)}
          {#if !cancelOnly || queued}
            <button class={take ? 'primary' : 'secondary'} disabled={$session.pending || (cancelOnly && !queued)}
              onclick={() => controller.submit({QueueChoice:{key:offer.key,response:cancelOnly && queued ? null : option.response}})}>
              {cancelOnly && queued ? 'Cancel queued choice' : take ? 'Queue take if offered' : 'Queue pass'}{#if take && !cancelOnly}<ResourceAmount pile={payment} />{/if}
            </button>
          {/if}
        {/each}
      </div>
      {#if offer.selected && !cancelOnly}
        <div class="queued-person-status">
          <span>Queued: {Object.values((offer.selected as {Payment: Record<string, number>[]}).Payment[0]).some(Boolean) ? 'take if offered' : 'pass'}</span>
          <button disabled={$session.pending} onclick={() => controller.submit({QueueChoice:{key:offer.key,response:null}})}>Cancel queued choice</button>
        </div>
      {/if}
    </CardFace>
  {/each}
  {#if $session.view?.actionCards?.some((card) => card.tactics)}
    <p class="card-use-rule">
      Choose one use, then discard. Battle uses require Tactics: one card per combat round.
    </p>
  {/if}
  {#each $session.view?.actionCards ?? [] as card}
    <CardFace event={card.event}>
      <header class="play-card-header">
        <h3>{printedCardName(card.name)}</h3>
        <button
          class="primary card-play-button"
          aria-label={`Play ${printedCardName(card.name)}`}
          title={printedCardText(card.reason ?? 'Play this card')}
          disabled={!card.action || $session.pending}
          onclick={() => card.action && controller.submit(card.action, card.cost)}
          ><span>Play</span>
          <span class="card-play-cost"
            >{#if card.cost && Object.values(card.cost).some(Boolean)}<ResourceAmount pile={card.cost} />{/if}
            <span
              aria-label={card.free ? 'Free action' : 'Costs 1 action'}
              title={card.free ? 'Free action' : 'Costs 1 action'}><Zap size={13} />{card.free ? 0 : 1}</span
            ></span
          ></button
        >
      </header>
      {#if $session.seat !== undefined}<CardTradeControls {controller} kind="action" id={card.id} owner={$session.seat} />{/if}
      <p><ResourceText text={handCardDescription(card.description)} /></p>
      {#if actionReason(card.reason)}<small>{printedCardText(actionReason(card.reason) ?? '')}</small>{/if}
      {#if card.tactics}<section
          class="card-battle-use"
          aria-label={`Battle use: ${printedCardName(card.tactics.name)}`}
        >
          <div class="card-use-label"><Swords size={15} />Or · Battle use</div>
          <h4>{printedCardName(card.tactics.name)}</h4>
          <p><ResourceText text={card.tactics.description} /></p>
        </section>{/if}
    </CardFace>
  {:else}{#if !offers.length}<p>No action cards in hand.</p>{/if}{/each}
  <TeammateCards {controller} teammates={$session.view?.teammateCards} kind="action" />
  {:else}
    <p class="pile-hint">Top of the pile first. Select a card to read its rules.</p>
    <div class="discard-list">
      {#key tab}
      {#each piles[tab] as entry, i}
        <details class="discard-card">
          <summary>
            <span class="pile-number">{i + 1}</span>
            <span class="discard-name"><strong>{tab === 'objectives' ? entry.name.split('/').map(name => printedCardName(name, 'objective')).join(' / ') : printedCardName(entry.name)}</strong>
              {#if entry.tactics}<small><Swords size={12} />{printedCardName(entry.tactics.name)}</small>{/if}
            </span>
            {#if i === 0}<span class="top-card">Top card</span>{/if}
            <ChevronDown size={16} />
          </summary>
          {#if entry.event}<CardBand event={entry.event} compact />{/if}
          <div class="discard-rules">
            <p class="discard-id">{entry.label}</p>
            {#if entry.wonder}<WonderCard card={entry.wonder} />
            {:else}
              {#each entry.rules as rule}<p><ResourceText text={handCardDescription(rule)} /></p>
              {:else}<p>Card details unavailable.</p>{/each}
            {/if}
            {#if entry.tactics}<section class="card-battle-use">
              <div class="card-use-label"><Swords size={15} />Battle use</div>
              <h4>{printedCardName(entry.tactics.name)}</h4>
              <p><ResourceText text={entry.tactics.description} /></p>
            </section>{/if}
          </div>
        </details>
      {:else}<p class="empty-pile">{tab === 'actions' ? 'No discarded action cards.' : tab === 'events' ? 'No discarded event cards.' : tab === 'objectives' ? 'No discarded objective cards.' : 'No discarded wonder cards.'}</p>{/each}
      {/key}
    </div>
  {/if}
  {#if $session.error}<p class="inline-error" role="alert">{$session.error}</p>{/if}
</dialog>

<style>
  .card-tabs { display: flex; gap: 0.4rem; flex-wrap: wrap; border-bottom: 1px solid var(--line); padding-bottom: 0.75rem; margin: 0.5rem 0 1rem; }
  .card-tabs button { display: inline-flex; align-items: center; gap: 0.4rem; border: 1px solid transparent; border-radius: 5px; background: transparent; padding: 0.6rem 0.7rem; color: var(--muted); font: inherit; font-size: 13px; cursor: pointer; }
  .card-tabs button.chosen { background: var(--paper2); color: var(--ink); border-color: var(--gold, #b79351); }
  .card-tabs button > span { font-size: 11px; padding: 0.1rem 0.35rem; border-radius: 4px; background: var(--paper2); color: var(--ink); }
  .pile-hint, .empty-pile { color: var(--muted); font-size: 13px; }
  .discard-list { display: grid; gap: 0.6rem; }
  .discard-card { background: var(--paper2); border: 1px solid var(--line); border-radius: 6px; overflow: hidden; }
  .discard-card summary { display: flex; align-items: center; gap: 0.8rem; cursor: pointer; list-style: none; padding: 0.8rem; }
  .discard-card summary::-webkit-details-marker { display: none; }
  .pile-number { color: var(--muted); font-size: 12px; min-width: 1rem; }
  .discard-name { display: grid; gap: 0.3rem; flex: 1; }
  .discard-name strong { font-size: 14px; }
  .discard-name small { display: flex; align-items: center; gap: 0.3rem; color: var(--muted); font-size: 12px; }
  .top-card { color: var(--ink); border: 1px solid var(--line); border-radius: 4px; padding: 0.2rem 0.4rem; font-size: 10px; white-space: nowrap; }
  .discard-card[open] summary { border-bottom: 1px solid var(--line); }
  .discard-card[open] summary > :global(svg:last-child) { transform: rotate(180deg); }
  .discard-rules { padding: 0.2rem 1rem 1rem; font-size: 14px; line-height: 1.6; }
  .discard-id { color: var(--muted); font-size: 11px; }
  .discard-rules .card-battle-use { margin-bottom: 0; }
  @media (max-width: 600px) { .card-tabs { gap: 0.15rem; } .card-tabs button { padding: 0.5rem 0.35rem; font-size: 11px; gap: 0.25rem; } }

  .queued-person-actions { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 16px; }
  .queued-person-actions button { display: flex; align-items: center; justify-content: center; gap: 8px; padding: 10px 14px; border: 1px solid var(--line); border-radius: 4px; }
  .queued-person-status { display: flex; flex-wrap: wrap; justify-content: space-between; gap: 8px; margin-top: 12px; font-size: .8rem; color: var(--muted); }
  .queued-person-status button { border: 1px solid var(--line); border-radius: 4px; padding: 5px 8px; }
</style>
