use crate::action::{Action, try_execute_action};
use crate::card::{HandCard, HandCardLocation};
use crate::consts::NON_HUMAN_PLAYERS;
use crate::content::persistent_events::PersistentEventType;
use crate::events::EventOrigin;
use crate::game::{CivSetupOption, Game, GameOptions};
use crate::game_api::log_length;
use crate::game_setup::{GameSetupBuilder, setup_game};
use crate::log::{ActionLogAction, ActionLogAge, ActionLogEntry, TurnType};
use crate::player::PlayerSettings;
use crate::wonder::Wonder;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, PartialEq)]
pub struct ReplayGameData {
    #[serde(default)]
    options: GameOptions,
    seed: String,
    #[serde(default)]
    asynchronous_combat_from: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    finalized_combat_from: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    routing_casualties_from: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    china_cancellation_from: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    immortals_payment_from: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    great_architect_action_cost_from: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    aggressor_eligibility_from: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    provinces_from: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    barbarian_movement_from: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    barbarian_reinforcement_from: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    wonderful_eligibility_from: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    wonderful_instant_from: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    final_objectives_from: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    battle_objectives_from: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    great_battle_retreat_from: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    retreat_objectives_from: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    roads_retreat_from: Option<usize>,
    /// First action with corrected Viking ship landing terrain and unloaded-cargo movement.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ship_conversion_movement_from: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    synergy_ship_construction_from: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pandemics_contributions_from: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    legacy_obelisk_color_from: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    warmonger_eligibility_from: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    brutus_rules_from: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    action_modifier_scope_from: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cultural_influence_validation_from: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    trade_route_markets_from: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    plague_rules_from: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    great_person_discard_from: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mausoleum_draws_from: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    draft_objective_from: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    map_regions_from: Option<usize>,
    #[serde(default, skip_serializing_if = "crate::map::HomeLayout::is_legacy")]
    home_layout: crate::map::HomeLayout,
    #[serde(
        default,
        skip_serializing_if = "crate::map::SixPlayerLayout::is_legacy"
    )]
    six_player_layout: crate::map::SixPlayerLayout,
    log: Vec<ActionLogAge>,
    log_index: usize,
    // Look-only information boundaries are intentionally absent from the log.
    #[serde(default)]
    undo_limit: Option<usize>,
    #[serde(default)]
    calendar_knowledge: Option<crate::calendar_knowledge::CalendarKnowledge>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    early_choices: Vec<crate::early_choices::SavedChoice>,
    #[serde(default)]
    early_choice_update: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    trade_offers: Vec<crate::team_trading::TradeOffer>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    trade_marks: Vec<crate::team_trading::TradeMark>,
    #[serde(default)]
    next_trade_id: u64,
    #[serde(default)]
    trade_asks_this_turn: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    action_plan: Option<crate::action_queue::Plan>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    incidents_left: Vec<u8>,
    #[serde(default)]
    age: Option<u32>,
    #[serde(default)]
    round: Option<u32>,
    #[serde(default)]
    current_player_index: Option<usize>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    cancelled: bool,
    players: Vec<ReplayPlayerData>,
    #[serde(default)]
    dropped_players: Vec<usize>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    withdrawals: Vec<(usize, usize)>,
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "crate::timing::deserialize_counters"
    )]
    time_increments: Vec<u64>,
}

#[derive(Serialize, Deserialize, PartialEq)]
pub struct ReplayPlayerData {
    id: usize,
    #[serde(default)]
    name: Option<String>,
    civilization: String,
    #[serde(default)]
    settings: PlayerSettings,
}

// The saved journal, not response types, is evidence of a historical draw.
// A Mausoleum decline draws from the deck too; an unrelated Bool response
// cannot stand in for either transfer. Inspect full entries (not the freshly
// reconstructed log, which may have already invented an extra prompt).
fn recorded_mausoleum_draws(action: &ActionLogAction, player: usize) -> usize {
    action
        .items
        .iter()
        .filter(|item| {
            (matches!(
                &item.origin,
                EventOrigin::Ability(name) if name == "Great Mausoleum"
            ) || item.origin == EventOrigin::Wonder(Wonder::GreatMausoleum))
                && matches!(
                    &item.entry,
                    ActionLogEntry::HandCard {
                        card: HandCard::ActionCard(_),
                        from: HandCardLocation::DiscardPile | HandCardLocation::DrawPile,
                        to: HandCardLocation::Hand(to),
                    } if *to == player
                )
        })
        .count()
}

