//! Atomic, zero-cost exchanges between the two human seats on a team.
use crate::action::Action;
use crate::card::{HandCard, HandCardLocation, log_card_transfer};
use crate::events::EventOrigin;
use crate::game::{Game, GameState};
use crate::log::{
    ActionLogBalance, ActionLogEntry, add_action_log_item, add_log_action, current_turn_log,
    current_turn_log_mut,
};

pub const MAX_COMPLETED_TRADES_PER_TURN: usize = 5;
pub const MAX_ASK_NOW_PER_TURN: u8 = 3;
pub const MAX_OPEN_OFFERS_PER_PLAYER: usize = 8;
use crate::objective_card::{deinit_objective_card, init_objective_card};
use crate::resource::{ResourceType, lose_resources};
use crate::resource_pile::ResourcePile;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum TradeMode {
    AskNow,
    LeaveOpen,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct TradeSide {
    #[serde(default)]
    pub resources: ResourcePile,
    #[serde(default)]
    pub cards: Vec<HandCard>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct TradeOffer {
    pub id: u64,
    pub from: usize,
    pub to: usize,
    pub give: TradeSide,
    pub take: TradeSide,
    pub mode: TradeMode,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct TradeMark {
    pub player: usize,
    pub card: HandCard,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum TradeAction {
    Post {
        to: usize,
        give: TradeSide,
        take: TradeSide,
        mode: TradeMode,
    },
    Respond {
        id: u64,
        accept: bool,
    },
    Cancel {
        id: u64,
    },
    Mark {
        card: HandCard,
        marked: bool,
    },
    Swap {
        with: usize,
        give: HandCard,
        take: HandCard,
    },
    // Retained history only: unlogged negotiations and marks are embedded in
    // the accepted transaction, never trusted as externally submitted actions.
    Commit {
        offer: TradeOffer,
    },
    // Distinct recorded action: unlike a teammate's explicit acceptance, this
    // was authorized by marks and may be withdrawn by the turn owner.
    AutoCommit {
        offer: TradeOffer,
    },
    SwapCommit {
        with: usize,
        give: HandCard,
        take: HandCard,
        // Missing in older saves: historical swaps stay sealed. New swaps
        // reserve a revision to invalidate Redo after later metadata edits.
        #[serde(default)]
        revision: u64,
    },
}

#[must_use]
pub fn prompt(game: &Game) -> Option<&TradeOffer> {
    game.trade_offers
        .iter()
        .find(|o| o.mode == TradeMode::AskNow)
}

#[must_use]
pub fn completed_trades_this_turn(game: &Game) -> usize {
    if game.log.is_empty() {
        return 0;
    }
    current_turn_log(game)
        .actions
        .iter()
        .take(game.log_index)
        .filter(|entry| {
            matches!(
                entry.action,
                Action::Trade(
                    TradeAction::Commit { .. }
                        | TradeAction::AutoCommit { .. }
                        | TradeAction::SwapCommit { .. }
                )
            )
        })
        .count()
}

pub(crate) fn eligible(game: &Game, from: usize, to: usize) -> bool {
    from != to
        && game.are_teammates(from, to)
        && !game.dropped_players.contains(&from)
        && !game.dropped_players.contains(&to)
        && game.state != GameState::Finished
        && game.civilization_draft.is_none()
}
pub(crate) fn own_turn(game: &Game, player: usize) -> bool {
    game.current_player_index == player
        && game.active_player() == player
        && game.events.is_empty()
        && game.state == GameState::Playing
}
fn card_owned(game: &Game, player: usize, card: &HandCard) -> bool {
    let p = game.player(player);
    match card {
        HandCard::ActionCard(id) => *id != 0 && p.action_cards.contains(id),
        HandCard::ObjectiveCard(id) => *id != 0 && p.objective_cards.contains(id),
        HandCard::Wonder(w) => *w != crate::wonder::Wonder::Hidden && p.wonder_cards.contains(w),
    }
}
fn valid_side(side: &TradeSide) -> bool {
    let r = &side.resources;
    if r.captives != 0 || side.cards.len() > 100 {
        return false;
    }
    side.cards
        .iter()
        .enumerate()
        .all(|(i, c)| !side.cards[..i].contains(c))
        && side.cards.iter().all(|c| match c {
            HandCard::ActionCard(id) | HandCard::ObjectiveCard(id) => *id != 0,
            HandCard::Wonder(w) => *w != crate::wonder::Wonder::Hidden,
        })
}
fn sums(side: &TradeSide) -> (u32, u32, usize, usize, usize) {
    let r = &side.resources;
    (
        u32::from(r.food)
            + u32::from(r.wood)
            + u32::from(r.ore)
            + u32::from(r.ideas)
            + u32::from(r.gold),
        u32::from(r.mood_tokens) + u32::from(r.culture_tokens),
        side.cards
            .iter()
            .filter(|c| matches!(c, HandCard::ActionCard(_)))
            .count(),
        side.cards
            .iter()
            .filter(|c| matches!(c, HandCard::ObjectiveCard(_)))
            .count(),
        side.cards
            .iter()
            .filter(|c| matches!(c, HandCard::Wonder(_)))
            .count(),
    )
}
fn terms(give: &TradeSide, take: &TradeSide) -> bool {
    valid_side(give)
        && valid_side(take)
        && sums(give) == sums(take)
        && sums(give) != (0, 0, 0, 0, 0)
        && give != take
        && !give.cards.iter().any(|c| take.cards.contains(c))
        && [
            (give.resources.food, take.resources.food),
            (give.resources.wood, take.resources.wood),
            (give.resources.ore, take.resources.ore),
            (give.resources.ideas, take.resources.ideas),
            (give.resources.gold, take.resources.gold),
            (give.resources.mood_tokens, take.resources.mood_tokens),
            (give.resources.culture_tokens, take.resources.culture_tokens),
        ]
        .iter()
        .all(|(g, t)| *g == 0 || *t == 0)
}
// A mark is consent to give this card in an immediate card-only offer,
// never consent to a resource/token transfer or an open-ended proposal.
fn preapproved_post(
    game: &Game,
    to: usize,
    give: &TradeSide,
    take: &TradeSide,
    mode: TradeMode,
) -> bool {
    mode == TradeMode::AskNow
        && !give.cards.is_empty()
        && !take.cards.is_empty()
        && give.resources == ResourcePile::empty()
        && take.resources == ResourcePile::empty()
        && take.cards.iter().all(|card| {
            game.trade_marks
                .iter()
                .any(|mark| mark.player == to && mark.card == *card)
        })
}

fn can_pay(game: &Game, player: usize, side: &TradeSide) -> bool {
    game.player(player).resources.has_at_least(&side.resources)
        && side.cards.iter().all(|c| card_owned(game, player, c))
}
// Storage above the normal resource limit is wasted, as with any other gain.
// Tokens have no storage limit, but their u8 counters must not wrap.
fn fits(game: &Game, player: usize, outgoing: &ResourcePile, incoming: &ResourcePile) -> bool {
    let r = &game.player(player).resources;
    [ResourceType::MoodTokens, ResourceType::CultureTokens]
        .iter()
        .all(|kind| {
            let held = r.get(kind);
            let out = outgoing.get(kind);
            held >= out
                && u8::try_from(u16::from(held - out) + u16::from(incoming.get(kind))).is_ok()
        })
}

fn executable(game: &Game, offer: &TradeOffer) -> bool {
    eligible(game, offer.from, offer.to)
        && terms(&offer.give, &offer.take)
        && can_pay(game, offer.from, &offer.give)
        && can_pay(game, offer.to, &offer.take)
        && fits(
            game,
            offer.from,
            &offer.give.resources,
            &offer.take.resources,
        )
        && fits(game, offer.to, &offer.take.resources, &offer.give.resources)
}
fn transfer_card(game: &mut Game, from: usize, to: usize, card: &HandCard) {
    match card {
        HandCard::ActionCard(id) => {
            let pos = game
                .player(from)
                .action_cards
                .iter()
                .position(|v| v == id)
                .expect("validated card");
            game.player_mut(from).action_cards.remove(pos);
            game.player_mut(to).action_cards.push(*id);
        }
        HandCard::ObjectiveCard(id) => {
            let pos = game
                .player(from)
                .objective_cards
                .iter()
                .position(|v| v == id)
                .expect("validated card");
            game.player_mut(from).objective_cards.remove(pos);
            deinit_objective_card(game, from, *id);
            let removed_names: Vec<_> = game
                .cache
                .get_objective_card(*id)
                .objectives
                .iter()
                .map(|o| o.name.clone())
                .collect();
            let still_owned_names: Vec<_> = game
                .player(from)
                .objective_cards
                .iter()
                .flat_map(|other| {
                    game.cache
                        .get_objective_card(*other)
                        .objectives
                        .iter()
                        .map(|o| o.name.clone())
                })
                .collect();
            game.player_mut(from)
                .objective_opportunities
                .retain(|name| !removed_names.contains(name) || still_owned_names.contains(name));
            init_objective_card(game, to, *id);
            game.player_mut(to).objective_cards.push(*id);
        }
        HandCard::Wonder(w) => {
            let pos = game
                .player(from)
                .wonder_cards
                .iter()
                .position(|v| v == w)
                .expect("validated card");
            game.player_mut(from).wonder_cards.remove(pos);
            game.player_mut(to).wonder_cards.push(*w);
        }
    }
    game.trade_marks
        .retain(|m| !(m.player == from && m.card == *card));
    log_card_transfer(
        game,
        card,
        HandCardLocation::Hand(from),
        HandCardLocation::Hand(to),
        &EventOrigin::Ability("Teammate trade".into()),
    );
}
fn receive(game: &mut Game, to: usize, resources: &ResourcePile, origin: &EventOrigin) {
    if *resources == ResourcePile::empty() {
        return;
    }
    let mut wasted = ResourcePile::empty();
    let mut extra_waste = ResourcePile::empty();
    let p = game.player_mut(to);
    for kind in ResourceType::resources() {
        let value = u16::from(p.resources.get(&kind)) + u16::from(resources.get(&kind));
        let cap = u16::from(p.resource_limit.get(&kind));
        *p.resources.get_mut(&kind) = value.min(cap) as u8;
        let excess = value.saturating_sub(cap);
        *wasted.get_mut(&kind) = excess.min(u16::from(u8::MAX)) as u8;
        *extra_waste.get_mut(&kind) = excess.saturating_sub(u16::from(u8::MAX)) as u8;
    }
    for kind in [ResourceType::MoodTokens, ResourceType::CultureTokens] {
        let value = u16::from(p.resources.get(&kind)) + u16::from(resources.get(&kind));
        *p.resources.get_mut(&kind) = u8::try_from(value).expect("validated token capacity");
    }
    add_action_log_item(
        game,
        to,
        ActionLogEntry::resources(resources.clone(), ActionLogBalance::Gain),
        origin.clone(),
        vec![],
    );
    for loss in [wasted, extra_waste] {
        if loss != ResourcePile::empty() {
            add_action_log_item(
                game,
                to,
                ActionLogEntry::resources(loss, ActionLogBalance::Loss),
                EventOrigin::Ability("Waste".into()),
                vec![],
            );
        }
    }
}
fn exchange(game: &mut Game, offer: &TradeOffer) {
    // Validate *before* any mutations: losses are exact; gains use the same
    // resource cap/waste rule as ordinary gains, without overflowing u8 first.
    let origin = EventOrigin::Ability("Teammate trade".into());
    for (from, resources) in [
        (offer.from, &offer.give.resources),
        (offer.to, &offer.take.resources),
    ] {
        if *resources != ResourcePile::empty() {
            lose_resources(
                game,
                from,
                resources.clone(),
                origin.clone(),
                vec![],
                ActionLogBalance::Loss,
            );
        }
    }
    receive(game, offer.to, &offer.give.resources, &origin);
    receive(game, offer.from, &offer.take.resources, &origin);
    for c in &offer.give.cards {
        transfer_card(game, offer.from, offer.to, c);
    }
    for c in &offer.take.cards {
        transfer_card(game, offer.to, offer.from, c);
    }
}

fn blocked_by_prompt(game: &Game, actor: usize, action: &TradeAction) -> bool {
    prompt(game).is_some_and(|p| {
        // Independent editable metadata is always available, even while the
        // current turn is waiting for its own immediate response.
        matches!(
            action,
            TradeAction::Post {
                mode: TradeMode::AskNow,
                ..
            } | TradeAction::Swap { .. }
        ) || matches!(action, TradeAction::Respond { id, accept: true } if p.id != *id || p.to != actor)
    })
}

/// Validates a trade without changing the game.
///
/// # Errors
/// Returns an error when the seat, timing, holdings, or trade terms are invalid.
pub fn validate(game: &Game, actor: usize, action: &TradeAction) -> Result<(), String> {
    if actor >= game.players.len() || !game.player(actor).is_human() {
        return Err("Invalid trading seat or filtered state".into());
    }
    if blocked_by_prompt(game, actor, action) {
        return Err("Answer the pending trade first".into());
    }
    match action {
        TradeAction::Post {
            to,
            give,
            take,
            mode,
        } => {
            if !eligible(game, actor, *to)
                || !terms(give, take)
                || !can_pay(game, actor, give)
                || !can_pay(game, *to, take)
                || !fits(game, actor, &give.resources, &take.resources)
                || !fits(game, *to, &take.resources, &give.resources)
            {
                return Err("Invalid teammate trade terms".into());
            }
            if *mode == TradeMode::AskNow {
                if !own_turn(game, actor) {
                    return Err("Ask now requires your playing turn".into());
                }
                if completed_trades_this_turn(game) >= MAX_COMPLETED_TRADES_PER_TURN {
                    return Err("Trade limit reached for this turn".into());
                }
                if !preapproved_post(game, *to, give, take, *mode)
                    && game.trade_asks_this_turn >= MAX_ASK_NOW_PER_TURN
                {
                    return Err("Ask now limit reached for this turn".into());
                }
            } else if game
                .trade_offers
                .iter()
                .filter(|o| o.from == actor && o.mode == TradeMode::LeaveOpen)
                .count()
                >= MAX_OPEN_OFFERS_PER_PLAYER
            {
                return Err("Too many open teammate offers".into());
            }
            if game
                .trade_offers
                .iter()
                .any(|o| o.from == actor && o.to == *to && o.give == *give && o.take == *take)
            {
                return Err("Duplicate teammate offer".into());
            }
        }
        TradeAction::Respond { id, accept } => {
            let o = game
                .trade_offers
                .iter()
                .find(|o| o.id == *id && o.to == actor)
                .ok_or("Trade offer not found")?;
            if *accept {
                if (o.mode == TradeMode::LeaveOpen
                    && !own_turn(game, actor)
                    && !own_turn(game, o.from))
                    || !executable(game, o)
                {
                    return Err(
                        "Trade cannot be accepted on this turn or with these holdings".into(),
                    );
                }
                if completed_trades_this_turn(game) >= MAX_COMPLETED_TRADES_PER_TURN {
                    return Err("Trade limit reached for this turn".into());
                }
            }
        }
        TradeAction::Cancel { id } => {
            if !game
                .trade_offers
                .iter()
                .any(|o| o.id == *id && o.from == actor)
            {
                return Err("Trade offer not found".into());
            }
        }
        TradeAction::Mark { card, marked } => {
            if game.state == GameState::Finished
                || game.civilization_draft.is_some()
                || !game.is_team_game()
                || game.dropped_players.contains(&actor)
            {
                return Err("Trading is unavailable".into());
            }
            if *marked && !card_owned(game, actor, card) {
                return Err("Card not held".into());
            }
            if game
                .trade_marks
                .iter()
                .any(|m| m.player == actor && m.card == *card)
                == *marked
            {
                return Err("Mark already has that state".into());
            }
        }
        TradeAction::Swap { with, give, take } => {
            if !eligible(game, actor, *with)
                || !own_turn(game, actor)
                || give == take
                || give.card_type() != take.card_type()
                || !card_owned(game, actor, give)
                || !card_owned(game, *with, take)
                || !game
                    .trade_marks
                    .iter()
                    .any(|m| m.player == *with && m.card == *take)
            {
                return Err("Invalid marked-card swap".into());
            }
            if completed_trades_this_turn(game) >= MAX_COMPLETED_TRADES_PER_TURN {
                return Err("Trade limit reached for this turn".into());
            }
        }
        TradeAction::Commit { .. }
        | TradeAction::AutoCommit { .. }
        | TradeAction::SwapCommit { .. } => {
            return Err("Recorded trades are not player actions".into());
        }
    }
    Ok(())
}

fn record(game: &mut Game, actor: usize, action: TradeAction) {
    add_log_action(game, Action::Trade(action));
    current_turn_log_mut(game)
        .actions
        .last_mut()
        .expect("logged action")
        .player = actor;
}

/// Unlogged trade actions (proposals, declines, cancellations, and marks) never
/// consume the replay cursor, clocks, or board snapshots. Only executed
/// exchanges (including preapproved `AskNow` posts) record a single history entry.
#[must_use]
pub fn is_metadata(game: &Game, action: &TradeAction) -> bool {
    match action {
        TradeAction::Post {
            to,
            give,
            take,
            mode,
        } => !preapproved_post(game, *to, give, take, *mode),
        TradeAction::Respond { accept: true, .. } | TradeAction::Swap { .. } => false,
        _ => true,
    }
}

fn execute_recorded(game: &mut Game, actor: usize, action: TradeAction) -> Result<(), String> {
    let reversible = matches!(
        action,
        TradeAction::AutoCommit { .. } | TradeAction::SwapCommit { revision: 1.., .. }
    );
    match action {
        action @ (TradeAction::Commit { .. } | TradeAction::AutoCommit { .. }) => {
            let offer = match &action {
                TradeAction::Commit { offer } | TradeAction::AutoCommit { offer } => offer.clone(),
                _ => unreachable!(),
            };
            if matches!(action, TradeAction::AutoCommit { .. })
                && (offer.mode != TradeMode::AskNow
                    || !offer.give.resources.is_empty()
                    || !offer.take.resources.is_empty()
                    || offer.take.cards.is_empty())
            {
                return Err("Invalid recorded automatic trade".into());
            }
            let valid_turn = match offer.mode {
                TradeMode::AskNow => own_turn(game, offer.from),
                TradeMode::LeaveOpen => own_turn(game, offer.to) || own_turn(game, offer.from),
            };
            if actor != offer.to
                || !valid_turn
                || prompt(game).is_some()
                || !executable(game, &offer)
                || completed_trades_this_turn(game) >= MAX_COMPLETED_TRADES_PER_TURN
            {
                return Err("Invalid recorded trade acceptance".into());
            }
            game.next_trade_id = game.next_trade_id.max(offer.id.saturating_add(1));
            record(game, actor, action);
            game.trade_offers.retain(|o| o.id != offer.id);
            exchange(game, &offer);
        }
        TradeAction::SwapCommit {
            with,
            give,
            take,
            revision,
        } => {
            if !own_turn(game, actor)
                || prompt(game).is_some()
                || !eligible(game, actor, with)
                || give == take
                || give.card_type() != take.card_type()
                || !card_owned(game, actor, &give)
                || !card_owned(game, with, &take)
                || completed_trades_this_turn(game) >= MAX_COMPLETED_TRADES_PER_TURN
            {
                return Err("Invalid recorded marked swap".into());
            }
            game.next_trade_id = game.next_trade_id.max(revision);
            record(
                game,
                actor,
                TradeAction::SwapCommit {
                    with,
                    give: give.clone(),
                    take: take.clone(),
                    revision,
                },
            );
            transfer_card(game, actor, with, &give);
            transfer_card(game, with, actor, &take);
        }
        _ => unreachable!(),
    }
    prune(game);
    crate::early_choices::prune_objectives(game);
    crate::objective_card::present_current_condition_objectives(game);
    if !reversible {
        game.lock_undo();
    }
    Ok(())
}

// Redo can reuse the original recorded consent only until any later live trade
// edit. Undo deliberately does not recreate marks already consumed by exchange.
#[must_use]
pub(crate) fn can_redo_recorded(game: &Game, action: &TradeAction) -> bool {
    let mut revision = match action {
        TradeAction::AutoCommit { offer } => offer.id.saturating_add(1),
        TradeAction::SwapCommit { revision, .. } if *revision != 0 => *revision,
        TradeAction::SwapCommit { .. } => return false,
        _ => return true,
    };
    // Several consecutive automatic trades may have been undone. Their IDs
    // remain reserved even though the cursor moved back: accept only a gapless
    // sequence of recorded auto-trade revisions in the Redo tail. Any unlogged
    // mark/offer edit after the last trade (or between two trades) leaves a gap
    // or advances next_trade_id and invalidates the remaining consent.
    for entry in crate::log::current_turn_log(game)
        .actions
        .iter()
        .skip(game.log_index + 1)
    {
        let next = match &entry.action {
            Action::Trade(TradeAction::AutoCommit { offer }) => offer.id.saturating_add(1),
            Action::Trade(TradeAction::SwapCommit { revision, .. }) if *revision > 0 => *revision,
            Action::Trade(_) => return false,
            _ => continue,
        };
        if next != revision.saturating_add(1) {
            return false;
        }
        revision = next;
    }
    game.next_trade_id == revision
}

pub(crate) fn redo_recorded(game: &mut Game, action: &TradeAction) -> Result<(), String> {
    // The Redo permission check runs before undo::redo advances the cursor.
    if prompt(game).is_some() {
        return Err("Cannot redo teammate trade".into());
    }
    match action {
        TradeAction::AutoCommit { offer }
            if offer.mode == TradeMode::AskNow
                && own_turn(game, offer.from)
                && executable(game, offer)
                && completed_trades_this_turn(game) <= MAX_COMPLETED_TRADES_PER_TURN =>
        {
            exchange(game, offer);
        }
        TradeAction::SwapCommit {
            with,
            give,
            take,
            revision,
        } if *revision != 0
            && own_turn(game, game.current_player_index)
            && eligible(game, game.current_player_index, *with)
            && card_owned(game, game.current_player_index, give)
            && card_owned(game, *with, take)
            && completed_trades_this_turn(game) <= MAX_COMPLETED_TRADES_PER_TURN =>
        {
            transfer_card(game, game.current_player_index, *with, give);
            transfer_card(game, *with, game.current_player_index, take);
        }
        _ => return Err("Cannot redo teammate trade".into()),
    }
    prune(game);
    crate::early_choices::prune_objectives(game);
    crate::objective_card::present_current_condition_objectives(game);
    Ok(())
}

// Reserve a monotonic revision for every unlogged trade edit so reverting a
// mark or cancelling/declining an offer still seals platform undo.
fn reserve_trade_id(game: &mut Game) -> Result<u64, String> {
    let id = game.next_trade_id;
    game.next_trade_id = id
        .checked_add(1)
        .filter(|next| *next < (1u64 << 53))
        .ok_or("Trade id exhausted")?;
    Ok(id)
}

fn execute_post(
    game: &mut Game,
    actor: usize,
    to: usize,
    give: TradeSide,
    take: TradeSide,
    mode: TradeMode,
) -> Result<(), String> {
    let id = reserve_trade_id(game)?;
    let instant = preapproved_post(game, to, &give, &take, mode);
    let offer = TradeOffer {
        id,
        from: actor,
        to,
        give,
        take,
        mode,
    };
    if instant {
        // Record as the accepting teammate: Commit replay already validates that
        // actor against offer.to and reconstructs the exchange without transient marks.
        record(
            game,
            to,
            TradeAction::AutoCommit {
                offer: offer.clone(),
            },
        );
        exchange(game, &offer);
    } else {
        if mode == TradeMode::AskNow {
            game.trade_asks_this_turn = game.trade_asks_this_turn.saturating_add(1);
        }
        game.trade_offers.push(offer);
    }
    Ok(())
}

/// Applies a validated trade, or a recorded transaction during historical replay.
///
/// # Errors
/// Returns an error for an invalid trade, filtered game, or exhausted trade IDs.
///
/// # Panics
/// Panics if a validated offer disappears before it is applied, or an internal
/// recorded-only action reaches the normal player-action branch.
pub fn execute(game: &mut Game, actor: usize, action: TradeAction) -> Result<(), String> {
    if game.secrets_stripped {
        return Err("Cannot trade from a filtered game".into());
    }
    if game.historical_actions
        && matches!(
            action,
            TradeAction::Commit { .. }
                | TradeAction::AutoCommit { .. }
                | TradeAction::SwapCommit { .. }
        )
    {
        return execute_recorded(game, actor, action);
    }
    validate(game, actor, &action)?;
    let transferred = !is_metadata(game, &action);
    let reversible = matches!(action, TradeAction::Swap { .. })
        || matches!(&action, TradeAction::Post { to, give, take, mode }
            if preapproved_post(game, *to, give, take, *mode));
    // Every trade action uses the platform live-update save path so clocks
    // never pause, reset, or earn increments while Ask now keeps both seats active.
    game.early_choice_update = true;
    // Unexecuted offers and marks are live metadata, not gameplay commitments.
    // They must not erase the active player's Undo, including when another
    // team edits its offers off-turn. Native patches retain the latest metadata
    // and prune offers against restored holdings. Explicit teammate acceptance
    // seals Undo; mark-authorized transfers use patches and a revision-guarded
    // Redo. Platform history rewinds retain their separate safety checks.
    if transferred && !reversible {
        game.lock_undo();
    }
    match action {
        TradeAction::Post {
            to,
            give,
            take,
            mode,
        } => {
            execute_post(game, actor, to, give, take, mode)?;
        }
        TradeAction::Respond { id, accept } => {
            let index = game
                .trade_offers
                .iter()
                .position(|o| o.id == id)
                .expect("validated offer");
            let offer = game.trade_offers.remove(index);
            if accept {
                record(
                    game,
                    actor,
                    TradeAction::Commit {
                        offer: offer.clone(),
                    },
                );
                exchange(game, &offer);
            } else {
                reserve_trade_id(game)?;
            }
        }
        TradeAction::Cancel { id } => {
            game.trade_offers.retain(|o| o.id != id);
            reserve_trade_id(game)?;
        }
        TradeAction::Mark { card, marked } => {
            reserve_trade_id(game)?;
            if marked {
                game.trade_marks.push(TradeMark {
                    player: actor,
                    card,
                });
            } else {
                game.trade_marks
                    .retain(|m| !(m.player == actor && m.card == card));
            }
        }
        TradeAction::Swap { with, give, take } => {
            let revision = reserve_trade_id(game)? + 1;
            record(
                game,
                actor,
                TradeAction::SwapCommit {
                    with,
                    give: give.clone(),
                    take: take.clone(),
                    revision,
                },
            );
            transfer_card(game, actor, with, &give);
            transfer_card(game, with, actor, &take);
        }
        TradeAction::Commit { .. }
        | TradeAction::AutoCommit { .. }
        | TradeAction::SwapCommit { .. } => {
            unreachable!()
        }
    }
    prune(game);
    crate::early_choices::prune_objectives(game);
    if transferred {
        crate::objective_card::present_current_condition_objectives(game);
    }
    if transferred && !reversible {
        game.lock_undo();
    }
    Ok(())
}

pub fn prune(game: &mut Game) {
    let marks = std::mem::take(&mut game.trade_marks);
    game.trade_marks = marks
        .into_iter()
        .filter(|m| {
            m.player < game.players.len()
                && !game.dropped_players.contains(&m.player)
                && game.state != GameState::Finished
                && card_owned(game, m.player, &m.card)
        })
        .collect();
    let offers = std::mem::take(&mut game.trade_offers);
    game.trade_offers = offers
        .into_iter()
        .filter(|o| {
            eligible(game, o.from, o.to)
                && executable(game, o)
                && (o.mode != TradeMode::AskNow || game.current_player_index == o.from)
        })
        .collect();
}
