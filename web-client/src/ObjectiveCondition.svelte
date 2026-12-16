<script lang="ts">
  import { printedCardName } from './card-names';
  import { Hourglass, Zap, CircleCheck } from 'lucide-svelte';
  import ObjectiveArt from './ObjectiveArt.svelte';
  import ResourceText from './ResourceText.svelte';
  import type { View } from './types';
  let { objective }: { objective: View['objectiveCards'][number]['objectives'][number] } = $props();
</script>

<section class="objective-condition">
  <header>
    <ObjectiveArt name={objective.name} />
    <div>
      <h3>{printedCardName(objective.name, 'objective')}</h3>
      <div class="objective-timings">
        {#if objective.timing !== 'Status phase'}
          <span class="objective-timing" title="Offered when its condition is met during play.">
            <Zap size={13} />During play
          </span>
        {/if}
        {#if objective.timing === 'Instant or Status phase'}
          <span class="objective-timing">or</span>
        {/if}
        {#if objective.timing !== 'Instant'}
          <span
            class="objective-timing"
            title="Objectives are checked before the free advance. Meet the condition at that check to claim it; an advance gained afterwards counts for the next age."
          >
            <Hourglass size={13} />End of age
          </span>
        {/if}
      </div>
      {#if !objective.teammateProgress}{@render readiness(objective.conditionMet)}{/if}
    </div>
  </header>
  <p><ResourceText text={objective.description} /></p>
  {#if objective.teammateProgress && (objective.progress?.length || objective.teammateProgress.progress.length || (objective.timing !== 'Instant' && (objective.conditionMet || objective.teammateProgress.conditionMet)))}
    <div class="objective-comparison">
      <section aria-label="Your progress">
        <h4>Your progress</h4>
        {@render readiness(objective.conditionMet)}
        {@render progressRows(objective.progress)}
      </section>
      <section aria-label="Teammate's progress">
        <h4>Teammate's progress</h4>
        {@render readiness(objective.teammateProgress.conditionMet)}
        {@render progressRows(objective.teammateProgress.progress)}
      </section>
    </div>
  {:else}
    {@render progressRows(objective.progress)}
  {/if}
</section>

{#snippet readiness(conditionMet: boolean | undefined)}
  {#if objective.timing !== 'Instant' && conditionMet}
    <span class="objective-ready" title="Keep meeting this condition until the objective check.">
      <CircleCheck size={14} />Condition met · End of age {objective.scoringAge ?? ''}
    </span>
  {/if}
{/snippet}

{#snippet progressRows(rows: typeof objective.progress)}
  {#if rows?.length}
    <div class="objective-progress" aria-label="Current progress">
      {#each rows as progress}
        <div class="objective-progress-row" class:met={progress.current >= progress.target}>
          <span>{progress.label}</span>
          <strong
            >{#if progress.current >= progress.target}<CircleCheck
                size={13}
                aria-label="Target reached"
              />{/if}{progress.current}/{progress.target}</strong
          >
          <meter
            min="0"
            max={Math.max(1, progress.target)}
            value={Math.min(progress.current, progress.target)}
            aria-label={progress.label}>{progress.current}/{progress.target}</meter
          >
        </div>
      {/each}
    </div>
  {:else if objective.teammateProgress}
    <p class="objective-progress-note">No current-state progress counter.</p>
  {/if}
{/snippet}

<style>
  .objective-comparison {
    display: grid;
    gap: 12px;
    margin-top: 12px;
  }
  .objective-comparison h4 {
    margin: 0 0 6px;
    font-size: 13px;
  }
  .objective-progress-note {
    color: var(--muted);
    font-size: 12px;
  }

  .objective-timings {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    column-gap: 6px;
  }
</style>
