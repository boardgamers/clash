use super::player::Player;
use crate::action::execute_action;
use crate::advance::Advance;
use crate::card::{HandCard, HandCardLocation};
use crate::combat_listeners::{CombatEventPhase, CombatRoundStart, PreparationStep};
use crate::content::effects::PermanentEffect;
use crate::content::persistent_events::{
    EventResponse, PersistentEventRequest, PersistentEventType,
};
use crate::events::EventOrigin;
use crate::game::GameOptions;
use crate::game_setup::{GameSetupBuilder, setup_game};
use crate::log::{
    ActionLogAction, ActionLogEntry, TurnType, linear_action_entries, linear_action_log,
};
use crate::position::Position;
use crate::status_phase::{StatusPhaseState, StatusPhaseStateType};
use crate::utils::Shuffle;
use crate::victory_points::{compare_score, compare_team_score};
use crate::wonder::Wonder;
use crate::{
    action::Action,
    game::{Game, GameState::*},
    log::LogSliceOptions,
    utils::Rng,
};
use std::cmp::Ordering::*;
use std::mem;
// Game API methods, see https://docs.boardgamers.space/guide/engine-api.html#required-methods

#[must_use]
pub fn init(player_amount: usize, seed: String, options: GameOptions) -> Game {
    setup_game(
        &GameSetupBuilder::new(player_amount)
            .seed(seed)
            .options(options)
            .build(),
    )
}

#[must_use]
pub fn execute(game: Game, action: Action, player_index: usize) -> Game {
    execute_action(game, action, player_index)
}

#[must_use]
pub fn ended(game: &Game) -> bool {
    game.cancelled || matches!(game.state, Finished)
}

#[must_use]
pub fn cancelled(game: &Game) -> bool {
    game.cancelled
}

#[must_use]
pub fn scores(game: &Game) -> Vec<f32> {
    game.players
        .iter()
        .filter(|p| p.is_human())
        .map(|player| player.victory_points(game))
        .collect()
}

#[must_use]
pub fn teams(game: &Game) -> Option<Vec<String>> {
    if !game.is_team_game() {
        return None;
    }
    Some(
        game.players
            .iter()
            .filter(|p| p.is_human())
            .map(|player| {
                game.player_team(player.index)
                    .expect("human seat should have a team in a team game")
                    .to_string()
            })
            .collect(),
    )
}

#[must_use]
pub fn drop_player(mut game: Game, player_index: usize) -> Game {
    game.drop_player(player_index);
    game
}

#[must_use]
pub fn log_length(game: &Game) -> usize {
    linear_action_log(game).len()
}

