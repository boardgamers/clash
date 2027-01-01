use crate::action_card::on_play_action_card;
use crate::advance::on_advance;
use crate::barbarians::on_stop_barbarian_movement;
use crate::city::{MoodState, on_found_city};
use crate::collect::on_collect;
use crate::combat::{combat_loop, start_combat};
use crate::combat_listeners::{combat_round_end, combat_round_start, on_end_combat};
use crate::construct::on_construct;
use crate::content::custom_actions::on_custom_action;
use crate::content::persistent_events::{EventResponse, PersistentEventType};
use crate::cultural_influence::on_cultural_influence;
use crate::events::{EventOrigin, EventPlayer};
use crate::explore::ask_explore_resolution;
use crate::game::GameState;
use crate::game::{Game, GameContext};
use crate::game_setup::execute_choose_civ;
use crate::incident::{on_choose_incident, on_trigger_incident};
use crate::log::{
    ActionLogBalance, ActionLogEntry, ActionLogItem, add_action_log_item, add_log_action,
    current_turn_log_mut,
};
use crate::movement::{MovementAction, execute_movement_action, on_ship_construction_conversion};
use crate::objective_card::{complete_objective_card, on_objective_cards};
use crate::playing_actions::{PlayingAction, PlayingActionType};
use crate::position::Position;
use crate::recruit::on_recruit;
use crate::resource::check_for_waste;
use crate::status_phase::status_phase_response;
use crate::undo::{clean_patch, diff_snapshot, redo, undo};
use crate::unit::units_killed;
use crate::victory_points::add_dynamic_victory_points;
use crate::wonder::{on_draw_wonder_card, on_play_wonder_card};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub enum Action {
    Playing(PlayingAction),
    Movement(MovementAction),
    Response(EventResponse),
    CalendarBury {
        turn: usize,
        incident: u8,
        payment: crate::resource_pile::ResourcePile,
    },
    QueueMoves {
        key: String,
        actions: Vec<Action>,
        waiting: bool,
    },
    QueueChoice {
        key: String,
        response: Option<EventResponse>,
    },
    Undo,
    Redo,
    Trade(crate::team_trading::TradeAction),
    StartTurn, // created for trade routes and status phase
    ChooseCivilization(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum ActionType {
    Playing(PlayingActionType),
    Movement,
    Response,
    Undo,
    Redo,
}

///
///
/// # Panics
///
/// Panics if the action is illegal
#[must_use]
pub fn execute_action(game: Game, action: Action, player_index: usize) -> Game {
    try_execute_action(game, action, player_index).expect("could not execute action")
}

///
///
/// # Errors
///
/// Returns an error if the action is not valid
pub fn try_execute_action(
    mut game: Game,
    action: Action,
    player_index: usize,
) -> Result<Game, String> {
    game.early_choice_update = false;
    if let Action::Trade(trade) = &action {
        let reversible = (matches!(
            trade,
            crate::team_trading::TradeAction::Swap { .. }
                | crate::team_trading::TradeAction::Post { .. }
        ) && !crate::team_trading::is_metadata(&game, trade))
            || (game.historical_actions
                && matches!(
                    trade,
                    crate::team_trading::TradeAction::AutoCommit { .. }
                        | crate::team_trading::TradeAction::SwapCommit { revision: 1.., .. }
                ));
        let before_index = game.log_index;
        let old = reversible.then(|| diff_snapshot(&game));
        crate::team_trading::execute(&mut game, player_index, trade.clone())?;
        if let Some(old) = old
            && game.log_index == before_index + 1
            && game.can_undo()
        {
            let new = diff_snapshot(&game);
            let patch = json_patch::diff(&new, &old);
            current_turn_log_mut(&mut game).actions[before_index].undo = clean_patch(patch.0);
        }
        return Ok(game);
    }
    if let Action::QueueMoves {
        key,
        actions,
        waiting,
    } = &action
    {
        crate::action_queue::save(&mut game, player_index, key, actions.clone(), *waiting)?;
        return Ok(game);
    }
    if let Action::QueueChoice { key, response } = &action {
        crate::early_choices::save(&mut game, player_index, key, response.clone())?;
        return Ok(game);
    }
    // AskNow blocks gameplay, not independent private queue edits. Keep this
    // after their own validators, matching canMoveOutOfTurn authorization.
    if crate::team_trading::prompt(&game).is_some() {
        return Err("Answer the pending trade first".into());
    }
    // A persisted transient prompt has no action/cursor to undo or deck to
    // mutate yet. Even lower-level callers must resolve it at the live boundary.
    // Recorded/replayed Calendar actions never carry this marker. Independent
    // private queue updates above must remain available to the other seats.
    if game.uncommitted_calendar || matches!(action, Action::CalendarBury { .. }) {
        return crate::board_history::execute(game, action, player_index);
    }
    if game.civilization_draft.is_some() {
        crate::game_setup::execute_draft_choice(&mut game, player_index, &action)?;
        return Ok(game);
    }
    if player_index != game.active_player() {
        return Err(format!("Player {player_index} is not the active player"));
    }

    if let Action::Response(response) = &action
        && crate::content::civilizations::maya::is_calendar_event(&game)
    {
        crate::content::civilizations::maya::validate_calendar_response(
            &game,
            response,
            player_index,
        )?;
    }

    if game.context == GameContext::AI {
        return execute_without_undo(&mut game, action, player_index).map(|()| game);
    }

    if let Action::Undo = action {
        if !game.can_undo() {
            return Err("action can't be undone".to_string());
        }
        return undo(game);
    }

    let add_undo = !matches!(&action, Action::Undo);
    let already_known = crate::calendar_knowledge::known(&game, player_index).is_some();
    let calendar_incident = crate::incident::calendar_undo_candidate(&game, player_index);
    game.calendar_incident_undo = calendar_incident;
    let mut old = diff_snapshot(&game);
    let old_player = game.active_player();
    execute_without_undo(&mut game, action, player_index)?;
    if game.calendar_incident_undo.take().is_none() && calendar_incident.is_some() && !already_known
    {
        // Treat this reveal like a free Calendar look just before the action.
        // Keep that knowledge boundary when applying the undo patch: otherwise
        // Undo could also refund Astronomy or a previous paid burial.
        old["undo_limit"] = old["log_index"].clone();
    }
    let new_player = game.active_player();
    if old_player != new_player {
        game.player_changed();
    } else if add_undo && game.can_undo() {
        // Reveals and player changes discard undo; only build a patch when it
        // will actually be retained.
        let new = diff_snapshot(&game);
        let patch = json_patch::diff(&new, &old);
        let i = game.log_index - 1;
        current_turn_log_mut(&mut game).actions[i].undo = clean_patch(patch.0);
    }
    Ok(game)
}

///
/// # Errors
///
/// Returns an error if the action is not valid
pub fn execute_without_undo(
    game: &mut Game,
    action: Action,
    player_index: usize,
) -> Result<(), String> {
    if let Action::Trade(trade) = &action {
        return crate::team_trading::execute(game, player_index, trade.clone());
    }
    if crate::team_trading::prompt(game).is_some() {
        return Err("Answer the pending trade first".into());
    }
    if matches!(action, Action::Redo) {
        if !game.can_redo() {
            return Err("action can't be redone".to_string());
        }
        redo(game, player_index)?;
        return Ok(());
    }

    add_log_action(game, action.clone());

    if game.context == GameContext::Replay
        && !game.events.is_empty()
        && !matches!(action, Action::Response(_))
    {
        // ignore missing response in replay
        game.add_log_item(ActionLogItem::new(
            player_index,
            ActionLogEntry::message(format!(
                "interrupted {} events in replay due to a missing response",
                game.events.len()
            )),
            EventOrigin::Ability("replay".to_string()),
            vec![],
        ));
        game.events.clear();
    }

    if let Action::Response(crate::content::persistent_events::EventResponse::SelectUnits(
        ref units,
    )) = action
        && let Some(handler) = game.current_event_handler()
        && let crate::content::persistent_events::PersistentEventRequest::SelectUnits(ref req) =
            handler.request
    {
        crate::unit::validate_units_selection(units, game, game.player(req.player))?;
    }

    match game.current_event_handler_mut() {
        Some(s) => {
            s.response = if let Action::Response(v) = action {
                Some(v)
            } else {
                return Err(format!(
                    "action should be a response: {action:?} - event: {s:?}"
                ));
            };
            let details = game.current_event().event_type.clone();
            execute_custom_phase_action(game, player_index, details)
        }
        _ => execute_regular_action(game, action, player_index),
    }?;

    after_action(game, player_index);
    Ok(())
}

pub(crate) fn after_action(game: &mut Game, player_index: usize) {
    check_for_waste(game);

    if game
        .player(player_index)
        .cities
        .iter()
        .filter(|c| c.mood_state == MoodState::Angry)
        .count()
        >= 4
        && !current_turn_log_mut(game).actions.is_empty()
    {
        //endless loop if this is not selected automatically
        // Never pull card 29 out from under an open hand-card selection prompt
        // (e.g. Bartering / Spy / Pandemics) that already offered it as a choice.
        let card_29_in_open_selection = game.events.iter().any(|e| {
            e.player.index == player_index
                && e.player.handler.as_ref().is_some_and(|h| {
                    matches!(
                        &h.request,
                        crate::content::persistent_events::PersistentEventRequest::SelectHandCards(
                            r
                        ) if r.choices.contains(&crate::card::HandCard::ObjectiveCard(29))
                    )
                })
        });
        if !card_29_in_open_selection {
            let card = game
                .player(player_index)
                .objective_cards
                .iter()
                .find(|o| **o == 29);
            if let Some(o) = card {
                // actually did an action
                complete_objective_card(game, player_index, *o, "Terror Regime");
            }
        }
    }

    // A draw without a discard choice completes synchronously. Keep draining
    // until a choice (or another event) needs a player's response.
    while game.player(player_index).great_mausoleum_action_cards > 0 {
        // Another response may have finished while an earlier Mausoleum
        // choice is still on the event stack. Never put its next choice
        // ahead of the one already awaiting a decision.
        if game.events.iter().any(|e| {
            e.player.index == player_index
                && e.player.handler.is_some()
                && matches!(e.event_type, PersistentEventType::ChooseActionCard)
        }) {
            break;
        }
        game.player_mut(player_index).great_mausoleum_action_cards -= 1;
        on_action_end(game, player_index);
        if game.events.iter().any(|e| e.player.handler.is_some()) {
            break;
        }
    }
    let mut city: Option<Position> = None;
    let mut activated = Vec::new();
    for c in &mut game.player_mut(player_index).cities {
        if c.activation_mood_decreased {
            city = Some(c.position);
        }
        c.activation_mood_decreased = false;
        if c.activated {
            activated.push(c.position);
        }
        c.activated = false;
    }
    if let Some(pos) = city {
        on_city_activation_mood_decreased(game, player_index, pos);
    }

    for pos in activated {
        on_city_activated(game, player_index, pos);
    }

    game.trigger_transient_event_with_game_value(
        player_index,
        |event| &mut event.after_action,
        &(),
        &(),
    );
    for p in game.human_player_ids() {
        crate::content::civilizations::carthage::sync_pirates(game, p);
        add_dynamic_victory_points(game, p);
    }
    crate::objective_card::present_current_condition_objectives(game);
    // Listeners above can consume or discard a hand card after the primary
    // action. Do not retain offers/marks for a card that vanished this turn.
    crate::team_trading::prune(game);
}

pub(crate) fn on_city_activated(game: &mut Game, player_index: usize, pos: Position) {
    let _ = game.trigger_persistent_event(
        &[player_index],
        |e| &mut e.city_activated,
        pos,
        PersistentEventType::CityActivated,
    );
}

pub(crate) fn on_city_activation_mood_decreased(
    game: &mut Game,
    player_index: usize,
    pos: Position,
) {
    let _ = game.trigger_persistent_event(
        &[player_index],
        |e| &mut e.city_activation_mood_decreased,
        pos,
        PersistentEventType::CityActivationMoodDecreased,
    );
}

pub(crate) fn on_action_end(game: &mut Game, player_index: usize) {
    let _ = game.trigger_persistent_event(
        &[player_index],
        |e| &mut e.choose_action_card,
        (),
        |()| PersistentEventType::ChooseActionCard,
    );
}

pub(crate) fn execute_custom_phase_action(
    game: &mut Game,
    player: usize,
    details: PersistentEventType,
) -> Result<(), String> {
    use PersistentEventType::*;
    match details {
        Collect(i) => on_collect(game, player, i),
        DrawWonderCard(draw) => {
            on_draw_wonder_card(game, player, draw);
        }
        ExploreResolution(r) => {
            ask_explore_resolution(game, player, r);
        }
        ShipExploreDestination(s) => crate::explore::ask_ship_explore_destination(game, player, s),
        InfluenceCultureBoost(r) => {
            on_cultural_influence(game, player, r);
        }
        UnitsKilled(k) => units_killed(game, player, k),
        CombatStart(c) => {
            start_combat(game, c);
        }
        CombatRoundStart(r) => {
            if let Some(c) = combat_round_start(game, r) {
                combat_loop(game, c);
            }
        }
        CombatRoundEnd(r) => {
            if let Some(c) = combat_round_end(game, r) {
                combat_loop(game, crate::combat_listeners::CombatRoundStart::new(c));
            }
        }
        CombatEnd(s) => {
            on_end_combat(game, s);
        }
        StatusPhase(s) => status_phase_response(game, s),
        TurnStart => game.on_start_turn(),
        PayAction(a) => {
            a.on_pay_action(game, player, game.current_event().origin_override.clone())?;
        }
        Advance(a) => {
            on_advance(game, player, a);
        }
        Construct(b) => {
            on_construct(game, player, b);
        }
        Recruit(r) => {
            on_recruit(game, player, r);
        }
        FoundCity(p) => on_found_city(game, player, p),
        Incident(i) => on_trigger_incident(game, i),
        StopBarbarianMovement(movable) => on_stop_barbarian_movement(game, movable),
        ReinforceBarbarians(cities) => {
            crate::barbarians::on_reinforce_barbarians(game, player, cities)
        }
        ActionCard(a) => on_play_action_card(game, player, a),
        DeclareActionCard(a) => crate::content::civilizations::japan::on_declare_card(game, a)?,
        WonderCard(w) => on_play_wonder_card(game, player, w),
        SelectObjectives(c) => {
            on_objective_cards(game, player, c);
        }
        CustomAction(a) => on_custom_action(game, player, a),
        ChooseActionCard => on_action_end(game, player),
        ChooseIncident(i) => on_choose_incident(game, player, i),
        CityActivated(p) => on_city_activated(game, player, p),
        CityActivationMoodDecreased(p) => {
            on_city_activation_mood_decreased(game, player, p);
        }
        ShipConstructionConversion(u) => on_ship_construction_conversion(game, player, u),
    }

    if let Some(s) = game.events.pop() {
        if s.player.handler.is_none() {
            let p = s.player.index;
            let event_type = s.event_type.clone();
            game.events.push(s);
            execute_custom_phase_action(game, p, event_type)?;
        } else {
            game.events.push(s);
        }
    }
    Ok(())
}

fn execute_regular_action(
    game: &mut Game,
    action: Action,
    player_index: usize,
) -> Result<(), String> {
    match game.state {
        GameState::ChooseCivilization => execute_choose_civ(game, player_index, &action),
        GameState::Playing => {
            if let Action::Movement(m) = action {
                execute_movement_action(game, m.clone(), player_index)
            } else {
                let Action::Playing(action) = action else {
                    if game.context == GameContext::Replay {
                        return Ok(());
                    }
                    return Err(format!("Action {action:?} is not a playing action"));
                };
                action.execute(game, player_index, false)
            }
        }
        GameState::Movement(_) => execute_movement_action(
            game,
            if let Action::Movement(v) = action {
                v
            } else {
                if game.context == GameContext::Replay {
                    return Ok(());
                }
                return Err(format!("action {action:?} is not a movement action"));
            },
            player_index,
        ),
        GameState::Finished => {
            if game.context == GameContext::Replay {
                return Ok(());
            }
            Err("actions can't be executed when the game is finished".to_string())
        }
    }
}

pub(crate) fn gain_action(game: &mut Game, player: &EventPlayer) {
    game.actions_left += 1;
    add_action_log_item(
        game,
        player.index,
        ActionLogEntry::action(ActionLogBalance::Gain, 1),
        player.origin.clone(),
        vec![],
    );
}

pub(crate) fn lose_action(game: &mut Game, player: &EventPlayer) {
    subtract_action(game, player, ActionLogBalance::Loss);
}

pub(crate) fn pay_action(game: &mut Game, player: &EventPlayer) {
    subtract_action(game, player, ActionLogBalance::Pay);
}

fn subtract_action(game: &mut Game, player: &EventPlayer, balance: ActionLogBalance) {
    if game.actions_left == 0 && game.context == GameContext::Replay {
        return;
    }

    game.actions_left -= 1;
    add_action_log_item(
        game,
        player.index,
        ActionLogEntry::action(balance, 1),
        player.origin.clone(),
        vec![],
    );
}