// A legacy queue is real only when the retained journal contains the draws
// it would resolve. Responses may be interspersed with unrelated decisions;
// the first following ordinary action may contain a deferred automatic draw
// (when the discard pile became empty). Do not borrow draws from later plays.
pub(crate) fn retained_mausoleum_draws(
    actions: &[&ActionLogAction],
    player: usize,
    waiting: bool,
) -> usize {
    let mut draws = 0;
    for action in actions {
        if !matches!(action.action, Action::Response(_)) {
            // A waiting prompt must resolve within its response chain. A new
            // card-drawing play can create its own Mausoleum transfer, which
            // cannot be evidence for the older queued draw. With no prompt,
            // only a non-drawing EndTurn can attest a deferred automatic draw.
            if !waiting
                && matches!(
                    action.action,
                    Action::Playing(crate::playing_actions::PlayingAction::EndTurn)
                )
            {
                draws += recorded_mausoleum_draws(action, player);
            }
            break;
        }
        draws += recorded_mausoleum_draws(action, player);
    }
    draws
}

pub(crate) fn reconcile_legacy_mausoleum_queue(
    game: &mut Game,
    actions: &[&ActionLogAction],
    player: usize,
) {
    if game.player(player).great_mausoleum_action_cards == 0 {
        return;
    }
    let waiting = game.events.iter().any(|e| {
        e.player.index == player
            && e.player.handler.is_some()
            && matches!(e.event_type, PersistentEventType::ChooseActionCard)
    });
    if !waiting
        && let Some(action) = actions.first()
        && !matches!(action.action, Action::Response(_))
    {
        let recorded = recorded_mausoleum_draws(action, player);
        if recorded == 0 {
            game.player_mut(player).great_mausoleum_action_cards = 0;
            return;
        }
        // Old uninterrupted native games could drain the transient queue after
        // any ordinary action, not just EndTurn. Probe that action without the
        // old queue: a new Writing/card effect must not attest an older draw,
        // but an otherwise unexplained recorded transfer preserves that draw.
        let count = |game: &Game| -> usize {
            game.log
                .iter()
                .flat_map(|age| &age.rounds)
                .flat_map(|round| &round.turns)
                .flat_map(|turn| &turn.actions)
                .map(|entry| recorded_mausoleum_draws(entry, player))
                .sum()
        };
        let before = count(game);
        let mut probe = game.clone();
        probe.player_mut(player).great_mausoleum_action_cards = 0;
        if let Ok(probe) = try_execute_action(probe, action.action.clone(), action.player)
            && count(&probe).saturating_sub(before) >= recorded
        {
            game.player_mut(player).great_mausoleum_action_cards = 0;
        }
        return;
    }
    // One recorded transfer resolves the existing prompt, not the extra draw.
    let required =
        usize::from(waiting) + usize::from(game.player(player).great_mausoleum_action_cards);
    if retained_mausoleum_draws(actions, player, waiting) < required {
        game.player_mut(player).great_mausoleum_action_cards = 0;
    }
}