/// Returns `true` only when `before -> after` by `player` revealed no hidden
/// information (to `player` or anyone else), handed control away from `player`,
/// and can safely be rewound via `replay(after, { to: log_length(before) })`.
#[must_use]
pub fn can_undo_move(before: &Game, after: &Game, player: usize) -> bool {
    if before.civilization_draft.is_some()
        || after.civilization_draft.is_some()
        || after.state == Finished
        || before.cancelled != after.cancelled
        || before.log.is_empty()
        || after.log.is_empty()
        || before.secrets_stripped
        || after.secrets_stripped
        || before.uncommitted_calendar
        || after.uncommitted_calendar
        || player >= before.players.len()
        || player >= after.players.len()
        || before.players.len() != after.players.len()
        || !before.player(player).is_human()
        || before.dropped_players != after.dropped_players
        || before.withdrawals != after.withdrawals
        || !before.trade_offers.is_empty()
        || !after.trade_offers.is_empty()
        || !before.trade_marks.is_empty()
        || !after.trade_marks.is_empty()
        || before.trade_offers != after.trade_offers
        || before.trade_marks != after.trade_marks
        || before.next_trade_id != after.next_trade_id
        || before.trade_asks_this_turn != after.trade_asks_this_turn
        || before.active_player() != player
        || after.active_player() == player
    {
        return false;
    }

    let before_log = linear_action_entries(before);
    let after_log = linear_action_entries(after);
    if before_log.is_empty() || after_log.len() <= before_log.len() {
        return false;
    }
    if before_log
        .iter()
        .zip(&after_log)
        .any(|(b, a)| b.action != a.action || b.player != a.player)
    {
        return false;
    }
    let new_actions = &after_log[before_log.len()..];
    for entry in new_actions {
        if matches!(entry.action, Action::Undo | Action::Redo | Action::Trade(_)) {
            return false;
        }
        if entry.action != Action::StartTurn && entry.player != player {
            return false;
        }
        for item in &entry.items {
            match &item.entry {
                ActionLogEntry::CombatRoll(_) | ActionLogEntry::Explore { .. } => return false,
                ActionLogEntry::HandCard { from, to, .. }
                    if matches!(
                        from,
                        HandCardLocation::DrawPile
                            | HandCardLocation::DrawPilePeeked(_)
                            | HandCardLocation::GreatSeer(_)
                            | HandCardLocation::RevealedHand(_)
                    ) || matches!(to, HandCardLocation::GreatSeer(_)) =>
                {
                    return false;
                }
                ActionLogEntry::Text(text)
                    if item.origin == EventOrigin::Advance(Advance::Tactics)
                        && text != "Did not play a Tactics Card" =>
                {
                    return false;
                }
                _ => {}
            }
            if matches!(item.origin, EventOrigin::TacticsCard(_)) {
                return false;
            }
        }
    }

    // Reject if another player's queued early choices or action plan changed.
    if before
        .early_choices
        .iter()
        .filter(|c| c.player != player)
        .ne(after.early_choices.iter().filter(|c| c.player != player))
    {
        return false;
    }
    if before.action_plan.as_ref().filter(|p| p.player != player)
        != after.action_plan.as_ref().filter(|p| p.player != player)
    {
        return false;
    }

    // Reject any RNG, dice, hidden deck, unexplored map, or Calendar change.
    if before.rng != after.rng
        || before.dice_roll_log != after.dice_roll_log
        || before.dice_roll_outcomes != after.dice_roll_outcomes
        || before.incidents_left != after.incidents_left
        || before.wonders_left != after.wonders_left
        || before.action_cards_left != after.action_cards_left
        || before.objective_cards_left != after.objective_cards_left
        || before.map.unexplored_blocks != after.map.unexplored_blocks
        || before.calendar_knowledge != after.calendar_knowledge
    {
        return false;
    }
    if before.map.tiles.iter().any(|(pos, terrain)| {
        terrain.is_unexplored() && after.map.get(*pos).is_none_or(|t| !t.is_unexplored())
    }) {
        return false;
    }
    if after
        .events
        .iter()
        .any(|e| matches!(e.event_type, PersistentEventType::ExploreResolution(_)))
    {
        return false;
    }

    // Reject Great Seer changes, revealed secrets, completed objectives, or any gained hand card.
    if before
        .permanent_effects
        .iter()
        .filter(|e| matches!(e, PermanentEffect::GreatSeer(_)))
        .ne(after
            .permanent_effects
            .iter()
            .filter(|e| matches!(e, PermanentEffect::GreatSeer(_))))
    {
        return false;
    }
    for (b, a) in before.players.iter().zip(&after.players) {
        if b.secrets != a.secrets
            || b.completed_objectives != a.completed_objectives
            || gained_any(&b.action_cards, &a.action_cards)
            || gained_any(&b.objective_cards, &a.objective_cards)
            || gained_any(&b.wonder_cards, &a.wonder_cards)
        {
            return false;
        }
    }

    // Reject conditional hidden-hand combat prompts: only DefenderAbilities
    // (Steel Weapons / Way of the Sword / Bladed Tusks) is purely public.
    for event in &after.events {
        match &event.event_type {
            PersistentEventType::CombatRoundStart(round) => {
                if round.preparation != Some(PreparationStep::DefenderAbilities)
                    || round.phase != CombatEventPhase::Default
                {
                    return false;
                }
            }
            PersistentEventType::CombatRoundEnd(end) => {
                let already_in_round_end = before.events.iter().any(|b| {
                    matches!(
                        &b.event_type,
                        PersistentEventType::CombatRoundEnd(prev)
                            if prev.combat.stats.round == end.combat.stats.round
                                && prev.combat.defender_position() == end.combat.defender_position()
                    )
                });
                if !already_in_round_end
                    && (end.attacker.tactics_card.is_some() || end.defender.tactics_card.is_some())
                {
                    return false;
                }
            }
            PersistentEventType::SelectObjectives(_)
            | PersistentEventType::StatusPhase(StatusPhaseState::CompleteObjectives) => {
                return false;
            }
            _ => {}
        }
    }

    // Reject crossing or leaving CompleteObjectives during Status Phase
    // (probing opponents' hidden objective hands, even if none are completable).
    if before.events.iter().any(|e| {
        matches!(
            e.event_type,
            PersistentEventType::StatusPhase(StatusPhaseState::CompleteObjectives)
        )
    }) || complete_objectives_turn_count(after) > complete_objectives_turn_count(before)
    {
        return false;
    }

    // Reject crossing a Viriatus Loyalty check (even skipping Loyalty leaks
    // that Viriatus holds no playable Tactics cards).
    if viriatus_loyalty_crossed(before, after, player, new_actions) {
        return false;
    }

    true
}

