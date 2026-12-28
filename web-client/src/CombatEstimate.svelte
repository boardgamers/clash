<script lang="ts">
  import EstimateWorker from './combat-estimate.worker?worker&inline';
  import wasm from '../.bridge/server_bg.wasm?url&no-inline';
  import type { Controller } from './controller';
  import type { Move } from './types';
  import {
    cachedEstimate,
    cacheEstimate,
    percentages,
    type CombatEstimate,
    type CombatScenario,
  } from './combat-estimate';
  import ResourceAmount from './ResourceAmount.svelte';
  let {
    controller,
    action,
    siege = false,
    steel = false,
    comparisons,
  }: {
    controller: Controller;
    action: Move;
    siege?: boolean;
    steel?: boolean;
    comparisons?: CombatScenario[];
  } = $props();
  const session = $derived(controller.session);
  let results = $state<(CombatEstimate | undefined)[]>([]);
  let errors = $state<(string | undefined)[]>([]);
  let done = $state(false);
  let expanded = $state(false);
  const scenarios = $derived<CombatScenario[]>(
    comparisons ?? [
      { label: siege ? 'No Siegecraft' : 'Battle estimate', siege: 0, steel: true },
      ...(steel ? [{ label: 'Without your Steel Weapons', siege: 0, steel: false }] : []),
      ...(siege
        ? [
            { label: 'Cancel extra die', siege: 1, steel: true },
            { label: 'Cancel ignored hit', siege: 2, steel: true },
            { label: 'Cancel both', siege: 3, steel: true },
          ]
        : []),
    ],
  );
  const selectedIndex = $derived(
    comparisons
      ? Math.max(
          0,
          scenarios.findIndex((scenario) => JSON.stringify(scenario.action) === JSON.stringify(action)),
        )
      : 0,
  );
  const selectedResult = $derived(results[selectedIndex]);
  const selectedError = $derived(errors[selectedIndex]);
  const isReady = (e?: CombatEstimate) => !!e && (!!e.exact || e.samples >= 256);
  $effect(() => {
    // Subscribe to game replacements as well as selection changes; never show stale odds.
    const game = $session.game;
    // Every comparison has its own action; selection alone can reuse all computed odds.
    const currentAction = comparisons?.[0]?.action ?? action;
    const variants = scenarios;
    results = [];
    errors = [];
    done = false;
    if (!game || $session.playback || $session.pending) return;
    const snapshot = controller.combatEstimateSnapshot();
    if (!snapshot) return;
    const key = JSON.stringify([snapshot.raw, snapshot.seat, currentAction, variants]);
    const cached = cachedEstimate(key);
    if (cached) {
      results = cached.results;
      errors = cached.errors;
      done = true;
      return;
    }
    let worker: Worker | undefined;
    const timer = setTimeout(() => {
      try {
        worker = new EstimateWorker();
      } catch {
        errors = variants.map(() => 'Background simulation is unavailable in this browser.');
        done = true;
        return;
      }
      worker.onmessage = ({ data }) => {
        results = data.results ?? [];
        errors = data.errors ?? variants.map(() => data.error);
        done = data.done;
        if (data.done) {
          cacheEstimate(key, {
            results: data.results ?? [],
            errors: data.errors ?? variants.map(() => data.error),
          });
          worker?.terminate();
        }
      };
      worker.onerror = () => {
        results = [];
        errors = variants.map(() => 'Estimate unavailable');
        done = true;
        worker?.terminate();
      };
      worker.postMessage({
        ...snapshot,
        action: currentAction,
        scenarios: variants,
        wasm: new URL(wasm, location.href).href,
      });
    }, 200);
    return () => {
      clearTimeout(timer);
      worker?.terminate();
    };
  });
</script>

