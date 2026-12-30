//! Private plans around narrowly identified off-turn reactions. The real event
//! stays in place until its owner responds; plans execute only afterwards.
use crate::{
    action::{Action, try_execute_action},
    content::persistent_events::{PersistentEventRequest, PersistentEventType},
    events::EventOrigin,
    game::Game,
    incident::IncidentBaseEffect,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    pub player: usize,
    pub key: String,
    pub actions: Vec<Action>,
    pub waiting: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub subterfuge: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

pub fn offer(game: &Game, player: usize) -> Option<(String, String)> {
    if game.dropped_players.contains(&player)
        || player != game.current_player_index
        || player == game.active_player()
        || game.round > 3
        || !(game.events.len() == 1 || nested_battle_objective(game, player))
        || game.civilization_draft.is_some()
    {
        return None;
    }
    let event = game.events.last()?;
    let handler = event.player.handler.as_ref()?;
    let label = match (&event.event_type, &handler.origin, &handler.request) {
        (
            PersistentEventType::SelectObjectives(info),
            EventOrigin::Ability(name),
            PersistentEventRequest::SelectHandCards(request),
        ) if name == "Select Objective Cards to Complete"
            && info.combat_turn_owner == Some(player)
            && request.needed == (0..=1)
            && request
                .choices
                .iter()
                .all(|card| matches!(card, crate::card::HandCard::ObjectiveCard(_))) =>
        {
            "Choosing an objective"
        }
        (
            PersistentEventType::CombatEnd(_),
            EventOrigin::Ability(name),
            PersistentEventRequest::SelectPositions(_),
        ) if name == "Place Settler" => "Placing a settler",
        (PersistentEventType::ActionCard(card), _, PersistentEventRequest::SelectAdvance(_))
            if card.active_player == Some(player)
                && card.selected_player == Some(game.active_player())
                && game.cache.get_action_card(card.id).civil_card.name == "Technology Trade" =>
        {
            "Choosing an advance"
        }
        (
            PersistentEventType::DeclareActionCard(announcement),
            EventOrigin::SpecialAdvance(crate::special_advance::SpecialAdvance::Subterfuge),
            PersistentEventRequest::SelectHandCards(_),
        ) if announcement.player == player
            && !announcement.cancelled
            && subterfuge_allowed_base(game, player).is_some() =>
        {
            "Subterfuge (if allowed)"
        }
        (
            PersistentEventType::Incident(i),
            EventOrigin::Incident(id),
            PersistentEventRequest::SelectPositions(request),
        ) if i.active_player == player
            && *id == i.incident_id
            && [27, 28, 34, 35].contains(id)
            && handler.priority == 11
            && i.selected_player == Some(game.active_player())
            && request.choices.iter().all(|position| {
                game.player(game.active_player())
                    .cities
                    .iter()
                    .any(|city| city.position == *position)
            }) =>
        {
            "Placing a settler"
        }
        (
            PersistentEventType::Incident(i),
            EventOrigin::Incident(id),
            PersistentEventRequest::Payment(requests),
        ) if i.active_player == player
            && *id == i.incident_id
            && !i.consumed
            && !i.replaced_by_sacrifice
            && i.selected_player.is_none()
            && game.cache.get_incident(*id).action_card.is_some()
            && handler.priority == 10
            && requests
                .iter()
                .any(|request| request.name == "Pay to gain the Action Card") =>
        {
            game.cache.get_incident(*id).name.as_str()
        }
        (
            PersistentEventType::Incident(i),
            EventOrigin::Incident(id),
            PersistentEventRequest::Payment(requests),
        ) if i.active_player == player
            && *id == i.incident_id
            && matches!(
                game.cache.get_incident(*id).base_effect,
                IncidentBaseEffect::PiratesSpawnAndRaid
            )
            && pirate_raid_base_active(i, game)
            && i.barbarians
                .as_ref()
                .is_some_and(|state| !state.must_reduce_mood.contains(&player))
            && handler.priority == 102
            && requests.len() == 1
            && !requests[0].optional
            && requests[0].name == "Pay 1 Resource or token to bribe the pirates"
            && requests[0].cost.origin == EventOrigin::Incident(*id) =>
        {
            // The raid's placement is over, and only another player's
            // mandatory bribe remains. An owner's deferred mood loss would
            // still require their own choice, so do not project past it.
            "Pirate raid"
        }
        (
            PersistentEventType::Incident(i),
            EventOrigin::Incident(id),
            PersistentEventRequest::SelectPositions(request),
        ) if i.active_player == player
            && *id == i.incident_id
            && event.players_used.contains(&player)
            && matches!(
                game.cache.get_incident(*id).base_effect,
                IncidentBaseEffect::PiratesSpawnAndRaid
            )
            && pirate_raid_base_active(i, game)
            && i.barbarians.as_ref().is_some_and(|state| {
                !state.must_reduce_mood.contains(&player)
                    && state.must_reduce_mood.contains(&game.active_player())
            })
            && handler.priority == 101
            && request.description == "Select a city to reduce Mood" =>
        {
            "Pirate raid"
        }
        (
            PersistentEventType::Incident(i),
            EventOrigin::Incident(id),
            PersistentEventRequest::SelectPlayer(_),
        ) if i.active_player == player
            && *id == 57
            && i.incident_id == *id
            && handler.priority == 1
            && i.selected_player == Some(game.active_player()) =>
        {
            "Choose a player"
        }
        (
            PersistentEventType::Incident(i),
            EventOrigin::Incident(47),
            PersistentEventRequest::ResourceReward(_),
        ) if i.active_player == player
            && i.incident_id == 47
            && !i.consumed
            && !i.replaced_by_sacrifice
            && i.passed.is_none()
            && i.selected_player.is_none()
            && handler.priority == 0 =>
        {
            // Only Era of Stability's reward, never its earlier exhausted-land
            // choice or another incident's resource/mood effects.
            "Choose resources"
        }
        (PersistentEventType::Incident(i), EventOrigin::Incident(id), request)
            if i.active_player == player
                && *id == i.incident_id
                && event.players_used.contains(&player)
                && !i.consumed
                && !i.replaced_by_sacrifice
                && i.passed.is_none()
                && i.selected_player.is_none()
                && is_off_turn_all_players_incident_prompt(*id, handler.priority, request) =>
        {
            // The turn owner has already completed all of their own choices for
            // this incident; only opponents' own losses/protections remain.
            game.cache.get_incident(*id).name.as_str()
        }
        (
            PersistentEventType::Incident(i),
            EventOrigin::LeaderAbility(name),
            PersistentEventRequest::BoolRequest(_),
        ) if name == "Storm Master"
            && handler.priority == -1000
            && i.active_player == player
            && event.players_used.contains(&player)
            && !i.consumed
            && !i.replaced_by_sacrifice
            && i.passed.is_none()
            && i.selected_player.is_none() =>
        {
            game.cache.get_incident(i.incident_id).name.as_str()
        }
        _ => return None,
    };
    // Passing a Great Person to another recipient, choosing a Diplomat partner,
    // or handing off multi-step / multi-player incident choices continues the
    // same unresolved reaction. Preserve queued actions and the explicit Wait preference.
    if let Some(plan) = game
        .action_plan
        .as_ref()
        .filter(|plan| plan.player == player && plan.error.is_none())
    {
        return Some((plan.key.clone(), label.into()));
    }
    // Objective identities and opponent hand card choices (e.g. Pandemics) are
    // private. Hash the same public event shape on authoritative and stripped boards.
    let mut key_events = game.events.clone();
    for event in &mut key_events {
        if let PersistentEventType::SelectObjectives(info) = &mut event.event_type {
            info.strip_secret();
        }
        if let Some(handler) = &mut event.player.handler {
            if let PersistentEventRequest::SelectHandCards(request) = &mut handler.request {
                request.choices.clear();
                request.description.clear();
            }
            handler.response = None;
        }
    }
    let key = format!(
        "{:x}",
        Sha256::digest(
            serde_json::to_vec(&(
                game.age,
                game.round,
                crate::game_api::log_length(game),
                &key_events
            ))
            .ok()?
        )
    );
    Some((key, label.into()))
}

fn subterfuge_announcement(
    game: &Game,
    player: usize,
) -> Option<&crate::content::civilizations::japan::CardAnnouncement> {
    if game.events.len() != 1 {
        return None;
    }
    let event = game.events.last()?;
    let handler = event.player.handler.as_ref()?;
    match (&event.event_type, &handler.origin, &handler.request) {
        (
            PersistentEventType::DeclareActionCard(announcement),
            EventOrigin::SpecialAdvance(crate::special_advance::SpecialAdvance::Subterfuge),
            PersistentEventRequest::SelectHandCards(_),
        ) if announcement.player == player && !announcement.cancelled => Some(announcement),
        _ => None,
    }
}

/// Simulates Japan declining Subterfuge to obtain a safe "if allowed" planning
/// base. Rejects cards that reveal hidden hands, draw from decks, roll dice,
/// explore hidden regions, or hand control to another player.
fn subterfuge_allowed_base(game: &Game, player: usize) -> Option<Game> {
    let announcement = subterfuge_announcement(game, player)?;
    // Spy (7/8) reveals an opponent hand; Cultural Awe (15/16) opens influence
    // rolls; New Plans (31/32) and Great Seer draw hidden objective cards after
    // payment; Technology Trade (39/40) hands off to the trade partner right
    // after the owner's advance pick (and already offers its own queue there).
    if matches!(announcement.card, 7 | 8 | 15 | 16 | 31 | 32 | 39 | 40)
        || game.cache.get_civil_card(announcement.card).name == "Great Seer"
    {
        return None;
    }
    let japan = game.active_player();
    let before = serde_json::to_value(game.cloned_data()).ok()?;
    let mut clone = game.clone();
    clone.action_plan = None;
    let allowed = try_execute_action(
        clone,
        Action::Response(crate::content::persistent_events::EventResponse::SelectHandCards(vec![])),
        japan,
    )
    .ok()?;
    if allowed.active_player() != player
        || allowed
            .events
            .iter()
            .any(|event| matches!(event.event_type, PersistentEventType::ExploreResolution(_)))
    {
        return None;
    }
    let after = serde_json::to_value(allowed.cloned_data()).ok()?;
    if before["rng"] != after["rng"]
        || before["dice_roll_log"] != after["dice_roll_log"]
        || [
            "incidents_left",
            "wonders_left",
            "action_cards_left",
            "objective_cards_left",
        ]
        .iter()
        .any(|key| {
            after[*key].as_array().map_or(0, Vec::len) < before[*key].as_array().map_or(0, Vec::len)
        })
        || after["map"]["unexplored_blocks"]
            .as_array()
            .map_or(0, Vec::len)
            < before["map"]["unexplored_blocks"]
                .as_array()
                .map_or(0, Vec::len)
    {
        return None;
    }
    Some(allowed)
}

/// Claiming a Great Person sets `consumed` and `selected_player` for the card
/// offer, while the base effect (`priority >= 100`) still runs for later players.
fn pirate_raid_base_active(i: &crate::player_events::IncidentInfo, game: &Game) -> bool {
    !i.replaced_by_sacrifice
        && i.passed.is_none()
        && ((!i.consumed && i.selected_player.is_none())
            || (i.consumed
                && i.selected_player.is_some()
                && game.cache.get_incident(i.incident_id).action_card.is_some()))
}

/// Only the defender's checkpoint after the attacker has finished all rewards
/// can be projected away. Other nested events remain deliberately unsupported.
fn nested_battle_objective(game: &Game, player: usize) -> bool {
    let [parent, child] = game.events.as_slice() else {
        return false;
    };
    let PersistentEventType::CombatEnd(stats) = &parent.event_type else {
        return false;
    };
    stats.result.is_some()
        && stats.attacker.player == player
        && parent.players_used.contains(&player)
        && parent.player.index == stats.defender.player
        && parent.player.handler.is_none()
        && parent.player.last_priority_used == Some(crate::combat_listeners::BATTLE_OBJECTIVES_PRIORITY)
        && [stats.attacker.player, stats.defender.player].contains(&child.player.index)
        && matches!(&child.event_type, PersistentEventType::SelectObjectives(info)
            if info.combat_turn_owner == Some(player))
        && child.player.handler.as_ref().is_some_and(|handler| {
            matches!((&handler.origin, &handler.request),
                (EventOrigin::Ability(name), PersistentEventRequest::SelectHandCards(request))
                if name == "Select Objective Cards to Complete"
                    && request.needed == (0..=1)
                    && request.choices.iter().all(|card| matches!(card, crate::card::HandCard::ObjectiveCard(_))))
        })
}

fn own_objective_prompt(game: &Game, player: usize) -> bool {
    (game.events.len() == 1 || nested_battle_objective(game, player))
        && game.events.last().is_some_and(|event| {
            event.player.index == player
                && matches!(event.event_type, PersistentEventType::SelectObjectives(_))
        })
}

fn late_battle_settler(game: &Game, player: usize) -> bool {
    let [event] = game.events.as_slice() else {
        return false;
    };
    matches!(&event.event_type, PersistentEventType::CombatEnd(stats)
        if stats.result.is_some()
            && stats.attacker.player == player
            && event.players_used.contains(&player)
            && event.player.index == stats.defender.player)
        && event.player.handler.as_ref().is_some_and(|handler| {
            handler.priority == crate::combat_listeners::BATTLE_OBJECTIVES_PRIORITY - 1
                && matches!((&handler.origin, &handler.request),
                    (EventOrigin::Ability(name), PersistentEventRequest::SelectPositions(_))
                    if name == "Place Settler")
        })
}

/// Categorizes whether an opponent's pending incident prompt is self-contained
/// (cannot alter the turn owner's board, resources, or hand), allowing the turn
/// owner to safely queue follow-up turn actions once their own step is finished.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum IncidentQueuePolicy {
    SafeSelfContained,
    UnsafeCrossPlayer,
}