fn gained_any<T: PartialEq>(before: &[T], after: &[T]) -> bool {
    after.iter().any(|card| {
        after.iter().filter(|c| *c == card).count() > before.iter().filter(|c| *c == card).count()
    })
}

fn complete_objectives_turn_count(game: &Game) -> usize {
    game.log
        .iter()
        .flat_map(|age| &age.rounds)
        .flat_map(|round| &round.turns)
        .filter(|turn| {
            matches!(
                turn.turn_type,
                TurnType::StatusPhase(StatusPhaseStateType::CompleteObjectives)
            )
        })
        .count()
}

fn before_loyalty_step(round: &CombatRoundStart) -> bool {
    matches!(
        round.preparation,
        Some(PreparationStep::AttackerAbilities | PreparationStep::Eligibility)
    ) || (round.preparation.is_none() && round.phase == CombatEventPhase::AllowTacticsCard)
}

fn combat_round_already_past_loyalty(before: &Game, round: u32, position: Position) -> bool {
    before.events.iter().any(|event| match &event.event_type {
        PersistentEventType::CombatRoundStart(r) => {
            r.combat.stats.round == round
                && r.combat.defender_position() == position
                && !before_loyalty_step(r)
        }
        PersistentEventType::CombatRoundEnd(r) => {
            r.combat.stats.round == round && r.combat.defender_position() == position
        }
        _ => false,
    })
}

fn stats_has_other_viriatus(
    game: &Game,
    stats: &crate::combat_stats::CombatStats,
    player: usize,
) -> bool {
    let Some(barb) = [stats.attacker.player, stats.defender.player]
        .into_iter()
        .find(|&p| game.player(p).civilization.is_barbarian())
    else {
        return false;
    };
    let opponent = if stats.attacker.player == barb {
        stats.defender.player
    } else {
        stats.attacker.player
    };
    game.players.iter().any(|p| {
        p.index != player
            && p.index != opponent
            && p.active_leader() == Some(crate::leader::Leader::Viriatus)
            && game.map.within_revealed_distance(
                crate::leader::leader_position(p),
                stats.defender.position,
                2,
            )
    })
}

fn viriatus_loyalty_crossed(
    before: &Game,
    after: &Game,
    player: usize,
    new_actions: &[&ActionLogAction],
) -> bool {
    for event in &before.events {
        if let PersistentEventType::CombatRoundStart(before_round) = &event.event_type
            && before_loyalty_step(before_round)
            && crate::content::civilizations::celts::loyalty_controller(
                before,
                &before_round.combat,
            )
            .is_some_and(|controller| controller != player)
        {
            let still_before = after.events.iter().any(|e| {
                matches!(
                    &e.event_type,
                    PersistentEventType::CombatRoundStart(after_round)
                        if after_round.combat.stats.round == before_round.combat.stats.round
                            && after_round.combat.defender_position()
                                == before_round.combat.defender_position()
                            && before_loyalty_step(after_round)
                )
            });
            if !still_before {
                return true;
            }
        }
    }

    for event in &after.events {
        match &event.event_type {
            PersistentEventType::CombatRoundStart(round) => {
                if !before_loyalty_step(round)
                    && crate::content::civilizations::celts::loyalty_controller(
                        after,
                        &round.combat,
                    )
                    .is_some_and(|controller| controller != player)
                    && !combat_round_already_past_loyalty(
                        before,
                        round.combat.stats.round,
                        round.combat.defender_position(),
                    )
                {
                    return true;
                }
            }
            PersistentEventType::CombatRoundEnd(round) => {
                if crate::content::civilizations::celts::loyalty_controller(after, &round.combat)
                    .is_some_and(|controller| controller != player)
                    && !combat_round_already_past_loyalty(
                        before,
                        round.combat.stats.round,
                        round.combat.defender_position(),
                    )
                {
                    return true;
                }
            }
            PersistentEventType::CombatEnd(stats) => {
                let started_round = new_actions.iter().any(|a| {
                    a.items
                        .iter()
                        .any(|item| matches!(item.entry, ActionLogEntry::CombatRound(_)))
                });
                if started_round
                    && (stats_has_other_viriatus(before, stats, player)
                        || stats_has_other_viriatus(after, stats, player))
                {
                    return true;
                }
            }
            _ => {}
        }
    }

    for action in new_actions {
        if let Some(stats) = &action.combat_stats
            && action
                .items
                .iter()
                .any(|item| matches!(item.entry, ActionLogEntry::CombatRound(_)))
            && (stats_has_other_viriatus(before, stats, player)
                || stats_has_other_viriatus(after, stats, player))
        {
            return true;
        }
    }

    false
}

