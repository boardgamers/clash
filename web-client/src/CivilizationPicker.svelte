<script lang="ts">
  import { MediaQuery } from 'svelte/reactivity';
  import { ArrowRight, Crown, GraduationCap, Check, Pencil, X, MessageCircle } from 'lucide-svelte';
  import CivilizationEmblem from './CivilizationEmblem.svelte';
  import ResourceText from './ResourceText.svelte';
  import type { Controller } from './controller';
  let { controller }: { controller: Controller } = $props();
  const session = $derived(controller.session);
  const civilizations = $derived($session.view?.civilizations ?? []);
  const draft = $derived($session.view?.civilizationDraft);
  let selected = $state('');
  let editing = $state(false);
  let tab = $state<'advances' | 'leaders'>('advances');
  const civilization = $derived(civilizations.find((c) => c.name === selected) ?? civilizations[0]);
  const wide = new MediaQuery('(min-width: 1100px)');
  let dialog: HTMLDialogElement;
  $effect(() => {
    if (!dialog) return;
    if ($session.activityOpen && !wide.current) dialog.close();
    else if (!dialog.open) dialog.show();
  });
</script>

<dialog
  class="field-guide civilization-picker"
  aria-labelledby="civilization-title"
  bind:this={dialog}
  oncancel={(e) => e.preventDefault()}
>
  <header class="civilization-header">
    <h2 id="civilization-title">{draft ? 'Choose your civilization' : 'Choose civilization'}</h2>
    <button class="draft-chat" onclick={() => controller.openChat()}>
      <MessageCircle size={18} />Chat{#if !controller.usesPlatformChat($session) && $session.unread}<span class="unread">{$session.unread}</span>{/if}
    </button>
  </header>
  <div class="civilization-body">
    {#if draft}
      <p class="draft-intro">
        {`Choose 1 of ${draft.offerCount ?? 3}. Each player has a different set. Choices reveal together, then the map is set up.`}
      </p>
      <div class="draft-status" aria-label="Civilization choices" aria-live="polite">
        {#each $session.view?.players ?? [] as player}
          <span class:ready={draft.ready[player.index]}>
            {#if draft.ready[player.index]}<Check size={14} />{:else}<span
                class="draft-pending"
                aria-hidden="true"
              ></span>{/if}
            {#if player.team}<b class="draft-team-tag" data-team={player.team}>Team {player.team}</b>{/if}
            {player.index === $session.seat ? 'You' : player.name} · {draft.ready[player.index]
              ? 'Submitted'
              : 'Choosing'}
          </span>
        {/each}
      </div>
    {/if}
    {#if draft?.waiting && !editing}
      <div class="draft-waiting" role="status">
        {#if draft.chosen}<CivilizationEmblem civilization={draft.chosen} size={40} />
          <h3>{draft.chosen} submitted</h3>{/if}
        <p>
          {draft.chosen
            ? 'Your choice is hidden. Waiting for the other players.'
            : 'Players are choosing privately.'}
        </p>
        {#if draft.chosen && civilizations.length}
          <button
            aria-label="Change choice"
            title="Change choice"
            disabled={$session.pending}
            onclick={() => {
              selected = draft.chosen!;
              editing = true;
            }}><Pencil size={18} aria-hidden="true" /></button
          >
        {/if}
      </div>
    {:else}
      <div class="faction-choices" role="group" aria-label="Available civilizations">
        {#each civilizations as option}
          <button
            class:selected={civilization?.name === option.name}
            aria-pressed={civilization?.name === option.name}
            onclick={() => (selected = option.name)}
          >
            <CivilizationEmblem civilization={option.name} />{option.name}
          </button>
        {/each}
      </div>
      {#if civilization}
        <div class="faction-tabs" role="tablist" aria-label={`${civilization.name} details`}>
          <button
            role="tab"
            aria-selected={tab === 'advances'}
            class:selected={tab === 'advances'}
            onclick={() => (tab = 'advances')}><GraduationCap size={17} />Advances</button
          >
          <button
            role="tab"
            aria-selected={tab === 'leaders'}
            class:selected={tab === 'leaders'}
            onclick={() => (tab = 'leaders')}><Crown size={17} />Leaders</button
          >
        </div>
        <div
          class="faction-details"
          role="tabpanel"
          aria-label={tab === 'advances' ? 'Civilization advances' : 'Leaders'}
        >
          {#if tab === 'advances'}
            {#each civilization.advances as advance}
              <article>
                <h3>{advance.name}</h3>
                <small>Unlocks with {advance.requirement}</small>
                <p><ResourceText text={advance.description} /></p>
              </article>
            {/each}
          {:else}
            {#each civilization.leaders as leader}
              <article>
                <h3><Crown size={17} />{leader.name}</h3>
                {#each leader.abilities as ability}<p>
                    <strong>{ability.name}</strong><br /><ResourceText text={ability.description} />
                  </p>{/each}
              </article>
            {/each}
          {/if}
        </div>
      {/if}
    {/if}
  </div>
  {#if !(draft?.waiting && !editing) && civilization}
    <footer>
      {#if editing}<button aria-label="Cancel" title="Cancel" onclick={() => (editing = false)}
          ><X size={18} aria-hidden="true" /></button
        >{/if}
      {#if draft}<small>Hidden until everyone is ready</small>{/if}
      {#key civilization.name}
        <button
          class="primary"
          aria-label={draft ? `Submit ${civilization.name}` : `Play as ${civilization.name}`}
          title={draft ? `Submit ${civilization.name}` : `Play as ${civilization.name}`}
          disabled={$session.pending}
          onclick={() => {
            controller.submit(civilization.action);
            editing = false;
          }}
          >{#if draft}<Check size={18} aria-hidden="true" />{:else}Play as {civilization.name}<ArrowRight
              size={17}
            />{/if}</button
        >
      {/key}
    </footer>
  {/if}
  {#if $session.error}<p class="inline-error" role="alert">{$session.error}</p>{/if}
</dialog>