fn incident_queue_policy(
    incident_id: u8,
    priority: i32,
    request: &PersistentEventRequest,
) -> IncidentQueuePolicy {
    // Reject base-effect map changes (`priority >= 100`) and cross-player targeting
    // (`SelectPlayer` / `SelectPlayers`, Reformation, Trojan Horse, Guillotine, Envoy,
    // Solar Eclipse, Anarchy).
    if priority >= 100
        || matches!(incident_id, 40 | 41 | 42 | 43 | 44 | 48)
        || matches!(
            request,
            PersistentEventRequest::SelectPlayer(_) | PersistentEventRequest::SelectPlayers(_)
        )
    {
        return IncidentQueuePolicy::UnsafeCrossPlayer;
    }

    match (incident_id, priority, request) {
        // Pestilence (1), Famines (3..=8), Heavy Flood (33), Flood (32), Vermin (51),
        // Drought (52), Fire (53): Myths payment, food/resource payment, and mood loss.
        (
            1 | 3..=8 | 32 | 33 | 51 | 52 | 53,
            0..=10,
            PersistentEventRequest::Payment(_) | PersistentEventRequest::SelectPositions(_),
        )
        // Volcano (29), Earthquake (30), Heavy Earthquake (31): structure destruction, Myths, mood.
        | (
            29..=31,
            0..=11,
            PersistentEventRequest::SelectStructures(_)
            | PersistentEventRequest::Payment(_)
            | PersistentEventRequest::SelectPositions(_),
        )
        // Epidemics (2) & Black Death (50): unit losses.
        | (2 | 50, 0..=2, PersistentEventRequest::SelectUnits(_))
        // Pandemics (49): unit, hand card, and resource/token losses.
        | (
            49,
            0..=2,
            PersistentEventRequest::SelectUnits(_)
            | PersistentEventRequest::SelectHandCards(_)
            | PersistentEventRequest::Payment(_),
        )
        // Civil War (36..=37), Revolution (38), Uprising (39): opponent's own mood/unit/leader prompts.
        | (
            36..=39,
            0..=11,
            PersistentEventRequest::SelectPositions(_)
            | PersistentEventRequest::SelectUnits(_)
            | PersistentEventRequest::Payment(_)
            | PersistentEventRequest::BoolRequest(_),
        )
        // Trade & Good-Year opponent resource rewards (45 Scientific Trade, 46 Flourishing Trade,
        // 47 Era of Stability, 54 Successful Year, 9..=17 Good/Awesome/Fantastic Year).
        | (9..=17 | 45 | 46 | 47 | 54, 0, PersistentEventRequest::ResourceReward(_)) => {
            IncidentQueuePolicy::SafeSelfContained
        }
        _ => IncidentQueuePolicy::UnsafeCrossPlayer,
    }
}

