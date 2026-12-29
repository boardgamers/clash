<script lang="ts">
  import { Swords } from 'lucide-svelte';
  import { printedCardName } from './card-names';
  import { handCardDescription } from './card-text';
  import ObjectiveCondition from './ObjectiveCondition.svelte';
  import ResourceText from './ResourceText.svelte';
  import WonderCard from './WonderCard.svelte';
  import type { View } from './types';
  import type { Controller } from './controller';
  import { cardMarked, handTradeCard } from './team-trade';
  import CardTradeControls from './CardTradeControls.svelte';
  import CardFace from './CardFace.svelte';

  let { teammates = [], kind, controller }: {
    teammates?: View['teammateCards'];
    kind: 'action' | 'objective' | 'wonder';
    controller: Controller;
  } = $props();

  const session = $derived(controller.session);
  function hasMarked(teammate: NonNullable<View['teammateCards']>[number]): boolean {
    const view = $session.view;
    if (!view?.teamTrading?.marks.length) return false;
    const ids = kind === 'action'
      ? teammate.actionCards.map(c => c.id)
      : kind === 'objective'
        ? teammate.objectiveCards.map(c => c.id)
        : teammate.wonderCards.map(c => c.id);
    return ids.some(id => cardMarked(view, teammate.playerIndex, handTradeCard(kind, id)));
  }
</script>

{#each teammates as teammate (teammate.playerIndex)}
  <section class="teammate-cards" aria-label={`${teammate.civilization} · ${teammate.playerName} (Teammate)`}>
    <h3 class="teammate-heading">{teammate.civilization} · {teammate.playerName} (Teammate)</h3>
    <p class="teammate-note">{hasMarked(teammate) ? 'Shared hand · Marked cards can be swapped on your turn' : 'Shared hand · Read-only'}</p>
    {#if kind === 'action'}
      {#each teammate.actionCards as card (card.id)}
        <CardFace event={card.event}>
          <header class="play-card-header"><h3>{printedCardName(card.name)}</h3></header>
          <CardTradeControls {controller} kind="action" id={card.id} owner={teammate.playerIndex} />
          <p><ResourceText text={handCardDescription(card.description)} /></p>
          {#if card.tactics}
            <section class="card-battle-use" aria-label={`Battle use: ${printedCardName(card.tactics.name)}`}>
              <div class="card-use-label"><Swords size={15} />Or · Battle use</div>
              <h4>{printedCardName(card.tactics.name)}</h4>
              <p><ResourceText text={card.tactics.description} /></p>
            </section>
          {/if}
        </CardFace>
      {:else}<p>No action cards in hand.</p>{/each}
    {:else if kind === 'objective'}
      <p class="teammate-note">Compare current progress before trading. Only the owner can claim a card. Trading does not count past events toward instant objectives.</p>
      {#each teammate.objectiveCards as card (card.id)}
        <article class="objective-card" aria-label={`Objective card: ${card.objectives.map(o => printedCardName(o.name, 'objective')).join(' / ')}`}>
          <CardTradeControls {controller} kind="objective" id={card.id} owner={teammate.playerIndex} />
          {#each card.objectives as objective, index}
            {#if index > 0}<div class="objective-divider">or</div>{/if}
            <ObjectiveCondition {objective} />
          {/each}
        </article>
      {:else}<p>No objective cards in hand.</p>{/each}
    {:else}
      {#each teammate.wonderCards as card (card.id)}
        <div class="wonder-hand-entry">
          <WonderCard {card} />
          <CardTradeControls {controller} kind="wonder" id={card.id} owner={teammate.playerIndex} />
        </div>
      {:else}<p>No wonder cards yet.</p>{/each}
    {/if}
  </section>
{/each}

<style>
  .teammate-cards { border-top: 2px solid var(--line); margin-top: 24px; padding-top: 16px; }
  .teammate-heading { font-size: 16px; margin: 0 0 8px; overflow-wrap: anywhere; }
  .teammate-note { color: var(--muted); font-size: 13px; line-height: 1.5; margin: 0 0 16px; }
</style>
