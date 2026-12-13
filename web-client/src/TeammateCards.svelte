<script lang="ts">
  import { Swords } from 'lucide-svelte';
  import { printedCardName } from './card-names';
  import { handCardDescription } from './card-text';
  import ObjectiveCondition from './ObjectiveCondition.svelte';
  import ResourceText from './ResourceText.svelte';
  import WonderCard from './WonderCard.svelte';
  import type { View } from './types';

  // Deliberately accepts data only: no controller, callbacks, or playable actions.
  let { teammates = [], kind }: {
    teammates?: View['teammateCards'];
    kind: 'action' | 'objective' | 'wonder';
  } = $props();
</script>

{#each teammates as teammate (teammate.playerIndex)}
  <section class="teammate-cards" aria-label={`${teammate.civilization} · ${teammate.playerName} (Teammate)`}>
    <h3 class="teammate-heading">{teammate.civilization} · {teammate.playerName} (Teammate)</h3>
    <p class="teammate-note">Shared hand · Read-only. Only your teammate can use these cards.</p>
    {#if kind === 'action'}
      {#each teammate.actionCards as card (card.id)}
        <article class="play-card">
          <header class="play-card-header"><h3>{printedCardName(card.name)}</h3></header>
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
          {#each card.objectives as objective, index}
            {#if index > 0}<div class="objective-divider">or</div>{/if}
            <ObjectiveCondition {objective} />
          {/each}
        </article>
      {:else}<p>No objective cards in hand.</p>{/each}
    {:else}
      {#each teammate.wonderCards as card (card.id)}
        <WonderCard {card} />
      {:else}<p>No wonder cards yet.</p>{/each}
    {/if}
  </section>
{/each}

<style>
  .teammate-cards { border-top: 2px solid var(--line); margin-top: 24px; padding-top: 16px; }
  .teammate-heading { font-size: 16px; margin: 0 0 8px; overflow-wrap: anywhere; }
  .teammate-note { color: var(--muted); font-size: 13px; line-height: 1.5; margin: 0 0 16px; }
</style>