/// Reconstruct a current-format save up to the requested history length.
///
/// # Errors
///
/// Returns an error for invalid history, an unavailable target, or an illegal
/// recorded action. No partial result is returned.
#[must_use]
pub fn replay(data: ReplayGameData, to: Option<usize>) -> Result<Game, String> {
    let turns: Vec<_> = data
        .log
        .iter()
        .flat_map(|age| age.rounds.iter().flat_map(|round| &round.turns))
        .collect();
    let last = turns
        .last()
        .ok_or("Cannot replay an empty action history")?;
    if data.log_index > last.actions.len() {
        return Err("Invalid replay history cursor".to_string());
    }
    let actions: Vec<_> = turns
        .iter()
        .enumerate()
        .flat_map(|(i, turn)| {
            let limit = if i + 1 == turns.len() {
                data.log_index
            } else {
                turn.actions.len()
            };
            turn.actions.iter().take(limit)
        })
        .collect();
    if actions.is_empty()
        && !(data.cancelled
            && data.age == Some(0)
            && data.options.civilization.draft_size().is_some()
            && data.withdrawals.iter().any(|(cursor, _)| *cursor == 0))
    {
        return Err("Cannot replay an empty action history".to_string());
    }
    let full_replay = to.is_none_or(|to| to == actions.len());
    let cancelled = data.cancelled;
    let to = to.unwrap_or(actions.len());
    if to > actions.len() {
        return Err(format!("Replay target {to} is outside the action history"));
    }
    let player_amount = data
        .players
        .len()
        .checked_sub(NON_HUMAN_PLAYERS)
        .filter(|n| matches!(n, 2 | 3 | 4 | 6))
        .ok_or("Invalid replay player count")?;
    if data.players.iter().enumerate().any(|(i, p)| p.id != i) {
        return Err("Invalid replay player indices".to_string());
    }
    let mut builder = GameSetupBuilder::new(player_amount)
        .home_layout(data.home_layout)
        .six_player_layout(data.six_player_layout)
        .seed(data.seed)
        .options(data.options.clone());
    if data.options.civilization == CivSetupOption::Random {
        let civilizations = (0..player_amount)
            .map(|player| {
                turns
                    .iter()
                    .find_map(|turn| match &turn.turn_type {
                        TurnType::Setup(setup) if setup.player == player => {
                            setup.civilization.clone()
                        }
                        _ => None,
                    })
                    .ok_or("Replay history is missing a setup civilization")
            })
            .collect::<Result<Vec<_>, _>>()?;
        builder = builder.assigned_civilizations(civilizations);
    }
    let setup = builder.build();
    let mut game = if data.options.variant == crate::game::GameVariant::Builder
        && data.aggressor_eligibility_from != Some(0)
    {
        let mut cache = crate::cache::Cache::new(&data.options);
        cache.retain_legacy_builder_aggressor();
        crate::game_setup::setup_game_with_cache(&setup, cache)
    } else {
        setup_game(&setup)
    };
    game.historical_actions = true;
    game.asynchronous_combat_from = Some(
        data.asynchronous_combat_from
            .unwrap_or(actions.len().saturating_add(1)),
    );
    game.finalized_combat_from = Some(
        data.finalized_combat_from
            .unwrap_or(actions.len().saturating_add(1)),
    );
    game.routing_casualties_from = Some(
        data.routing_casualties_from
            .unwrap_or(actions.len().saturating_add(1)),
    );
    game.china_cancellation_from = Some(
        data.china_cancellation_from
            .unwrap_or(actions.len().saturating_add(1)),
    );
    game.immortals_payment_from = Some(
        data.immortals_payment_from
            .unwrap_or(actions.len().saturating_add(1)),
    );
    game.great_architect_action_cost_from = Some(
        data.great_architect_action_cost_from
            .unwrap_or(actions.len().saturating_add(1)),
    );
    game.aggressor_eligibility_from = Some(
        data.aggressor_eligibility_from
            .unwrap_or(actions.len().saturating_add(1)),
    );
    game.provinces_from = Some(
        data.provinces_from
            .unwrap_or(actions.len().saturating_add(1)),
    );
    game.barbarian_movement_from = Some(
        data.barbarian_movement_from
            .unwrap_or(actions.len().saturating_add(1)),
    );
    game.barbarian_reinforcement_from = Some(
        data.barbarian_reinforcement_from
            .unwrap_or(actions.len().saturating_add(1)),
    );
    game.wonderful_eligibility_from = Some(
        data.wonderful_eligibility_from
            .unwrap_or(actions.len().saturating_add(1)),
    );
    game.wonderful_instant_from = Some(
        data.wonderful_instant_from
            .unwrap_or(actions.len().saturating_add(1)),
    );
    game.final_objectives_from = Some(
        data.final_objectives_from
            .unwrap_or(actions.len().saturating_add(1)),
    );
    game.battle_objectives_from = Some(
        data.battle_objectives_from
            .unwrap_or(actions.len().saturating_add(1)),
    );
    game.great_battle_retreat_from = Some(
        data.great_battle_retreat_from
            .unwrap_or(actions.len().saturating_add(1)),
    );
    game.retreat_objectives_from = Some(
        data.retreat_objectives_from
            .unwrap_or(actions.len().saturating_add(1)),
    );
    game.roads_retreat_from = Some(
        data.roads_retreat_from
            .unwrap_or(actions.len().saturating_add(1)),
    );
    game.ship_conversion_movement_from = Some(
        data.ship_conversion_movement_from
            .unwrap_or(actions.len().saturating_add(1)),
    );
    game.synergy_ship_construction_from = Some(
        data.synergy_ship_construction_from
            .unwrap_or(actions.len().saturating_add(1)),
    );
    game.pandemics_contributions_from = Some(
        data.pandemics_contributions_from
            .unwrap_or(actions.len().saturating_add(1)),
    );
    game.legacy_obelisk_color_from = Some(
        data.legacy_obelisk_color_from
            .unwrap_or(actions.len().saturating_add(1)),
    );
    game.warmonger_eligibility_from = Some(
        data.warmonger_eligibility_from
            .unwrap_or(actions.len().saturating_add(1)),
    );
    game.brutus_rules_from = Some(
        data.brutus_rules_from
            .unwrap_or(actions.len().saturating_add(1)),
    );
    game.action_modifier_scope_from = Some(
        data.action_modifier_scope_from
            .unwrap_or(actions.len().saturating_add(1)),
    );
    game.cultural_influence_validation_from = Some(
        data.cultural_influence_validation_from
            .unwrap_or(actions.len().saturating_add(1)),
    );
    game.trade_route_markets_from = Some(
        data.trade_route_markets_from
            .unwrap_or(actions.len().saturating_add(1)),
    );
    game.plague_rules_from = Some(
        data.plague_rules_from
            .unwrap_or(actions.len().saturating_add(1)),
    );
    game.mausoleum_draws_from = Some(
        data.mausoleum_draws_from
            .unwrap_or(actions.len().saturating_add(1)),
    );
    game.great_person_discard_from = Some(
        data.great_person_discard_from
            .unwrap_or(actions.len().saturating_add(1)),
    );
    game.draft_objective_from = Some(
        data.draft_objective_from
            .unwrap_or(actions.len().saturating_add(1)),
    );
    game.map_regions_from = Some(
        data.map_regions_from
            .unwrap_or(actions.len().saturating_add(1)),
    );
    if data.options.civilization.draft_size().is_some() && !actions.is_empty() {
        // Draft locks are private and absent from the action log; setup turns
        // record their final choices. Re-deal before locking to preserve the RNG.
        // A cancelled, still-empty draft has no choices to reconstruct: its
        // recorded cursor-zero withdrawal is applied below instead.
        for player in 0..player_amount {
            let civilization = turns
                .iter()
                .find_map(|turn| match &turn.turn_type {
                    TurnType::Setup(setup) if setup.player == player => setup.civilization.clone(),
                    _ => None,
                })
                .ok_or("Replay history is missing a draft civilization")?;
            game = try_execute_action(game, Action::ChooseCivilization(civilization), player)?;
        }
    }
    for player in &data.players {
        if let Some(name) = &player.name {
            game.players[player.id].set_name(name.clone());
        }
    }
    let discarded_has_calendar = actions[to..].iter().any(|item| match &item.action {
        Action::CalendarBury { .. } => true,
        Action::Playing(crate::playing_actions::PlayingAction::Custom(custom)) => {
            custom.action == crate::content::custom_actions::CustomActionType::Calendar
        }
        _ => false,
    });
    let mut first_calendar_eligible: Option<(usize, Option<u8>)> = None;
    let mut track_calendar = |game: &Game| {
        if !full_replay
            && first_calendar_eligible.is_none()
            && let Some(knowledge) = &data.calendar_knowledge
            && knowledge.turn == crate::calendar_knowledge::turn(game)
            && crate::calendar_knowledge::eligible(game, knowledge.player)
        {
            first_calendar_eligible = Some((game.log_index, game.incidents_left.first().copied()));
        }
    };
    track_calendar(&game);
    let mut board_history = crate::board_history::BoardHistory::default();
    let mut prev_board: Option<crate::board_history::BoardFrame> = None;
    for (i, item) in actions.iter().take(to).enumerate() {
        if game.mausoleum_draws_from.is_none_or(|from| i + 1 < from) {
            reconcile_legacy_mausoleum_queue(&mut game, &actions[i..], item.player);
        }
        for &(cursor, player) in &data.withdrawals {
            if cursor == i {
                game.apply_withdrawal(player);
                if cancelled && game.age <= 1 {
                    game.cancel_after_early_drop();
                }
            }
        }
        if item.action == Action::StartTurn {
            // Live migration may have inserted a synthetic StartTurn for an
            // empty turn. Recreate it even if replay stops before the response.
            if game
                .wonderful_instant_from
                .is_some_and(|from| i + 1 >= from)
            {
                game.historical_actions = false;
                crate::objective_card::present_current_condition_objectives(&mut game);
                game.historical_actions = true;
            }
            continue;
        }
        // A mixed old/new history must perform the same live-load repair before
        // its first corrected action. Otherwise the previous legacy action may
        // leave a stale defender/objective handler that rejects the recorded
        // turn owner's new move before its eligibility check can even run.
        game.historical_actions = false;
        if game
            .great_person_discard_from
            .is_some_and(|from| i + 1 >= from)
        {
            crate::content::incidents::great_persons::normalize_great_person_discards(&mut game);
        }
        if game
            .action_modifier_scope_from
            .is_some_and(|from| i + 1 >= from)
        {
            crate::content::action_cards::cultural_takeover::normalize_cultural_takeover(&mut game);
        }
        if game
            .warmonger_eligibility_from
            .is_some_and(|from| i + 1 >= from)
        {
            crate::objective_card::revalidate_pending_warmonger(&mut game);
        }
        if game
            .wonderful_instant_from
            .is_some_and(|from| i + 1 >= from)
        {
            crate::objective_card::present_current_condition_objectives(&mut game);
        }
        game.historical_actions = true;
        // Older saves recorded ending Great Diplomat as a card play, including
        // Subterfuge responses. Preserve those historical declarations only.
        let context = game.context.clone();
        if matches!(item.action, Action::Playing(crate::playing_actions::PlayingAction::ActionCard(id))
            if id == crate::content::incidents::great_diplomat::DIPLOMAT_ID
                + crate::content::incidents::great_persons::GREAT_PERSON_OFFSET)
        {
            game.context = crate::game::GameContext::Replay;
        }
        // Availability is queried after the recorded action is appended.
        if matches!(
            item.action,
            Action::Playing(crate::playing_actions::PlayingAction::ActionCard(155))
        ) {
            game.context = crate::game::GameContext::Replay;
        }
        let choosing_civilization =
            matches!(game.state, crate::game::GameState::ChooseCivilization);
        let before_cursor = log_length(&game);
        if !game.map.tiles.is_empty()
            && board_history
                .deltas
                .last()
                .is_none_or(|f| f.cursor != before_cursor)
        {
            let before =
                crate::board_history::snapshot(&game, None, "Earlier position".to_owned(), false);
            board_history.push_after(prev_board.as_ref(), &before);
            prev_board = Some(before);
        }
        let ended_turn = matches!(
            item.action,
            Action::Playing(crate::playing_actions::PlayingAction::EndTurn)
        );
        let label = crate::board_history::action_label(&game, &item.action, item.player);
        game = try_execute_action(game, item.action.clone(), item.player)
            .map_err(|e| format!("Failed to replay move {}: {e}", i + 1))?;
        game.context = context;
        let mut after = if choosing_civilization {
            crate::board_history::snapshot(&game, None, "Game setup".to_owned(), false)
        } else {
            crate::board_history::snapshot(&game, Some(item.player), label, ended_turn)
        };
        after.effects = crate::board_history::effects(&game, before_cursor);
        if !after.tiles.is_empty()
            && board_history
                .deltas
                .last()
                .is_none_or(|f| f.cursor != after.cursor)
        {
            board_history.push_after(prev_board.as_ref(), &after);
            prev_board = Some(after);
        }
        if game.mausoleum_draws_from.is_none_or(|from| i + 1 < from) {
            reconcile_legacy_mausoleum_queue(&mut game, &actions[i + 1..], item.player);
        }
        if full_replay {
            crate::calendar_knowledge::disclose(&mut game);
        } else {
            track_calendar(&game);
        }
    }
    if log_length(&game) != to {
        return Err(format!(
            "Replay target {to} is not a complete action boundary"
        ));
    }
    // The returned position is playable, not a promise to execute the discarded
    // future. Preserve the recorded switch while reconstructing, then enable new
    // battles at the first action beyond this cursor. An open battle keeps its
    // own persisted preparation mode, so legacy continuations remain legacy.
    game.asynchronous_combat_from = game
        .asynchronous_combat_from
        .map(|from| from.min(to.saturating_add(1)));
    game.finalized_combat_from = game
        .finalized_combat_from
        .map(|from| from.min(to.saturating_add(1)));
    game.routing_casualties_from = game
        .routing_casualties_from
        .map(|from| from.min(to.saturating_add(1)));
    game.china_cancellation_from = game
        .china_cancellation_from
        .map(|from| from.min(to.saturating_add(1)));
    game.immortals_payment_from = game
        .immortals_payment_from
        .map(|from| from.min(to.saturating_add(1)));
    game.great_architect_action_cost_from = game
        .great_architect_action_cost_from
        .map(|from| from.min(to.saturating_add(1)));
    game.aggressor_eligibility_from = game
        .aggressor_eligibility_from
        .map(|from| from.min(to.saturating_add(1)));
    game.provinces_from = game
        .provinces_from
        .map(|from| from.min(to.saturating_add(1)));
    game.barbarian_movement_from = game
        .barbarian_movement_from
        .map(|from| from.min(to.saturating_add(1)));
    game.barbarian_reinforcement_from = game
        .barbarian_reinforcement_from
        .map(|from| from.min(to.saturating_add(1)));
    game.wonderful_eligibility_from = game
        .wonderful_eligibility_from
        .map(|from| from.min(to.saturating_add(1)));
    game.warmonger_eligibility_from = game
        .warmonger_eligibility_from
        .map(|from| from.min(to.saturating_add(1)));
    game.brutus_rules_from = game
        .brutus_rules_from
        .map(|from| from.min(to.saturating_add(1)));
    game.action_modifier_scope_from = game
        .action_modifier_scope_from
        .map(|from| from.min(to.saturating_add(1)));
    game.wonderful_instant_from = game
        .wonderful_instant_from
        .map(|from| from.min(to.saturating_add(1)));
    game.final_objectives_from = game
        .final_objectives_from
        .map(|from| from.min(to.saturating_add(1)));
    game.battle_objectives_from = game
        .battle_objectives_from
        .map(|from| from.min(to.saturating_add(1)));
    game.great_battle_retreat_from = game
        .great_battle_retreat_from
        .map(|from| from.min(to.saturating_add(1)));
    game.retreat_objectives_from = game
        .retreat_objectives_from
        .map(|from| from.min(to.saturating_add(1)));
    game.roads_retreat_from = game
        .roads_retreat_from
        .map(|from| from.min(to.saturating_add(1)));
    game.ship_conversion_movement_from = game
        .ship_conversion_movement_from
        .map(|from| from.min(to.saturating_add(1)));
    game.synergy_ship_construction_from = game
        .synergy_ship_construction_from
        .map(|from| from.min(to.saturating_add(1)));
    game.pandemics_contributions_from = game
        .pandemics_contributions_from
        .map(|from| from.min(to.saturating_add(1)));
    game.legacy_obelisk_color_from = game
        .legacy_obelisk_color_from
        .map(|from| from.min(to.saturating_add(1)));
    game.trade_route_markets_from = game
        .trade_route_markets_from
        .map(|from| from.min(to.saturating_add(1)));
    game.plague_rules_from = game
        .plague_rules_from
        .map(|from| from.min(to.saturating_add(1)));
    game.mausoleum_draws_from = game
        .mausoleum_draws_from
        .map(|from| from.min(to.saturating_add(1)));
    game.great_person_discard_from = game
        .great_person_discard_from
        .map(|from| from.min(to.saturating_add(1)));
    game.draft_objective_from = game
        .draft_objective_from
        .map(|from| from.min(to.saturating_add(1)));
    game.map_regions_from = game
        .map_regions_from
        .map(|from| from.min(to.saturating_add(1)));
    game.cultural_influence_validation_from = game
        .cultural_influence_validation_from
        .map(|from| from.min(to.saturating_add(1)));
    // A branch cannot execute the discarded future. An old transient queue
    // survives only when that future explicitly recorded its draw(s).
    if game.mausoleum_draws_from.is_some_and(|from| to < from) {
        for player in 0..game.players.len() {
            reconcile_legacy_mausoleum_queue(&mut game, &actions[to..], player);
        }
    }
    game.historical_actions = false;
    // Reconstruction preserves completed historical effects/awards, but the
    // returned cursor is a live branch, not permission to claim an old bug.
    crate::content::incidents::great_persons::normalize_great_person_discards(&mut game);
    crate::content::action_cards::cultural_takeover::normalize_cultural_takeover(&mut game);
    crate::objective_card::revalidate_pending_warmonger(&mut game);
    crate::objective_card::present_current_condition_objectives(&mut game);
    for player in data.players {
        game.players[player.id].settings = player.settings;
    }
    for &(cursor, player) in &data.withdrawals {
        if cursor == to {
            game.apply_withdrawal(player);
            if cancelled && game.age <= 1 {
                game.cancel_after_early_drop();
            }
        }
    }
    let has_withdrawal_history = !data.withdrawals.is_empty();
    game.withdrawals = data
        .withdrawals
        .into_iter()
        .filter(|(cursor, _)| *cursor <= to)
        .collect();
    if full_replay || !has_withdrawal_history {
        game.dropped_players = data.dropped_players;
    }
    if full_replay {
        // Legacy dropped-seat saves may have no withdrawal cursor. Preserve an
        // explicitly cancelled terminal save instead of turning it into a win.
        game.cancelled = cancelled;
    }
    // Clock totals belong to the live session, not the historical position.
    // Reconstructing any cursor must neither earn nor revoke existing credits.
    game.time_increments = data.time_increments;
    if full_replay {
        game.calendar_knowledge = data.calendar_knowledge;
        // Reconstructing a playable current save must not reopen actions sealed
        // by an unrecorded Calendar look. Historical cursors keep their own limits.
        if let Some(limit) = data.undo_limit {
            seal_undo_limit(&mut game, limit);
        }
        game.finish_after_drop();
    } else if let Some(knowledge) = data.calendar_knowledge
        && !discarded_has_calendar
        && data.incidents_left == game.incidents_left
        && knowledge.turn == crate::calendar_knowledge::turn(&game)
        && knowledge.player == game.current_player_index
        && first_calendar_eligible.is_some()
    {
        game.calendar_knowledge = Some(knowledge.clone());
        if knowledge.incident.is_some() {
            let seal = match first_calendar_eligible {
                Some((limit, top)) if top == knowledge.incident => limit,
                _ => game.log_index,
            };
            seal_undo_limit(&mut game, seal);
        }
    } else {
        // Historical cursors are not live private disclosures.
        game.calendar_knowledge = None;
    }
    if full_replay {
        // Leave-open negotiations and hand marks are editable, unlogged private
        // metadata. Only restore their current snapshot at the exact live tip;
        // a historical replay must never inherit future private offers.
        game.early_choice_update = data.early_choice_update;
        game.trade_offers = data.trade_offers;
        game.trade_marks = data.trade_marks;
        game.next_trade_id = game.next_trade_id.max(data.next_trade_id);
        game.trade_asks_this_turn = data.trade_asks_this_turn;
        crate::team_trading::prune(&mut game);
    }
    let choices: Vec<_> = data
        .early_choices
        .into_iter()
        .filter(|choice| {
            !choice.key.ends_with("/tactics") && !game.dropped_players.contains(&choice.player)
        })
        .collect();
    if full_replay {
        game.early_choices = choices;
    } else {
        // Restore pass one before validating pass two's hypothetical prerequisites.
        game.early_choices = choices
            .iter()
            .filter(|choice| !choice.key.ends_with("/second/advance"))
            .filter(|choice| early_choice_valid_at(&game, choice))
            .cloned()
            .collect();
        let second: Vec<_> = choices
            .into_iter()
            .filter(|choice| choice.key.ends_with("/second/advance"))
            .filter(|choice| early_choice_valid_at(&game, choice))
            .collect();
        game.early_choices.extend(second);
    }
    if !full_replay {
        crate::early_choices::prune_objectives(&mut game);
    }
    if let Some(plan) = data.action_plan
        && !game.dropped_players.contains(&plan.player)
        && (full_replay
            || (plan.error.is_none()
                && data.age == Some(game.age)
                && data.round == Some(game.round)
                && data.current_player_index == Some(game.current_player_index)
                && crate::action_queue::offer(&game, plan.player).is_some()
                && crate::action_queue::project(&game, plan.player, &plan.actions).is_ok()))
    {
        game.action_plan = Some(plan);
    }
    if board_history.deltas.is_empty() && !game.map.tiles.is_empty() {
        let initial = crate::board_history::snapshot(&game, None, "Game setup".to_owned(), false);
        board_history.push_after(None, &initial);
    }
    if !board_history.deltas.is_empty() {
        board_history.ensure_id(&game.seed);
    }
    game.board_history = board_history;
    // Replaying historical turns must not re-emit already delivered chat announcements.
    game.messages.clear();
    Ok(game)
}

