<script lang="ts">
  import {
    X,
    Wheat,
    Hammer,
    Users,
    Smile,
    Footprints,
    ArrowRight,
    Shield,
    Compass,
    LogOut,
    Mountain,
  } from 'lucide-svelte';
  import type { Controller } from './controller';
  import { canMoveOnMap } from './map-actions';
  import { explorerTokensAt } from './map-tokens';
  import { terrainInfo } from './terrain';
  import TerrainIcon from './TerrainIcon.svelte';
  import TerrainRules from './TerrainRules.svelte';
  import UnitIcon from './UnitIcon.svelte';
  import TileUnits from './TileUnits.svelte';
  import PirateDetails from './PirateDetails.svelte';
  import BarbarianDetails from './BarbarianDetails.svelte';
  import CityFacts from './CityFacts.svelte';
  import ActivationStatus from './ActivationStatus.svelte';
  import CityBuildings from './CityBuildings.svelte';
  import LeaderDetails from './LeaderDetails.svelte';
  import FoundCityAction from './FoundCityAction.svelte';
  let {
    controller,
    onHighlight,
  }: { controller: Controller; onHighlight: (position: string | null) => void } = $props();
  const session = $derived(controller.session);
  const position = $derived($session.focus!);
  const terrain = $derived($session.game?.map.tiles.find(([p]) => p === position)?.[1]);
  const owner = $derived($session.view?.players.find((p) => p.cities.some((c) => c.position === position)));
  const city = $derived(owner?.cities.find((c) => c.position === position));
  const publicOwner = $derived(
    $session.game?.players.find((p) => p.cities?.some((c) => c.position === position)),
  );
  const publicCity = $derived(publicOwner?.cities?.find((c) => c.position === position));
  const ownCity = $derived($session.view?.cities.find((c) => c.position === position));
  const explorerTokens = $derived(explorerTokensAt($session.game?.players ?? [], position));
  const cityMountainStop = $derived(ownCity?.size === 1 && !!publicCity?.nomad_mountain);
  const ownUnits = $derived($session.view?.units?.filter((u) => u.position === position) ?? []);
  const settler = $derived($session.view?.settlers.find((u) => u.position === position));
  const raided = $derived($session.tradeRoutes && $session.mode === 'overview' &&
    $session.view?.tradeRoutes?.find(p => p.player === ($session.tradeRoutePlayer ?? $session.seat ?? $session.view?.activePlayer))
      ?.raidedSettlers?.some(source => source.position === position));
  const canMove = $derived(canMoveOnMap($session.view, $session.game));
  const origins = $derived.by(() => {
    // Recompute when the filtered game state changes, never from hidden state.
    $session.view;
    return controller.moveOrigins(position);
  });
  const collectors = $derived(
    $session.view?.canPlay
      ? $session.view.cities.filter(
          (c) => !c.reason && c.choices.some((choice) => choice.position === position),
        )
      : [],
  );
  function close() {
    onHighlight(null);
    controller.patch({ tilePanel: false });
  }
</script>

