<script lang="ts">
  import EventReveal from './EventReveal.svelte';
  import { tick, untrack } from 'svelte';
  import {
    X,
    Search,
    Check,
    LockKeyhole,
    ArrowRight,
    Wheat,
    Trees,
    Mountain,
    Lightbulb,
    Coins,
    Smile,
    Drama,
    Link,
    Hammer,
    BookOpen,
    ScrollText,
    Map,
    Layers,
    Info,
    Landmark,
    Zap,
  } from 'lucide-svelte';
  import type { Controller } from './controller';
  import CardReferenceDialog from './CardReferenceDialog.svelte';
  import { printedCardName } from './card-names';
  import type { ActionCard } from './types';
  import ResourceAmount from './ResourceAmount.svelte';
  import ContextualCards from './ContextualCards.svelte';
  import PaymentPicker from './PaymentPicker.svelte';
  import EventMarkers from './EventMarkers.svelte';
  import CivilizationAdvances from './CivilizationAdvances.svelte';
  import CivilizationEmblem from './CivilizationEmblem.svelte';
  import ResourceText from './ResourceText.svelte';
  import {
    resourceNames,
    type Resource,
    type Pile,
    type AdvanceView,
    type PublicAdvance,
    type View,
  } from './types';
  import { buildingInfo } from './city';
  import { manGodAbility, researchOwners, researchFreeHints, aqueductResearch, researchCardHints, researchAbilityHints, wonderResearchHints, type ResearchReference } from './research-links';
  import { actionReason, pileText } from './model';
  import { groupIcons, researchPresentation } from './research';
  import { wonderIcons } from './wonder-icons';
  import { researchDecision } from './decision-controls';
  let {
    controller,
    reference,
    onDismiss,
    desktopOverview = false,
  }: {
    controller: Controller;
    reference?: { target: ResearchReference; view: View };
    onDismiss?: () => void;
    desktopOverview?: boolean;
  } = $props();
  const session = $derived(controller.panelSession);
  const view = $derived(reference?.view ?? $session.view);
  const earlyAdvances = $derived(!reference && !$session.playback
    ? (view?.earlyChoices ?? []).filter((o) => o.key.endsWith('/advance')) : []);
  let earlyKey = $state<string | null>(null);
  const early = $derived(earlyAdvances.find((o) => o.key === earlyKey) ?? earlyAdvances[0]);
  const cancelOnlyEarly = $derived(!!early?.cancelOnly);
  const secondEarly = $derived(early?.key.endsWith('/second/advance') ?? false);
  function queuedAdvance(response: unknown): string | null {
    return (response as { SelectAdvance?: string } | null)?.SelectAdvance ?? null;
  }
  function queuedOfferFor(id: string) {
    return earlyAdvances.find((o) => queuedAdvance(o.selected) === id);
  }
  $effect(() => {
    const key = early?.key;
    const saved = queuedAdvance(early?.selected);
    if (key) untrack(() => selectAdvance(saved));
  });
  const choice = $derived(early && !cancelOnlyEarly ? { name: early.title, description: '', advanceMode: 'free', endOfAge: true } : !reference && !$session.playback && researchDecision(view) ? view!.decision : null);
  const freeResearch = $derived(!!choice && choice.advanceMode === 'free');
  const borrowing = $derived(choice?.advanceMode === 'borrow');
  let query = $state('');
  let category = $state('All');
  let researchedOnly = $state(false);
  let inspectAvailableOnly = $state(false);
  let inspectedAdvance = $state<string | null>(null);
  let selectedCivilization = $state<string | null>(null);
  const availableOnly = $derived(reference ? inspectAvailableOnly : $session.availableOnly);
  const selectedId = $derived(reference ? inspectedAdvance : $session.selectedAdvance);
  function selectAdvance(id: string | null) {
    selectedCivilization = null;
    if (reference) inspectedAdvance = id;
    else controller.patch({ selectedAdvance: id });
  }
  const statusFilter = $derived(researchedOnly ? 'owned' : availableOnly ? 'available' : 'all');
  function setStatusFilter(value: string) {
    researchedOnly = value === 'owned';
    if (!researchedOnly) {
      if (reference) inspectAvailableOnly = value === 'available';
      else controller.setAvailableOnly(value === 'available');
    }
  }
  let chosenPayment = $state<{ advance: string; payment: Pile } | null>(null);
  const samePayment = (a: Pile, b: Pile) =>
    (Object.keys(resourceNames) as Resource[]).every((r) => (a[r] ?? 0) === (b[r] ?? 0));
  function costLabel(advance: AdvanceView) {
    return (advance.costGroups ?? [{ amount: advance.costAmount, resources: advance.costResources }])
      .map((group) =>
        group.amount === 0
          ? 'No resources'
          : `${group.amount} ${group.resources.length > 1 ? 'total: any mix of ' : ''}${group.resources.map((r) => resourceNames[r]).join(', ')}`,
      )
      .join(' or ');
  }
  const resourceIcons = {
    food: Wheat,
    wood: Trees,
    ore: Mountain,
    ideas: Lightbulb,
    gold: Coins,
    mood_tokens: Smile,
    culture_tokens: Drama,
    captives: Link,
  };
  let advances = $derived((view?.advances ?? []).map((advance) => {
    if (!early || cancelOnlyEarly) return advance;
    const option = early.options.find((o) => queuedAdvance(o.response) === advance.id);
    return {
      ...advance,
      action: option ? { QueueChoice: { key: early.key, response: option.response } } : null,
      reason: option ? null : advance.owned ? 'Already researched' : 'Unavailable for this choice',
      triggersEvent: !secondEarly && !!option && !!advance.triggersEvent,
    };
  }).sort((a, b) => a.order - b.order));
  const governmentGroups = ['Democracy', 'Autocracy', 'Theocracy'];
  const currentGovernment = $derived(
    advances.find((a) => a.owned && governmentGroups.includes(a.group))?.group,
  );
  function governmentLocked(group: string) {
    return (
      !!currentGovernment &&
      governmentGroups.includes(group) &&
      group !== currentGovernment &&
      !advances.some((a) => a.group === group && a.action)
    );
  }
  let cardReference = $state<ActionCard | null>(null);
  function cardHints(advance: AdvanceView) {
    return !reference && !choice && !$session.playback ? researchCardHints(view, advance) : [];
  }
  function abilityHints(advance: AdvanceView) {
    // Aqueduct already has its own two-option payment explanation below.
    return !reference && !choice && !$session.playback
      ? researchAbilityHints(view, advance).filter((offer) => offer !== aqueduct(advance)) : [];
  }
  function aqueduct(advance: AdvanceView | undefined) {
    return !reference && !choice ? aqueductResearch(view, advance) : undefined;
  }
  function researchAvailable(advance: AdvanceView) {
    const alternative = aqueduct(advance);
    return !!advance.action || !!(alternative && !alternative.reason) || cardHints(advance).length > 0 || abilityHints(advance).length > 0;
  }
  function unavailableReason(advance: AdvanceView) {
    if (researchAvailable(advance)) return "";
    return !advance.owned && governmentLocked(advance.group)
      ? `Your government is ${currentGovernment}. Switch to ${advance.group} at the end of an age for 1 mood token + 1 culture token. You must meet its prerequisite; your government advances are replaced with the same number from the new government.`
      : actionReason(advance.reason);
  }
  const availableAdvances = $derived(
    advances.filter((a) => (researchedOnly ? a.owned : !availableOnly || researchAvailable(a))),
  );
  let player = $derived(
    view?.players.find(
      (p) =>
        p.index ===
        (reference ? (reference.target.player ?? $session.seat ?? view?.activePlayer) : ($session.inspection?.subject ?? $session.seat)),
    ),
  );
  let civilizationAdvances = $derived(player?.civilizationAdvances ?? []);
  let visibleCivilizationAdvances = $derived(
    category === 'All' || category === 'Civilization'
      ? civilizationAdvances.filter(
          (a) =>
            (researchedOnly
              ? a.owned
              : !availableOnly ||
                (!a.owned &&
                  a.prerequisites.some((p) => availableAdvances.some((advance) => advance.id === p.id)))) &&
            (matches(a) ||
              a.requirement.toLowerCase().includes(query.trim().toLowerCase()) ||
              a.prerequisites.some((p) => p.name.toLowerCase().includes(query.trim().toLowerCase()))),
        )
      : [],
  );
  let groups = $derived([...new Set(advances.map((a) => a.group))]);
  let selected = $derived(availableAdvances.find((a) => a.id === selectedId));
  const selectedIsQueued = $derived(!!early && !!selected && queuedAdvance(early.selected) === selected.id);
  let selectedPayment = $derived(
    selected?.payments.find((p) =>
      samePayment(
        p.payment,
        chosenPayment?.advance === selected.id ? chosenPayment.payment : selected.payment,
      ),
    ) ?? selected?.payments[0],
  );
  let visibleGroups = $derived(
    groups.filter(
      (group) =>
        (category === 'All' || group === category) &&
        (availableAdvances.some((a) => a.group === group && matches(a)) ||
          (category === group && governmentLocked(group) && !researchedOnly)),
    ),
  );
  const selectedAqueduct = $derived(aqueduct(selected));
  const selectedAction = $derived(cancelOnlyEarly ? null : choice ? selected?.action : selectedPayment?.action);
  const researchPlan = $derived(
    !choice && !reference
      ? controller.researchPlan(selectedAction ?? null)
      : { eligible: false, affordable: false },
  );
  const eventImminent = $derived(
    !reference &&
      (selected
        ? !!selected.triggersEvent
        : advances.some((a) => a.triggersEvent) &&
          !advances.some((a) => a.action && !a.triggersEvent)),
  );
  function matches(advance: PublicAdvance) {
    return `${advance.name} ${advance.description} ${researchPresentation(advance).summary}`
      .toLowerCase()
      .includes(query.trim().toLowerCase());
  }
  function close() {
    if (reference) onDismiss?.();
    else if ($session.mode === 'research') controller.patch({ mode: 'overview', selectedAdvance: null });
  }
  async function selectCategory(value: string) {
    category = value;
    selectAdvance(null);
    await tick();
    document.querySelector('.research-tree')?.scrollTo({ top: 0, left: 0 });
  }
  function open(node: HTMLDialogElement) {
    node.showModal();
    return { destroy: () => node.close() };
  }
  async function showCivilizationAdvance(id: string) {
    setStatusFilter('all');
    query = '';
    if (category !== 'All') category = 'Civilization';
    selectAdvance(null);
    selectedCivilization = id;
    await tick();
    document.getElementById(`civilization-${id}`)?.scrollIntoView({
      block: 'nearest',
      behavior: $session.reducedMotion ? 'instant' : 'smooth',
    });
  }
  async function showAdvance(id: string) {
    if (researchedOnly || !advances.find((a) => a.id === id)?.action) setStatusFilter('all');
    query = '';
    if (category !== 'All') category = advances.find((a) => a.id === id)?.group ?? 'All';
    selectAdvance(id);
    await tick();
    document.getElementById(`research-${id}`)?.scrollIntoView({
      block: 'nearest',
      inline: 'nearest',
      behavior: $session.reducedMotion ? 'instant' : 'smooth',
    });
  }
  $effect(() => {
    const target = reference?.target;
    if (target)
      untrack(() => {
        if (target.civilization) void showCivilizationAdvance(target.id);
        else void showAdvance(target.id);
      });
  });
