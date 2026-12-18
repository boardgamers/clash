<script lang="ts">
  import {
    X, ArrowRightLeft, Check, Clock3, Minus, Plus,
    Wheat, Trees, Mountain, Lightbulb, Coins, Smile, Drama,
    Layers, Target, Landmark, TriangleAlert,
  } from 'lucide-svelte';
  import type { Controller } from './controller';
  import { resourceNames, type HandTradeCard, type Pile, type TeamTradeSide } from './types';
  import { printedCardName } from './card-names';
  import { cardMarked, hasTradeSelection, isMarkedCardTrade, validateTradeSides, tradeBalanceHint, teamTradeStorageWaste } from './team-trade';
  import TradableBadge from './TradableBadge.svelte';
  import { pileText } from './model';
  import ResourceAmount from './ResourceAmount.svelte';
  import ResourceText from './ResourceText.svelte';

  let { controller, onClose }: { controller: Controller; onClose: () => void } = $props();
  const session = $derived(controller.session);
  const trade = $derived($session.view?.teamTrading);
  const teammate = $derived($session.view?.teammateCards?.[0]);
  const own = $derived($session.game?.players.find(p => p.id === $session.seat));
  const other = $derived($session.game?.players.find(p => p.id === trade?.teammate));

  const materialKeys = ['food', 'wood', 'ore', 'ideas', 'gold'] as const;
  const tokenKeys = ['mood_tokens', 'culture_tokens'] as const;
  type TradeKey = typeof materialKeys[number] | typeof tokenKeys[number];
  const icons = {
    food: Wheat, wood: Trees, ore: Mountain, ideas: Lightbulb, gold: Coins,
    mood_tokens: Smile, culture_tokens: Drama,
  };

  type TradeTab = 'resources' | 'tokens' | 'cards';
  let tab = $state<TradeTab>('resources');
  let give = $state<TeamTradeSide>({ resources: {}, cards: [] });
  let take = $state<TeamTradeSide>({ resources: {}, cards: [] });

  const ownCards = $derived([
    ...($session.view?.actionCards ?? []).map(c => ({ kind: 'action' as const, card: { ActionCard: c.id } as HandTradeCard, label: printedCardName(c.name) })),
    ...($session.view?.objectiveCards ?? []).map(c => ({ kind: 'objective' as const, card: { ObjectiveCard: c.id } as HandTradeCard, label: c.objectives.map(o => printedCardName(o.name, 'objective')).join(' / ') })),
    ...($session.view?.wonderCards ?? []).map(c => ({ kind: 'wonder' as const, card: { Wonder: c.id } as HandTradeCard, label: printedCardName(c.name) })),
  ]);
  const otherCards = $derived([
    ...(teammate?.actionCards ?? []).map(c => ({ kind: 'action' as const, card: { ActionCard: c.id } as HandTradeCard, label: printedCardName(c.name) })),
    ...(teammate?.objectiveCards ?? []).map(c => ({ kind: 'objective' as const, card: { ObjectiveCard: c.id } as HandTradeCard, label: c.objectives.map(o => printedCardName(o.name, 'objective')).join(' / ') })),
    ...(teammate?.wonderCards ?? []).map(c => ({ kind: 'wonder' as const, card: { Wonder: c.id } as HandTradeCard, label: printedCardName(c.name) })),
  ]);
  const cardGroups = $derived([
    { kind: 'action' as const, label: 'Action cards', icon: Layers,
      own: ownCards.filter(c => c.kind === 'action'), other: otherCards.filter(c => c.kind === 'action') },
    { kind: 'objective' as const, label: 'Objectives', icon: Target,
      own: ownCards.filter(c => c.kind === 'objective'), other: otherCards.filter(c => c.kind === 'objective') },
    { kind: 'wonder' as const, label: 'Wonders', icon: Landmark,
      own: ownCards.filter(c => c.kind === 'wonder'), other: otherCards.filter(c => c.kind === 'wonder') },
  ].filter(group => group.own.length > 0 && group.other.length > 0));
  const hasSwappableCards = $derived(cardGroups.length > 0);
  $effect(() => {
    if (tab === 'cards' && !hasSwappableCards) switchTab('resources');
  });

  const blockingIncoming = $derived(trade?.offers.find(o => o.to === $session.seat && o.mode === 'AskNow') ?? null);
  const blockingOutgoing = $derived(trade?.offers.find(o => o.from === $session.seat && o.mode === 'AskNow') ?? null);
  const blockingPrompt = $derived(blockingIncoming ?? blockingOutgoing);
  const visibleOffers = $derived(blockingPrompt ? [blockingPrompt] : (trade?.offers ?? []));
  const activeKeys = $derived<readonly TradeKey[]>(tab === 'resources' ? materialKeys : tokenKeys);
  const hasSelection = $derived(hasTradeSelection(give, take));
  const error = $derived(validateTradeSides(give, take, own?.resources));
  const balanceHint = $derived(tradeBalanceHint(give, take, own?.resources));
  const tradeLimitReached = $derived((trade?.completedThisTurn ?? 0) >= (trade?.maxTradesPerTurn ?? 5));
  const askLimitReached = $derived((trade?.asksThisTurn ?? 0) >= (trade?.maxAsksPerTurn ?? 3));
  const markedCardTrade = $derived(isMarkedCardTrade($session.view, give, take));
  const instantSwap = $derived(markedCardTrade && !!trade?.canSwap);
  const isTeamTurn = $derived(
    $session.game?.current_player_index === $session.seat ||
      (trade?.teammate != null && $session.game?.current_player_index === trade.teammate),
  );
  const resourceSelectionCount = $derived(
    Math.max(sideTotal(give, materialKeys), sideTotal(take, materialKeys)),
  );
  const tokenSelectionCount = $derived(
    Math.max(sideTotal(give, tokenKeys), sideTotal(take, tokenKeys)),
  );
  const cardSelectionCount = $derived(Math.max(give.cards.length, take.cards.length));
  const askNow = $derived(
    (instantSwap
      || (trade?.canAskNow ?? (!!$session.view?.canPlay && !$session.view?.decision && !trade?.blocking)))
      && !$session.playback,
  );
  const leaveOpenAllowed = $derived((trade?.canLeaveOpen ?? !!trade?.canPost) && !$session.playback);
  const canPost = $derived(!!trade?.canPost && !!teammate && !$session.pending && !$session.playback && !error);

  function switchTab(next: TradeTab) {
    if (tab === next) return;
    tab = next;
  }
  function clearDraft() {
    give = { resources: {}, cards: [] };
    take = { resources: {}, cards: [] };
  }
  function stepResource(side: TeamTradeSide, key: TradeKey, delta: number, max: number) {
    const next = Math.min(255, Math.min(max, Math.max(0, (side.resources[key] ?? 0) + delta)));
    side.resources[key] = next;
  }
  function sideTotal(side: TeamTradeSide, keys: readonly TradeKey[]) {
    return keys.reduce((sum, key) => sum + (side.resources[key] ?? 0), 0);
  }
  function hasCard(side: TeamTradeSide, card: HandTradeCard) {
    const serialized = JSON.stringify(card);
    return side.cards.some(c => JSON.stringify(c) === serialized);
  }
  function toggleCard(side: TeamTradeSide, card: HandTradeCard) {
    const serialized = JSON.stringify(card);
    side.cards = side.cards.some(c => JSON.stringify(c) === serialized)
      ? side.cards.filter(c => JSON.stringify(c) !== serialized) : [...side.cards, card];
  }
  function post(mode: 'AskNow' | 'LeaveOpen') {
    if (!canPost || (mode === 'AskNow' && !askNow) || (mode === 'LeaveOpen' && !leaveOpenAllowed) || trade?.teammate == null) return;
    controller.submit({ Trade: { Post: { to: trade.teammate,
      give: { resources: { ...give.resources }, cards: [...give.cards] },
      take: { resources: { ...take.resources }, cards: [...take.cards] }, mode } } });
    give = { resources: {}, cards: [] };
    take = { resources: {}, cards: [] };
  }
  function show(node: HTMLDialogElement) { node.showModal(); return { destroy: () => node.close() }; }
  function hasResources(pile: Pile) { return Object.values(pile).some(n => (n ?? 0) > 0); }
  function cardIcon(card: HandTradeCard) {
    return 'ActionCard' in card ? Layers : 'ObjectiveCard' in card ? Target : Landmark;
  }
  function cardLabel(card: HandTradeCard) {
    const entry = [...ownCards, ...otherCards].find(c => JSON.stringify(c.card) === JSON.stringify(card));
    return entry?.label ?? ('ActionCard' in card ? `Action #${card.ActionCard}` : 'ObjectiveCard' in card ? `Objective #${card.ObjectiveCard}` : String(card.Wonder));
  }