fn is_off_turn_all_players_incident_prompt(
    incident_id: u8,
    priority: i32,
    request: &PersistentEventRequest,
) -> bool {
    incident_queue_policy(incident_id, priority, request) == IncidentQueuePolicy::SafeSelfContained
}

fn safe_step(game: Game, action: Action, player: usize) -> Result<Game, String> {
    if !matches!(
        action,
        Action::Playing(_) | Action::Movement(_) | Action::Response(_)
    ) {
        return Err("This action cannot be queued".into());
    }
    // Spy can reveal a hand without consuming randomness or a draw pile.
    if game.events.iter().any(|event| match &event.event_type {
        PersistentEventType::ActionCard(card) => [7, 8].contains(&card.id),
        PersistentEventType::PayAction(pay) => serde_json::to_value(pay)
            .ok()
            .is_some_and(|v| matches!(v["action"]["ActionCard"].as_u64(), Some(7 | 8))),
        _ => false,
    }) {
        return Err("Wait for the earlier choice before revealing a hand".into());
    }
    // A battle must not be sampled, even if its first step only asks for tactics.
    if let Action::Movement(crate::movement::MovementAction::Move(ref movement)) = action {
        if game.players.iter().any(|p| {
            p.index != player
                && p.units.iter().any(|u| {
                    u.position == movement.destination
                        && u.unit_type != crate::unit::UnitType::Settler
                })
        }) {
            return Err("Wait for the earlier choice before attacking".into());
        }
    }
    let pre_step_nested_objectives = nested_battle_objective(&game, player);
    let pre_step_own_objectives = own_objective_prompt(&game, player);
    let before = serde_json::to_value(game.cloned_data()).map_err(|e| e.to_string())?;
    let result = try_execute_action(game, action, player)?;
    // Exploration can draw a hidden block into a pending placement event before
    // removing it from unexplored_blocks. Never return that intermediate board
    // to webPlanning (or persist a plan that replays it off-turn).
    if result
        .events
        .iter()
        .any(|event| matches!(event.event_type, PersistentEventType::ExploreResolution(_)))
    {
        return Err("Wait for the earlier choice before exploring a hidden region".into());
    }
    let objective_handoff = pre_step_own_objectives
        && ((result.events.len() == 1
            && matches!(&result.events[0].event_type, PersistentEventType::SelectObjectives(info)
                if info.combat_turn_owner == Some(player)))
            || nested_battle_objective(&result, player)
            || (pre_step_nested_objectives && late_battle_settler(&result, player)));
    let after = serde_json::to_value(result.cloned_data()).map_err(|e| e.to_string())?;
    if before["rng"] != after["rng"]
        || before["dice_roll_log"] != after["dice_roll_log"]
        || [
            "incidents_left",
            "wonders_left",
            "action_cards_left",
            "objective_cards_left",
        ]
        .iter()
        .any(|key| {
            after[*key].as_array().map_or(0, Vec::len) < before[*key].as_array().map_or(0, Vec::len)
        })
        || after["map"]["unexplored_blocks"]
            .as_array()
            .map_or(0, Vec::len)
            < before["map"]["unexplored_blocks"]
                .as_array()
                .map_or(0, Vec::len)
        || (result.active_player() != player && !objective_handoff)
    {
        return Err(
            "Wait for the earlier choice: this action reveals information or needs another player"
                .into(),
        );
    }
    Ok(result)
}