<div class="combat-estimate" aria-label="Estimated combat outcome">
  <div class="estimate-overview">
    {#if isReady(selectedResult)}
      {@const odds = percentages(selectedResult!)}
      <div class="estimate-summary">
        <strong>Win ≈{odds[0]}%</strong><span>Draw {odds[1]}%</span><span>Loss {odds[2]}%</span>
      </div>
    {:else if done}<span class="estimate-losses" title={selectedError}
        >Estimate unavailable for this battle.</span
      >
    {:else}<span class="estimate-losses">Estimating battle…</span>{/if}
    <button
      class="estimate-details"
      onclick={() => (expanded = !expanded)}
      aria-expanded={expanded}
      title="Assumptions & options"
      >{expanded ? 'Hide' : 'Details'}{!done && isReady(selectedResult)
        ? ' · refining…'
        : ''}</button
    >
  </div>
  {#if expanded}
    {#if isReady(selectedResult)}
      <div class="estimate-losses">
        Average losses: you {(
          selectedResult!.ownLossAvg ?? selectedResult!.ownLosses / selectedResult!.samples
        ).toFixed(1)} · enemy {(
          selectedResult!.enemyLossAvg ?? selectedResult!.enemyLosses / selectedResult!.samples
        ).toFixed(1)}
      </div>
    {/if}
    {#if selectedError}<p>{selectedError}</p>{/if}
    <p>Selected choice included; no extra/hidden tactics. Affordable Steel only; no voluntary retreat.</p>
    <p>Loss order: infantry, cavalry, elephants, leaders. Forced retreat: defender wins.</p>
  {/if}
  {#if comparisons?.length}
    <p>Immortals spending applies to this round only; no further Immortals spending is assumed.</p>
  {/if}
  {#if comparisons?.length || (expanded && scenarios.length > 1)}
    <div class="estimate-options">
      {#each scenarios as scenario, i}
        <div class="estimate-option" class:selected={!!comparisons && i === selectedIndex}>
          <span>{scenario.label}</span>
          {#if scenario.payment}
            {#if Object.values(scenario.payment).some(Boolean)}<ResourceAmount
                pile={scenario.payment}
              />{:else}<span>Free</span>{/if}
          {/if}
          {#if isReady(results[i])}<strong>≈{percentages(results[i]!)[0]}% win</strong>
            {#if !scenario.payment}
              {#if Object.values(results[i]!.cost).some(Boolean)}<ResourceAmount
                  pile={results[i]!.cost}
                />{:else}<span>Free</span>{/if}
            {/if}
          {:else if errors[i]}<small title={errors[i]}>Unavailable</small>{:else}<small>Calculating…</small
            >{/if}
        </div>
      {/each}
    </div>
    {#if comparisons}<p>Comparisons do not select or spend resources.</p>
    {:else}<p>
        Costs shown are Steel Weapons and Siegecraft payments. Comparisons do not select or spend them.
      </p>{/if}
  {/if}
  {#if expanded && selectedResult?.samples}
    <p>{selectedResult.samples} simulations{done ? '' : ' · refining'}</p>
  {/if}
</div>

<style>
  .combat-estimate {
    border-top: 1px solid var(--line);
    padding-top: 0.6rem;
    margin-top: 0.6rem;
    font-size: 12px;
  }
  .estimate-overview {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 0.25rem 0.75rem;
    flex-wrap: wrap;
  }
  .estimate-summary {
    display: flex;
    align-items: baseline;
    flex-wrap: wrap;
    gap: 0.45rem 1rem;
  }
  .estimate-summary strong {
    color: var(--text);
    font-size: 14px;
  }
  .estimate-losses,
  p {
    color: var(--muted);
    font-size: 11px;
    margin: 0.35rem 0;
  }
  .estimate-details {
    background: none;
    border: 0;
    padding: 0.2rem 0;
    color: var(--muted);
    font-size: 11px;
    text-decoration: underline;
  }
  .estimate-options {
    display: grid;
    gap: 0.4rem;
    margin: 0.5rem 0;
  }
  .estimate-option {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.35rem 0.65rem;
  }
  .estimate-option.selected {
    outline: 1px solid var(--line);
    border-radius: 4px;
    background: var(--paper2);
  }
  .estimate-option > span:first-child {
    flex: 1;
    min-width: 140px;
  }
  .estimate-option small {
    color: var(--muted);
  }
</style>
