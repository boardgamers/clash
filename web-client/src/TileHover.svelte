<script lang="ts">
  import { buildingInfo } from './city';
  import type { Readable } from 'svelte/store';
  import { Skull, Landmark, Star, Ban, Shield, Drama, Compass } from 'lucide-svelte';
  import type { TileHoverData } from './tile-hover';
  import { playerColor, playerSymbol } from './types';
  import { terrainInfo } from './terrain';
  import TerrainIcon from './TerrainIcon.svelte';
  import UnitIcon from './UnitIcon.svelte';
  import CivilizationEmblem from './CivilizationEmblem.svelte';
  let { data }: { data: Readable<TileHoverData | null> } = $props();
</script>

{#if $data}
  {#if $data.city}
    <strong class="tile-hover-city"
      ><Landmark size={15} />{#if $data.colorBlind}{playerSymbol($data.city.owner, $data.playerSymbols)}
      {/if}{$data.city.civilization} city<small class="tile-coordinate">{$data.position}</small><small
        >{$data.city.mood}</small
      ></strong
    >
  {:else}<strong class="tile-hover-terrain"
      ><TerrainIcon terrain={$data.terrain} size={15} />{terrainInfo($data.terrain).label}<small
        class="tile-coordinate">{$data.position}</small
      ></strong
    >{/if}
  {#if $data.city && terrainInfo($data.terrain).exhausted}
    <strong class="tile-hover-terrain"
      ><TerrainIcon terrain={$data.terrain} size={15} />{terrainInfo($data.terrain).label}</strong
    >
  {/if}
  {#if $data.city}
    <div class="tile-hover-buildings">
      {#each $data.city.buildings as { name, civilization }}
        {@const Icon = buildingInfo[name]?.icon ?? Landmark}
        <span
          ><Icon size={14} />{name}{#if civilization}
            · {civilization}{/if}</span
        >
      {/each}
      {#each $data.city.wonders as name}<span><Star size={14} />{name}</span>{/each}
    </div>
    {#if $data.city.protection > 0}
      <div class="tile-hover-token">
        <Drama size={14} /> Beloved · {$data.city.protection} culture to attack
      </div>
    {/if}
    {#if $data.city.druidicMarker}
      <div class="tile-hover-token">
        <Shield size={14} />
        {$data.city.druidicMarker.civilization} · Druidic Influence · 1 VP
      </div>
    {/if}
  {/if}
  {#each $data.explorerTokens as token}
    <div class="tile-hover-token">
      <Compass size={14} /><span>{token.civilization}</span><span>·</span><span>Explorer Token</span>
    </div>
  {/each}
  {#if $data.pirateBlockade}
    <div class="tile-hover-blockade">
      <strong><Ban size={15} />Pirate blockade</strong>
      <small>No collection or Trade Routes on this sea tile.</small>
    </div>
  {/if}
  {#each $data.stacks as { player, groups }}
    <div
      class="tile-hover-owner"
      style={`--owner:${playerColor(player.id, $data.colorBlind, $data.playerColors)}`}
    >
      {#if player.id !== $data.city?.owner}<strong
          ><CivilizationEmblem
            civilization={player.civilization}
            size={15}
          />{#if $data.colorBlind}{playerSymbol(player.id, $data.playerSymbols)}
          {/if}{player.civilization}</strong
        >{/if}
      {#each [false, true] as aboard}
        {@const visible = groups.filter((group) => group.aboard === aboard)}
        {#if visible.length}
          <div class="tile-hover-units">
            {#if aboard}<small>Aboard</small>{/if}
            {#each visible as group}
              <span
                >{#if group.pirate}<Skull size={15} />{:else}<UnitIcon type={group.type} size={15} />{/if}<b
                  >{group.count}</b
                >
                {group.name}</span
              >
            {/each}
          </div>
        {/if}
      {/each}
    </div>
  {:else}{#if $data.terrain !== 'Unexplored'}<small class="tile-hover-empty">No units</small>{/if}{/each}
{/if}