</script>

<dialog
  data-tutorial="research"
  class="research-dialog"
  class:desktop-overview={desktopOverview}
  aria-labelledby="research-title"
  use:open
  onclose={close}
  onclick={(e) => {
    if (e.target === e.currentTarget) close();
  }}
  onkeydown={(e) => {
    if (e.key === 'Escape') close();
  }}
>
  <header class="research-header" class:event-ready={eventImminent}>
    <div>
      <h2 id="research-title">
        {early ? early.title : choice ? (choice.endOfAge ? 'Free advance' : choice.name) : 'Advances'}
        {#if reference && player}<span>· {player.civilization}</span>{/if}
        {#if player}<EventMarkers remaining={player.eventTokens} />{/if}
      </h2>
      {#if !early}<p>
        {choice
          ? choice.description
          : 'Each advance scores ½ point. Branches unlock from their first advance.'}
      </p>
      {:else if earlyAdvances.length > 1}<p>
        {secondEarly
          ? 'Second pass · No event marker. Prerequisites may include your queued first advance.'
          : 'First pass · Uses an event marker.'}
      </p>{/if}
      {#if eventImminent}<p
          class="research-event-notice"
          id="research-event-notice"
          title="This advance uses your last event marker. The event resolves after research bonuses and choices."
        >
          <ScrollText size={14} aria-hidden="true" />Next advance triggers an event
        </p>{/if}
    </div>
    <!-- The dialog focuses its first control; avoid opening the mobile keyboard. -->
    <button class="icon-button" data-panel-close aria-label="Close research" onclick={close}><X size={21} /></button>
    <label class="research-search"
      ><Search size={17} /><input
        aria-label="Search research"
        placeholder="Find an effect or advance…"
        bind:value={query}
      /></label
    >
  </header>
  {#if early && (cancelOnlyEarly || earlyAdvances.length > 1)}
    <div class="early-advance-bar" role="group" aria-label="Queued free advances">
      {#each earlyAdvances as offer (offer.key)}
        {@const savedId = queuedAdvance(offer.selected)}
        {@const savedLabel = offer.options.find((o) => queuedAdvance(o.response) === savedId)?.label}
        <div class="early-slot-pill" class:active={early.key === offer.key} class:queued={!!savedId}>
          <button
            class="early-slot-select"
            aria-pressed={early.key === offer.key}
            disabled={$session.pending}
            onclick={() => { earlyKey = offer.key; if (savedId) void showAdvance(savedId); }}
          >
            {#if savedId}<Check size={13} aria-hidden="true" />{/if}
            <span class="early-slot-kicker">{offer.title}</span>
            {#if savedLabel}<span class="early-slot-sep" aria-hidden="true">·</span><strong>{savedLabel}</strong>{/if}
          </button>
          {#if offer.selected}
            <button
              class="early-slot-clear"
              aria-label={`Clear ${offer.title.toLowerCase()}`}
              title="Clear"
              disabled={$session.pending}
              onclick={() => controller.submit({ QueueChoice: { key: offer.key, response: null } })}
            ><X size={13} /></button>
          {/if}
        </div>
      {/each}
    </div>
  {/if}
  {#if cancelOnlyEarly && early}
    <div class="early-cancel-panel">
      <span><Check size={15} aria-hidden="true" />Queued: {early.options.find((option) => queuedAdvance(option.response) === queuedAdvance(early.selected))?.label}</span>
      <button
        class="secondary"
        disabled={$session.pending}
        onclick={() => controller.submit({ QueueChoice: { key: early.key, response: null } })}
      >Cancel queued choice</button>
    </div>
  {/if}
  {#if !choice && !reference && !$session.playback}<ContextualCards {controller} context="research" />{/if}
  <nav class="research-filters" aria-label="Research categories">
    <select
      class="research-status-filter"
      aria-label="Filter advances"
      value={statusFilter}
      onchange={(event) => setStatusFilter(event.currentTarget.value)}
    >
      <option value="available" disabled={!!$session.inspection}>Available</option><option value="all">All</option><option value="owned"
        >Researched</option
      >
    </select>
    <button class:active={category === 'All'} onclick={() => selectCategory('All')}>All advances</button>
    {#if player && civilizationAdvances.length}<button
        class:active={category === 'Civilization'}
        onclick={() => selectCategory('Civilization')}
        ><CivilizationEmblem civilization={player.civilization} size={16} />{player.civilization}</button
      >{/if}
    {#each groups as group}{@const Icon = groupIcons[group] ?? BookOpen}<button
        class:active={category === group}
        onclick={() => selectCategory(group)}><Icon size={15} />{group}</button
      >{/each}
  </nav>
  <div class="research-tree" class:civilization-only={category === 'Civilization'} aria-label="Advances">
    {#if player && visibleCivilizationAdvances.length}
      <CivilizationAdvances
        civilization={player.civilization}
        advances={visibleCivilizationAdvances}
        onPrerequisite={showAdvance}
        selected={selectedCivilization}
      />
    {/if}
    {#each visibleGroups as group}{@const GroupIcon = groupIcons[group] ?? BookOpen}
      {@const lockedGovernment = governmentLocked(group)}
      <section class="research-branch" class:government-locked={lockedGovernment} aria-label={group}>
        <h3>
          <GroupIcon size={18} />{group}
          {#if group === currentGovernment}<span class="government-label"
              ><Check size={12} />Current government</span
            >
          {:else if lockedGovernment}<LockKeyhole size={13} aria-label="Government unavailable" />{/if}
        </h3>
        {#if group === currentGovernment && !reference && !$session.playback}<label class="keep-government"><input type="checkbox" checked={$session.keepGovernment} disabled={!!$session.inspection || $session.pending} onchange={e => controller.setKeepGovernment(e.currentTarget.checked)} />Always keep this government</label>{/if}
        {#each (view?.actionCards ?? []).filter(card => card.name === 'Synergies' && advances.some(a => a.group === group && cardHints(a).includes(card))) as card}
          <div class="research-card-hint">
            <button class="research-advance-link" disabled={$session.pending}
              onclick={() => controller.playContextualCard(card.id, 'research')}>
              <Layers size={13} /><span>Use {printedCardName(card.name)} <span>· 2 advances · normal resource costs</span></span>
            </button>
            <button class="icon-button" aria-label={`Details of ${printedCardName(card.name)}`} onclick={() => cardReference = card}><Info size={15} /></button>
          </div>
        {/each}
        {#if governmentGroups.includes(group)}<p class="government-rule">
            {#if lockedGovernment}
              <span class="government-switch"
                >Switch at end of age · <ResourceAmount pile={{ mood_tokens: 1, culture_tokens: 1 }} /></span
              >
            {:else if !currentGovernment}You can switch at the end of an age.{/if}
          </p>{/if}
        {#if lockedGovernment && statusFilter === 'available'}<button
            class="show-all-options"
            onclick={() => setStatusFilter('all')}>Show advances</button
          >{/if}
        {#each availableAdvances.filter((a) => a.group === group) as advance, index}{@const presentation =
            researchPresentation(advance)}{@const Icon = presentation.icon}{@const parent = advances.find(
            (a) => a.id === advance.required,
          )}
          {@const warnsEvent = !reference && !!advance.action && !!advance.triggersEvent}
          {@const granted = manGodAbility(advance, player?.advances)}
          {@const queuedOffer = queuedOfferFor(advance.id)}
          <article
            id={`research-${advance.id}`}
            class="research-node"
            class:child={statusFilter === 'all' && index > 0}
            class:owned={advance.owned}
            class:queued={!!queuedOffer}
            class:ability-granted={granted}
            class:available={researchAvailable(advance)}
            class:choice-available={!!choice && !!advance.action}
            class:choice-unavailable={!!choice && !advance.action && !advance.owned}
            class:selected={selected?.id === advance.id}
            class:search-muted={!!query.trim() && !matches(advance)}
          >
            <button
              class="research-pick"
              aria-label={`${advance.name}: ${presentation.summary}`}
              aria-pressed={selected?.id === advance.id}
              aria-describedby={[warnsEvent ? `research-${advance.id}-event` : '', granted ? `research-${advance.id}-granted` : ''].filter(Boolean).join(' ') || undefined}
              title={advance.description}
              onclick={() => selectAdvance(advance.id)}
            >
              <span class="research-node-title"
                ><span class="advance-pictogram"><Icon size={21} /></span><strong>{advance.name}</strong
                >{#if advance.owned}<Check
                    size={16}
                    aria-label="Researched"
                  />{:else if !choice && !researchAvailable(advance) && (lockedGovernment || actionReason(advance.reason) || (parent && !parent.owned))}<LockKeyhole
                    size={13}
                    aria-label={lockedGovernment
                      ? 'Switch government at end of age'
                      : !choice && parent && !parent.owned
                        ? `Needs ${parent.name}`
                        : actionReason(advance.reason)}
                  />{/if}</span
              >
              {#if queuedOffer}<span class="research-queued-badge"
                ><Check size={13} aria-hidden="true" />{earlyAdvances.length > 1 ? queuedOffer.title : 'Queued'}</span
              >{/if}
              {#if granted}<span class="research-granted-badge" id={`research-${advance.id}-granted`}
                title="Ability only: not researched, no extra advance or victory points."
                ><Link size={13} aria-hidden="true" />Ability active · Man God</span>{/if}
              <span class="research-summary"><ResourceText text={presentation.summary} /></span>
              {#if researchOwners(view, advance.id, player?.index).length}
                <span class="research-other-owners" aria-label="Other civilizations with this advance">
                  {#each researchOwners(view, advance.id, player?.index) as owner}
                    <span title={`Researched by ${owner.civilization} (${owner.name})`}>
                      <CivilizationEmblem civilization={owner.civilization} size={14} />{owner.civilization}
                    </span>
                  {/each}
                </span>
              {/if}
            </button>
            <div class="research-effects">
              {#if advance.unlocks}<span
                  title={`${advance.unlocks}: ${buildingInfo[advance.unlocks]?.effect ?? 'Unlocked building'}`}
                  ><Hammer size={12} />{advance.unlocks}</span
                >{/if}{#each Object.entries(advance.bonus ?? {}) as [resource, amount]}{@const BonusIcon =
                  resourceIcons[resource as Resource]}{@const bonusKind =
                  resource === 'mood_tokens' ? 'mood' : resource === 'culture_tokens' ? 'culture' : undefined}<span
                  class:research-token-bonus={!!bonusKind}
                  data-token={bonusKind}
                  title={`Research bonus: ${amount} ${resourceNames[resource as Resource]}`}
                  ><BonusIcon size={12} /><span>+{amount} {resourceNames[resource as Resource]}</span></span
                >{/each}{#each advance.bonusEffects ?? [] as bonus}<span
                  title={`Gain ${pileText(bonus.pile)} from ${bonus.source}`}
                >
                  +<ResourceAmount pile={bonus.pile} compact /> · {bonus.source}
                </span>{/each}
            </div>
            {#each wonderResearchHints(view, advance) as card (card.id)}{@const WonderIcon = wonderIcons[card.id] ?? Landmark}
              <div class="research-wonder-hint">
                <WonderIcon size={16} aria-hidden="true" />
                <span class="research-wonder-hint-text"><strong>{`Required for ${printedCardName(card.name)}`}</strong><small>Wonder in your hand</small></span>
              </div>
            {/each}
            {#if !advance.owned && (!choice || advance.action) && (!early || warnsEvent)}<div class="research-node-cost">
                {#if !early}<span
                  class="research-flexible-cost"
                  title={borrowing
                    ? 'Borrow until end of turn'
                    : freeResearch
                      ? 'Free advance'
                      : costLabel(advance)}
                  aria-label={borrowing
                    ? 'Borrow until end of turn'
                    : freeResearch
                      ? 'Free advance'
                      : costLabel(advance)}
                >
                  {#if borrowing}This turn{:else if freeResearch}Free{:else if advance.costAmount === 0}No
                    resources{:else}
                    {#each advance.costGroups ?? [{ amount: advance.costAmount, resources: advance.costResources }] as group, gi}
                      {#if gi > 0}<span>or</span>{/if}<b>{group.amount}</b>
                      {#each group.resources as resource, i}{@const CostIcon = resourceIcons[resource]}
                        {#if i > 0}/{/if}<CostIcon size={13} />
                      {/each}
                      {#if group.resources.length > 1}<span>any mix</span>{/if}
                    {/each}
                  {/if}
                </span>{/if}<span class="research-availability"
                  >{#if researchAvailable(advance)}
                    {#if warnsEvent}<span
                        id={`research-${advance.id}-event`}
                        class="research-event-warning"
                        title="Uses your last event marker. The event resolves after research bonuses and choices."
                        ><ScrollText size={12} aria-hidden="true" />Triggers an event</span
                      >{:else if !early}Available{/if}
                  {:else if !choice && parent && !parent.owned}
                    <button
                      class="research-advance-link"
                      title={`View ${parent.name}`}
                      onclick={() => showAdvance(parent.id)}>Needs {parent.name}</button
                    >
                  {:else if !choice && !lockedGovernment}{actionReason(advance.reason)}{/if}</span
                >
                {#if !borrowing && !freeResearch}
                  {#each researchFreeHints(advance, advances) as source}
                    <span class="research-free-hint">
                      <button
                        class="research-advance-link"
                        title="No resource cost; the research action and prerequisites still apply."
                        onclick={() => showAdvance(source.id)}
                        >{source.oncePerTurn ? `Free with ${source.name} · once per turn` : `Free with ${source.name}`} </button
                      >
                    </span>
                  {/each}
                {/if}
              </div>{/if}
            {#each cardHints(advance).filter(card => card.name !== 'Synergies') as card}
              <div class="research-card-hint">
                <button class="research-advance-link" disabled={$session.pending}
                  title={card.description}
                  onclick={() => controller.playContextualCard(card.id, 'research')}>
                  <Layers size={13} /><span>Use {printedCardName(card.name)}{#if card.name === 'Synergies'}<small>· 2 advances in this category</small>{/if}{#if card.freeResearch}<small>No research resource cost</small>{/if}</span>
                </button>
                <button class="icon-button" aria-label={`Details of ${printedCardName(card.name)}`}
                  onclick={() => (cardReference = card)}><Info size={14} /></button>
              </div>
            {/each}
            {#each abilityHints(advance) as ability}
              <div class="research-card-hint">
                <button class="research-advance-link" disabled={!ability.action || $session.pending}
                  title={ability.description}
                  onclick={() => controller.submit(ability.action, ability.cost)}>
                  <Lightbulb size={13} /><span>Use {ability.name}{#if ability.freeResearch}<small>No research resource cost</small>{/if}</span>
                </button>
              </div>
            {/each}
            {#each advances.filter((a) => a.required === advance.id && a.group !== advance.group) as unlocked}
              {@const UnlockIcon = researchPresentation(unlocked).icon}
              <button
                class="research-civilization-link"
                onclick={() => showAdvance(unlocked.id)}
                title={`${unlocked.group} · ${unlocked.name}`}
              >
                <UnlockIcon size={14} /><span>Unlocks</span><span>{unlocked.name}</span><ArrowRight size={12} />
              </button>
            {/each}
            {#each civilizationAdvances.filter( (a) => a.prerequisites.some((p) => p.id === advance.id) ) as special}
              <button
                class="research-civilization-link"
                onclick={() => showCivilizationAdvance(special.id)}
                title={`${special.active ? 'Unlocked' : 'Unlocks automatically'}: ${special.name}`}
              >
                <CivilizationEmblem civilization={player!.civilization} size={14} />
                <span>{special.active ? 'Unlocked' : 'Unlocks'}</span>
                <span>{special.name}</span><ArrowRight size={12} />
              </button>
            {/each}
          </article>
        {/each}
      </section>
    {/each}
    {#if !visibleGroups.length && !visibleCivilizationAdvances.length}<p class="research-empty">
        {researchedOnly
          ? 'No researched advances match these filters.'
          : availableOnly
            ? 'No research available with these filters.'
            : query.trim()
              ? `No advances match “${query}”.`
              : 'No advances in this category.'}
        {#if statusFilter !== 'all'}<button class="show-all-options" onclick={() => setStatusFilter('all')}
            >Show all</button
          >{/if}
      </p>{/if}
  </div>
  {#if selected}
    <section class="research-detail" aria-label="Research details">
      <div>
        <h3>
          {selected.name}{#if selected.group === 'Seafaring' && !reference}<button
              class="icon-button sea-map-link"
              aria-label="Show sea routes on map"
              title="Show connected seas and Navigation shortcuts on the map"
              onclick={() => controller.showSeaRoutes()}><Map size={18} /></button
            >{/if}
        </h3>
        <p>
          {selected.id === 'Navigation'
            ? 'Ships sail through connected sea tiles. Navigation adds a clockwise or counterclockwise shortcut around the edge to the next sea area. Unexplored regions must be explored before sailing farther.'
            : selected.description}
        </p>
        {#if manGodAbility(selected, player?.advances)}<p class="research-granted-explanation">
          <strong>Ability active · Man God</strong><br />
          Ability only: not researched, no extra advance or victory points.
        </p>{/if}
        {#if selected.unlocks && buildingInfo[selected.unlocks]}<p>
            <strong>{selected.unlocks}:</strong>
            {buildingInfo[selected.unlocks].effect}
          </p>{/if}
        {#if unavailableReason(selected) && !selected.owned}<small>{unavailableReason(selected)}</small>{/if}
        {#if cardHints(selected).length || abilityHints(selected).length}
          <section class="research-alternatives" aria-label="Alternative research available">

            {#each cardHints(selected) as card}
              <div class="research-source-row">
                <button class="secondary research-source" disabled={$session.pending}
                  title={card.description} onclick={() => controller.playContextualCard(card.id, 'research')}>
                  <span><Layers size={15} />Use {printedCardName(card.name)}{#if card.name === 'Synergies'}<span>· 2 advances in this category</span>{/if}</span>
                  <span class="research-source-cost">
                    {card.freeResearch ? 'No research resource cost' : 'Pay research cost next'}
                    {#if Object.values(card.cost).some(Boolean)}<ResourceAmount pile={card.cost} compact />{/if}
                    · <span class="research-action-cost" title={card.free ? 'Free action' : 'Costs 1 action'} aria-label={card.free ? 'Free action' : 'Costs 1 action'}>{card.free ? 0 : 1}<Zap size={13} aria-hidden="true" /></span>
                  </span>
                </button>
                <button class="icon-button" aria-label={`Details of ${printedCardName(card.name)}`}
                  onclick={() => cardReference = card}><Info size={16} /></button>
              </div>
            {/each}
            {#each abilityHints(selected) as ability}
              <button class="secondary research-source" disabled={!ability.action || $session.pending}
                title={ability.description} onclick={() => controller.submit(ability.action, ability.cost)}>
                <span><Lightbulb size={15} />Use {ability.name}</span>
                <span class="research-source-cost">
                  {ability.freeResearch ? 'No research resource cost' : 'Pay research cost next'}
                  {#if ability.cost && Object.values(ability.cost).some(Boolean)}<ResourceAmount pile={ability.cost} compact />{/if}
                  · <span class="research-action-cost" title={ability.free ? 'Free action' : 'Costs 1 action'} aria-label={ability.free ? 'Free action' : 'Costs 1 action'}>{ability.free ? 0 : 1}<Zap size={13} aria-hidden="true" /></span>
                </span>
              </button>
            {/each}
          </section>
        {/if}
        {#if $session.error && !reference}<p class="inline-error" role="alert">{$session.error}</p>{/if}
      </div>
      {#if !reference && !$session.playback}<div class="research-payment" class:early-payment={!!early}>

          {#if !choice && !cancelOnlyEarly && !selected.owned && selected.payments.length > 1}
            <PaymentPicker
              options={selected.payments.map((option) => ({
                payment: option.payment,
                disabled: !option.action,
              }))}
              value={selectedPayment?.payment ?? selected.payment}
              onChange={(payment) => {
                chosenPayment = { advance: selected!.id, payment };
              }}
              pending={$session.pending}
              label="Research payment"
              minimal
            />
          {/if}
          {#if selectedAqueduct}
            <button
              class="secondary"
              disabled={!selectedAqueduct.action || !!selectedAqueduct.reason || $session.pending}
              title={selectedAqueduct.reason ? actionReason(selectedAqueduct.reason) : undefined}
              onclick={() => controller.submit(selectedAqueduct!.action, selectedAqueduct!.cost)}
            >Advance · Sanitation · free action
              <span>2 <Wheat size={14} /> / <Lightbulb size={14} /> / <Coins size={14} /> · any mix</span>
            </button>
            <small>Aqueduct: pay the normal research cost, or spend 1 action with no resources.</small>
          {/if}
          {#if researchPlan.eligible && !researchPlan.affordable}
            <small class="research-payment-hint"
              >Free Education: keep 1 idea after research to gain 1 mood token.</small
            >
          {/if}
          {#if selectedIsQueued && early}
            <span class="early-queued-status"><Check size={15} aria-hidden="true" />Queued</span>
            {#if !cancelOnlyEarly}<button
              class="secondary clear-choice"
              disabled={$session.pending}
              onclick={() => controller.submit({ QueueChoice: { key: early.key, response: null } })}
            >Cancel queued choice</button>{/if}
          {:else}
            <button
              class="primary"
              title={unavailableReason(selected) || (eventImminent ? 'Research triggers an event' : undefined)}
              aria-describedby={eventImminent ? 'research-event-notice' : undefined}
              disabled={!selectedAction || $session.pending}
              onclick={() =>
                selectedAction &&
                controller.submit(selectedAction, !choice ? selected?.actionPayment : undefined)}
            >
              {$session.pending
                ? 'Confirming…'
                : selected.owned
                  ? 'Researched'
                  : early ? `Queue ${early.title.toLowerCase()}` : borrowing ? `Use ${selected.name}` : choice?.advanceMode === 'paid' ? `Choose ${selected.name}` : `Advance · ${selected.name}`}
              {#if !selected.owned && !early}<span
                  >{#if eventImminent}<ScrollText size={13} aria-hidden="true" />{/if}{#if borrowing}Until end
                    of turn{:else if freeResearch}Free{:else if choice}{selected.costAmount === 0
                      ? 'Free'
                      : 'Pay research cost next'}{:else}{#if selectedPayment}Pay
                      <ResourceAmount pile={selectedPayment.payment} compact /> ·
                    {/if}<span class="research-action-cost" title="Costs 1 action" aria-label="Costs 1 action">1<Zap size={13} aria-hidden="true" /></span>{/if}</span
                >{/if}
            </button>
          {/if}
        </div>{/if}
      {#if !early}<button class="icon-button" aria-label="Close research details" onclick={() => selectAdvance(null)}
        ><X size={18} /></button
      >{/if}
    </section>
  {:else}<div class="research-legend">
      <span><Check size={14} /> Researched</span><span class="available-key">Available</span><span
        ><LockKeyhole size={13} /> Unavailable</span
      ><span
        >{reference
          ? 'Select an advance for its full rules.'
          : 'Select an advance for its full rules and confirmation.'}</span
      >
    </div>{/if}
  {#if !reference}<EventReveal {controller}/>{/if}
</dialog>

{#if cardReference}<CardReferenceDialog card={cardReference} onDismiss={() => (cardReference = null)} />{/if}
<style>
  /* Opt-in desktop spacing only: retain the original tree, content and scrolling. */
  @media (min-width: 1100px) and (min-height: 601px) {
    .research-dialog.desktop-overview { width: calc(100% - 24px); max-width: none; height: calc(100dvh - 24px); max-height: none; }
    .desktop-overview .research-header { padding: 12px 18px 10px; gap: 16px; }
    .desktop-overview .research-filters { padding: 0 18px 10px; }
    .desktop-overview .research-tree { padding: 16px 18px 20px; gap: 20px 16px; }
    .desktop-overview .research-tree:not(.civilization-only) {
      grid-template-columns: repeat(auto-fill, minmax(250px, 1fr));
    }
    .desktop-overview .research-branch > h3 { margin-bottom: 10px; }
    .desktop-overview .research-pick { padding: 10px 12px; gap: 7px; }
    .desktop-overview .research-detail { padding: 12px 18px; }
    .desktop-overview .research-legend { padding: 10px 18px; }
  }
  .early-cancel-panel { display: flex; align-items: center; justify-content: space-between; flex-wrap: wrap; gap: 8px; margin: 0 25px 12px; padding: 10px 12px; border: 1px solid var(--line); border-radius: 6px; }
  .early-cancel-panel > span { display: inline-flex; align-items: center; gap: 6px; color: var(--muted); }
  .early-advance-bar { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; margin-top: -4px; padding: 0 25px 12px; flex-shrink: 0; }
  .early-slot-pill {
    display: inline-flex;
    align-items: stretch;
    max-width: 100%;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--paper2);
    color: var(--ink);
    overflow: hidden;
    font-size: 12px;
  }
  .early-slot-pill.queued { border-color: color-mix(in srgb, #4b7c63 55%, var(--line)); }
  .early-slot-pill.active { background: #355948; border-color: #4b7c63; color: #f7f3e8; }
  .early-slot-select {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 6px 10px;
    min-height: 30px;
    min-width: 0;
  }
  .early-slot-select:hover:not(:disabled) { background: rgba(255, 255, 255, 0.08); }
  .early-slot-kicker { opacity: 0.85; }
  .early-slot-sep { opacity: 0.55; }
  .early-slot-clear {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    padding: 0 8px;
    border-left: 1px solid color-mix(in srgb, currentColor 20%, transparent);
    opacity: 0.8;
  }
  .early-slot-clear:hover:not(:disabled) { opacity: 1; background: rgba(255, 255, 255, 0.14); }
  .research-queued-badge {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    width: fit-content;
    padding: 2px 8px;
    border-radius: 999px;
    background: color-mix(in srgb, #355948 14%, var(--paper2));
    border: 1px solid color-mix(in srgb, #4b7c63 45%, var(--line));
    color: #2b5944;
    font-size: 11px;
    font-weight: 600;
  }
  :global(.dark) .research-queued-badge {
    background: color-mix(in srgb, #4b7c63 26%, var(--paper2));
    color: #b9e2cb;
  }
  .early-queued-status {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 0 4px;
    font-size: 12px;
    font-weight: 600;
    color: #2b5944;
    white-space: nowrap;
  }
  :global(.dark) .early-queued-status { color: #b9e2cb; }
  @media (max-width: 760px), (max-width: 1000px) and (max-height: 500px) {
    .early-advance-bar { padding: 0 15px 10px; }
  }

  .research-card-hint { display: flex; align-items: center; gap: .4rem; padding: .35rem .6rem; border-top: 1px solid var(--border); }
  .research-card-hint .research-advance-link { display: flex; align-items: center; gap: .35rem; text-align: left; font-size: .8rem; }
  .research-card-hint .icon-button { flex-shrink: 0; }
  .research-card-hint small { display: block; color: var(--muted); font-size: .7rem; }
  .research-alternatives { display: flex; flex-wrap: wrap; align-items: center; gap: .4rem; margin-top: .6rem; }
  .research-source-row { display: flex; align-items: center; gap: .35rem; }
  .research-source-row .icon-button { flex-shrink: 0; }
  .research-source { display: flex; flex-wrap: wrap; align-items: center; gap: .4rem .8rem; padding: .45rem .6rem; min-width: 0; max-width: 100%; text-align: left; white-space: normal; }
  .research-source > span { display: flex; align-items: center; flex-wrap: wrap; gap: .3rem; }
  .research-source .research-source-cost { font-size: .72rem; font-weight: normal; }
</style>
