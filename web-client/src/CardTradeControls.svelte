<script lang="ts">
  import { ArrowRightLeft, Check } from 'lucide-svelte';
  import type { Controller } from './controller';
  import type { HandTradeCard } from './types';
  import { printedCardName } from './card-names';
  import TradableBadge from './TradableBadge.svelte';
  import { cardMarked, handTradeCard, type TradeCardKind } from './team-trade';

  let { controller, kind, id, owner }: {
    controller: Controller;
    kind: TradeCardKind;
    id: number | string;
    owner: number;
  } = $props();

  const session = $derived(controller.session);
  const card = $derived(handTradeCard(kind, id));
  const marked = $derived(cardMarked($session.view, owner, card));
  const mine = $derived(owner === $session.seat);
  const canMark = $derived(
    mine
      && $session.game?.state !== 'Finished'
      && !$session.game?.dropped_players?.includes(owner)
      && !$session.view?.civilizationDraft
      && !$session.playback
      && !$session.pending,
  );
  const ownMatching = $derived(
    kind === 'action'
      ? ($session.view?.actionCards ?? []).map(c => ({ card: { ActionCard: c.id } as HandTradeCard, label: printedCardName(c.name) }))
      : kind === 'objective'
        ? ($session.view?.objectiveCards ?? []).map(c => ({ card: { ObjectiveCard: c.id } as HandTradeCard, label: c.objectives.map(o => printedCardName(o.name, 'objective')).join(' / ') }))
        : ($session.view?.wonderCards ?? []).map(c => ({ card: { Wonder: c.id } as HandTradeCard, label: printedCardName(c.name) })),
  );
  const tradeLimitReached = $derived(
    ($session.view?.teamTrading?.completedThisTurn ?? 0) >= ($session.view?.teamTrading?.maxTradesPerTurn ?? 5),
  );
  const canSwap = $derived(
    !mine
      && marked
      && ($session.view?.teamTrading?.canSwap ?? (!!$session.view?.canPlay && !$session.view?.decision))
      && !$session.pending
      && !$session.playback
      && !$session.view?.teamTrading?.blocking
      && !tradeLimitReached
      && ownMatching.length > 0,
  );
  let picking = $state(false);
  $effect(() => {
    if (!canSwap) picking = false;
  });
  function swapFor(give: HandTradeCard) {
    if (!canSwap) return;
    controller.submit({ Trade: { Swap: { with: owner, give, take: card } } });
    picking = false;
  }
</script>

{#if $session.seat !== undefined && $session.view?.teamTrading?.teammate != null && $session.game?.state !== 'Finished' && (mine || marked)}
  <div class="card-trade-controls">
    {#if mine}
      <button type="button" class="trade-toggle" class:marked disabled={!canMark} aria-pressed={marked}
        title={marked ? 'Remove tradable mark' : 'Allow your teammate to swap this card on their turn'}
        onclick={() => controller.submit({ Trade: { Mark: { card, marked: !marked } } })}>
        {#if marked}<Check size={12} aria-hidden="true" />Tradable{:else}<ArrowRightLeft size={12} aria-hidden="true" />Mark tradable{/if}
      </button>
    {:else if marked}
      <TradableBadge />
      {#if !picking}
        <button type="button" class="swap-button" disabled={!canSwap}
          title={!$session.view?.canPlay ? 'Available on your turn' : tradeLimitReached ? 'Trade limit reached for this turn' : !ownMatching.length ? 'Requires a card of the same kind in your hand' : 'Swap for one of your cards'}
          onclick={() => (picking = true)}>
          <ArrowRightLeft size={12} aria-hidden="true" />Swap
        </button>
      {:else}
        <div class="swap-picker" role="group" aria-label="Choose a card to swap">
          {#each ownMatching as entry (JSON.stringify(entry.card))}
            <button type="button" class="swap-choice" disabled={$session.pending}
              onclick={() => swapFor(entry.card)}>
              <ArrowRightLeft size={12} aria-hidden="true" />Swap for {entry.label}
            </button>
          {/each}
          <button type="button" class="swap-cancel" onclick={() => (picking = false)}>Cancel</button>
        </div>
      {/if}
    {/if}
  </div>
{/if}

<style>
  .card-trade-controls { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; margin: 6px 0 4px; }
  .trade-toggle, .swap-button, .swap-choice, .swap-cancel {
    display: inline-flex; align-items: center; gap: 4px;
    font: inherit; font-size: 11px; line-height: 1.25;
    border: 1px solid var(--line); border-radius: 999px; padding: 3px 9px;
    color: var(--muted); background: var(--paper);
  }
  .trade-toggle:hover:not(:disabled), .swap-cancel:hover:not(:disabled) { color: var(--ink); border-color: var(--gold, #b58a45); }
  .trade-toggle.marked {
    border-color: var(--gold, #b58a45); color: var(--ink);
    background: color-mix(in srgb, var(--gold, #b58a45) 14%, var(--paper));
  }
  .swap-button, .swap-choice {
    background: var(--green); border-color: var(--green); color: #fff; font-weight: 500;
  }
  .swap-button:hover:not(:disabled), .swap-choice:hover:not(:disabled) { filter: brightness(1.08); }
  .swap-picker { display: flex; flex-wrap: wrap; align-items: center; gap: 5px; }
  .swap-choice { text-align: left; overflow-wrap: anywhere; }
  :global(.dark) .swap-button, :global(.dark) .swap-choice { background: #557655; border-color: #557655; }
</style>
