<script lang="ts">
  import { handCardDescription } from './card-text';
  import GreatPersonEffect from './GreatPersonEffect.svelte';
  import CardReferenceDialog from './CardReferenceDialog.svelte';
  import { pendingActionCardContext } from './card-reference';
  import CalendarEventPreview from './CalendarEventPreview.svelte';
  import GreatPersonAcquisition from './GreatPersonAcquisition.svelte';
  import RazeActions from './RazeActions.svelte';
  import CombatEstimate from './CombatEstimate.svelte';
  import { immortalsScenarios } from './combat-estimate';
  import CombatForces from './CombatForces.svelte';
  import { printedCardName } from './card-names';
  import { onDestroy } from 'svelte';
  import { untrack } from 'svelte';
  import { Check, Sparkles, Layers, BookOpen, ChevronRight, ArrowLeft, ArrowRight, Undo2, X, Zap, Wheat, TriangleAlert, Coins, Route, Store, Link, ShieldBan } from 'lucide-svelte';
  import type { Controller } from './controller';
  import type { Decision, Move, Pile, UnitKind } from './types';
  import { playerColor, playerSymbol, resourceNames } from './types';
  import { unitInfo } from './city';
  import CivilizationEmblem from './CivilizationEmblem.svelte';
  import OwnershipSymbol from './OwnershipSymbol.svelte';
  import ResourceAmount from './ResourceAmount.svelte';
  import InfluenceFlow from './InfluenceFlow.svelte';
  import PaymentPicker from './PaymentPicker.svelte';
  import { samePayment } from './payment-options';
  import { pileText } from './model';
  import { combinedRewardStorageWaste } from './reward-storage';
  import ResourceText from './ResourceText.svelte';
  import TerrainIcon from './TerrainIcon.svelte';
  import DecisionOptionContent from './DecisionOptionContent.svelte';
  import TacticsOption from './TacticsOption.svelte';
  import UnitPicker, { type UnitChoice } from './UnitPicker.svelte';
  import StructurePicker, { type StructureChoice } from './StructurePicker.svelte';
  import TileUnits from './TileUnits.svelte';
  import { researchPresentation } from './research';
  import { canCancelAbility, captiveCaptureDecision, captiveUnitType, mapDecisionOptions, opponentTacticsLabel, shipConversionDecision, tradeRouteMarketOutcome } from './decision-controls';
  import { steelWeaponsBenefit } from './active-combat';
  let {
    controller,
    decision,
    onHighlight,
  }: { controller: Controller; decision: Decision; onHighlight: (position: string | null) => void } =
    $props();
  const session = $derived(controller.session);
  const announced = $derived(pendingActionCardContext($session.view, decision));
  const announcedCard = $derived(announced?.card ?? null);
  const announcedActor = $derived(announced?.player ?? null);
  const announcedTarget = $derived(announced?.target ?? null);
  const announcedCost = $derived(announced?.cost ?? null);
  let announcedRulesOpen = $state(false);
  const panelId = $props.id();
  const selected = $derived($session.decisionSelection);
  const selectedSubterfugeCard = $derived.by(() => {
    if (!announcedCard || selected.length !== 1) return null;
    const option = decision.options[selected[0]];
    if (!option) return null;
    return printedCardName(option.card?.kind === 'action' ? option.card.name : option.name);
  });
  const rewardPlayer = $derived($session.game?.players.find((player) => player.id === $session.seat));
  const opponentTactics = $derived(opponentTacticsLabel(decision));
  const resourceChoice = $derived(decision.reward && decision.name === 'Select a resource to gain');
  const title = $derived(resourceChoice ? 'Gain resources' : printedCardName(decision.name));
  const tribalStopChoice = $derived(decision.name === 'Tribal Allies' && decision.description === 'Select armies to stop · 1 food total');
  const razeChoice = $derived(decision.name === 'Raze city');
  const queuedExplorer = $derived(
    !!$session.planning && !$session.planning.waiting && decision.name === 'Explorer' &&
    decision.description === 'Choose a region to explore' &&
    (decision.origin?.CivilCard === 21 || decision.origin?.CivilCard === 22),
  );
  const captiveCapture = $derived(captiveCaptureDecision(decision));
  const heldCaptives = $derived(rewardPlayer?.resources?.captives ?? 0);
  const shipConversion = $derived(shipConversionDecision(decision));
  const singleShipConversion = $derived(shipConversion && decision.options.length === 1);
  const conversionChoices = $derived.by(() => {
    if (!singleShipConversion) return [];
    return (['Infantry', 'Settler'] as const).map((type) => {
      try {
        return {
          type,
          ...controller.query<{ action: Move }>({
            kind: 'decision', values: type === 'Settler' ? [decision.options[0].value] : [], payments: [],
          }),
        };
      } catch {
        return { type, action: null };
      }
    });
  });
  const firstPlayerChoice = $derived(decision.name === 'Determine First Player');
  const mapChoice = $derived(mapDecisionOptions(decision).length > 0);
  const combatBenefit = $derived(
    decision.name === 'Steel Weapons'
      ? steelWeaponsBenefit($session.game, $session.view, $session.view?.activePlayer ?? $session.seat)
      : null,
  );
  const cardOffer = $derived(decision.eventContext?.card && !decision.eventContext.card.later
    && decision.fields.some((field) => field.name === 'Pay to gain the Action Card')
    ? decision.eventContext.card : null);
  const description = $derived(
    decision.objectiveExchange ? 'Exchange one objective from your hand for one new objective, or keep your current hand.' :
    singleShipConversion ? 'Choose a unit type' :
    razeChoice ? 'Select a highlighted city on the map.' : combatBenefit ??
      (decision.tacticsSelection && decision.name === 'Tactics'
        ? ''
        : decision.name === 'Place Settler'
          ? 'Free Settler after losing a city.'
          : decision.description),
  );
  const pieceChoice = $derived(mapChoice && decision.options.some((option) => option.mapTarget));
  const unitChoice = $derived(pieceChoice && decision.options.every((o) => o.mapTarget?.kind === 'unit'));
  const pandemicsSkipLabel = $derived(
    decision.origin?.Incident === 49 && decision.min === 0 && !decision.fields.length
      ? unitChoice
        ? 'Use cards or resources instead'
        : 'Pay resources or tokens instead'
      : null,
  );
  const structureChoices: StructureChoice[] = $derived(
    pieceChoice
      ? decision.options.flatMap((option, id) =>
          option.mapTarget?.kind === 'structure' && option.position
            ? [{
                id,
                position: option.position,
                structure: option.mapTarget.structure,
                owner: option.mapTarget.owner,
                cityOwner: option.mapTarget.cityOwner,
              }]
            : [],
        )
      : [],
  );
  const structureChoice = $derived(
    structureChoices.length > 0 && structureChoices.length === decision.options.length,
  );
  const unitChoices: UnitChoice[] = $derived(
    decision.options.flatMap((option, id) => {
      const target = option.mapTarget;
      if (target?.kind !== 'unit' || !option.position) return [];
      const units = $session.game?.players.find((p) => p.id === target.player)?.units;
      const unit = units?.find((u) => u.id === target.unit);
      const carrier = unit?.carrier_id;
      const name =
        typeof target.unitType === 'string'
          ? target.unitType
          : ($session.view?.players
              .find((p) => p.index === target.player)
              ?.leaders?.find((l) => l.unit === target.unit)?.name ?? target.unitType.Leader);
      return [
        {
          id,
          type: target.unitType,
          player: target.player,
          position: option.position,
          name,
          detail: carrier != null ? 'Aboard ship' : undefined,
          pirate: unit?.pirate,
          civilization: $session.game?.players.find((p) => p.id === target.player)?.civilization,
        },
      ];
    }),
  );
  let payments = $state<Pile[]>(
    untrack(() => decision.fields.map((f) => ({ ...(f.choices?.length === 1 ? f.choices[0] : f.initial) }))),
  );
  const directPayments = $derived.by(() => {
    const field = decision.fields.length === 1 && !decision.options.length ? decision.fields[0] : undefined;
    if (!field?.choices) return null;
    return field.choices.map((payment) => {
      try {
        return {
          payment,
          ...controller.query<{ action: Move }>({ kind: 'decision', values: [], payments: [payment] }),
        };
      } catch {
        return { payment, action: null };
      }
    });
  });
  const immortalsComparisons = $derived(
    decision.name === 'Immortals' && directPayments ? immortalsScenarios(directPayments) : undefined,
  );
  const paymentEstimate = $derived(decision.name === 'Steel Weapons' || decision.name === 'Immortals');
  function choosePayment(i: number, payment: Pile) {
    payments = payments.map((p, j) => (i === j ? payment : p));
  }
  const preview = $derived.by(() => {
    try {
      return {
        ...controller.query<{ action: Move }>({
          kind: 'decision',
          values: selected.map((i) => decision.options[i].value),
          payments,
        }),
        error: '',
      };
    } catch (error) {
      return { action: null, error: String(error) };
    }
  });
  // The picker handles a single legal choice; other decisions may gain from
  // multiple fields simultaneously, so show their combined waste at Confirm.
  const tradeMarketOutcome = $derived(tradeRouteMarketOutcome(decision, selected));
  const skipMarketOutcome = $derived(
    decision.tradeRouteMarkets ? tradeRouteMarketOutcome(decision, []) : null,
  );
  const marketGoldNames = $derived(
    (tradeMarketOutcome?.marketGold ?? [])
      .map((id) => $session.game?.players.find((player) => player.id === id)?.civilization ?? '')
      .filter(Boolean),
  );
  const marketRaidNames = $derived(
    (tradeMarketOutcome?.raids ?? [])
      .map((id) => $session.game?.players.find((player) => player.id === id)?.civilization ?? '')
      .filter(Boolean),
  );
  const footerWaste = $derived(
    Object.values(tradeMarketOutcome?.waste ?? {}).some(Boolean)
      ? (tradeMarketOutcome!.waste ?? {})
      : decision.reward && preview.action && (decision.fields.length > 1 || decision.fields.some((f) => !f.choices))
        ? combinedRewardStorageWaste(payments, rewardPlayer?.resources, rewardPlayer?.resource_limit)
        : {},
  );
  const count = $derived(
    decision.min === decision.max ? `Choose ${decision.max}` : `Choose ${decision.min}–${decision.max}`,
  );
  const optionGroups = $derived.by(() => {
    const indexed = decision.options.map((option, index) => ({option,index}));
    if (decision.objectiveExchange) return [
      {label:'New objectives — choose one to keep', options:indexed.filter(({option}) => option.exchangeRole === 'keep')},
      {label:'Your objectives — choose one to return', options:indexed.filter(({option}) => option.exchangeRole === 'return')},
    ];
    if (new Set(indexed.map(({option})=>option.owner?.player).filter(p=>p!==undefined)).size < 2)
      return [{label:'', options:indexed}];
    const type = (option: typeof decision.options[number]) => option.card?.kind === 'action' ? 'Action cards' : option.card?.kind === 'objective' ? 'Objectives' : 'Wonders';
    const groups = new Map<string, {label:string; options:typeof indexed; order:number}>();
    for (const item of indexed) {
      const owner=item.option.owner, kind=type(item.option);
      const key=`${owner?.player}:${kind}`;
      const group=groups.get(key) ?? {label:`${owner?.civilization ?? 'Cards'}${owner?.you ? ' · You' : ''} — ${kind}`, options:[], order:(owner?.you ? 0 : (owner?.player ?? 0)+1)*10+['Action cards','Objectives','Wonders'].indexOf(kind)};
      group.options.push(item);groups.set(key,group);
    }
    return [...groups.values()].sort((a,b)=>a.order-b.order);
  });
  function toggle(i: number) {
    controller.selectDecisionOption(i);
  }
  onDestroy(() => onHighlight(null));