{#if terrain}
  <section class="board-context" aria-label={`Tile ${position} actions`}>
    <header>
      <TerrainIcon {terrain} size={21} />
      <strong
        >{owner || publicOwner
          ? `${(owner ?? publicOwner)!.civilization} city`
          : terrainInfo(terrain).label}</strong
      >
      <small class="tile-coordinate">{position}</small>
      {#if city}<CityFacts size={city.size} mood={city.mood} />{/if}
      <button class="icon-button" data-panel-close aria-label="Close tile actions" onclick={close}><X size={18} /></button>
    </header>
    <TerrainRules {terrain} showHeading={!!(owner || publicOwner)} />
    {#if publicCity && publicOwner}<CityBuildings
        city={publicCity}
        owner={publicOwner.id}
        players={$session.game?.players ?? []}
        wonders={$session.view?.builtWonders}
      />{/if}
    {#if city?.protection}<p
        class="city-rule"
        title="Beloved: an attacking player pays these culture tokens before entering. The protection is then removed."
      >
        <Shield size={16} /> Beloved · {city.protection} culture to attack
      </p>{/if}
    {#if city?.independentPort}<p class="city-rule">
        City Independence · Port 1½ VP · Protected from influence
      </p>{/if}
    {#if city?.influenceMarker != null}<p class="city-rule">
        <Shield size={16} />
        {$session.view?.players.find((p) => p.index === city?.influenceMarker)?.civilization} · Druidic Influence
        · 1 VP
      </p>{/if}
    {#each explorerTokens as token}<p class="city-rule">
        <Compass size={16} /><span>{token.civilization}</span><span>·</span><span>Explorer Token</span>
      </p>{/each}
    {#if ownCity}
      <div class="tile-city-actions" aria-label={`City ${position} actions`}>
        <button
          disabled={!!ownCity.reason || !$session.view?.canPlay || $session.pending}
          title={ownCity.reason ?? 'Collect resources · 1 action'}
          onclick={() => controller.beginCollect(position)}><Wheat size={19} />Collect</button
        >
        {#if $session.view?.nomadCities?.includes(position) || cityMountainStop}<button
            disabled={cityMountainStop || $session.pending}
            aria-describedby={cityMountainStop ? 'city-mountain-stop' : undefined}
            onclick={() => controller.openNomadCity(position)}><Footprints size={19} />Move city</button
          >{/if}
        <button onclick={() => controller.openCities(position, 'build')}><Hammer size={19} />Construct</button>
        <button onclick={() => controller.openCities(position, 'recruit')}><Users size={19} />Recruit</button>
        <button onclick={() => controller.openCities(position, 'happiness')}
          ><Smile size={19} />Happiness</button
        >
      </div>
      {#if cityMountainStop}<p id="city-mountain-stop" class="city-movement-note" role="note">
          <Mountain size={18} aria-hidden="true" />
          <span>This city entered mountains this turn and cannot move again until next turn.</span>
        </p>{/if}
      {#if ownCity.activations > 0}<ActivationStatus city={ownCity} warning />{/if}
    {/if}
    {#if ownUnits.length && canMove}
      <div class="tile-unit-actions" role="group" aria-label={`Move units at ${position}`}>
        {#each ownUnits as unit}<button
            aria-label={`${unit.carrier !== null ? 'Disembark' : 'Move'} ${typeof unit.type === 'string' ? unit.type : unit.type.Leader} from ${position}`}
            onclick={() => controller.openUnits([unit.id])}
          >
            <UnitIcon type={unit.type} /><span
              >{unit.carrier !== null ? 'Disembark ' : ''}{typeof unit.type === 'string'
                ? unit.type
                : ($session.view?.players
                    .find((p) => p.index === $session.seat)
                    ?.leaders?.find((l) => l.unit === unit.id)?.name ?? unit.type.Leader)}</span
            >{#if unit.carrier !== null}<LogOut size={16} />{:else}<Footprints size={16} />{/if}
          </button>{/each}
      </div>
    {:else}<TileUnits players={$session.game?.players ?? []} {position} />{/if}
    {#if raided}<p class="city-rule raided-settlers-note"><UnitIcon type="Settler" size={16} />Settlers blocked by Huns’ Raiders</p>{/if}
    {#if settler && !publicCity}<FoundCityAction {controller} {settler} />{/if}
    {#each $session.view?.players ?? [] as player}
      {#each player.leaders?.filter((l) => l.position === position) ?? [] as leader}
        <LeaderDetails
          {leader}
          civilization={player.civilization}
          actions={player.index === $session.seat
            ? [...($session.view?.specialActions ?? []), ...($session.view?.unavailableSpecialActions ?? [])]
            : []}
          pending={$session.pending}
          onUse={(action, payment) => controller.submit(action, payment)}
        />
      {/each}
    {/each}
    {#if $session.game}<PirateDetails game={$session.game} {position} {onHighlight} /><BarbarianDetails
        game={$session.game}
        {position}
      />{/if}
    {#if origins.length}
      <div class="tile-arrivals" role="group" aria-label={`Move to ${position}`}>
        <h3><Footprints size={15} />{terrain === 'Unexplored' ? 'Explore here' : 'Move here'}</h3>
        {#each origins as unit}<button
            aria-label={`${unit.carrier !== null ? 'Disembark' : 'Move'} ${typeof unit.type === 'string' ? unit.type : unit.type.Leader} from ${unit.position} to ${position}`}
            onmouseenter={() => onHighlight(unit.position)}
            onmouseleave={() => onHighlight(null)}
            onfocus={() => onHighlight(unit.position)}
            onblur={() => onHighlight(null)}
            onclick={() => {
              onHighlight(null);
              controller.openUnits([unit.id], position);
            }}
          >
            <UnitIcon type={unit.type} /><span
              >{typeof unit.type === 'string' ? unit.type : unit.type.Leader}</span
            ><ArrowRight size={14} />Move here
          </button>{/each}
      </div>
    {/if}
    {#if !ownCity && collectors.length}<div
        class="tile-harvest"
        role="group"
        aria-label={`Collect at ${position}`}
      >
        <span class="tile-harvest-label"><Wheat size={16} />Collect</span>
        {#each collectors as c}<button
            aria-label={`Collect with ${c.mood.toLowerCase()} city, size ${c.size}, capacity ${c.capacity}`}
            title={`${c.mood} city · Size ${c.size} · Capacity ${c.capacity}`}
            onclick={() => controller.collectFromTile(c.position, position)}
            onmouseenter={() => onHighlight(c.position)}
            onmouseleave={() => onHighlight(null)}
            onfocus={() => onHighlight(c.position)}
            onblur={() => onHighlight(null)}
          >
            <CityFacts size={c.size} mood={c.mood} />
          </button>{/each}
      </div>{/if}
  </section>
{/if}