pub fn project(game: &Game, player: usize, actions: &[Action]) -> Result<Game, String> {
    if offer(game, player).is_none() {
        return Err("Planning is no longer available".into());
    }
    let mut projected = if let Some(allowed) = subterfuge_allowed_base(game, player) {
        allowed
    } else {
        let mut projected = game.clone();
        projected.events.clear();
        projected
    };
    projected.action_plan = None;
    for p in &mut projected.players {
        if p.index != player {
            p.objective_opportunities.clear();
        }
    }
    if projected.events.is_empty() && !projected.player(player).objective_opportunities.is_empty() {
        let opportunities =
            std::mem::take(&mut projected.player_mut(player).objective_opportunities);
        crate::objective_card::present_objective_cards(&mut projected, player, opportunities);
    }
    for (index, action) in actions.iter().enumerate() {
        if matches!(
            action,
            Action::Playing(crate::playing_actions::PlayingAction::EndTurn)
        ) {
            if index + 1 != actions.len() || !projected.events.is_empty() {
                return Err("End turn must be last, after your choices".into());
            }
            break;
        }
        projected = safe_step(projected, action.clone(), player)?;
    }
    Ok(projected)
}

pub fn save(
    game: &mut Game,
    player: usize,
    key: &str,
    actions: Vec<Action>,
    waiting: bool,
) -> Result<(), String> {
    if actions.is_empty()
        && game
            .action_plan
            .as_ref()
            .is_some_and(|p| p.player == player && p.key == key && p.error.is_some())
    {
        game.action_plan = None;
        game.early_choice_update = true;
        return Ok(());
    }
    if actions.len() > 100 {
        return Err("Too many queued actions".into());
    }
    if !offer(game, player).is_some_and(|(current, _)| current == key) {
        return Err("The earlier choice has changed; review your plan".into());
    }
    project(game, player, &actions)?;
    game.early_choice_update = true;
    game.action_plan = Some(Plan {
        player,
        key: key.into(),
        actions,
        waiting,
        subterfuge: subterfuge_announcement(game, player).is_some(),
        error: None,
    });
    Ok(())
}

