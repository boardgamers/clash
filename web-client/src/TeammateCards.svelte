<script lang="ts">
  import { Swords } from 'lucide-svelte';
  import { printedCardName } from './card-names';
  import { handCardDescription } from './card-text';
  import ObjectiveCondition from './ObjectiveCondition.svelte';
  import ResourceText from './ResourceText.svelte';
  import WonderCard from './WonderCard.svelte';
  import type { View } from './types';
  import type { Controller } from './controller';
  import type { TradeItem } from './team-trade';
  import CardTradeControls from './CardTradeControls.svelte';

  let { teammates = [], kind, controller, selected = null, onSelect = () => {} }: {
    teammates?: View['teammateCards'];
    kind: 'action' | 'objective' | 'wonder';
    controller?: Controller;
    selected?: TradeItem | null;
    onSelect?: (item: TradeItem | null) => void;
  } = $props();
</script>

{#each teammates as teammate (teammate.playerIndex)}
  <section class="teammate-cards" aria-label={`${teammate.civilization} · ${teammate.playerName} (Teammate)`}>
    <h3 class="teammate-heading">{teammate.civilization} · {teammate.playerName} (Teammate)</h3>
    <p class="teammate-note">Shared hand · Only your teammate can play, score, or construct these cards. Marked cards can be swapped on your turn.</p>
    {#if kind === 'action'}
      {#each teammate.actionCards as card (card.id)}
        <article class="play-card">
          <header class="play-card-header"><h3>{printedCardName(card.name)}</h3></header>
          {#if controller}<CardTradeControls {controller} {selected} {onSelect} kind="action" id={card.id} owner={teammate.playerIndex} />{/if}
          <p><ResourceText text={handCardDescription(card.description)} /></p>
          {#if card.tactics}
            <section class="card-battle-use" aria-label={`Battle use: ${printedCardName(card.tactics.name)}`}>
              <div class="card-use-label"><Swords size={15} />Or · Battle use</div>
              <h4>{printedCardName(card.tactics.name)}</h4>
              <p><ResourceText text={card.tactics.description} /></p>
            </section>
          {/if}
        </article>
      {:else}<p>No action cards in hand.</p>{/each}
    {:else if kind === 'objective'}
      {#each teammate.objectiveCards as card (card.id)}
        <article class="objective-card" aria-label={`Objective card: ${card.objectives.map(o => printedCardName(o.name, 'objective')).join(' / ')}`}>
          {#if controller}<CardTradeControls {controller} {selected} {onSelect} kind="objective" id={card.id} owner={teammate.playerIndex} />{/if}
          {#each card.objectives as objective, index}
            {#if index > 0}<div class="objective-divider">or</div>{/if}
            <ObjectiveCondition {objective} />
          {/each}
        </article>
      {:else}<p>No objective cards in hand.</p>{/each}
    {:else}
      {#each teammate.wonderCards as card (card.id)}
        <WonderCard {card} />
        {#if controller}<CardTradeControls {controller} {selected} {onSelect} kind="wonder" id={card.id} owner={teammate.playerIndex} />{/if}
      {:else}<p>No wonder cards yet.</p>{/each}
    {/if}
  </section>
{/each}

<style>
  .teammate-cards { border-top: 2px solid var(--line); margin-top: 24px; padding-top: 16px; }
  .teammate-heading { font-size: 16px; margin: 0 0 8px; overflow-wrap: anywhere; }
  .teammate-note { color: var(--muted); font-size: 13px; line-height: 1.5; margin: 0 0 16px; }
</style>