</script>

{#snippet storageWarnings(outgoing: Pile, incoming: Pile)}
  <div class="trade-storage-warnings" role="status" aria-atomic="true">
    {#each [
      { player: own, give: outgoing, receive: incoming },
      { player: other, give: incoming, receive: outgoing },
    ] as recipient}
      {@const waste = teamTradeStorageWaste(recipient.player, recipient.give, recipient.receive)}
      {#if hasResources(waste)}
        <p class="trade-storage-warning" data-player={recipient.player?.id}>
          <TriangleAlert size={15} aria-hidden="true" />
          <strong><ResourceText text={recipient.player?.civilization ?? ''} /></strong>
          <ResourceText text="Storage limit:" />
          <ResourceText text={`${pileText(waste)} will be lost to the storage limit`} />
        </p>
      {/if}
    {/each}
  </div>
{/snippet}

<dialog class="field-guide team-trade-dialog" aria-labelledby="team-trade-title" use:show
  onclose={onClose} onclick={(e) => { if (e.target === e.currentTarget) onClose(); }}
  onkeydown={(e) => { if (e.key === 'Escape') onClose(); }}>
  <button class="close-guide icon-button" data-panel-close aria-label="Close trade" onclick={onClose}><X size={20} /></button>
  <h2 id="team-trade-title">
    <ArrowRightLeft size={20} aria-hidden="true" />
    <span>Trade</span>
    {#if teammate}<span class="trade-partner">· {teammate.civilization}</span>{/if}
  </h2>

  {#if visibleOffers.length}
    <section class="trade-offers" aria-label="Pending team trades">
      {#if !blockingPrompt}<h3>Pending offers</h3>{/if}
      {#each visibleOffers as offer (offer.id)}
        {@const incoming = offer.to === $session.seat}
        {@const myGive = incoming ? offer.take : offer.give}
        {@const myReceive = incoming ? offer.give : offer.take}
        <article class="trade-offer" aria-label={incoming ? 'Incoming trade offer' : 'Outgoing trade offer'}>
          <div class="offer-heading">
            <strong>{incoming ? 'Incoming' : 'Outgoing'}</strong>
            <span class="offer-mode">{offer.mode === 'AskNow' ? 'Ask now' : 'Leave open'}</span>
          </div>
          <div class="offer-exchange">
            <div class="offer-side">
              <span class="offer-side-label">You give</span>
              <div class="offer-items">
                {#if hasResources(myGive.resources)}<ResourceAmount pile={myGive.resources} />{/if}
                {#each myGive.cards as card (JSON.stringify(card))}
                  {@const Icon = cardIcon(card)}
                  <span class="offer-card-tag"><Icon size={12} aria-hidden="true" />{cardLabel(card)}</span>
                {/each}
              </div>
            </div>
            <ArrowRightLeft size={14} class="offer-arrow" aria-hidden="true" />
            <div class="offer-side">
              <span class="offer-side-label">You receive</span>
              <div class="offer-items">
                {#if hasResources(myReceive.resources)}<ResourceAmount pile={myReceive.resources} />{/if}
                {#each myReceive.cards as card (JSON.stringify(card))}
                  {@const Icon = cardIcon(card)}
                  <span class="offer-card-tag"><Icon size={12} aria-hidden="true" />{cardLabel(card)}</span>
                {/each}
              </div>
            </div>
          </div>
          {@render storageWarnings(myGive.resources, myReceive.resources)}
          <div class="offer-buttons">
            {#if incoming}
              {@const acceptBlockedReason = offer.acceptAction
                ? null
                : tradeLimitReached
                  ? 'Trade limit reached for this turn'
                  : offer.mode === 'LeaveOpen' && !isTeamTurn
                    ? 'Available on your or your teammate’s turn'
                    : 'Both players must still have the offered items'}
              <button class="primary" disabled={!offer.acceptAction || $session.pending || !!$session.playback}
                title={acceptBlockedReason ?? undefined}
                onclick={() => offer.acceptAction && controller.submit(offer.acceptAction)}><Check size={15} /> Accept</button>
              <button class="secondary" disabled={!offer.declineAction || $session.pending || !!$session.playback}
                onclick={() => offer.declineAction && controller.submit(offer.declineAction)}>Decline</button>
              {#if acceptBlockedReason}<span class="offer-waiting">{acceptBlockedReason}</span>{/if}
            {:else}
              <button class="secondary" disabled={!offer.cancelAction || $session.pending || !!$session.playback}
                onclick={() => offer.cancelAction && controller.submit(offer.cancelAction)}>Cancel</button>
              {#if offer.mode === 'AskNow'}
                <span class="offer-waiting">Waiting for {teammate?.civilization ?? 'teammate'}…</span>
              {/if}
            {/if}
          </div>
        </article>
      {/each}
    </section>
  {/if}

  {#if trade?.canPost && teammate && !blockingPrompt}
    <section class="trade-builder" class:after-offers={visibleOffers.length > 0} aria-label="Build a trade">
      {#if visibleOffers.length}<h3>New offer</h3>{/if}
      <nav class="trade-tabs" aria-label="Trade category">
        <button type="button" class:chosen={tab === 'resources'} aria-pressed={tab === 'resources'}
          onclick={() => switchTab('resources')}><Wheat size={15} />Resources{#if resourceSelectionCount > 0}<span class="tab-count" aria-hidden="true">{resourceSelectionCount}</span>{/if}</button>
        <button type="button" class:chosen={tab === 'tokens'} aria-pressed={tab === 'tokens'}
          onclick={() => switchTab('tokens')}><Drama size={15} />Tokens{#if tokenSelectionCount > 0}<span class="tab-count" aria-hidden="true">{tokenSelectionCount}</span>{/if}</button>
        {#if hasSwappableCards}
          <button type="button" class:chosen={tab === 'cards'} aria-pressed={tab === 'cards'}
            onclick={() => switchTab('cards')}><Layers size={15} />Cards{#if cardSelectionCount > 0}<span class="tab-count" aria-hidden="true">{cardSelectionCount}</span>{/if}</button>
        {/if}
        {#if trade}
          <span class="trade-quota" title="Trades completed this turn">
            {trade.completedThisTurn}/{trade.maxTradesPerTurn} trades
          </span>
        {/if}
      </nav>

      {#if tab === 'cards'}
        <div class="trade-sides trade-card-columns">
          <h4>You give{#if give.cards.length} <span class="side-total">{give.cards.length}</span>{/if}</h4>
          <h4>You receive{#if take.cards.length} <span class="side-total">{take.cards.length}</span>{/if}</h4>
        </div>
        <div class="trade-card-groups">
          {#each cardGroups as group (group.kind)}
            {@const GroupIcon = group.icon}
            <div class="trade-card-group">
              <div class="trade-card-group-title"><GroupIcon size={13} aria-hidden="true" /><span>{group.label}</span></div>
              <div class="trade-sides">
                {#each [{ side: give, cards: group.own }, { side: take, cards: group.other }] as column, idx}
                  <div class="trade-card-list">
                    {#each column.cards as entry (JSON.stringify(entry.card))}
                      {@const picked = hasCard(column.side, entry.card)}
                      <button type="button" class="trade-card-chip" class:picked aria-pressed={picked}
                        onclick={() => toggleCard(idx === 0 ? give : take, entry.card)}>
                        <span class="trade-card-name">{entry.label}</span>
                        {#if idx === 1 && trade?.teammate != null && cardMarked($session.view, trade.teammate, entry.card)}<TradableBadge />{/if}
                        {#if picked}<Check size={13} aria-hidden="true" />{/if}
                      </button>
                    {/each}
                  </div>
                {/each}
              </div>
            </div>
          {/each}
        </div>
      {:else}
        <div class="trade-sides">
          {#each [
            { title: 'You give', side: give, otherSide: take, player: own },
            { title: 'You receive', side: take, otherSide: give, player: other },
          ] as column, index}
            {@const total = sideTotal(column.side, activeKeys)}
            <div class="trade-side">
              <h4><span>{column.title}</span>{#if total > 0}<span class="side-total">{total}</span>{/if}</h4>
              <div class="trade-steppers">
                {#each activeKeys as key}
                  {@const Icon = icons[key]}
                  {@const avail = column.player?.resources?.[key] ?? 0}
                  {@const amount = column.side.resources[key] ?? 0}
                  {@const oppositeAmount = column.otherSide.resources[key] ?? 0}
                  <div class="trade-stepper-row" class:picked={amount > 0}>
                    <span class="trade-item-meta" title={`${resourceNames[key]} · ${avail}`}>
                      <span class={`resource-icon ${key}`}><Icon size={15} strokeWidth={1.8} aria-hidden="true" /></span>
                      <span class="trade-item-name">{resourceNames[key]}</span>
                      <span class="trade-stock" aria-label={`${avail} available`}>{avail}</span>
                    </span>
                    <div class="trade-stepper">
                      <button type="button" class="step-btn"
                        aria-label={`${column.title}: remove ${resourceNames[key]}`}
                        disabled={amount <= 0}
                        onclick={() => stepResource(index === 0 ? give : take, key, -1, avail)}><Minus size={13} /></button>
                      <output class:nonzero={amount > 0} aria-label={`${column.title} ${resourceNames[key]}`}>{amount}</output>
                      <button type="button" class="step-btn"
                        aria-label={`${column.title}: add ${resourceNames[key]}`}
                        disabled={amount >= avail || oppositeAmount > 0}
                        title={oppositeAmount > 0 ? 'Selected on the other side' : undefined}
                        onclick={() => stepResource(index === 0 ? give : take, key, 1, avail)}><Plus size={13} /></button>
                    </div>
                  </div>
                {/each}
              </div>
            </div>
          {/each}
        </div>
      {/if}

      {@render storageWarnings(give.resources, take.resources)}
      {#if hasSelection && balanceHint}<p class="trade-hint trade-error" role="status">{balanceHint}</p>{/if}
      <div class="trade-submit">
        <button class="primary" disabled={!canPost || !askNow}
          title={instantSwap ? 'Swap immediately using your teammate’s tradable cards' : askNow ? 'Ask your teammate for an immediate answer' : tradeLimitReached ? 'Trade limit reached for this turn' : askLimitReached ? 'Ask now limit reached for this turn' : 'Available only on your active turn'}
          onclick={() => post('AskNow')}><Check size={15} /> {instantSwap ? 'Swap now' : 'Ask now'}</button>
        <button class="secondary" disabled={!canPost || !leaveOpenAllowed}
          title={leaveOpenAllowed ? 'Let your teammate accept on either of your turns' : 'Too many open teammate offers'}
          onclick={() => post('LeaveOpen')}><Clock3 size={15} /> Leave open</button>
        {#if hasSelection}
          <button type="button" class="secondary trade-clear" onclick={clearDraft}>Clear</button>
        {/if}
      </div>
    </section>
  {:else if !visibleOffers.length}
    <p class="trade-hint">Trades are available to teammates during the game.</p>
  {/if}
  {#if $session.error}<p class="inline-error" role="alert">{$session.error}</p>{/if}
</dialog>

<style>
  .trade-storage-warning {
    display: flex; align-items: center; flex-wrap: wrap; gap: 4px;
    margin: 5px 0; font-size: .8rem; color: var(--warning, var(--ink));
  }
  .trade-storage-warning :global(svg) { flex-shrink: 0; }
  .team-trade-dialog { width: min(94vw, 620px); max-height: 88dvh; padding: 24px 26px; overflow-y: auto; }
  .team-trade-dialog h2 {
    display: flex; align-items: baseline; gap: 8px; flex-wrap: wrap;
    font-size: 26px; line-height: 1.15; margin: 0 0 14px; padding-right: 34px;
  }
  .team-trade-dialog h2 :global(svg) { align-self: center; color: var(--green); }
  .trade-partner { font-family: 'DM Sans', sans-serif; font-size: 14px; color: var(--muted); font-weight: 500; }
  .trade-quota {
    margin-left: auto; font-family: 'DM Sans', sans-serif; font-size: 11px; font-weight: 600;
    color: var(--muted); background: var(--paper2); border: 1px solid var(--line);
    border-radius: 999px; padding: 2px 8px; font-variant-numeric: tabular-nums;
  }
  .tab-count {
    font-size: 10px; font-weight: 700; font-variant-numeric: tabular-nums;
    background: var(--gold, #b58a45); color: var(--paper);
    border-radius: 999px; min-width: 16px; padding: 0 5px; line-height: 16px; text-align: center;
  }
  .trade-clear { margin-left: auto; }

  .trade-offers { display: grid; gap: 10px; }
  .trade-offers h3, .trade-builder h3 { font-size: 16px; margin: 0 0 4px; color: var(--ink); }
  .trade-offer {
    border: 1px solid var(--line); background: var(--paper2);
    border-radius: 8px; padding: 12px 14px; display: grid; gap: 10px;
  }
  .offer-heading { display: flex; align-items: center; gap: 8px; font-size: 13px; }
  .offer-mode {
    font-size: 11px; color: var(--muted); background: var(--paper);
    border: 1px solid var(--line); border-radius: 999px; padding: 1px 8px;
  }
  .offer-exchange {
    display: flex; align-items: center; gap: 6px 12px; flex-wrap: wrap;
    background: var(--paper); border: 1px solid var(--line); border-radius: 6px; padding: 8px 10px;
  }
  .offer-side { display: inline-flex; align-items: center; gap: 6px; flex-wrap: wrap; flex: 0 1 auto; min-width: 0; }
  .offer-side-label { font-size: 11px; color: var(--muted); font-weight: 500; white-space: nowrap; }
  .offer-items { display: inline-flex; align-items: center; gap: 6px; flex-wrap: wrap; }
  .offer-exchange :global(.offer-arrow) { color: var(--muted); flex-shrink: 0; }
  .offer-card-tag {
    display: inline-flex; align-items: center; gap: 4px; font-size: 12px;
    background: var(--paper2); border: 1px solid var(--line); border-radius: 4px; padding: 2px 7px;
  }
  .offer-buttons, .trade-submit { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  .offer-waiting { font-size: 12px; color: var(--muted); }
  .offer-buttons button, .trade-submit button {
    display: inline-flex; gap: 6px; align-items: center; min-height: 36px; padding: 7px 13px; font-size: 12px;
  }

  .trade-builder.after-offers { border-top: 1px solid var(--line); margin-top: 14px; padding-top: 14px; }
  .trade-tabs {
    display: flex; align-items: center; gap: 6px; flex-wrap: wrap;
    border-bottom: 1px solid var(--line); padding-bottom: 10px; margin-bottom: 12px;
  }
  .trade-tabs button {
    display: inline-flex; align-items: center; gap: 6px;
    border: 1px solid transparent; border-radius: 5px; background: transparent;
    padding: 6px 11px; color: var(--muted); font-size: 13px;
  }
  .trade-tabs button.chosen {
    background: var(--paper2); color: var(--ink); border-color: var(--gold, #b58a45);
  }

  .trade-sides { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 10px; }
  .trade-side {
    border: 1px solid var(--line); border-radius: 8px; padding: 10px;
    background: var(--paper); min-width: 0;
  }
  .trade-side h4, .trade-card-columns h4 {
    display: flex; align-items: center; justify-content: space-between;
    margin: 0 0 8px; font-family: 'DM Sans', sans-serif; font-size: 12px;
    font-weight: 600; color: var(--muted); text-transform: uppercase; letter-spacing: 0.4px;
  }
  .side-total {
    font-variant-numeric: tabular-nums; font-size: 11px; font-weight: 700;
    color: var(--ink); background: var(--paper2); border: 1px solid var(--gold, #b58a45);
    border-radius: 999px; min-width: 20px; padding: 0 6px; text-align: center;
  }

  .trade-steppers { display: grid; gap: 6px; }
  .trade-stepper-row {
    display: flex; align-items: center; justify-content: space-between; gap: 6px;
    padding: 4px 6px; border-radius: 6px; border: 1px solid transparent;
    background: var(--paper2);
  }
  .trade-stepper-row.picked { border-color: var(--gold, #b58a45); }
  .trade-item-meta { display: flex; align-items: center; gap: 6px; min-width: 0; }
  .trade-item-meta .resource-icon { width: 24px; height: 24px; }
  .trade-item-meta .resource-icon :global(svg) { fill: currentColor; fill-opacity: 0.45; }
  .trade-item-name { font-size: 12px; color: var(--ink); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .trade-stock { font-size: 11px; color: var(--muted); font-variant-numeric: tabular-nums; }
  .trade-stepper { display: inline-flex; align-items: center; gap: 3px; flex-shrink: 0; }
  .step-btn {
    width: 26px; height: 26px; display: grid; place-items: center;
    border: 1px solid var(--line); border-radius: 4px; background: var(--paper); color: var(--ink);
  }
  .step-btn:hover:not(:disabled) { border-color: var(--gold, #b58a45); }
  .trade-stepper output {
    min-width: 18px; text-align: center; font-size: 13px;
    font-variant-numeric: tabular-nums; color: var(--muted);
  }
  .trade-stepper output.nonzero { color: var(--ink); font-weight: 700; }

  .trade-card-columns { margin-bottom: 4px; padding: 0 2px; }
  .trade-card-columns h4 { margin: 0; }
  .trade-card-groups { display: grid; gap: 10px; }
  .trade-card-group {
    border: 1px solid var(--line); border-radius: 8px; padding: 8px 10px; background: var(--paper2);
  }
  .trade-card-group-title {
    display: flex; align-items: center; gap: 5px;
    font-size: 11px; font-weight: 600; color: var(--muted); margin-bottom: 6px;
  }
  .trade-card-list { display: grid; gap: 5px; align-content: start; }
  .trade-card-chip {
    display: flex; align-items: center; justify-content: space-between; flex-wrap: wrap; gap: 6px;
    text-align: left; font-size: 12px; padding: 6px 8px; border-radius: 5px;
    border: 1px solid var(--line); background: var(--paper); color: var(--ink);
    overflow-wrap: anywhere;
  }
  .trade-card-name { flex: 1 1 80px; min-width: 0; }
  .trade-card-chip.picked {
    border-color: var(--gold, #b58a45); background: color-mix(in srgb, var(--gold, #b58a45) 14%, var(--paper));
    font-weight: 600;
  }

  .trade-submit { margin-top: 12px; }
  .trade-hint { color: var(--muted); font-size: 12px; line-height: 1.4; margin: 10px 0 0; }
  .trade-error { color: var(--ink); }

  .trade-item-meta .resource-icon.food { color: #b58024; }
  .trade-item-meta .resource-icon.wood { color: #33844d; }
  .trade-item-meta .resource-icon.ore { color: #527eac; }
  .trade-item-meta .resource-icon.ideas { color: #cd9c20; }
  .trade-item-meta .resource-icon.gold { color: #c48b18; }
  .trade-item-meta .resource-icon.mood_tokens { color: #cf862e; }
  .trade-item-meta .resource-icon.culture_tokens { color: #a75f96; }
  :global(.dark) .trade-item-meta .resource-icon { background: color-mix(in srgb, currentColor 16%, var(--paper)); }
  :global(.dark) .trade-item-meta .resource-icon.food { color: #d4b975; }
  :global(.dark) .trade-item-meta .resource-icon.wood { color: #a5c995; }
  :global(.dark) .trade-item-meta .resource-icon.ore { color: #abc4db; }
  :global(.dark) .trade-item-meta .resource-icon.ideas { color: #d9c68a; }
  :global(.dark) .trade-item-meta .resource-icon.gold { color: #e1ba65; }
  :global(.dark) .trade-item-meta .resource-icon.mood_tokens { color: #dbb17c; }
  :global(.dark) .trade-item-meta .resource-icon.culture_tokens { color: #c7a5ca; }

  @media (max-width: 560px) {
    .team-trade-dialog { padding: 14px 12px; }
    .team-trade-dialog h2 { font-size: 21px; margin-bottom: 10px; }
    .trade-tabs { gap: 4px; padding-bottom: 8px; margin-bottom: 10px; }
    .trade-tabs button { padding: 5px 8px; font-size: 12px; gap: 4px; }
    .trade-sides { gap: 6px; }
    .trade-side { padding: 7px; }
    .trade-item-name { display: none; }
    .trade-stepper-row { padding: 3px 4px; gap: 4px; }
    .trade-item-meta { gap: 4px; }
    .trade-item-meta .resource-icon { width: 22px; height: 22px; }
    .step-btn { width: 24px; height: 24px; }
    .trade-stepper output { min-width: 15px; font-size: 12px; }
    .trade-card-group { padding: 7px; }
    .trade-card-chip { padding: 5px 7px; font-size: 11px; }
    .trade-submit { position: sticky; bottom: 0; padding: 8px 0 2px; background: var(--paper); }
  }
</style>
