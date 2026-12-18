<script lang="ts">
  import { seaTransportState, toggleMoveUnitSelection } from './boarding';
  import CombatEstimate from './CombatEstimate.svelte';
  import { onDestroy } from 'svelte';
  import {
    Footprints,
    Landmark,
    X,
    ArrowRight,
    Check,
    Zap,
    Ship,
    Swords,
    TriangleAlert,
  } from 'lucide-svelte';
  import type { Controller } from './controller';
  import ResourceAmount from './ResourceAmount.svelte';
  import ResourceText from './ResourceText.svelte';
  import TerrainIcon from './TerrainIcon.svelte';
  import TerrainRules from './TerrainRules.svelte';
  import UnitPicker from './UnitPicker.svelte';
  import LeaderDetails from './LeaderDetails.svelte';
  import TileUnits from './TileUnits.svelte';
  import CityBuildings from './CityBuildings.svelte';
  import FoundCityAction from './FoundCityAction.svelte';
  import { terrainInfo } from './terrain';
  import { movementBonus } from './movement-bonus';
  import { cityCaptureReward } from './map-actions';
  let {
    controller,
    onHighlight,
  }: { controller: Controller; onHighlight: (position: string | null) => void } = $props();
  onDestroy(() => onHighlight(null));
  const session = $derived(controller.panelSession);
  const units = $derived($session.view?.units ?? []);
  const bonus = $derived(movementBonus($session.game));
  const movesLeft = $derived($session.view?.movementLeft ?? 0);
  const first = $derived(units.find((u) => $session.selectedUnits.includes(u.id)));
  const origin = $derived(
    $session.movingCity ?? $session.unitPosition ?? first?.position ?? units[0]?.position ?? null,
  );
  const selectedUnits = $derived(units.filter((u) => $session.selectedUnits.includes(u.id)));
  const disembarking = $derived(selectedUnits.length > 0 && selectedUnits.every((u) => u.carrier !== null));
  const movementNotes = $derived([...new Set(selectedUnits.flatMap((u) => u.movementNotes ?? []))]);
  const unitName = (u: (typeof units)[number]) =>
    typeof u.type === 'string'
      ? u.type
      : ($session.view?.players.find((p) => p.index === ($session.inspection?.subject ?? $session.seat))?.leaders?.find((l) => l.unit === u.id)
          ?.name ?? u.type.Leader);
  const destination = $derived(
    $session.moveDestination === null ? null : $session.moveDestinations[$session.moveDestination],
  );
  const captureReward = $derived(cityCaptureReward($session.game, $session.view, $session.seat, destination));
  const seaTransport = $derived(
    seaTransportState($session.selectedUnits, units, $session.view?.shipCapacity ?? 2),
  );
  const seaCapacityWarning = $derived.by(() => {
    if (!seaTransport || seaTransport.totalLand === 0) return null;
    if (seaTransport.overDeparting)
      return `Selected ships can carry at most ${seaTransport.departingCap} units`;
    if (seaTransport.overStaying)
      return seaTransport.leftBehind === 1
        ? 'Remaining ships cannot carry the unit left behind'
        : `Remaining ships cannot carry the ${seaTransport.leftBehind} units left behind`;
    return null;
  });
  const ownAdvances = $derived($session.view?.players.find(p => p.index === ($session.inspection?.subject ?? $session.seat))?.advances ?? []);
  const defender = $derived($session.game?.players.find(p => p.id !== $session.seat && (
    p.units?.some(u => u.position === destination?.position) || p.cities?.some(c => c.position === destination?.position)
  )));
  const canDeclineSteel = $derived(destination?.terrain !== 'Water' && ownAdvances.some(a => a.id === 'SteelWeapons') && (
    !ownAdvances.some(a => a.id === 'Metallurgy') || !!$session.view?.players.find(p => p.index === defender?.id)?.advances.some(a => a.id === 'SteelWeapons')
  ));
  const settler = $derived.by(() => {
    const here = $session.view?.settlers.filter((u) => u.position === origin) ?? [];
    return (
      here.find((u) => $session.selectedUnits.includes(u.id)) ?? here.find((u) => u.foundAction) ?? here[0]
    );
  });
  const canMove = $derived(
    !!$session.view?.stopMovement || (!!$session.view?.canPlay && ($session.game?.actions_left ?? 0) > 0),
  );
  function select(id: number) {
    controller.selectUnits(
      toggleMoveUnitSelection($session.selectedUnits, id, units),
      $session.moveTarget,
    );
  }