#[must_use]
pub fn log_slice(game: &Game, options: &LogSliceOptions) -> Vec<Action> {
    let log = linear_action_log(game);
    // BGS requests the post-move delta using the pre-move length, which can be
    // beyond the end after undo. Only return entries still in the active log.
    let end = options
        .end
        .map_or(log.len(), |end| end.saturating_add(1).min(log.len()));
    log.get(options.start..end).unwrap_or_default().to_vec()
}

// logSlice can be called on authoritative state, independently of stripSecret.
// Trade history stays private even in that path; replay uses the saved log instead.
const REDACTED_TRADE_ACTION: Action =
    Action::Trade(crate::team_trading::TradeAction::Cancel { id: 0 });

/// BGS consumes `text` for its ongoing-game list; replay keeps using saved actions.
#[derive(serde::Serialize)]
pub struct PlatformLogEntry<'a> {
    pub action: &'a Action,
    pub player: usize,
    pub text: String,
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub kind: Option<&'static str>,
}

#[must_use]
pub fn platform_log_slice<'a>(
    game: &'a Game,
    options: &LogSliceOptions,
) -> Vec<PlatformLogEntry<'a>> {
    let log = crate::log::linear_action_entries(game);
    let end = options
        .end
        .map_or(log.len(), |end| end.saturating_add(1).min(log.len()));
    log.get(options.start..end)
        .unwrap_or_default()
        .iter()
        .map(|entry| PlatformLogEntry {
            action: if matches!(entry.action, Action::Trade(_)) {
                &REDACTED_TRADE_ACTION
            } else {
                &entry.action
            },
            player: entry.player,
            kind: (matches!(entry.action, Action::StartTurn) && entry.items.is_empty())
                .then_some("phase"),
            text: crate::move_summary::summary(game, entry),
        })
        .collect()
}

#[must_use]
pub fn set_player_name(mut game: Game, player_index: usize, name: String) -> Game {
    game.players[player_index].set_name(name);
    game
}

#[must_use]
pub fn rankings(game: &Game) -> Vec<u32> {
    if game.human_players_count() == 0 {
        return game
            .players
            .iter()
            .filter(|p| p.is_human())
            .map(|_| 1)
            .collect();
    }
    if game.is_team_game() {
        let mut rankings = Vec::new();
        for player in &game.players {
            if !player.is_human() {
                continue;
            }
            let my_team = game
                .player_team(player.index)
                .expect("human seat should belong to a team");
            let mut rank = 1;
            for other in &game.players {
                if !other.is_human() {
                    continue;
                }
                let other_team = game
                    .player_team(other.index)
                    .expect("human seat should belong to a team");
                if other_team != my_team && compare_team_score(other_team, my_team, game) == Greater
                {
                    rank += 1;
                }
            }
            rankings.push(rank);
        }
        return rankings;
    }
    let mut rankings = Vec::new();
    for player in &game.players {
        if !player.is_human() {
            continue;
        }
        let mut rank = 1;
        for other in &game.players {
            if other.is_human() && compare_score(other, player, game) == Greater {
                rank += 1;
            }
        }
        rankings.push(rank);
    }
    rankings
}

