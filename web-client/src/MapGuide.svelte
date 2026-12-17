<script lang="ts">
  import type { Snippet } from 'svelte';
  import { ChevronDown, X } from 'lucide-svelte';
  import { positionMapGuide } from './strategy-key';
  let { title, children, onClose }: { title: string; children: Snippet; onClose: () => void } = $props();
</script>

<details open class="map-tooltip pirate-spawn-key collapsible-map-guide" use:positionMapGuide>
  <summary><strong>{title}</strong><span class="map-guide-actions"><ChevronDown size={18} /><button
    type="button" class="map-guide-close" aria-label="Close field guide" title="Close field guide"
    onclick={(event) => { event.preventDefault(); event.stopPropagation(); onClose(); }}
  ><X size={16} /></button></span></summary>
  {@render children()}
</details>
