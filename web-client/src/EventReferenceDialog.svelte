<script lang="ts">
  import { X } from 'lucide-svelte';
  import CardFace from './CardFace.svelte';
  import { printedCardName } from './card-names';
  import type { EventInfo } from './types';
  import ResourceText from './ResourceText.svelte';
  let { event, onClose }: { event: EventInfo; onClose: () => void } = $props();
  function show(node: HTMLDialogElement) {
    node.showModal();
  }
</script>

<dialog
  class="field-guide"
  aria-label={`${printedCardName(event.name)} rules`}
  use:show
  onclose={onClose}
  onclick={(e) => {
    if (e.target === e.currentTarget) onClose();
  }}
  onkeydown={(e) => {
    if (e.key === 'Escape') onClose();
  }}
>
  <button class="close-guide icon-button" data-panel-close aria-label="Close card rules" onclick={onClose}
    ><X size={20} /></button
  >
  <CardFace event={event}>
    <h2>{printedCardName(event.name)}</h2>
    {#each event.rules as rule}<p><ResourceText text={rule} /></p>{/each}
  </CardFace>
</dialog>