#[must_use]
pub fn round(game: &Game) -> String {
    if game.age == 0
        || matches!(game.state, ChooseCivilization)
        || game.civilization_draft.is_some()
    {
        return "Setup".to_string();
    }
    if ended(game) {
        return format!("{}.{}", game.age, game.round.clamp(1, 3));
    }
    if crate::status_phase::get_status_phase(game).is_some() || game.round > 3 {
        return format!("{}.S", game.age);
    }
    format!("{}.{}", game.age, game.round.clamp(1, 3))
}

#[must_use]
pub fn civilizations(game: Game) -> Vec<String> {
    game.players
        .into_iter()
        .filter(Player::is_human)
        .map(|player| player.civilization.name)
        .collect()
}

#[must_use]
pub fn strip_secret(mut game: Game, player_index: Option<usize>) -> Game {
    // Platform bookkeeping is not public evidence of a private commitment.
    game.early_choice_update = false;
    game.trade_offers
        .retain(|o| player_index.is_some_and(|viewer| viewer == o.from || viewer == o.to));
    game.next_trade_id = 0;
    if !player_index.is_some_and(|viewer| {
        viewer == game.current_player_index || game.are_teammates(viewer, game.current_player_index)
    }) {
        game.trade_asks_this_turn = 0;
    }
    let visible_marks: Vec<usize> = (0..game.players.len())
        .filter(|&i| {
            player_index.is_some_and(|viewer| viewer == i || game.are_teammates(viewer, i))
        })
        .collect();
    game.trade_marks
        .retain(|m| visible_marks.contains(&m.player));
    crate::calendar_knowledge::strip(&mut game, player_index);
    if game
        .action_plan
        .as_ref()
        .is_some_and(|p| Some(p.player) != player_index)
    {
        game.action_plan = None;
    }
    game.early_choices
        .retain(|c| Some(c.player) == player_index);
    if let Some(draft) = &mut game.civilization_draft {
        for i in 0..draft.offers.len() {
            if player_index != Some(i) {
                draft.offers[i].clear();
                draft.choices[i] = None;
            }
        }
    }
    for e in &mut game.permanent_effects {
        if let PermanentEffect::GreatSeer(g) = e
            && player_index != Some(g.player)
        {
            // player shouldn't see other player's great seer
            g.strip_secret();
        }
    }
    game.incidents_left.shuffle(&mut game.rng);
    game.wonders_left.shuffle(&mut game.rng);
    game.action_cards_left.shuffle(&mut game.rng);
    game.objective_cards_left.shuffle(&mut game.rng);
    // Publish the stable history identity before the first move, so a filtered
    // client can predict that move without needing the secret setup seed.
    game.board_history.ensure_id(&game.seed);
    game.seed = String::new();
    game.rng = Rng::default();
    // Determine authorization before moving players out: are_teammates needs
    // the complete human seat list to distinguish a real 4-seat team game.
    let shared_hand_seats: Vec<usize> = (0..game.players.len())
        .filter(|&i| player_index.is_some_and(|viewer| game.are_teammates(viewer, i)))
        .collect();
    let mut players = mem::take(&mut game.players);
    for (i, player) in players.iter_mut().enumerate() {
        if player_index != Some(i) {
            // Share only the three hands with a teammate. All other private
            // player state (settings, secrets, offers) remains private.
            player.strip_secret(&game, shared_hand_seats.contains(&i));
        }
    }
    game.players = players;
    game.map.strip_secret();
    strip_events(&mut game, player_index);
    strip_log(&mut game, player_index);

    game
}

fn strip_log(game: &mut Game, player_index: Option<usize>) {
    for age in &mut game.log {
        for round in &mut age.rounds {
            for player in &mut round.turns {
                for action in &mut player.actions {
                    strip_action(action, player_index);
                }
            }
        }
    }
}