</script>

<section
  data-tutorial="movement"
  class="action-panel floating-panel settler-panel board-movement selection-tray"
  class:has-destination={!!destination}
  aria-label="Unit movement"
>
  <header class="movement-heading">
    <h2><Footprints size={18} />{disembarking ? 'Disembark' : 'Move'}</h2>
    {#if $session.moveTarget}<span class="movement-route">
        <span class="tile-coordinate">{origin}</span><ArrowRight size={12} aria-hidden="true" /><span
          class="tile-coordinate">{$session.moveTarget}</span
        >
      </span>{/if}
    {#if $session.view?.stopMovement}<span class="movement-remaining" title={bonus?.label}
        >{!bonus && movesLeft <= 3
          ? `${movesLeft}/3 group moves left`
          : `${movesLeft} ${bonus ? 'bonus' : 'group'} ${movesLeft === 1 ? 'move' : 'moves'} left`}</span
      >{/if}
    {#if $session.view?.stopMovement}<button
        class="movement-done"
        disabled={!!$session.playback || $session.pending}
        aria-label="Finish moving"
        onclick={() => $session.view?.stopMovement && controller.submit($session.view.stopMovement)}
        >Done<Check size={14} /></button
      >{/if}
    <button
      class="icon-button close-movement"
      data-panel-close aria-label="Close movement controls"
      onclick={() =>
        controller.patch({
          mode: 'overview',
          tilePanel: false,
          moveTarget: null,
          moveDestination: null,
          error: '',
        })}><X size={18} /></button
    >
  </header>
  <div class="movement-body">
  {#if bonus}<div class="movement-bonus"><strong>{bonus.source}</strong><span>{bonus.label}</span></div>{/if}
  {#if $session.view?.nomadCities?.length}<div
      class="settler-picker"
      role="group"
      aria-label="Nomadic cities"
    >
      {#each $session.view.nomadCities as position}<button
          class:selected={$session.movingCity === position}
          aria-pressed={$session.movingCity === position}
          onmouseenter={() => onHighlight(position)}
          onmouseleave={() => onHighlight(null)}
          onclick={() => controller.toggleNomadCity(position)}
          ><Landmark size={15} />Move city {position}</button
        >{/each}
    </div>{/if}
  {#if $session.disembarkCarriers}<p class="movement-hint">Choose passengers · Ship stays at sea</p>{/if}
  {#if units.length}<UnitPicker
      choices={units
        .filter(
          (u) =>
            !$session.disembarkCarriers ||
            (u.carrier !== null && $session.disembarkCarriers.includes(u.carrier)),
        )
        .map((u) => ({
          id: u.id,
          type: u.type,
          player: ($session.inspection?.subject ?? $session.seat)!,
          position: u.position,
          name: unitName(u),
          detail:
            u.carrier !== null
              ? seaTransport
                ? 'Aboard ship'
                : 'Aboard ship · Disembark'
              : u.movementNotes?.join(' · '),
          muted:
            u.carrier === null &&
            !!u.movementNotes?.some((note) => note.startsWith('Already moved')),
          pirate: u.pirate,
          civilization: $session.game?.players.find((p) => p.id === ($session.inspection?.subject ?? $session.seat))?.civilization,
        }))}
      selected={$session.selectedUnits}
      position={origin}
      pending={$session.pending}
      colorBlind={$session.colorBlind}
      playerColors={$session.playerColors}
      label={$session.disembarkCarriers ? 'Passengers to disembark' : 'Units to move'}
      onPosition={(position) => controller.focusUnitPosition(position)}
      onSelect={select}
      {onHighlight}
    />{/if}
  {#if seaTransport && seaTransport.totalLand > 0}
    <p
      class="sea-transport-status"
      class:invalid={!seaTransport.valid}
      role={seaCapacityWarning ? 'alert' : 'status'}
    >
      <Ship size={14} aria-hidden="true" />
      <span>{`Cargo: ${seaTransport.cargoIds.length} / ${seaTransport.departingCap}`}</span>
      {#if seaCapacityWarning}<span class="sea-transport-warning">{seaCapacityWarning}</span>{/if}
    </p>
  {/if}
  {#if movementNotes.length}<div class="movement-notes" role="note">
      {#each movementNotes as note}<p><TriangleAlert size={14} />{note}</p>{/each}
    </div>{/if}
  {#if selectedUnits.some((u) => typeof u.type !== 'string')}
    <div class="movement-leader-info">
      {#each $session.view?.players
        .find((p) => p.index === ($session.inspection?.subject ?? $session.seat))
        ?.leaders?.filter((l) => $session.selectedUnits.includes(l.unit)) ?? [] as leader}
        <LeaderDetails
          {leader}
          compact
          actions={[
            ...($session.view?.specialActions ?? []),
            ...($session.view?.unavailableSpecialActions ?? []),
          ]}
          pending={$session.pending}
          onUse={(action, payment) => controller.submit(action, payment)}
        />
      {/each}
    </div>
  {/if}
  {#if $session.moveTarget && $session.moveDestinations.filter((d) => d.position === $session.moveTarget).length > 1}
    <div class="settler-destinations" role="group" aria-label="Choose how to move">
      <span class="route-label">{destination?.attack ? 'Attack payment' : 'Route / payment'}</span>
      {#each $session.moveDestinations as d, i}{#if d.position === $session.moveTarget}
          <button
            disabled={!!$session.playback || $session.pending}
            class:active={$session.moveDestination === i}
            aria-pressed={$session.moveDestination === i}
            onmouseenter={() => onHighlight(d.position)}
            onmouseleave={() => onHighlight(null)}
            onclick={() => controller.chooseMoveRoute(i)}
          >
            {#if d.pirateCarrier != null}<Ship size={16} />Allied pirate
            {:else if d.carrier != null || d.boarding}<Ship size={16} />Board ship
            {:else if d.attack}<Swords size={16} />{Object.values(d.payment).some(Boolean) ? 'Pay' : (d.label ?? 'Attack')}
            {:else if d.terrain === 'Water' && $session.moveDestinations.some(other => other.position === d.position && other.label === 'Attack pirates')}<Ship size={16} />Sail peacefully
            {:else}<TerrainIcon terrain={d.terrain} />{d.label ?? terrainInfo(d.terrain).label}{/if}
            {#if Object.values(d.payment).some(Boolean)}<ResourceAmount pile={d.payment} />{/if}
          </button>
        {/if}{/each}
    </div>
  {:else if !destination && !seaCapacityWarning}
    <p class="movement-hint">
      {!selectedUnits.length && !$session.movingCity
        ? 'Select units, then a highlighted hex.'
        : $session.moveDestinations.length
          ? disembarking
            ? 'Choose a highlighted shore.'
            : $session.landingTargets?.length
              ? 'Choose sea to sail, or shore to disembark.'
              : 'Choose a highlighted destination.'
          : canMove
            ? 'No legal destinations for this group.'
            : 'No moves available.'}
    </p>
  {/if}
  {#if destination?.attack}
    <div class="movement-leader-info" aria-label="Attack preview">
      <div class="movement-defenders">
        <span class="defenders-label"><Swords size={14} />Defenders</span>
        <TileUnits players={$session.game?.players ?? []} position={destination.position} />
      </div>
      {#each $session.game?.players ?? [] as player}
        {#each player.cities?.filter((city) => city.position === destination.position) ?? [] as city}
          <CityBuildings {city} owner={player.id} players={$session.game?.players ?? []} wonders={$session.view?.builtWonders} />
        {/each}
      {/each}
      {#each $session.view?.players ?? [] as player}
        {#each player.leaders?.filter((leader) => leader.position === destination.position) ?? [] as leader}
          <LeaderDetails {leader} civilization={player.civilization} compact />
        {/each}
      {/each}
      <CombatEstimate {controller} action={destination.action}
        siege={!!$session.view?.players.find(p => p.index === ($session.inspection?.subject ?? $session.seat))?.advances.some(a => a.id === 'Siegecraft') && !!$session.game?.players.some(p => p.cities?.some(c => c.position === destination.position && c.city_pieces?.fortress != null))}
        steel={canDeclineSteel} />
    </div>
  {/if}
  {#if destination?.terrain === 'Unexplored'}
    <p class="movement-hint" role="status">Click the destination again to explore the highlighted region.</p>
  {/if}
  {#if destination && !$session.movingCity}<details class="movement-terrain"><summary><TerrainIcon terrain={destination.terrain} />{terrainInfo(destination.terrain).label}<span>Movement rules</span></summary><TerrainRules
      terrain={destination.terrain}
      notes={destination.terrainNotes}
      showHeading={false}
    /></details>{/if}
  {#if captureReward}
    <div class="diplomacy-warning capture-reward" role="status">
      <strong title="Before other rewards and resource limits.">
        <ResourceAmount pile={{ gold: captureReward.totalGold }} compact={false} showZero />
        <span>if city is captured</span>
      </strong>
      {#if captureReward.razeGold}
        <strong title="You have no city centers left."><TriangleAlert size={16} />City will be razed</strong>
      {/if}
    </div>
  {/if}
  {#if destination?.breaksDiplomacy}
    <div class="diplomacy-warning" role="alert">
      <strong><TriangleAlert size={16} />Great Diplomat</strong>
      <p>
        <ResourceText
          text="This attack costs 2 culture tokens, ends your diplomatic agreement and discards Great Diplomat."
        />
      </p>
    </div>
  {/if}
  {#if settler && !$session.game?.players.some((p) => p.cities?.some((c) => c.position === settler.position))}
    <FoundCityAction {controller} {settler} />
  {/if}

  {#if !units.length && !$session.view?.nomadCities?.length}<p>Recruit units in a city to explore.</p>{/if}
  {#if $session.error}<p class="inline-error" role="alert">{$session.error}</p>{/if}
  </div>
  {#if destination && destination.terrain !== 'Unexplored'}<div class="settler-confirm">
      <button
        class="primary wide"
        disabled={!!$session.playback || $session.pending}
        onclick={() => destination.boarding ? controller.boardSelectedUnits() : controller.submit(destination.action)}
      >
        {destination.breaksDiplomacy
          ? 'Break agreement & attack'
          : destination.attack
            ? 'Attack'
            : destination.boarding || destination.carrier != null || destination.pirateCarrier != null
              ? 'Board ship'
              : disembarking
                ? 'Disembark'
                : (destination.label ?? 'Move here')}
        {#if Object.values(destination.payment).some(Boolean)}<ResourceAmount pile={destination.payment} />{/if}
        {#if !$session.view?.stopMovement}<span class="settler-action-cost" aria-label="Costs 1 action"
            ><Zap size={13} />1</span
          >{/if}<ArrowRight size={16} />
      </button>
    </div>{/if}
</section>

<style>
  .sea-transport-status { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem 0.55rem; margin: 0; font-size: 12px; color: var(--muted); }
  .sea-transport-status.invalid { color: var(--danger, #c44536); }
  .sea-transport-warning { font-weight: 500; }
  .movement-body { min-height: 0; overflow-y: auto; }
  .movement-heading, .settler-confirm { flex-shrink: 0; }
  .settler-confirm { border-top: 1px solid var(--line); padding-top: 0.5rem; }
  .movement-body > :global(*) { margin-bottom: 0.65rem; }
  .settler-destinations button.active { border-color: var(--gold); background: var(--paper2); box-shadow: inset 0 0 0 1px var(--gold); }
  .route-label { grid-column: 1 / -1; color: var(--muted); font-size: 11px; }
  .movement-leader-info { border-top: 1px solid var(--line); padding-top: 0.6rem; }
  .movement-leader-info :global(.tile-leader) { border: 0; padding: 0; }
  .movement-leader-info :global(.combat-estimate) { border: 0; margin-top: 0.4rem; padding-top: 0; }
  .movement-defenders { display: flex; align-items: center; flex-wrap: wrap; gap: 0.3rem 0.75rem; margin-bottom: 0.35rem; }
  .defenders-label { display: inline-flex; align-items: center; gap: 0.3rem; font-size: 11px; color: var(--muted); }
  .movement-defenders :global(.tile-unit-stack) { margin: 0; padding: 0; }

  .movement-terrain { font-size: 12px; }
  .movement-terrain summary { display: flex; align-items: center; gap: 0.4rem; cursor: pointer; }
  .movement-terrain summary span { margin-left: auto; color: var(--muted); text-decoration: underline; }
</style>
