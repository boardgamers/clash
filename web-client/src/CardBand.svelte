<script lang="ts">
  import { Layers, ScrollText, Ship, Tent, Footprints, Mountain, Coins } from 'lucide-svelte';
  import type { CardEvent } from './types';
  import { eventPresentation } from './card-presentation';
  let { event, compact = false }: { event?: CardEvent | null; compact?: boolean } = $props();
  const effect = $derived(eventPresentation(event?.baseEffectKind));
  const icons = { ship: Ship, camp: Tent, march: Footprints, land: Mountain, gold: Coins, event: ScrollText };
  const Icon = $derived(event ? icons[effect.icon] : Layers);
</script>

<div class="card-band" class:compact data-tone={event ? effect.tone : 'action'}>
  <span class="card-seal" aria-hidden="true"><Icon size={compact ? 17 : 23} strokeWidth={1.6} /></span>
  <span class="card-band-label">{#if event}<small>Event</small>{effect.label || 'Event rules'}{:else}Action card{/if}</span>
  {#if event}<span class="card-edition" translate="no">{'E' + event.id}</span>{/if}
</div>

<style>
  .card-band { --card-accent: #35657c; display: flex; align-items: center; gap: 10px; padding: 10px 16px; border-bottom: 1px solid var(--line); background: linear-gradient(110deg, color-mix(in srgb, var(--card-accent) 18%, var(--paper)), var(--paper2)); color: var(--ink); }
  .card-band[data-tone='barbarian'] { --card-accent: #aa674b; }
  .card-band[data-tone='land'] { --card-accent: #7c8457; }
  .card-band[data-tone='gold'] { --card-accent: #ba8c36; }
  .card-band[data-tone='neutral'] { --card-accent: #856896; }
  .card-band[data-tone='action'] { --card-accent: #627c68; }
  .card-seal { display: grid; place-items: center; flex: 0 0 auto; width: 38px; height: 38px; border-radius: 50%; border: 1px solid color-mix(in srgb, var(--gold) 70%, var(--line)); background: var(--paper); box-shadow: inset 0 0 0 3px var(--paper2), 0 2px 3px #0001; }
  .card-band-label small { display: block; color: var(--muted); font-size: 9px; font-weight: 500; margin-bottom: 2px; }
  .card-band-label { font-size: 11px; font-weight: 700; letter-spacing: .07em; text-transform: uppercase; line-height: 1.4; overflow-wrap: anywhere; }
  .card-edition { margin-left: auto; font-size: 11px; color: var(--muted); font-variant-numeric: tabular-nums; white-space: nowrap; }
  .compact { padding: 6px 10px; gap: 8px; }
  .compact .card-seal { width: 28px; height: 28px; }
</style>