fn strip_action(action: &mut ActionLogAction, player_index: Option<usize>) {
    // undo has secret information, like gained action cards
    action.undo.clear();

    if let Action::Trade(trade) = &mut action.action {
        // Actions in the history are a separate privacy channel from current offers.
        // Never expose card identities or negotiation terms through replay metadata.
        // Keep the opaque placeholder within JavaScript's exact integer range:
        // viewers parse/stringify this filtered save before asking for a view.
        *trade = crate::team_trading::TradeAction::Cancel { id: 0 };
    }
    if let Action::Response(EventResponse::SelectHandCards(c)) = &mut action.action {
        // player shouldn't see other player's hand cards
        c.clear();
    }

    for item in &mut action.items {
        if let ActionLogEntry::HandCard { card, from, to } = &mut item.entry
            && !is_visible_card_info(player_index, from, to)
        {
            match &card {
                HandCard::ActionCard(_) => *card = HandCard::ActionCard(0),
                HandCard::ObjectiveCard(_) => *card = HandCard::ObjectiveCard(0),
                HandCard::Wonder(_) => *card = HandCard::Wonder(Wonder::Hidden),
            }
        }
    }
}

// Historical transfers are not the current hand. In particular a past
// face-down tactics commitment must remain secret even from a teammate;
// sharing hands does not authorize log, prompt, undo or deck access.
fn is_visible_card_info(
    player_index: Option<usize>,
    from: &HandCardLocation,
    to: &HandCardLocation,
) -> bool {
    player_index.is_some_and(|player| from.player() == Some(player) || to.player() == Some(player))
        || from.is_public()
        || to.is_public()
}

fn strip_events(game: &mut Game, player_index: Option<usize>) {
    let mut pending_tactics = Vec::new();
    for s in &mut game.events {
        match &mut s.event_type {
            PersistentEventType::CustomAction(a)
                if a.action.action
                    == crate::content::custom_actions::CustomActionType::Calendar
                    && Some(s.player.index) != player_index =>
            {
                if let Some(handler) = &mut s.player.handler {
                    if let PersistentEventRequest::Payment(requests) = &mut handler.request {
                        for request in requests {
                            request.name = "Calendar · Inspecting the next event".into();
                        }
                    }
                }
            }
            PersistentEventType::CombatRoundStart(r)
                if matches!(
                    r.phase,
                    CombatEventPhase::AllowTacticsCard
                        | CombatEventPhase::Loyalty
                        | CombatEventPhase::Default
                ) =>
            {
                // Committing immediately adds the card to the discard pile. Save
                // the real IDs before replacing them with the presence sentinel.
                for (card, participant) in [
                    (r.attacker_strength.tactics_card, r.combat.attacker()),
                    (r.defender_strength.tactics_card, r.combat.defender()),
                ] {
                    if let Some(card) = card.filter(|id| *id != 0) {
                        pending_tactics.push((card, participant));
                    }
                }
                // Either side may commit first (Loyalty can supply the defender).
                // Keep presence for eligibility/status, but never disclose the ID
                // before reveal. Owners still see their own card in the transfer log.
                r.attacker_strength.tactics_card = r.attacker_strength.tactics_card.map(|_| 0);
                r.defender_strength.tactics_card = r.defender_strength.tactics_card.map(|_| 0);
            }
            PersistentEventType::SelectObjectives(o) if Some(s.player.index) != player_index => {
                // player shouldn't see other player's objectives
                o.strip_secret();
                if let Some(handler) = &mut s.player.handler
                    && let PersistentEventRequest::SelectHandCards(c) = &mut handler.request
                {
                    c.description = "Complete an objective card".to_string();
                }
            }
            _ => {}
        }
        let current_event_player = &mut s.player;
        if player_index != Some(current_event_player.index)
            && let Some(handler) = &mut current_event_player.handler
        {
            if let PersistentEventRequest::SelectHandCards(c) = &mut handler.request {
                // player shouldn't see other player's hand cards
                c.choices.clear();
            }
            if let Some(EventResponse::SelectHandCards(c)) = &mut handler.response {
                // player shouldn't see other player's hand cards
                c.clear();
            }
        }
    }
    pending_tactics.sort_unstable();
    pending_tactics.dedup();
    for (card, participant) in pending_tactics {
        // The hand owner may be the Loyalty controller, not the combatant.
        // Match discard_card's insertion end and mask only this commitment:
        // an earlier, publicly discarded copy of the same ID can remain here.
        let owner = crate::content::civilizations::celts::delegated_player(game, participant);
        let discarded = &mut game.action_cards_discarded;
        let position = if game.players[owner]
            .wonders_owned
            .contains(Wonder::GreatMausoleum)
        {
            discarded.iter().position(|id| *id == card)
        } else {
            discarded.iter().rposition(|id| *id == card)
        };
        if let Some(position) = position {
            discarded[position] = 0;
        }
    }
}
