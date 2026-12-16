<script lang="ts">
  import type { Controller } from './controller';
  import type { HandTradeCard } from './types';
  import { cardMarked, handTradeCard, ownsTradeCard, sameCardKind, type TradeCardKind, type TradeItem } from './team-trade';
  let { controller, kind, id, owner, selected, onSelect }: {
    controller: Controller;
    kind: TradeCardKind;
    id: number | string;
    owner: number;
    selected: TradeItem | null;
    onSelect: (item: TradeItem | null) => void;
  } = $props();
  const session = $derived(controller.session);
  const card = $derived(handTradeCard(kind, id));
  const marked = $derived(cardMarked($session.view, owner, card));
  const mine = $derived(owner === $session.seat);
  const item = $derived({ kind: 'card' as const, cardKind: kind, id });
  const selectable = $derived(mine && $session.game?.state !== 'Finished' && !$session.game?.dropped_players?.includes(owner) && !$session.view?.civilizationDraft && !$session.playback && !$session.pending);
  const swappable = $derived(!mine && marked && $session.view?.canPlay && !$session.pending && !$session.playback && !$session.view?.teamTrading?.blocking && sameCardKind(selected, item) && selected?.kind === 'card' && selected.id !== id && ownsTradeCard($session.view, selected));
  function swap() {
    if (!selected || selected.kind !== 'card' || !swappable) return;
    controller.submit({ Trade: { Swap: { with: owner, give: handTradeCard(selected.cardKind, selected.id), take: card } } });
    onSelect(null);
  }
</script>

{#if $session.seat !== undefined && $session.view?.teamTrading?.teammate != null && $session.game?.state !== 'Finished'}
  <div class="card-trade-controls">
    {#if mine}
      <button class:marked disabled={!selectable} aria-pressed={marked}
        onclick={() => controller.submit({ Trade: { Mark: { card, marked: !marked } } })}>
        {marked ? 'Tradable ✓' : 'Mark tradable'}
      </button>
      <button class:selected={sameCardKind(selected, item) && selected?.kind === 'card' && selected.id === id}
        disabled={!selectable}
        aria-pressed={selected?.kind === 'card' && selected.cardKind === kind && selected.id === id}
        onclick={() => onSelect(selected?.kind === 'card' && selected.cardKind === kind && selected.id === id ? null : item)}>
        {selected?.kind === 'card' && selected.cardKind === kind && selected.id === id ? 'Cancel swap' : 'Choose for swap'}
      </button>
    {:else if marked}
      <span class="trade-pill">Tradable</span>
      <button class="swap-button" disabled={!swappable} title={selected?.kind !== 'card' || selected.cardKind !== kind ? 'Choose one of your cards of the same kind for a swap first' : 'Swap these cards immediately on your turn'} onclick={swap}>Swap</button>
    {/if}
  </div>
{/if}

<style>
  .card-trade-controls { display: flex; flex-wrap: wrap; align-items: center; gap: 7px; padding: 8px 0; }
  .card-trade-controls button, .trade-pill { font: inherit; font-size: 12px; border: 1px solid var(--line); border-radius: 999px; padding: 5px 10px; color: var(--green); background: var(--paper2); }
  .card-trade-controls button { cursor: pointer; }
  .card-trade-controls button:disabled { opacity: .5; cursor: default; }
  .card-trade-controls button.marked, .card-trade-controls button.selected, .trade-pill { border-color: var(--gold, #b79351); color: var(--ink); }
  .card-trade-controls .swap-button { background: var(--green); color: white; }
</style>
