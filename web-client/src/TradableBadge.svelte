<script lang="ts">
  import { ArrowRightLeft } from 'lucide-svelte';
</script>

<span class="trade-pill"><ArrowRightLeft size={11} aria-hidden="true" />Tradable</span>

<style>
  .trade-pill {
    display: inline-flex; align-items: center; gap: 4px; flex-shrink: 0;
    font: inherit; font-size: 11px; line-height: 1.25;
    border: 1px solid var(--gold, #b58a45); border-radius: 999px; padding: 3px 9px;
    color: var(--ink); background: color-mix(in srgb, var(--gold, #b58a45) 14%, var(--paper));
  }
</style>
