<script lang="ts">
  import { X, ArrowRightLeft, Check, Clock3 } from 'lucide-svelte';
  import type { Controller } from './controller';
  import type { HandTradeCard, TeamTradeSide } from './types';
  import { printedCardName } from './card-names';
  import { validateTradeSides } from './team-trade';

  let { controller, onClose }: { controller: Controller; onClose: () => void } = $props();
  const session = $derived(controller.session);
  const trade = $derived($session.view?.teamTrading);
  const teammate = $derived($session.view?.teammateCards?.[0]);
  const own = $derived($session.game?.players.find(p => p.id === $session.seat));
  const other = $derived($session.game?.players.find(p => p.id === trade?.teammate));
  const ownCards = $derived([
    ...($session.view?.actionCards ?? []).map(c => ({ card: { ActionCard: c.id } as HandTradeCard, label: printedCardName(c.name) })),
    ...($session.view?.objectiveCards ?? []).map(c => ({ card: { ObjectiveCard: c.id } as HandTradeCard, label: c.objectives.map(o => printedCardName(o.name, 'objective')).join(' / ') })),
    ...($session.view?.wonderCards ?? []).map(c => ({ card: { Wonder: c.id } as HandTradeCard, label: printedCardName(c.name) })),
  ]);
  const otherCards = $derived([
    ...(teammate?.actionCards ?? []).map(c => ({ card: { ActionCard: c.id } as HandTradeCard, label: printedCardName(c.name) })),
    ...(teammate?.objectiveCards ?? []).map(c => ({ card: { ObjectiveCard: c.id } as HandTradeCard, label: c.objectives.map(o => printedCardName(o.name, 'objective')).join(' / ') })),
    ...(teammate?.wonderCards ?? []).map(c => ({ card: { Wonder: c.id } as HandTradeCard, label: printedCardName(c.name) })),
  ]);
  const resourceKeys = ['food', 'wood', 'ore', 'ideas', 'gold', 'mood_tokens', 'culture_tokens'] as const;
  const labels: Record<typeof resourceKeys[number], string> = {
    food: 'Food', wood: 'Wood', ore: 'Ore', ideas: 'Ideas', gold: 'Gold',
    mood_tokens: 'Mood tokens', culture_tokens: 'Culture tokens',
  };
  let give = $state<TeamTradeSide>({ resources: {}, cards: [] });
  let take = $state<TeamTradeSide>({ resources: {}, cards: [] });
  const error = $derived(validateTradeSides(give, take, own?.resources));
  const askNow = $derived(!!$session.view?.canPlay && !$session.view?.decision && !$session.view?.teamTrading?.blocking && !$session.playback);
  const canPost = $derived(!!trade?.canPost && !!teammate && !$session.pending && !$session.playback && !error);
  function updateResource(side: TeamTradeSide, key: typeof resourceKeys[number], event: Event) {
    const raw = Number((event.currentTarget as HTMLInputElement).value);
    side.resources[key] = Number.isFinite(raw) ? Math.min(255, Math.max(0, Math.trunc(raw))) : 0;
  }
  function toggleCard(side: TeamTradeSide, card: HandTradeCard) {
    const serialized = JSON.stringify(card);
    side.cards = side.cards.some(c => JSON.stringify(c) === serialized)
      ? side.cards.filter(c => JSON.stringify(c) !== serialized) : [...side.cards, card];
  }
  function post(mode: 'AskNow' | 'LeaveOpen') {
    if (!canPost || (mode === 'AskNow' && !askNow) || trade?.teammate == null) return;
    controller.submit({ Trade: { Post: { to: trade.teammate,
      give: { resources: { ...give.resources }, cards: [...give.cards] },
      take: { resources: { ...take.resources }, cards: [...take.cards] }, mode } } });
    give = { resources: {}, cards: [] };
    take = { resources: {}, cards: [] };
  }
  function show(node: HTMLDialogElement) { node.showModal(); return { destroy: () => node.close() }; }
  function cardLabel(card: HandTradeCard) {
    const entry = [...ownCards, ...otherCards].find(c => JSON.stringify(c.card) === JSON.stringify(card));
    return entry?.label ?? ('ActionCard' in card ? `Action #${card.ActionCard}` : 'ObjectiveCard' in card ? `Objective #${card.ObjectiveCard}` : String(card.Wonder));
  }
  function sideLabel(side: TeamTradeSide) {
    return [resourceKeys.filter(key => side.resources[key]).map(key => `${side.resources[key]} ${labels[key]}`).join(', '),
      side.cards.map(cardLabel).join(', ')].filter(Boolean).join(' · ') || 'Nothing';
  }
