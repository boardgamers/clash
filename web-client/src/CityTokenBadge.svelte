<script lang="ts">
  import { Shield, Drama } from 'lucide-svelte';

  let {
    count,
    compact = false,
  }: {
    count: number;
    compact?: boolean;
  } = $props();
</script>

<span class="beloved-token-content" class:compact aria-hidden="true">
  <Shield size={compact ? 11 : 12} strokeWidth={2.3} />
  <Drama size={compact ? 11 : 12} strokeWidth={2.2} />
  <b>{count}</b>
</span>
