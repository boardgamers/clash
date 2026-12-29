<script lang="ts">
  import { printedCardName } from './card-names';
  import { Hourglass, Zap, Layers, Swords, Target, Landmark } from 'lucide-svelte';
  import type { Decision } from './types';
  import CivilizationEmblem from './CivilizationEmblem.svelte';
  import ObjectiveArt from './ObjectiveArt.svelte';
  import ResourceText from './ResourceText.svelte';
  let { option, id, hideOwner = false }: { option: Decision['options'][number]; id: string; hideOwner?: boolean } = $props();
</script>

<span {id} class="decision-option-content">
  {#if option.owner && !hideOwner}<span class="decision-card-owner"><CivilizationEmblem civilization={option.owner.civilization} size={18}/>{option.owner.civilization}{option.owner.you ? ' · You' : ''}</span>{/if}
  {#if option.card?.kind === 'objective'}
    {#each option.card.objectives as objective, i}
      {#if i}<span class="decision-alternative">or</span>{/if}
      <span class="decision-card-face">
        <span class="decision-face-heading">
          <ObjectiveArt name={objective.name} />
          <span>
            <strong>{printedCardName(objective.name, 'objective')}</strong>
            <span class="decision-face-timings">
              {#if objective.timing !== 'Status phase'}
                <span class="decision-face-timing"><Zap size={12} />During play</span>
              {/if}
              {#if objective.timing === 'Instant or Status phase'}
                <span class="decision-face-timing">or</span>
              {/if}
              {#if objective.timing !== 'Instant'}
                <span class="decision-face-timing"><Hourglass size={12} />End of age</span>
              {/if}
            </span>
          </span>
        </span>
        <span class="decision-rule"><ResourceText text={objective.description} /></span>
        {#if objective.otherProgress && (objective.progress?.length || objective.otherProgress.progress.length || (objective.timing !== 'Instant' && (objective.conditionMet || objective.otherProgress.conditionMet)))}
          <span class="decision-objective-comparison">
            <span class="decision-comparison-group">
              <strong class="decision-comparison-label">Your progress</strong>
              {#if objective.timing !== 'Instant' && objective.conditionMet}<span class="objective-ready">Condition met · End of age</span>{/if}
              {#if objective.progress?.length}<span class="objective-progress" aria-label="Your progress">
                {#each objective.progress as progress}<span class="objective-progress-row" class:met={progress.current >= progress.target}>
                  <span>{progress.label}</span><strong>{progress.current}/{progress.target}</strong>
                  <meter min="0" max={Math.max(1,progress.target)} value={Math.min(progress.current,progress.target)} aria-label={progress.label}></meter>
                </span>{/each}
              </span>{:else}<span class="decision-progress-note">No current-state progress counter.</span>{/if}
            </span>
            <span class="decision-comparison-group">
              <strong class="decision-comparison-label"><CivilizationEmblem civilization={objective.otherProgress.civilization} size={14} />{objective.otherProgress.civilization}</strong>
              {#if objective.timing !== 'Instant' && objective.otherProgress.conditionMet}<span class="objective-ready">Condition met · End of age</span>{/if}
              {#if objective.otherProgress.progress.length}<span class="objective-progress" aria-label={`${objective.otherProgress.civilization} progress`}>
                {#each objective.otherProgress.progress as progress}<span class="objective-progress-row" class:met={progress.current >= progress.target}>
                  <span>{progress.label}</span><strong>{progress.current}/{progress.target}</strong>
                  <meter min="0" max={Math.max(1,progress.target)} value={Math.min(progress.current,progress.target)} aria-label={progress.label}></meter>
                </span>{/each}
              </span>{:else}<span class="decision-progress-note">No current-state progress counter.</span>{/if}
            </span>
          </span>
        {:else}
          {#if objective.timing !== 'Instant' && objective.conditionMet}<span class="objective-ready">Condition met · End of age</span>{/if}
          {#if objective.progress?.length}<span class="objective-progress" aria-label="Current progress">
            {#each objective.progress as progress}<span class="objective-progress-row" class:met={progress.current >= progress.target}>
              <span>{progress.label}</span><strong>{progress.current}/{progress.target}</strong>
              <meter min="0" max={Math.max(1,progress.target)} value={Math.min(progress.current,progress.target)} aria-label={progress.label}></meter>
            </span>{/each}
          </span>{/if}
        {/if}
      </span>
    {/each}
  {:else if option.card?.kind === 'action'}
    <span class="decision-card-face">
      <span class="decision-use"><Layers size={13} />Action</span>
      <strong>{printedCardName(option.card.name)}</strong>
      <span class="decision-rule"><ResourceText text={option.card.description} /></span>
    </span>
    {#if option.card.tactics}
      <span class="decision-alternative">or</span>
      <span class="decision-card-face">
        <span class="decision-use"><Swords size={13} />Battle · Requires Tactics</span>
        <strong>{printedCardName(option.card.tactics.name)}</strong>
        <span class="decision-rule"><ResourceText text={option.card.tactics.description} /></span>
      </span>
    {/if}
  {:else}
    <span class="decision-option-name">{option.name}</span>
    {#if option.handCounts}
      <span class="decision-hand-counts" role="group">
        <span class="decision-hand-count" data-card-kind="action" title="Action cards">
          <Layers size={12} aria-hidden="true" /><span>Action</span> <b>{option.handCounts.action}</b>
        </span>
        <span class="decision-hand-count" data-card-kind="objective" title="Objective cards">
          <Target size={12} aria-hidden="true" /><span>Objectives</span> <b>{option.handCounts.objective}</b>
        </span>
        <span class="decision-hand-count" data-card-kind="wonder" title="Wonders">
          <Landmark size={12} aria-hidden="true" /><span>Wonders</span> <b>{option.handCounts.wonder}</b>
        </span>
      </span>
    {/if}
    {#if option.description}
      <span class="decision-rule"><ResourceText text={option.description} /></span>
    {/if}
  {/if}
</span>

<style>
  .decision-face-timings { display:flex; align-items:center; flex-wrap:wrap; column-gap:5px; }
  .decision-card-owner { display:flex; align-items:center; gap:.4rem; padding-bottom:.5rem; margin-bottom:.6rem; border-bottom:1px solid var(--line); color:var(--muted); font-size:.8rem; }
  .objective-progress { display:block; }
  .decision-objective-comparison { display:grid; gap:10px; margin-top:6px; padding-top:6px; border-top:1px solid var(--line); }
  .decision-comparison-group { display:grid; gap:4px; }
  .decision-comparison-label { display:inline-flex; align-items:center; gap:5px; font-size:.76rem; color:var(--ink); }
  .decision-progress-note { color:var(--muted); font-size:.74rem; }
  .decision-hand-counts { display:flex; flex-wrap:wrap; gap:.35rem .75rem; color:var(--muted); font-size:.7rem; line-height:1.4; }
  .decision-hand-count { display:inline-flex; align-items:center; gap:.25rem; white-space:nowrap; }
  .decision-hand-count b { color:var(--ink); font-variant-numeric:tabular-nums; }
</style>
