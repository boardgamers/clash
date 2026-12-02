<script lang="ts">
  import { Compass } from 'lucide-svelte';
  import OwnershipSymbol from './OwnershipSymbol.svelte';
  import { emblemInkColor } from './building-owner';
  import type { MapTokenOwner } from './map-tokens';
  import { playerColor, playerSymbol } from './types';

  let {
    tokens,
    colorBlind = false,
    playerColors = [],
    playerSymbols = [],
    compact = false,
  }: {
    tokens: readonly MapTokenOwner[];
    colorBlind?: boolean;
    playerColors?: readonly string[];
    playerSymbols?: readonly string[];
    compact?: boolean;
  } = $props();
</script>

<span class="explorer-medallions" class:compact aria-hidden="true">
  {#each tokens as token (token.owner)}
    {@const bg = playerColor(token.owner, colorBlind, playerColors)}
    {@const ink = emblemInkColor(bg)}
    <span class="explorer-medallion" style={`--medallion-bg:${bg};--medallion-ink:${ink}`}>
      <Compass size={compact ? 12 : 14} strokeWidth={2.2} />
      {#if colorBlind && !['Barbarians', 'Pirates'].includes(token.civilization)}
        {@const symbol = playerSymbol(token.owner, playerSymbols)}
        <span class="influence-symbol" data-symbol={symbol}>
          <OwnershipSymbol {symbol} size={compact ? 6 : 8} />
        </span>
      {/if}
    </span>
  {/each}
</span>
