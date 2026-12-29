<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { CardEvent } from './types';
  import CardBand from './CardBand.svelte';
  let { event, label, children }: { event?: CardEvent | null; label?: string; children: Snippet } = $props();
</script>

<article class="play-card illustrated-card" class:person={!!event} aria-label={label}>
  <CardBand {event} />
  <div class="card-face-body">{@render children()}</div>
</article>

<style>
  .play-card.illustrated-card { padding: 0; margin: 0 0 16px; border: 1px solid var(--line); border-radius: 12px; overflow: hidden; background: linear-gradient(145deg, var(--paper), var(--paper2)); box-shadow: 0 3px 12px #0000000a; }
  .card-face-body { padding: 18px; }
  .card-face-body :global(h3) { font-family: Georgia, 'Times New Roman', serif; font-size: 19px; line-height: 1.3; letter-spacing: .01em; }
  .card-face-body :global(.card-battle-use) { border-left: 3px solid color-mix(in srgb, #a54f42 60%, var(--gold)); background: color-mix(in srgb, #a54f42 6%, var(--paper2)); }
  .card-face-body :global(.card-battle-use h4) { font-family: Georgia, 'Times New Roman', serif; font-size: 16px; }
  .card-face-body :global(p) { line-height: 1.65; }
  .person .card-face-body { background: linear-gradient(125deg, color-mix(in srgb, var(--gold) 8%, transparent), transparent); }
  @media (max-width: 600px) { .card-face-body { padding: 14px; } .card-face-body :global(.play-card-header) { flex-wrap: wrap; } .card-face-body :global(.play-card-header h3) { flex-basis: 60%; } }
</style>