</script>

<dialog class="field-guide team-trade-dialog" aria-labelledby="team-trade-title" use:show
  onclose={onClose} onclick={(e) => { if (e.target === e.currentTarget) onClose(); }}
  onkeydown={(e) => { if (e.key === 'Escape') onClose(); }}>
  <button class="close-guide icon-button" data-panel-close aria-label="Close trade" onclick={onClose}><X size={20} /></button>
  <h2 id="team-trade-title"><ArrowRightLeft size={22} /> Trade</h2>
  <p class="guide-intro">Exchange with {teammate?.civilization ?? 'your teammate'} · No action cost. Match the total resources, tokens, and each card kind on both sides.</p>
  {#if trade?.offers.length}
    <section class="trade-offers" aria-label="Pending team trades">
      <h3>Pending offers</h3>
      {#each trade.offers as offer (offer.id)}
        <article class="trade-offer" aria-label={offer.to === $session.seat ? 'Incoming trade offer' : 'Outgoing trade offer'}>
          <div class="offer-heading"><strong>{offer.to === $session.seat ? 'Incoming' : 'Outgoing'}</strong>
            <span>{offer.mode === 'AskNow' ? 'Ask now' : 'Leave open'}</span></div>
          <p>Give: {sideLabel(offer.to === $session.seat ? offer.take : offer.give)}</p>
          <p>Receive: {sideLabel(offer.to === $session.seat ? offer.give : offer.take)}</p>
          <div class="offer-buttons">
            {#if offer.to === $session.seat}
              <button class="primary" disabled={!offer.acceptAction || $session.pending || !!$session.playback}
                title={!offer.acceptAction ? offer.mode === 'AskNow' ? 'Both players must still have the offered items' : 'Accept on your turn, when both players still have the offered items' : undefined}
                onclick={() => offer.acceptAction && controller.submit(offer.acceptAction)}><Check size={15} /> Accept</button>
              <button class="secondary" disabled={!offer.declineAction || $session.pending || !!$session.playback}
                onclick={() => offer.declineAction && controller.submit(offer.declineAction)}>Decline</button>
            {:else}
              <button class="secondary" disabled={!offer.cancelAction || $session.pending || !!$session.playback}
                onclick={() => offer.cancelAction && controller.submit(offer.cancelAction)}>Cancel</button>
            {/if}
          </div>
        </article>
      {/each}
    </section>
  {/if}
  {#if trade?.canPost && teammate}
    <section class="trade-builder" aria-label="Build a trade">
      <h3>New offer</h3>
      <div class="trade-sides">
        {#each [{ title: 'You give', side: give, player: own, cards: ownCards }, { title: 'You receive', side: take, player: other, cards: otherCards }] as column, index}
          <div class="trade-side">
            <h4>{column.title}</h4>
            <div class="trade-resources">
              {#each resourceKeys as key}
                <label><span>{labels[key]} <small>({column.player?.resources?.[key] ?? 0})</small></span>
                  <input aria-label={`${column.title} ${labels[key]}`} type="number" min="0" max={column.player?.resources?.[key] ?? 0}
                    value={column.side.resources[key] ?? 0} oninput={(event) => updateResource(index === 0 ? give : take, key, event)} /></label>
              {/each}
            </div>
            {#if column.cards.length}
              <fieldset><legend>Cards</legend>
                {#each column.cards as entry (JSON.stringify(entry.card))}
                  <label class="card-choice"><input type="checkbox" checked={column.side.cards.some(card => JSON.stringify(card) === JSON.stringify(entry.card))}
                    onchange={() => toggleCard(index === 0 ? give : take, entry.card)} />{entry.label}</label>
                {/each}
              </fieldset>
            {/if}
          </div>
        {/each}
      </div>
      {#if error}<p class="trade-hint" role="status">{error}</p>{/if}
      <div class="trade-submit">
        <button class="primary" disabled={!canPost || !askNow} title={!askNow ? 'Ask now is available only on your active turn' : undefined}
          onclick={() => post('AskNow')}><Check size={15} /> Ask now</button>
        <button class="secondary" disabled={!canPost} onclick={() => post('LeaveOpen')}><Clock3 size={15} /> Leave open</button>
      </div>
      <p class="trade-hint">Ask now requests an immediate answer; Leave open lets your teammate accept on their turn. Both sides must still own the offered items when accepting.</p>
    </section>
  {:else if !trade?.offers.length}
    <p class="trade-hint">Trades are available to teammates during the game.</p>
  {/if}
  {#if $session.error}<p class="inline-error" role="alert">{$session.error}</p>{/if}
</dialog>

<style>
  .team-trade-dialog { width: min(94vw, 820px); max-height: 88vh; overflow-y: auto; }
  .team-trade-dialog h2 { display: flex; align-items: center; gap: 8px; }
  .trade-offers { margin: 18px 0; }
  .trade-offers h3, .trade-builder h3 { margin: 0 0 10px; }
  .trade-offer { border: 1px solid var(--line); background: var(--paper2); border-radius: 7px; padding: 10px 14px; margin-bottom: 8px; }
  .trade-offer p { margin: 6px 0; font-size: 13px; overflow-wrap: anywhere; }
  .offer-heading, .offer-buttons, .trade-submit { display: flex; align-items: center; gap: 9px; flex-wrap: wrap; }
  .offer-heading span { font-size: 12px; color: var(--muted); }
  .offer-buttons { margin-top: 10px; }
  .trade-builder { border-top: 1px solid var(--line); padding-top: 17px; }
  .trade-sides { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 12px; }
  .trade-side { border: 1px solid var(--line); border-radius: 7px; padding: 12px; min-width: 0; }
  .trade-side h4 { margin: 0 0 9px; }
  .trade-resources { display: grid; gap: 5px; }
  .trade-resources label { display: flex; align-items: center; justify-content: space-between; gap: 5px; font-size: 13px; }
  .trade-resources small { color: var(--muted); }
  .trade-resources input { width: 58px; padding: 5px; box-sizing: border-box; }
  .trade-side fieldset { display: grid; gap: 6px; margin-top: 10px; border: 1px solid var(--line); min-width: 0; }
  .trade-side legend { font-size: 12px; }
  .card-choice { display: flex; align-items: start; gap: 7px; font-size: 13px; overflow-wrap: anywhere; }
  .trade-submit { margin-top: 14px; }
  .offer-buttons button, .trade-submit button { display: inline-flex; gap: 6px; align-items: center; padding: 8px 12px; }
  .trade-hint { color: var(--muted); font-size: 12px; line-height: 1.5; }
  @media(max-width: 600px) {
    .trade-sides { gap: 8px; }
    .trade-side { padding: 8px; }
    .trade-resources label { font-size: 11px; gap: 3px; }
    .trade-resources input { width: 48px; padding: 4px; }
    .trade-side fieldset { margin-inline: 0; padding: 6px; }
    .card-choice { font-size: 11px; gap: 4px; }
    .trade-submit { position: sticky; bottom: 0; padding: 8px 0; background: var(--paper); }
  }
</style>
