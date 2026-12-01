<script lang="ts">
  import { printedCardName } from './card-names';
  import { RotateCcw, CircleSlash, Swords, X } from 'lucide-svelte';
  import type { CombatDie, CombatRound } from './combat-journal';
  import CivilizationEmblem from './CivilizationEmblem.svelte';
  import UnitIcon from './UnitIcon.svelte';
  import ResourceText from './ResourceText.svelte';
  import { researchReferences, type ResearchReference } from './research-links';
  import type { View } from './types';
  type TacticsRule = NonNullable<NonNullable<View['cardCatalog']>[number]['tactics']>;
  let {
    combat,
    researchCatalog,
    onResearch,
  }: {
    combat: CombatRound;
    researchCatalog?: View | null;
    onResearch?: (reference: ResearchReference) => void;
  } = $props();
  let selectedTactics = $state<TacticsRule | null>(null);
  const sides = $derived([combat.attacker, combat.defender]);
  const tacticsRule = (name: string | undefined): TacticsRule | null =>
    (name && researchCatalog?.cardCatalog?.find((card) => card.tactics?.name === name)?.tactics) || null;
  function showDialog(node: HTMLDialogElement) {
    node.showModal();
  }
  const dieLabel = (die: CombatDie) =>
    `${die.value} · ${die.symbol ? `${die.symbol} face · ${die.effect === 're-roll' ? 'Rerolled' : die.blockedBy ? `Ability blocked by ${die.blockedBy}` : (die.effect ?? 'No ability activated')}` : 'Face not recorded'}`;
</script>

<table class="combat-table" aria-label={`Combat round ${combat.round ?? ''}`}>
  <thead
    ><tr
      ><td></td>{#each sides as side, i}<th scope="col">
          <span class="combat-role">{i === 0 ? 'Attacker' : 'Defender'}</span>
          <span class="combat-civilization"
            >{#if side.civilization}<CivilizationEmblem
                civilization={side.civilization}
                size={18}
              />{/if}{side.civilization ?? '—'}</span
          >
        </th>{/each}</tr
    ></thead
  >
  <tbody>
    <tr
      ><th scope="row">Units</th>{#each sides as side}<td
          ><div class="combat-units">
            {#if side.units?.length}{#each side.units as unit}<span title={unit.label} aria-label={unit.label}
                  ><UnitIcon type={unit.type} size={14} /><b>{unit.count}</b></span
                >{/each}
            {:else}{side.units ? 'None' : '—'}{/if}
          </div></td
        >{/each}</tr
    >
    {#if sides.some((s) => s.tactics)}<tr
        ><th scope="row">Tactics</th>{#each sides as side}{@const tactics = tacticsRule(side.tactics)}<td
            >{#if tactics}<button
                type="button"
                class="journal-research-link combat-tactics-link"
                title={`View ${printedCardName(tactics.name)} rules`}
                onclick={() => (selectedTactics = tactics)}>{printedCardName(tactics.name)}</button
              >{:else}{side.tactics ? printedCardName(side.tactics) : '—'}{/if}
            {#if side.tacticsBlocked}<span class="combat-tactics-effect"
                ><ResourceText
                  text={side.tacticsBlocked}
                  research={researchReferences(researchCatalog ?? null, side.player)}
                  {onResearch}
                /></span
              >{/if}
            {#if side.tacticsEffect}<span class="combat-tactics-effect"
                ><ResourceText text={side.tacticsEffect} /></span
              >{/if}
          </td>{/each}</tr
      >{/if}
    <tr
      ><th scope="row">Dice</th>{#each sides as side}<td
          ><div class="combat-dice">
            {#each side.dice ?? [] as die}<span
                class="combat-die"
                class:activated={!!die.effect}
                class:ability-blocked={!!die.blockedBy}
                class:rerolled={die.effect === 're-roll'}
                role="img"
                aria-label={dieLabel(die)}
                title={dieLabel(die)}
              >
                <b>{die.value}</b>{#if die.symbol}<UnitIcon
                    type={die.symbol === 'Leader' ? { Leader: 'Leader' } : die.symbol}
                    size={14}
                  />{/if}{#if die.blockedBy}<CircleSlash
                    size={10}
                  />{/if}{#if die.effect === 're-roll'}<RotateCcw size={10} />{/if}
              </span>{:else}{side.dice ? 'None' : '—'}{/each}
          </div>
          {#if side.dice?.some((d) => d.blockedBy)}<span class="combat-blocked-note"
              >Dice-symbol abilities blocked by {side.diceBlockedBy}</span
            >{/if}
          {#each side.dice?.filter((d) => d.effect && d.effect !== 're-roll') ?? [] as die}
            <span class="combat-die-effect"
              ><UnitIcon type={die.symbol === 'Leader' ? { Leader: 'Leader' } : die.symbol!} size={12} />
              {#if die.effect === '-1 hits, no combat value'}<span>Blocks 1 hit<br />0 value</span
                >{:else}{die.effect?.replace('combat value', 'value')}{/if}
            </span>
          {/each}
        </td>{/each}</tr
    >
    {#if sides.some((s) => s.modifiers.length)}<tr
        ><th scope="row">Effects</th>{#each sides as side}<td>
            {#each side.modifiers as modifier}<span class="combat-modifier"
                ><ResourceText
                  text={modifier}
                  research={researchReferences(researchCatalog ?? null, side.player)}
                  {onResearch}
                /></span
              >{:else}—{/each}
          </td>{/each}</tr
      >{/if}
    <tr
      ><th scope="row">Value</th>{#each sides as side}<td class="combat-value">{side.value ?? '—'}</td
        >{/each}</tr
    >
    <tr class="combat-hits"
      ><th scope="row">Hits dealt</th>{#each sides as side}<td
          title={side.cancelledHits?.reasons.join(' · ')}
          aria-label={side.cancelledHits
            ? `${side.cancelledHits.before} before cancellation; ${side.nominalHits ?? side.hits} hits dealt. ${side.cancelledHits.reasons.join('. ')}`
            : undefined}
          >{#if side.cancelledHits}<s aria-hidden="true">{side.cancelledHits.before}</s>
          {/if}<b>{side.nominalHits ?? side.hits ?? '—'}</b></td
        >{/each}</tr
    >
    {#if sides.some((s) => s.nominalHits !== undefined && s.nominalHits !== s.hits)}
      <tr class="combat-casualties"
        ><th scope="row">Casualties</th>{#each sides as side}<td>{side.hits ?? '—'}</td>{/each}</tr
      >
    {/if}
  </tbody>
</table>
<div class="combat-dice-legend">Dice: number + face · Highlighted: ability used</div>
{#if combat.result}<div class="combat-result">{combat.result}</div>{/if}
{#if selectedTactics}
  <dialog
    class="field-guide cards-dialog combat-tactics-dialog"
    aria-label={`${printedCardName(selectedTactics.name)} rules`}
    use:showDialog
    onclose={() => (selectedTactics = null)}
    onclick={(e) => {
      if (e.target === e.currentTarget) selectedTactics = null;
    }}
    onkeydown={(e) => {
      if (e.key === 'Escape') selectedTactics = null;
    }}
  >
    <button
      type="button"
      class="close-guide icon-button"
      data-panel-close
      aria-label="Close card rules"
      onclick={() => (selectedTactics = null)}><X size={20} /></button
    >
    <h2><Swords size={23} />{printedCardName(selectedTactics.name)}</h2>
    <p class="card-use-rule">Battle use</p>
    <p><ResourceText text={selectedTactics.description} /></p>
  </dialog>
{/if}