fn seal_undo_limit(game: &mut Game, limit: usize) {
    game.undo_limit = game.undo_limit.max(limit.min(game.log_index));
    let limit = game.undo_limit;
    for action in crate::log::current_turn_log_mut(game)
        .actions
        .iter_mut()
        .take(limit)
    {
        action.undo.clear();
    }
}

fn early_choice_valid_at(game: &Game, choice: &crate::early_choices::SavedChoice) -> bool {
    if choice.player >= game.players.len() || !game.player(choice.player).is_human() {
        return false;
    }
    if choice.key.starts_with(&format!("{}:objective:", game.age)) {
        let past_complete_objectives = matches!(
            crate::status_phase::get_status_phase(game),
            Some(
                crate::status_phase::StatusPhaseState::FreeAdvance
                    | crate::status_phase::StatusPhaseState::SecondFreeAdvance
                    | crate::status_phase::StatusPhaseState::DrawCards
                    | crate::status_phase::StatusPhaseState::RazeSize1City
                    | crate::status_phase::StatusPhaseState::ChangeGovernmentType(_)
                    | crate::status_phase::StatusPhaseState::DetermineFirstPlayer(_)
            )
        );
        return !past_complete_objectives;
    }
    if choice.key == format!("{}:first", game.age)
        && choice.player != game.active_player()
        && matches!(
            crate::status_phase::get_status_phase(game),
            Some(
                crate::status_phase::StatusPhaseState::ChangeGovernmentType(_)
                    | crate::status_phase::StatusPhaseState::DetermineFirstPlayer(_)
            )
        )
        && matches!(
            choice.response,
            crate::content::persistent_events::EventResponse::SelectPlayer(target)
                if game.human_player_ids().contains(&target)
        )
    {
        return true;
    }
    let legacy_advance = choice.key.starts_with(&format!("{}:", game.age))
        && choice.key.ends_with(":FreeAdvance/advance");
    let advance_key = format!("{}:status/advance", game.age);
    // Being active in pass one (or one of its nested events) prevents saving a
    // new queue choice, but must not discard an already saved pass-two plan.
    let second_advance = choice.key == format!("{}:status/second/advance", game.age);
    (choice.player != game.active_player() || second_advance)
        && crate::early_choices::offers(game, choice.player)
            .iter()
            .any(|offer| {
                (offer.key == choice.key || (legacy_advance && offer.key == advance_key))
                    && offer
                        .options
                        .iter()
                        .any(|option| option.response == choice.response)
            })
}