/// Called after ordinary resolution. Keep the failed suffix private for review.
pub fn resume(mut game: Game) -> Game {
    let Some(mut plan) = game.action_plan.take() else {
        return game;
    };
    if game.dropped_players.contains(&plan.player) {
        return game;
    }
    if plan.error.is_none() && plan.actions.is_empty() && game.active_player() == plan.player {
        return game;
    }
    let ready_to_replay = plan.error.is_none()
        && game.active_player() == plan.player
        && (game.events.is_empty()
            || (own_objective_prompt(&game, plan.player)
                && matches!(
                    plan.actions.first(),
                    Some(Action::Response(
                        crate::content::persistent_events::EventResponse::SelectHandCards(_)
                    ))
                ))
            || (plan.subterfuge && matches!(plan.actions.first(), Some(Action::Response(_)))));
    if !ready_to_replay {
        game.action_plan = Some(plan);
        return game;
    }
    while !plan.actions.is_empty() {
        let action = plan.actions[0].clone();
        if !matches!(
            action,
            Action::Playing(crate::playing_actions::PlayingAction::EndTurn)
        ) {
            if let Err(error) = safe_step(game.clone(), action.clone(), plan.player) {
                plan.error = Some(error);
                game.action_plan = Some(plan);
                return game;
            }
        }
        match crate::board_history::execute(game.clone(), action, plan.player) {
            Ok(next) => {
                game = next;
                plan.actions.remove(0);
                if !plan.actions.is_empty() && game.active_player() != plan.player {
                    game.action_plan = Some(plan);
                    return game;
                }
            }
            Err(error) => {
                plan.error = Some(error);
                game.action_plan = Some(plan);
                return game;
            }
        }
    }
    game
}
