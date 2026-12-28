<script lang="ts">
  import { Wheat, Trees, Mountain, Lightbulb, Coins, Smile, Drama, Link, GraduationCap } from 'lucide-svelte';
  import type { ResourceMarker } from './resource-playback';
  import { resourceNames } from './types';
  let {
    markers,
    advances = [],
    animate,
    transient,
    civilization,
  }: {
    markers: ResourceMarker[];
    advances?: string[];
    animate: boolean;
    transient: boolean;
    civilization: string;
  } = $props();
  const resources = $derived(markers.map((m) => `${m.amount} ${resourceNames[m.resource].toLowerCase()}`).join(', '));
  const summary = $derived([advances.join(', '), resources].filter(Boolean).join(' · '));
  const position = $derived(markers[0]?.position);
  const icons = {
    food: Wheat,
    wood: Trees,
    ore: Mountain,
    ideas: Lightbulb,
    gold: Coins,
    mood_tokens: Smile,
    culture_tokens: Drama,
    captives: Link,
  };
</script>

<div
  class="resource-gain-badge"
  class:global-gain={!position}
  class:rise={animate}
  class:transient
  role="img"
  aria-label={position
    ? `${civilization}: gained ${summary} at ${position}`
    : `${civilization}: gained ${summary}`}
>
  {#if !position}<span class="gain-civilization">{civilization}</span>{/if}
  {#each advances as advance}
    <span class="gain advance-gain"
      ><GraduationCap size={17} strokeWidth={1.8} aria-hidden="true" /><b>{advance}</b></span
    >
  {/each}
  {#each markers as marker}
    {@const Icon = icons[marker.resource]}
    <span class="gain {marker.resource}"
      ><b>+{marker.amount}</b><Icon size={20} strokeWidth={1.8} aria-hidden="true" /></span
    >
  {/each}
</div>
