<script lang="ts">
  import { X, Sparkles, Zap, ArrowLeft, MapPin } from 'lucide-svelte';
  import { activeCityAbility, groupAbilities, abilityReason, leaderModifierAbilities } from './abilities';
  import CityFacts from './CityFacts.svelte';
  import InfluencePicker from './InfluencePicker.svelte';
  import { activeInfluence } from './influence';
  import type { Controller } from './controller';
  import ResourceText from './ResourceText.svelte';
  import ResourceAmount from './ResourceAmount.svelte';
  import ActivationStatus from './ActivationStatus.svelte';
  let {
    controller,
    onHighlight,
  }: { controller: Controller; onHighlight: (position: string | null) => void } = $props();
  const session = $derived(controller.panelSession);
  const drafts = $derived($session.view && controller.shogunateDraftOffers());
  const modifierAbilities = $derived(leaderModifierAbilities($session));
  const groups = $derived(
    groupAbilities([
      ...($session.view?.specialActions ?? []),
      ...($session.availableOnly ? [] : ($session.view?.unavailableSpecialActions ?? [])),
    ]),
  );
  const active = $derived(activeCityAbility($session));
  const influence = $derived(activeInfluence($session));
  const selected = $derived(active?.offers.find((offer) => offer.position === $session.abilityCity));
  const selectedCity = $derived($session.view?.cities.find((city) => city.position === selected?.position));
</script>

<section
  class="action-panel floating-panel abilities-panel"
  class:board-ability={!!active || !!influence}
  class:selection-tray={!!active || !!influence}
  class:influence-mode={!!influence}
  aria-label={$session.influenceMode ? 'Cultural influence' : 'Abilities'}
>
  {#if influence}
    <InfluencePicker {controller} {onHighlight} />
  {:else if active}
    <header class="movement-heading">
      <button
        class="icon-button"
        aria-label="Back to abilities"
        onclick={() => controller.patch({ abilityChoice: null, abilityCity: null })}
        ><ArrowLeft size={17} /></button
      >
      <h2><Sparkles size={18} />{active.offer.name}</h2>
      <button
        class="icon-button close-movement"
        data-panel-close aria-label="Close abilities"
        onclick={() => controller.patch({ abilitiesOpen: false })}><X size={18} /></button
      >
    </header>
    <p class="decision-description"><ResourceText text={active.offer.description} /></p>
    <div class="ability-map-confirm">
      {#if selectedCity}<span class="ability-selected-city"
          ><MapPin size={15} />Selected city <CityFacts
            size={selectedCity.size}
            mood={selectedCity.mood}
          /></span
        >
      {:else}<span class="movement-hint">Choose a highlighted city.</span>{/if}
      <button
        class="primary"
        disabled={!!$session.inspection || !!$session.playback || !selected || $session.pending}
        onclick={() => selected?.action && controller.submit(selected.action, selected.cost)}
      >
        Use {active.offer.name}
        {#if selected?.cost && Object.values(selected.cost).some(Boolean)}<ResourceAmount
            pile={selected.cost}
            compact
          />{/if}
        {#if active.offer.free}<small>Free action</small>{:else if active.offer.free === false}<span
            class="ability-cost"><Zap size={14} />1</span
          >{/if}
      </button>
    </div>
    {#if selected?.activatesCity && selectedCity && selectedCity.activations > 0}<ActivationStatus
        city={selectedCity}
        warning
      />{/if}
  {:else}
    <button
      class="icon-button close-action"
      data-panel-close aria-label="Close abilities"
      onclick={() => controller.patch({ abilitiesOpen: false })}><X size={18} /></button
    >
    <h2><Sparkles size={21} />Abilities</h2>
    {#if !groups.length && !modifierAbilities.length && !drafts?.length}<p class="settler-empty">No abilities available.</p>{/if}
    {#each modifierAbilities as mod}
      <article class="ability-offer">
        <h3>{mod.name}</h3>
        <p><ResourceText text={mod.description} /></p>
        <button
          class="primary wide"
          disabled={!!$session.inspection || !!$session.playback || $session.pending}
          onclick={() =>
            mod.kind === 'collect'
              ? controller.beginCollect(mod.city, true, mod.variant)
              : controller.beginHappiness(mod.city, true, mod.variantIndex)}
          >{`Use ${mod.name}`}
          <span class="ability-cost">
            {#if mod.cost && Object.values(mod.cost).some(Boolean)}<ResourceAmount
                pile={mod.cost}
                compact
              />{/if}
            {#if mod.free}<small>Free action</small>{:else}<Zap size={14} />1{/if}
          </span></button
        >
      </article>
    {/each}
    {#each groups as group}
      {@const action = group.offer}
      {@const city = $session.view?.cities.find((c) => c.position === action.activatesCity)}
      <article class="ability-offer" class:unavailable={!!action.reason}>
        <h3>{action.name}</h3>
        <p><ResourceText text={action.description} /></p>
        {#if action.reason}<p class="settler-empty">{abilityReason(action.reason)}</p>{/if}
        {#if city && city.activations > 0}<ActivationStatus {city} warning />{/if}
        <button
          class="primary wide"
          disabled={!!$session.inspection || !!action.reason || !!$session.playback || $session.pending}
          onclick={() =>
            action.position
              ? controller.chooseAbility(group.key)
              : action.action && controller.submit(action.action, action.cost)}
          >{action.position ? 'Choose city' : `Use ${action.name}`}
          <span class="ability-cost">
            {#if action.cost && Object.values(action.cost).some(Boolean)}<ResourceAmount
                pile={action.cost}
                compact
              />{/if}
            {#if action.activatesCity}<small>+ research</small>{/if}
            {#if action.free}<small>Free action</small>{:else if action.free === false}<Zap size={14} />1{/if}
          </span></button
        >
      </article>{/each}
    {#if drafts?.length}
      <article class="ability-card">
        <h3>Shogunate · Draft an action card</h3>
        <p>
          Once per turn, use Draft to recruit an action card. Spends 1 action and activates the city. Separate
          from Shogunate's free card-play allowance.
        </p>
        <div class="decision-options">
          {#each drafts as offer}<button onclick={() => controller.beginShogunateDraft(offer.position)}>
              Draft in {offer.position}<ResourceAmount pile={offer.payment} compact />
            </button>{/each}
        </div>
      </article>
    {/if}
  {/if}
  {#if $session.error}<p class="inline-error" role="alert">{$session.error}</p>{/if}
</section>
