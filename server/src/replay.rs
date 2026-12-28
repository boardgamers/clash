use crate::action::{Action, try_execute_action};
use crate::consts::NON_HUMAN_PLAYERS;
use crate::game::{CivSetupOption, Game, GameOptions};
use crate::game_api::log_length;
use crate::game_setup::{GameSetupBuilder, setup_game};
use crate::log::{ActionLogAge, TurnType};
use crate::player::PlayerSettings;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, PartialEq)]
pub struct ReplayGameData {
    #[serde(default)]
    options: GameOptions,
    seed: String,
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
    let mut game = setup_game(&setup);
    game.historical_actions = true;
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
        for &(cursor, player) in &data.withdrawals {
            if cursor == i {
                game.apply_withdrawal(player);
                if cancelled && game.age <= 1 {
                    game.cancel_after_early_drop();
                }
            }
        }
        if item.action == Action::StartTurn {
            continue;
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
    game.historical_actions = false;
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