</script>

{#snippet options()}
  <div class="decision-options">
    {#each optionGroups as group}
      {#if group.label}<h3 class="decision-card-group">{group.label} <small>({group.options.length})</small></h3>{/if}
      {#each group.options as {option, index: i}}
      {@const unit =
        typeof option.value === 'string' && Object.hasOwn(unitInfo, option.value)
          ? unitInfo[option.value as UnitKind]
          : null}
      {@const marketPlayer =
        decision.tradeRouteMarkets && typeof option.value === 'number'
          ? $session.game?.players.find((player) => player.id === option.value)
          : undefined}
      {@const marketActive =
        typeof option.value === 'number' && !!tradeMarketOutcome?.marketGold.includes(option.value)}
      {@const presented = unit
        ? {
            ...option,
            name: option.value as string,
            description: option.description || unit.choiceEffect || unit.effect,
          }
        : decision.tradeRouteMarkets && option.marketCities?.length
          ? {
              ...option,
              description: `Market · ${option.marketCities.join(', ')}`,
            }
          : option}
      {@const advance =
        typeof option.value === 'string'
          ? $session.view?.advances.find((a) => a.id === option.value)
          : undefined}
      {@const foodRecipient = decision.description === 'Select a player to gain 1 food'
        ? $session.game?.players.find((player) => player.id === option.value)
        : undefined}
      {@const captiveUnit = captiveUnitType(option.value)}
      {@const Icon = unit?.icon ?? (captiveUnit ? unitInfo[captiveUnit].icon : null) ?? (advance ? researchPresentation(advance).icon : null)}
      <button
        class="decision-option"
        class:has-description={!!presented.description || !!option.handCounts}
        class:card-option={!!option.card}
        class:exchange-option={decision.objectiveExchange}
        class:trade-market-option={!!decision.tradeRouteMarkets}
        class:selected={selected.includes(i)}
        aria-label={presented.name}
        aria-describedby={presented.description || option.handCounts ? `${panelId}-option-${i}` : undefined}
        aria-pressed={selected.includes(i)}
        disabled={$session.pending ||
          (!decision.objectiveExchange && !selected.includes(i) && decision.max > 1 && selected.length >= decision.max)}
        onmouseenter={() => onHighlight(option.position)}
        onmouseleave={() => onHighlight(null)}
        onfocus={() => onHighlight(option.position)}
        onblur={() => onHighlight(null)}
        onclick={() => { if (!firstPlayerChoice || !selected.includes(i)) toggle(i); }}
      >
        {#if decision.tradeRouteMarkets}<CivilizationEmblem civilization={option.name} size={20} />{:else if option.terrain}<TerrainIcon terrain={option.terrain} />{:else if Icon}<Icon size={19} />{/if}
        <DecisionOptionContent option={presented} id={`${panelId}-option-${i}`} hideOwner={!!announcedCard} />
        {#if foodRecipient}
          <span class="recipient-food" aria-label="Food">
            {foodRecipient.resources?.food ?? 0}/{foodRecipient.resource_limit?.food ?? 0}<Wheat size={15} />
          </span>
        {:else if marketPlayer}
          <span class="market-gold-info">
            {#if marketActive}
              <span class="market-bonus-pill" aria-label="Gains 1 gold">+1<Coins size={13} aria-hidden="true" /></span>
            {/if}
            <span class="recipient-gold" aria-label="Gold">
              {marketPlayer.resources?.gold ?? 0}/{marketPlayer.resource_limit?.gold ?? 0}<Coins size={14} aria-hidden="true" />
            </span>
          </span>
        {/if}
        {#if decision.objectiveExchange && selected.includes(i)}
          <span class="exchange-selection"><Check size={13} />{option.exchangeRole === 'keep' ? 'Keep' : 'Return'}</span>
        {:else if firstPlayerChoice}
          {#if selected.includes(i)}<Check size={18} aria-hidden="true" />{/if}
        {:else}<span class="decision-selection" aria-hidden="true"
          >{#if selected.includes(i)}<Check size={13} />{/if}</span>{/if}
      </button>
      {/each}
    {/each}
  </div>
{/snippet}

<section
  class="action-panel floating-panel decision-panel"
  data-tutorial="decision"
  class:raze-prompt={razeChoice}
  class:board-decision={mapChoice}
  class:selection-tray={mapChoice}
  class:unit-decision={unitChoice}
  class:card-decision={decision.options.some((option) => option.card)}
  class:tactics-decision={decision.tacticsSelection}
  class:resource-decision={resourceChoice}
  class:calendar-decision={!!decision.calendarPreview}
  class:subterfuge-decision={!!announcedCard}
  aria-label={title}
>
  {#if decision.endOfAge && !razeChoice}<span class="tiny-label">END OF AGE</span>{/if}
  <header class="decision-heading">
    {#if !$session.planning && canCancelAbility($session.game, $session.view)}
      <button class="icon-button" aria-label="Cancel ability" title="Cancel ability" disabled={$session.pending} onclick={() => controller.submit('Undo')}><X size={18} /></button>
    {:else if !$session.planning && $session.view?.canUndo && $session.game?.events?.some((event) => typeof event.event_type === 'object' && event.event_type !== null && 'CustomAction' in event.event_type)}
      <button class="icon-button" aria-label="Back" title="Back" disabled={$session.pending} onclick={() => controller.submit('Undo')}><ArrowLeft size={17} /></button>
    {:else if $session.view?.canUndo && !$session.planning && !$session.playback && !$session.inspection}
      <button class="icon-button decision-undo" aria-label="Undo last action" title="Undo last action" disabled={$session.pending} onclick={() => controller.submit('Undo')}><Undo2 size={17} /></button>
    {/if}
    {#if $session.view?.influenceContext}
      <InfluenceFlow context={$session.view.influenceContext} />
    {:else}<h2>{#if announcedCard}<ShieldBan size={20} />{:else if decision.tradeRouteMarkets}<Route size={20} />{:else if captiveCapture}<Link size={20} />{:else}<Sparkles size={resourceChoice ? 18 : 21} />{/if}{title}</h2>{/if}
    {#if decision.eventContext && !decision.calendarPreview}
      {@const context = decision.eventContext}
      <div class="decision-event-context" class:full-context={!!context.card}>
        {#if context.card}
          {@const card = context.card}
          {#if !cardOffer}<div class="event-card-offer">
            <Layers size={16} />
            <span
              >{card.later
                ? card.firstOffer
                  ? 'Then: take the card'
                  : 'If passed to you'
                : 'Take the card'}</span
            >
            <ResourceAmount pile={card.cost} />
          </div>
          {/if}
          <details class="event-rules">
            <summary aria-label={`${printedCardName(card.name)} event details`}
              ><BookOpen size={13} />Event rules<ChevronRight size={13} /></summary
            >
            {#if context.placement}<p>{context.placement}</p>{/if}
            {#if context.raid}<p class="event-raid"><ResourceText text={context.raid} /></p>{/if}
            <GreatPersonAcquisition />
            {#if !cardOffer}<p>
              <span class="event-card-use">Play <Zap size={13} />{card.free ? 0 : 1}</span><ResourceText
                text={handCardDescription(card.description)}
              />
            </p>{/if}
          </details>
        {:else}
          <details class="event-rules">
            <summary aria-label={`${printedCardName(context.name)} event details`}
              ><BookOpen size={13} />Event rules<ChevronRight size={13} /></summary
            >
            {#if context.placement}<p>{context.placement}</p>{/if}
            {#if context.raid}<p class="event-raid"><ResourceText text={context.raid} /></p>{/if}
            {#each context.rules as rule}<p><ResourceText text={rule} /></p>{/each}
          </details>
        {/if}
      </div>
    {/if}
  </header>
  {#if !$session.playback}<CombatForces game={$session.game} view={$session.view} />{/if}
  {#if cardOffer}
    <GreatPersonEffect card={cardOffer} />
  {/if}
  {#if description && !cardOffer && !decision.calendarPreview && !$session.view?.influenceContext && !announcedCard}<p class="decision-description">
      <ResourceText
        text={description.replaceAll('Status Phase', 'End of age').replaceAll('status phase', 'end of age')}
      />
    </p>{/if}
  {#if queuedExplorer && selected.length}
    <p class="inline-error queued-explorer-warning" role="alert">Exploring a hidden region cannot be queued safely. Explore after choice saves this selection locally for your turn; you must confirm it then. Skip exploration only if you do not want to explore.</p>
  {/if}
  {#if announcedCard}
    {@const actorColor = announcedActor
      ? playerColor(announcedActor.index, $session.colorBlind, $session.playerColors)
      : undefined}
    {@const targetColor = announcedTarget
      ? playerColor(announcedTarget.index, $session.colorBlind, $session.playerColors)
      : undefined}
    {@const targetsYou = announcedTarget?.index === $session.seat}
    <article
      class="play-card announced-card"
      style={actorColor ? `--actor:${actorColor}` : undefined}
    >
      {#if announcedActor}
        <div class="announced-card-actors">
          <div class="announced-actor-group">
            <span class="announced-role">Played by</span>
            <span class="announced-player" style={`--player:${actorColor}`}>
              <span class="announced-player-mark" aria-hidden="true">
                {#if $session.colorBlind}
                  <OwnershipSymbol symbol={playerSymbol(announcedActor.index, $session.playerSymbols)} size={13} />
                {:else}
                  <CivilizationEmblem civilization={announcedActor.civilization} size={16} />
                {/if}
              </span>
              <strong>{announcedActor.civilization}</strong>
              {#if announcedActor.name && announcedActor.name !== announcedActor.civilization}
                <span class="announced-player-name">{announcedActor.name}</span>
              {/if}
            </span>
          </div>
          {#if announcedTarget}
            <div class="announced-actor-group">
              <ArrowRight size={13} class="announced-target-arrow" aria-hidden="true" />
              <span class="announced-role">Targeting</span>
              <span
                class="announced-player"
                class:targets-you={targetsYou}
                style={`--player:${targetColor}`}
              >
                <span class="announced-player-mark" aria-hidden="true">
                  {#if $session.colorBlind}
                    <OwnershipSymbol symbol={playerSymbol(announcedTarget.index, $session.playerSymbols)} size={13} />
                  {:else}
                    <CivilizationEmblem civilization={announcedTarget.civilization} size={16} />
                  {/if}
                </span>
                <strong>{announcedTarget.civilization}</strong>
                {#if targetsYou}
                  <span class="announced-you-badge">You</span>
                {:else if announcedTarget.name && announcedTarget.name !== announcedTarget.civilization}
                  <span class="announced-player-name">{announcedTarget.name}</span>
                {/if}
              </span>
            </div>
          {/if}
        </div>
      {/if}
      <div class="announced-card-body">
        <header class="play-card-header">
          <button class="secondary" onclick={() => (announcedRulesOpen = true)}>
            <BookOpen size={16} />{printedCardName(announcedCard.name)}
          </button>
          <p class="card-use-rule">
            <Zap size={14} />{announcedCard.free ? 'Free action' : 'Costs 1 action'}{#if announcedCost}<span class="announced-card-cost"><ResourceAmount pile={announcedCost} compact /></span>{/if}
          </p>
        </header>
        <p class="announced-card-effect"><ResourceText text={handCardDescription(announcedCard.description)} /></p>
      </div>
    </article>
    {#if announcedRulesOpen}
      <CardReferenceDialog card={announcedCard} onDismiss={() => (announcedRulesOpen = false)} />
    {/if}
    <div class="subterfuge-hand-heading">
      <span>Discard a card from your hand to cancel</span>
      <small>Its costs are not paid if cancelled.</small>
    </div>
  {/if}
  {#if opponentTactics}<p class="tactics-opponent-status" role="status">
    <Layers size={16} aria-hidden="true" /><span>{opponentTactics}</span>
  </p>{/if}
  {#if decision.options.length && !singleShipConversion}
    {#if decision.tacticsSelection}
      <div class="decision-options tactics-options">
        {#each decision.options as option, i}
          <TacticsOption
            {option}
            selected={selected.includes(i)}
            pending={$session.pending}
            id={`${panelId}-option-${i}`}
            onSelect={() => toggle(i)}
          />
        {/each}
      </div>
    {:else if unitChoice}
      <UnitPicker
        choices={unitChoices}
        {selected}
        position={$session.decisionPosition ?? null}
        limit={decision.max}
        pending={$session.pending}
        colorBlind={$session.colorBlind}
        playerColors={$session.playerColors}
        label={count}
        onPosition={(position) => controller.focusDecisionPosition(position)}
        onSelect={toggle}
        {onHighlight}
      />
    {:else if structureChoice}
      <StructurePicker
        choices={structureChoices}
        {selected}
        position={$session.decisionPosition ?? null}
        limit={decision.max}
        pending={$session.pending}
        onPosition={(position) => controller.focusDecisionPosition(position)}
        onSelect={toggle}
        {onHighlight}
      />
    {:else if pieceChoice}
      {@render options()}
    {:else if mapChoice}
      {@const inspectedOption = selected.length === 1 ? decision.options[selected[0]] : null}
      {#if inspectedOption?.position}<TileUnits players={$session.game?.players ?? []} position={inspectedOption.position} />{/if}
      {#if inspectedOption?.description}<p class="decision-storage-warning" role="status"><TriangleAlert size={15} aria-hidden="true" /><ResourceText text={inspectedOption.description} /></p>{/if}
    {:else}
      {@render options()}
    {/if}
  {/if}
  {#if directPayments}
    {@const field = decision.fields[0]}
    {@const noResourceCost =
      !decision.reward &&
      !field.optional &&
      directPayments.length > 0 &&
      directPayments.every((choice) => !Object.values(choice.payment).some(Boolean))}
    {#if field.name !== decision.name && !cardOffer && !decision.calendarPreview && !combatBenefit && !$session.view?.influenceContext}<p
        class="decision-description"
      >
        <ResourceText text={noResourceCost ? 'Free' : field.name} />
      </p>{/if}
    {#if decision.calendarPreview}
      <CalendarEventPreview
        preview={decision.calendarPreview}
        choices={directPayments}
        pending={$session.pending}
        onSubmit={(action) => controller.submit(action)}
      />
    {:else if cardOffer}
      <div class="great-person-actions">
        {#each directPayments as choice}
          {@const paid = Object.values(choice.payment).some(Boolean)}
          <button class:primary={paid} class:secondary={!paid}
            disabled={!choice.action || $session.pending}
            onclick={() => choice.action && controller.submit(choice.action)}>
            {#if paid}<Layers size={16} />Take card <ResourceAmount pile={choice.payment} />{:else}Pass{/if}
          </button>
        {/each}
      </div>
    {:else if $session.view?.influenceContext}
      {@const context = $session.view.influenceContext}
      <div class="influence-decisions">
        {#each directPayments as choice}
          {@const paid = Object.values(choice.payment).some(Boolean)}
          <button
            class:primary={paid}
            class:secondary={!paid}
            disabled={!choice.action || $session.pending}
            onclick={() => choice.action && controller.submit(choice.action)}
          >
            <span
              >{context.stage === 'boost'
                ? paid
                  ? 'Spend culture & succeed'
                  : 'Accept failure'
                : context.stage === 'range'
                  ? 'Extend range & roll'
                  : 'Pay & continue'}</span
            >
            {#if paid}<ResourceAmount pile={choice.payment} compact />{/if}
          </button>
        {/each}
      </div>
    {:else}
      <PaymentPicker
        options={directPayments.map((choice) => ({ payment: choice.payment, disabled: !choice.action }))}
        value={payments[0]}
        onChange={(payment) => choosePayment(0, payment)}
        onPay={paymentEstimate ? undefined : (payment) => {
          const action = directPayments.find((choice) => samePayment(choice.payment, payment))?.action;
          if (action) controller.submit(action);
        }}
        pending={$session.pending}
        optional={field.optional}
        reward={decision.reward}
        stock={rewardPlayer?.resources}
        storageLimit={rewardPlayer?.resource_limit}
        variableAmount={field.variableAmount}
        label={field.name}
      />
    {/if}
    {#if paymentEstimate && preview.action}
      <CombatEstimate {controller} action={preview.action} comparisons={immortalsComparisons} />
      <button class="primary wide" disabled={$session.pending} onclick={() => preview.action && controller.submit(preview.action)}>Confirm<Check size={16} /></button>
    {/if}
  {:else}
    {#each decision.fields as field, i}
      <div class="decision-payment">
        {#if decision.fields.length > 1 || field.name !== decision.name}<strong
            ><ResourceText text={field.name} /></strong
          >{/if}
        {#if field.choices}
          <PaymentPicker
            options={field.choices.map((payment) => ({ payment }))}
            value={payments[i]}
            onChange={(payment) => choosePayment(i, payment)}
            pending={$session.pending}
            optional={field.optional}
            reward={decision.reward}
            stock={decision.fields.length === 1 ? rewardPlayer?.resources : undefined}
            storageLimit={decision.fields.length === 1 ? rewardPlayer?.resource_limit : undefined}
            variableAmount={field.variableAmount}
            label={field.name}
          />
        {:else}
          {#if !decision.reward}<div class="decision-cost">
              Cost <ResourceAmount pile={field.cost} />
            </div>{/if}
          <div class="payment-amounts">
            {#each field.resources as resource}
              {@const available = decision.reward
                ? 255
                : ($session.game?.players.find((p) => p.id === $session.seat)?.resources?.[resource] ?? 0)}
              <label
                ><span>{resourceNames[resource]}</span>
                <select
                  aria-label={`${resourceNames[resource]} amount for ${field.name}`}
                  disabled={$session.pending}
                  value={payments[i][resource] ?? 0}
                  onchange={(event) =>
                    choosePayment(i, { ...payments[i], [resource]: Number(event.currentTarget.value) })}
                >
                  {#each Array.from({ length: available + 1 }, (_, n) => n) as n}<option value={n}>{n}</option
                    >{/each}
                </select>
              </label>
            {/each}
          </div>
          {#if field.optional}<button
              class="secondary compact"
              disabled={$session.pending}
              onclick={() => choosePayment(i, {})}>Decline</button
            >{/if}
        {/if}
      </div>
    {/each}
    {#if !$session.analysis && decision.endOfAge && decision.name === 'Raze city' && decision.min === 0}
      <label class="skip-raze-preference">
        <input
          type="checkbox"
          checked={$session.skipRazeCity}
          disabled={$session.pending}
          onchange={(event) => controller.setSkipRazeCity(event.currentTarget.checked)}
        />
        Always keep cities in future ages
      </label>
    {/if}
    {#if tradeMarketOutcome}
      <div class="trade-market-summary" role="status">
        <span class="trade-market-routes">
          <Route size={15} aria-hidden="true" />
          <strong>
            {#if tradeMarketOutcome.routes.length === 0}No trade routes{:else if tradeMarketOutcome.routes.length === 1}1 trade route{:else}{tradeMarketOutcome.routes.length} trade routes{/if}
          </strong>
        </span>
        {#if tradeMarketOutcome.pygmalion}
          <span class="trade-market-note">+1 extra</span>
        {/if}
        {#if tradeMarketOutcome.prosperityCulture > 0}
          <span class="trade-market-note">{tradeMarketOutcome.prosperityCulture} culture</span>
        {/if}
        {#if marketRaidNames.length}
          <span class="trade-market-note">Raids {marketRaidNames.join(', ')}</span>
        {/if}
        <span class="trade-market-gold">
          <Store size={14} aria-hidden="true" />
          {#if marketGoldNames.length}
            <span>{marketGoldNames.join(', ')}</span><ResourceAmount pile={{ gold: 1 }} compact />
          {:else}
            <span>No Market gold</span>
          {/if}
        </span>
      </div>
    {/if}
    {#if (decision.tacticsSelection || decision.name === 'Siegecraft') && preview.action}
      <CombatEstimate {controller} action={preview.action} />
    {/if}
    {#if Object.values(footerWaste).some(Boolean)}<p class="decision-storage-warning" role="status"><TriangleAlert size={15} aria-hidden="true" /><ResourceText text="Storage limit:" /> <ResourceText text={`${pileText(footerWaste)} will be lost to the storage limit`} /></p>{/if}
    {#if captiveCapture}
      <div class="decision-count captive-capture-summary" role="status">
        <span class="captive-capture-label"><Link size={14} aria-hidden="true" /><span>Captives</span></span>
        <span>{heldCaptives} → {heldCaptives + selected.length}/4</span>
      </div>
    {/if}
    {#if shipConversion && !singleShipConversion}
      <div class="decision-count ship-conversion-outcome" role="status">
        <span>{selected.length} <span>Settler</span></span>
        <span>{decision.options.length - selected.length} <span>Infantry</span></span>
      </div>
    {/if}
    <div class="decision-footer" class:objective-exchange-footer={decision.objectiveExchange} class:trade-market-footer={!!decision.tradeRouteMarkets} class:captive-capture-footer={captiveCapture} class:subterfuge-footer={!!announcedCard} class:map-decision-footer={mapChoice}>
      {#if singleShipConversion}
        {#each conversionChoices as choice}
          <button class="primary" disabled={!choice.action || $session.pending}
            onclick={() => choice.action && controller.submit(choice.action)}>
            <span>Convert</span> · <span>{choice.type}</span><Check size={16} />
          </button>
        {/each}
      {:else if razeChoice}
        <RazeActions selected={selected.length ? decision.options[selected[0]].position : null} pending={$session.pending}
          onkeep={() => { const response = controller.query<{action: Move}>({kind:'decision', values:[], payments:[]}); controller.submit(response.action); }}
          onraze={() => preview.action && controller.submit(preview.action)} />
      {:else if decision.objectiveExchange}
        <button class="secondary" disabled={$session.pending}
          onclick={() => {
            const response = controller.query<{action: Move}>({kind:'decision', values:[], payments:[]});
            controller.submit(response.action);
          }}>Keep current objectives</button>
        <button class="primary" disabled={$session.pending || !preview.action || selected.length !== 2 ||
          !selected.some(i => decision.options[i].exchangeRole === 'keep') ||
          !selected.some(i => decision.options[i].exchangeRole === 'return')}
          onclick={() => preview.action && selected.length === 2 && controller.submit(preview.action)}
          >Exchange objectives<Check size={16} /></button>
      {:else if decision.tacticsSelection}
        <button
          class="secondary"
          disabled={$session.pending}
          onclick={() => {
            const response = controller.query<{ action: Move }>({
              kind: 'decision',
              values: [],
              payments: [],
            });
            controller.submit(response.action);
          }}>Skip</button
        >
        {#if selected.length}<button
            class="primary"
            disabled={!preview.action || $session.pending}
            onclick={() => preview.action && controller.submit(preview.action)}
            >Play tactics<Check size={16} /></button
          >{/if}
      {:else if decision.tradeRouteMarkets}
        {#if selected.length > 0}
          <button
            class="secondary"
            disabled={$session.pending}
            onclick={() => {
              const response = controller.query<{ action: Move }>({
                kind: 'decision',
                values: [],
                payments: [],
              });
              controller.submit(response.action);
            }}
          >
            <span>Skip Markets</span>{#if skipMarketOutcome?.routes.length}<span class="skip-route-count">({skipMarketOutcome.routes.length})</span>{/if}
          </button>
        {/if}
        <button
          class="primary"
          class:wide={selected.length === 0}
          disabled={!preview.action || $session.pending}
          onclick={() => preview.action && controller.submit(preview.action)}
        >
          {#if selected.length === 0}Skip Markets{:else}Confirm{/if}<Check size={16} />
        </button>
      {:else if captiveCapture}
        {#if selected.length > 0}
          <button
            class="secondary"
            disabled={$session.pending}
            onclick={() => {
              const response = controller.query<{ action: Move }>({
                kind: 'decision',
                values: [],
                payments: [],
              });
              controller.submit(response.action);
            }}
          >Take no captives</button>
          <button
            class="primary"
            disabled={!preview.action || $session.pending}
            onclick={() => preview.action && controller.submit(preview.action)}
          >
            Keep captives<Check size={16} />
          </button>
        {:else}
          <button
            class="secondary wide"
            disabled={!preview.action || $session.pending}
            onclick={() => preview.action && controller.submit(preview.action)}
          >
            Take no captives<Check size={16} />
          </button>
        {/if}
      {:else if announcedCard}
        {#if selected.length > 0}
          {#if selectedSubterfugeCard}
            <div class="subterfuge-selection-summary" role="status">
              <ShieldBan size={14} aria-hidden="true" />
              <span>{`Discard ${selectedSubterfugeCard} to cancel ${printedCardName(announcedCard.name)}`}</span>
            </div>
          {/if}
          <button
            class="secondary"
            disabled={$session.pending}
            onclick={() => {
              const response = controller.query<{ action: Move }>({
                kind: 'decision',
                values: [],
                payments: [],
              });
              controller.submit(response.action);
            }}
          >Allow card</button>
          <button
            class="primary"
            disabled={!preview.action || $session.pending}
            onclick={() => preview.action && controller.submit(preview.action)}
          >
            Cancel card<Check size={16} />
          </button>
        {:else}
          <button
            class="secondary wide"
            disabled={!preview.action || $session.pending}
            onclick={() => preview.action && controller.submit(preview.action)}
          >
            Allow card<Check size={16} />
          </button>
        {/if}
      {:else}
        {#if decision.options.length && !mapChoice && !firstPlayerChoice}<div class="decision-count">
            {count}<span>{selected.length}/{decision.max}</span>
          </div>{/if}
        {#if mapChoice && !unitChoice && decision.max > 1}<span
            class="map-selection-count"
            aria-label={`${selected.length} of ${decision.max} selected`}
            >{selected.length}/{decision.max}</span
          >{/if}
        {#if queuedExplorer && selected.length}
          <button class="secondary" disabled={$session.pending}
            onclick={() => controller.deferExplorer(decision.options[selected[0]].position!, decision.origin!.CivilCard as number)}>Explore after choice</button>
          <button class="secondary" disabled={$session.pending} onclick={() => controller.waitForChoice()}>Wait for choice</button>
        {/if}
        {#if pandemicsSkipLabel && selected.length > 0}
          <button
            class="secondary"
            disabled={$session.pending}
            onclick={() => {
              const response = controller.query<{ action: Move }>({
                kind: 'decision',
                values: [],
                payments: [],
              });
              controller.submit(response.action);
            }}
          >{pandemicsSkipLabel}</button>
        {/if}
        <button
          class="primary"
          class:wide={!mapChoice && !(pandemicsSkipLabel && selected.length > 0)}
          aria-label={!shipConversion && mapChoice && decision.max > 1 && selected.length
            ? `Confirm · ${selected.length}/${decision.max}`
            : undefined}
          disabled={!preview.action || $session.pending || (queuedExplorer && selected.length > 0)}
          title={queuedExplorer && selected.length ? 'Wait for choice' : preview.error || 'Confirm selection'}
          onclick={() => { if (!(queuedExplorer && selected.length) && preview.action) controller.submit(preview.action); }}
        >
          {shipConversion ? 'Convert' : selected.length === 0 && !decision.fields.length && decision.min === 0 ? pandemicsSkipLabel ?? (queuedExplorer ? 'Skip exploration' : 'Skip') : tribalStopChoice ? 'Continue' : 'Confirm'}{#if tribalStopChoice && selected.length}<ResourceAmount pile={{ food: 1 }} compact />{/if}<Check
            size={16}
          />
        </button>
      {/if}
      {#if !decision.objectiveExchange && preview.error && (selected.length > 0 || decision.fields.length)}<p class="inline-error">
          {preview.error}
        </p>{/if}
    </div>
  {/if}
  {#if $session.error}<p class="inline-error" role="alert">{$session.error}</p>{/if}
</section>

<style>
  .decision-storage-warning { display: flex; align-items: center; flex-wrap: wrap; gap: 4px; margin: 5px 0; font-size: .8rem; color: var(--warning, var(--ink)); }
  .queued-explorer-warning { padding: 12px 14px; border: 1px solid currentColor; border-radius: 8px; font-weight: 650; }
  .decision-options .exchange-option { flex-direction: column; }
  .exchange-option :global(.decision-option-content) { width: 100%; }
  .exchange-option > .exchange-selection, .exchange-option > .decision-selection { order: -1; align-self: flex-end; }
  .exchange-selection { display: inline-flex; align-items: center; gap: 3px; font-weight: 700; color: var(--ink); }
  .objective-exchange-footer { display: flex; flex-wrap: wrap; gap: 8px; }
  .objective-exchange-footer button { white-space: normal; flex: 1 1 180px; }
  @media (min-width: 761px) {
    :global(.play-layout) .action-panel.floating-panel.calendar-decision {
      width: min(460px, calc(100% - 40px));
    }
  }

  :global(.game-shell) .resource-decision .decision-heading h2 {
    min-width: 0;
    font-size: 20px;
    line-height: 1.25;
  }
  .resource-decision .decision-heading h2 :global(svg),
  .decision-heading > .icon-button {
    flex-shrink: 0;
  }

  :global(.game-shell) .announced-card,
  .announced-card {
    margin: 4px 0 12px;
    padding: 0;
    border: 1px solid var(--line);
    border-left: 4px solid var(--actor, var(--gold));
    border-radius: 10px;
    background: var(--paper2);
    overflow: hidden;
  }
  .announced-card-actors {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 8px;
    padding: 9px 12px;
    background: color-mix(in srgb, var(--actor, var(--gold)) 11%, var(--paper2));
    border-bottom: 1px solid var(--line);
  }
  .announced-actor-group {
    display: inline-flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }
  .announced-role {
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.02em;
    color: var(--muted);
  }
  .announced-player {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    max-width: 100%;
    padding: 2px 9px 2px 4px;
    border-radius: 999px;
    background: var(--paper);
    border: 1px solid color-mix(in srgb, var(--player, var(--line)) 48%, var(--line));
    font-size: 12.5px;
    line-height: 1.25;
    color: var(--ink);
  }
  .announced-player.targets-you {
    border-color: var(--gold, #b58a45);
    background: color-mix(in srgb, var(--gold, #b58a45) 14%, var(--paper));
  }
  .announced-player-mark {
    display: inline-grid;
    place-items: center;
    width: 22px;
    height: 22px;
    border-radius: 50%;
    background: color-mix(in srgb, var(--player, var(--gold)) 16%, var(--paper2));
    color: var(--player, var(--ink));
    flex-shrink: 0;
  }
  .announced-player strong {
    font-weight: 700;
    color: var(--ink);
  }
  .announced-player-name {
    color: var(--muted);
    font-size: 11.5px;
  }
  .announced-you-badge {
    padding: 1px 6px;
    border-radius: 999px;
    background: color-mix(in srgb, var(--gold, #b58a45) 26%, var(--paper2));
    color: var(--ink);
    font-size: 11px;
    font-weight: 700;
  }
  .announced-card-actors :global(.announced-target-arrow) {
    color: var(--muted);
    flex-shrink: 0;
  }
  .announced-card-body {
    padding: 11px 12px 12px;
  }
  .announced-card .play-card-header {
    flex-wrap: wrap;
    gap: 8px 12px;
  }
  .announced-card .play-card-header button {
    background: var(--paper);
  }
  .announced-card .card-use-rule {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    margin: 0;
  }
  .announced-card .card-use-rule :global(svg) { flex-shrink: 0; }
  .announced-card-cost {
    display: inline-flex;
    align-items: center;
    margin-left: 4px;
    padding-left: 6px;
    border-left: 1px solid var(--line);
  }
  .announced-card .announced-card-effect { margin: 8px 0 0; }
  .subterfuge-hand-heading {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    justify-content: space-between;
    gap: 2px 10px;
    margin: 2px 0 8px;
    font-size: 12.5px;
    font-weight: 650;
    color: var(--ink);
  }
  .subterfuge-hand-heading small {
    font-weight: 400;
    font-size: 11.5px;
    color: var(--muted);
  }
  .subterfuge-selection-summary {
    flex: 1 0 100%;
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    padding: 6px 10px;
    border-radius: 7px;
    border: 1px solid color-mix(in srgb, var(--gold, #b58a45) 45%, var(--line));
    background: color-mix(in srgb, var(--gold, #b58a45) 12%, var(--paper2));
    font-size: 12px;
    font-weight: 600;
    color: var(--ink);
  }
  .subterfuge-selection-summary :global(svg) {
    flex-shrink: 0;
    color: var(--gold, var(--ink));
  }
  @media (max-width: 760px) {
    :global(.game-shell) .announced-card {
      margin: 4px 0 10px;
      padding: 0;
    }
    .announced-card-actors {
      padding: 8px 10px;
    }
    .announced-card-body {
      padding: 9px 10px 10px;
    }
    .subterfuge-hand-heading {
      margin: 2px 0 6px;
    }
  }

  .tactics-opponent-status {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.6rem 0.75rem;
    margin: 0 0 0.75rem;
    border: 1px solid var(--line);
    border-radius: 6px;
    font-size: 0.85rem;
  }
  .tactics-opponent-status :global(svg) { flex: 0 0 auto; }

  .decision-card-group { grid-column: 1 / -1; margin: 1rem 0 .25rem; font-size: .95rem; padding-bottom: .5rem; border-bottom: 1px solid var(--line); }
  .decision-card-group:first-child { margin-top: 0; }
  .decision-card-group small { font-weight: normal; color: var(--muted); }

  .decision-options .decision-option > .recipient-food,
  .decision-options .decision-option > .market-gold-info {
    display: inline-flex;
    align-items: center;
    gap: 0.45rem;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
    flex: 0 0 auto;
    margin-left: auto;
    margin-right: 0.35rem;
  }
  .decision-options .decision-option.trade-market-option {
    align-items: center;
  }
  .decision-options .decision-option.trade-market-option > :global(.civilization-emblem),
  .decision-options .decision-option.trade-market-option > :global(svg) {
    flex: 0 0 auto;
  }
  .skip-route-count {
    opacity: 0.78;
    font-variant-numeric: tabular-nums;
  }
  .recipient-gold {
    display: inline-flex;
    align-items: center;
    gap: 0.2rem;
    color: var(--muted);
    font-size: 0.8rem;
  }
  .market-bonus-pill {
    display: inline-flex;
    align-items: center;
    gap: 0.15rem;
    padding: 0.12rem 0.42rem;
    border-radius: 999px;
    border: 1px solid var(--gold);
    background: #b6893926;
    color: var(--ink);
    font-size: 0.75rem;
    font-weight: 700;
  }
  .trade-market-summary {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem 0.75rem;
    margin: 0.5rem 0 0.65rem;
    padding: 0.5rem 0.7rem;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--paper2);
    font-size: 0.82rem;
  }
  .trade-market-routes,
  .trade-market-gold {
    display: inline-flex;
    align-items: center;
    gap: 0.3rem;
  }
  .trade-market-gold {
    margin-left: auto;
    color: var(--muted);
  }
  .trade-market-note {
    font-size: 0.75rem;
    color: var(--muted);
  }
  .trade-market-footer,
  .captive-capture-footer,
  .subterfuge-footer {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .trade-market-footer button,
  .captive-capture-footer button,
  .subterfuge-footer button {
    flex: 1 1 130px;
  }
  .captive-capture-label {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
  }
</style>
