<script lang="ts">
  import { Swords, Ship, Footprints, Landmark, Shield, Skull, Smile, Meh, Frown } from 'lucide-svelte';
  import { cityInfluenceSummary } from './building-owner';
  import { belovedSummary, druidicSummary, explorerTokenSummary } from './map-tokens';
  import BarbarianIcon from './BarbarianIcon.svelte';
  import CityInfluenceBubble from './CityInfluenceBubble.svelte';
  import CityTokenBadge from './CityTokenBadge.svelte';
  import ExplorerTokenBadge from './ExplorerTokenBadge.svelte';
  import OwnershipSymbol from './OwnershipSymbol.svelte';
  import TerrainIcon from './TerrainIcon.svelte';
  import { terrainDisplay } from './terrain-display';
  import { playerColor, playerSymbol } from './types';
  import type { StrategyTile } from './strategy';
  let {
    tile,
    colorBlind,
    playerColors,
    playerSymbols,
  }: { tile: StrategyTile; colorBlind: boolean; playerColors: string[]; playerSymbols: string[] } = $props();
  const terrain = $derived(terrainDisplay(tile.terrain));
</script>

<span class="strategy-terrain" class:important={terrain.prominent}
  ><TerrainIcon
    terrain={tile.terrain}
    size={terrain.prominent ? 30 : 18}
  /></span
>
{#each tile.occupants as occupant}
  {@const bubbleInfluencers =
    occupant.druidicMarker && !occupant.influencers.some((entry) => entry.owner === occupant.druidicMarker!.owner)
      ? [
          ...occupant.influencers,
          {
            owner: occupant.druidicMarker.owner,
            civilization: occupant.druidicMarker.civilization,
            count: 1,
            buildings: [],
          },
        ]
      : occupant.influencers}
  <span class="strategy-owner" style={`--owner:${playerColor(occupant.player.id, colorBlind, playerColors)}`}>
    {#if colorBlind && !['Barbarians', 'Pirates'].includes(occupant.player.civilization)}{@const symbol = playerSymbol(
        occupant.player.id,
        playerSymbols,
      )}<span class="strategy-symbol" data-symbol={symbol}><OwnershipSymbol {symbol} size={13} /></span>{/if}
    {#if occupant.city}<span class="strategy-city"
        >{#if occupant.player.civilization === 'Barbarians'}<BarbarianIcon size={17} />{:else}<Landmark
            size={17}
          />{/if}{occupant.size}{#if occupant.city.city_pieces?.fortress != null}<Shield
            size={16}
          />{/if}{#if occupant.city.mood_state}{@const Mood =
            occupant.city.mood_state === 'Happy'
              ? Smile
              : occupant.city.mood_state === 'Angry'
                ? Frown
                : Meh}<span
            class="city-mood strategy-mood"
            data-mood={occupant.city.mood_state.toLowerCase()}
            title={occupant.city.mood_state}><Mood size={17} aria-hidden="true" /></span
          >{/if}</span
      >{/if}
    {#if bubbleInfluencers.length}
      <span
        class="strategy-influence-bubble"
        title={[cityInfluenceSummary(occupant.influencers), druidicSummary(occupant.druidicMarker)]
          .filter(Boolean)
          .join(' · ')}
      >
        <CityInfluenceBubble
          influencers={bubbleInfluencers}
          {colorBlind}
          {playerColors}
          {playerSymbols}
          compact
        />
      </span>
    {/if}
    {#if occupant.protection > 0}
      <span class="strategy-protection-badge" title={belovedSummary(occupant.protection)}>
        <CityTokenBadge count={occupant.protection} compact />
      </span>
    {/if}
    {#if occupant.army || occupant.ships || occupant.settlers}<span class="strategy-forces">
        {#if occupant.army - occupant.aboard > 0}<span
            >{#if occupant.player.civilization === 'Barbarians'}<BarbarianIcon size={18} />{:else}<Swords
                size={18}
              />{/if}<b>{occupant.army - occupant.aboard}</b></span
          >{/if}
        {#if occupant.ships}<span
            >{#if occupant.player.civilization === 'Pirates'}<Skull size={18} />{:else}<Ship
                size={18}
              />{/if}<b>{occupant.ships}</b></span
          >{/if}
        {#if occupant.aboard}<span class="strategy-aboard"
            ><Swords size={14} />{occupant.aboard}<small>aboard</small></span
          >{/if}
        {#if occupant.settlers}<span class="strategy-settlers"
            ><Footprints size={15} />{occupant.settlers}</span
          >{/if}
      </span>{/if}
  </span>
{/each}
{#if tile.explorerTokens.length}
  <span class="strategy-explorer-badge" title={explorerTokenSummary(tile.explorerTokens)}>
    <ExplorerTokenBadge
      tokens={tile.explorerTokens}
      {colorBlind}
      {playerColors}
      {playerSymbols}
      compact
    />
  </span>
{/if}
