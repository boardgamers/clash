use crate::advance::Advance;
use crate::card::{HandCard, HandCardLocation};
use crate::city::MoodState;
use crate::combat_roll::UnitCombatRoll;
use crate::combat_stats::CombatStats;
use crate::cultural_influence::InfluenceCultureAttemptInfo;
use crate::events::EventOrigin;
use crate::game::GameContext;
use crate::map::Terrain;
use crate::movement::{MoveUnits, move_event_origin};
use crate::player::Player;
use crate::position::Position;
use crate::resource_pile::ResourcePile;
use crate::status_phase::StatusPhaseStateType;
use crate::structure::Structure;
use crate::unit::Units;
use crate::{action::Action, game::Game};
use json_patch::PatchOperation;
use num::Zero;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct ActionLogAge {
    pub age: u32,
    pub rounds: Vec<ActionLogRound>,
}

impl ActionLogAge {
    #[must_use]
    pub(crate) fn new(age: u32) -> Self {
        Self {
            age,
            rounds: Vec::new(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct ActionLogRound {
    pub round: u32,
    pub turns: Vec<ActionLogTurn>,
}

impl ActionLogRound {
    #[must_use]
    pub(crate) fn new(round: u32) -> Self {
        Self {
            round,
            turns: Vec::new(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct SetupTurnType {
    pub player: usize,
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub civilization: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub enum TurnType {
    Player(usize),
    Setup(SetupTurnType),
    StatusPhase(StatusPhaseStateType),
}

#[derive(Serialize, Clone, PartialEq)]
pub struct ActionLogTurn {
    pub turn_type: TurnType,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<ActionLogAction>,
}

impl<'de> Deserialize<'de> for ActionLogTurn {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct SavedTurn {
            turn_type: serde_json::Value,
            #[serde(default)]
            actions: Vec<serde_json::Value>,
        }
        let saved = SavedTurn::deserialize(deserializer)?;
        let turn_type = match saved.turn_type.as_str() {
            Some("Setup") => TurnType::Setup(SetupTurnType {
                player: 0,
                civilization: None,
            }),
            Some("StatusPhase") => TurnType::StatusPhase(StatusPhaseStateType::CompleteObjectives),
            _ => serde_json::from_value(saved.turn_type).map_err(serde::de::Error::custom)?,
        };
        let turn_player = match &turn_type {
            TurnType::Player(p) => Some(*p),
            _ => None,
        };
        let actions = saved
            .actions
            .into_iter()
            .map(|mut value| {
                if value.get("player").is_none() {
                    let actor = value["items"]
                        .as_array()
                        .and_then(|items| items.first())
                        .and_then(|item| item["player"].as_u64())
                        .map(|p| p as usize);
                    let player = if value["action"].get("Response").is_some() {
                        actor.or(turn_player)
                    } else {
                        turn_player.or(actor)
                    }
                    .unwrap_or(0);
                    value["player"] = player.into();
                }
                serde_json::from_value(value).map_err(serde::de::Error::custom)
            })
            .collect::<Result<_, D::Error>>()?;
        Ok(Self { turn_type, actions })
    }
}

impl ActionLogTurn {
    #[must_use]
    pub(crate) fn new(turn_type: TurnType) -> Self {
        Self {
            actions: Vec::new(),
            turn_type,
        }
    }

    pub(crate) fn last_action(&self, game: &Game) -> &ActionLogAction {
        &self.actions[game.log_index]
    }

    pub(crate) fn clear_undo(&mut self) {
        for item in &mut self.actions {
            item.undo.clear();
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct ActionLogAction {
    pub action: Action,
    pub player: usize,
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origin: Option<EventOrigin>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub undo: Vec<PatchOperation>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub combat_stats: Option<CombatStats>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<ActionLogItem>,
    // Saves before the structured-log refactor keep their public journal prose.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub log: Vec<String>,
    #[serde(default)]
    #[serde(skip_serializing_if = "usize::is_zero")]
    pub active_events: usize,
}

impl ActionLogAction {
    #[must_use]
    pub fn new(
        action: Action,
        player: usize,
        origin: Option<EventOrigin>,
        active_events: usize,
    ) -> Self {
        Self {
            action,
            player,
            origin,
            undo: Vec::new(),
            combat_stats: None,
            items: Vec::new(),
            log: Vec::new(),
            active_events,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
pub enum ActionLogIncidentToken {
    Take(u8),
    #[default]
    NoChange,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub enum ActionLogBalance {
    Gain,
    Loss,
    Pay, // Like loss, but for payment
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct ActionLogEntryStructure {
    pub structure: Structure,
    pub balance: ActionLogBalance,
    pub position: Position,
    pub port_position: Option<Position>,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct ActionLogEntryMove {
    pub units: Units,
    pub start: Position,
    pub destination: Position,
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub embark_carrier_id: Option<u32>,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct ActionLogEntryCombatRound {
    pub attackers: Units,
    pub defending_player: usize,
    pub defenders: Units,
    pub round: u32,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct ActionLogEntryCombatRoll {
    pub rolls: Vec<UnitCombatRoll>,
    pub combat_value: u8,
    pub hits: u8,
    #[serde(default)]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub combat_modifiers: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct ActionLogEntryAdvance {
    pub advance: Advance,
    #[serde(default)]
    pub incident_token: ActionLogIncidentToken,
    balance: ActionLogBalance,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub enum ActionLogEntry {
    Text(String),
    Action {
        balance: ActionLogBalance,
        #[serde(default)]
        #[serde(skip_serializing_if = "Option::is_none")]
        amount: Option<u32>,
    },
    Resources {
        resources: ResourcePile,
        balance: ActionLogBalance,
    },
    Advance(ActionLogEntryAdvance),
    Units {
        units: Units,
        balance: ActionLogBalance,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        position: Option<Position>,
    },
    Structure(ActionLogEntryStructure),
    HandCard {
        card: HandCard,
        from: HandCardLocation,
        to: HandCardLocation,
    },
    MoodChange {
        city: Position,
        mood: MoodState,
    },
    Move(ActionLogEntryMove),
    Explore {
        tiles: Vec<(Position, Terrain)>,
    },
    CombatRound(ActionLogEntryCombatRound),
    CombatRoll(ActionLogEntryCombatRoll),
    // Reporting only: retain the uncapped arithmetic separately from casualties.
    CombatHitReport {
        combat_value: u8,
        hit_cancels: u8,
        extra_hits: u8,
        casualties: u8,
    },
    InfluenceCultureAttempt(InfluenceCultureAttemptInfo),
}

impl ActionLogEntry {
    #[must_use]
    pub fn balance(&self) -> Option<&ActionLogBalance> {
        match self {
            ActionLogEntry::Action { balance, .. }
            | ActionLogEntry::Resources { balance, .. }
            | ActionLogEntry::Units { balance, .. } => Some(balance),
            ActionLogEntry::Structure(s) => Some(&s.balance),
            ActionLogEntry::Advance(a) => Some(&a.balance),
            _ => None,
        }
    }

    #[must_use]
    pub fn message(text: String) -> Self {
        Self::Text(text)
    }

    #[must_use]
    pub fn resources(resources: ResourcePile, balance: ActionLogBalance) -> Self {
        Self::Resources { resources, balance }
    }

    #[must_use]
    pub fn units(units: Units, balance: ActionLogBalance, position: Position) -> Self {
        Self::Units {
            units,
            balance,
            position: Some(position),
        }
    }

    #[must_use]
    pub fn advance(
        advance: Advance,
        balance: ActionLogBalance,
        incident_token: ActionLogIncidentToken,
    ) -> Self {
        Self::Advance(ActionLogEntryAdvance {
            advance,
            incident_token,
            balance,
        })
    }

    #[must_use]
    pub fn structure(
        structure: Structure,
        balance: ActionLogBalance,
        position: Position,
        port_position: Option<Position>,
    ) -> Self {
        Self::Structure(ActionLogEntryStructure {
            structure,
            balance,
            position,
            port_position,
        })
    }

    #[must_use]
    pub fn hand_card(card: HandCard, from: HandCardLocation, to: HandCardLocation) -> Self {
        Self::HandCard { card, from, to }
    }

    #[must_use]
    pub fn mood_change(city: Position, mood: MoodState) -> Self {
        Self::MoodChange { city, mood }
    }

    #[must_use]
    pub fn action(balance: ActionLogBalance, amount: u32) -> Self {
        Self::Action {
            balance,
            amount: if amount == 1 { None } else { Some(amount) },
        }
    }

    #[must_use]
    pub fn move_units(player: &Player, m: &MoveUnits) -> Self {
        Self::Move(ActionLogEntryMove {
            units: m
                .units
                .iter()
                .map(|unit| player.get_unit(*unit).unit_type)
                .collect::<Units>(),
            start: player.get_unit(m.units[0]).position,
            destination: m.destination,
            embark_carrier_id: m.embark_carrier_id,
        })
    }

    #[must_use]
    pub(crate) fn explore_tiles(tiles: Vec<(Position, Terrain)>) -> ActionLogEntry {
        Self::Explore { tiles }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct ActionLogItem {
    pub player: usize,
    #[serde(flatten)]
    pub entry: ActionLogEntry,
    pub origin: EventOrigin,
    #[serde(default)]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub modifiers: Vec<EventOrigin>,
}

impl ActionLogItem {
    #[must_use]
    pub fn new(
        player: usize,
        entry: ActionLogEntry,
        origin: EventOrigin,
        modifiers: Vec<EventOrigin>,
    ) -> Self {
        Self {
            player,
            entry,
            origin,
            modifiers,
        }
    }
}

#[derive(Serialize, Deserialize)]
pub struct LogSliceOptions {
    #[serde(default, deserialize_with = "deserialize_log_player")]
    pub player: Option<usize>,
    pub start: usize,
    pub end: Option<usize>,
}

// BGS uses -1 for a spectator's public log request.
fn deserialize_log_player<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<usize>, D::Error> {
    Ok(Option::<i64>::deserialize(deserializer)?.and_then(|seat| usize::try_from(seat).ok()))
}

pub(crate) fn linear_action_entries(game: &Game) -> Vec<&ActionLogAction> {
    let turns: Vec<_> = game
        .log
        .iter()
        .flat_map(|age| age.rounds.iter().flat_map(|round| &round.turns))
        .collect();
    turns
        .iter()
        .enumerate()
        .flat_map(|(i, turn)| {
            let limit = if i + 1 == turns.len() {
                game.log_index
            } else {
                turn.actions.len()
            };
            turn.actions.iter().take(limit)
        })
        .collect()
}

pub(crate) fn linear_action_log(game: &Game) -> Vec<Action> {
    linear_action_entries(game)
        .into_iter()
        .map(|item| item.action.clone())
        .collect()
}

/// Corrected action modifiers apply to every live load/action. Only explicit
/// historical reconstruction/redo may use the saved pre-correction behavior.
pub(crate) fn uses_scoped_action_modifiers(game: &Game) -> bool {
    !game.historical_actions
        || game
            .action_modifier_scope_from
            .is_some_and(|from| crate::game_api::log_length(game) >= from)
}

/// Live influence declarations always validate the target and replacement supply.
/// Retained history keeps the validation rules under which it was recorded.
pub(crate) fn uses_cultural_influence_validation(game: &Game) -> bool {
    !game.historical_actions
        || game
            .cultural_influence_validation_from
            .is_some_and(|from| crate::game_api::log_length(game) >= from)
}

// Preserve pre-fix naval loss accounting and Brutus prompts while replaying
// recorded actions. A live continuation uses the corrected rules immediately.
pub(crate) fn uses_brutus_rules(game: &Game) -> bool {
    !game.historical_actions
        || game
            .brutus_rules_from
            .is_some_and(|from| crate::game_api::log_length(game) >= from)
}

pub(crate) fn uses_great_battle_retreat(game: &Game) -> bool {
    game.context != GameContext::CombatPreview
        && (!game.historical_actions
            || game
                .great_battle_retreat_from
                .is_some_and(|from| crate::game_api::log_length(game) >= from))
}

pub(crate) fn uses_retreat_objectives(game: &Game) -> bool {
    game.context != GameContext::CombatPreview
        && (!game.historical_actions
            || game
                .retreat_objectives_from
                .is_some_and(|from| crate::game_api::log_length(game) >= from))
}

pub(crate) fn uses_draft_objective_rules(game: &Game) -> bool {
    !game.historical_actions
        || game
            .draft_objective_from
            .is_some_and(|from| crate::game_api::log_length(game) >= from)
}

pub(crate) fn uses_pandemics_contributions(game: &Game) -> bool {
    !game.historical_actions
        || game
            .pandemics_contributions_from
            .is_some_and(|from| crate::game_api::log_length(game) >= from)
}

pub(crate) fn uses_legacy_obelisk_color(game: &Game) -> bool {
    !game.historical_actions
        || game
            .legacy_obelisk_color_from
            .is_some_and(|from| crate::game_api::log_length(game) >= from)
}

/// Retained actions use their saved Mausoleum draw behavior; new branches
/// immediately enable complete, durable draw queues.
pub(crate) fn uses_mausoleum_draws(game: &Game) -> bool {
    !game.historical_actions
        || game
            .mausoleum_draws_from
            .is_some_and(|from| crate::game_api::log_length(game) >= from)
}

pub(crate) fn add_log_action(game: &mut Game, item: Action) {
    let next = crate::game_api::log_length(game).saturating_add(1);
    if matches!(
        item,
        Action::Playing(crate::playing_actions::PlayingAction::ActionCard(155))
    ) {
        game.great_architect_action_cost_from.get_or_insert(next);
    }
    game.aggressor_eligibility_from.get_or_insert(next);
    game.provinces_from.get_or_insert(next);
    game.barbarian_movement_from.get_or_insert(next);
    // A pre-boundary reinforcement already waiting for a response keeps its
    // original city-choice flow until that event completes.
    if game
        .barbarian_reinforcement_from
        .is_none_or(|from| crate::game_api::log_length(game) < from)
    {
        for state in &mut game.events {
            if matches!(
                state.event_type,
                crate::content::persistent_events::PersistentEventType::ReinforceBarbarians(_)
            ) && state.barbarian_reinforcement_legacy.is_none()
            {
                state.barbarian_reinforcement_legacy = Some(true);
            }
        }
    }
    game.barbarian_reinforcement_from.get_or_insert(next);
    game.wonderful_eligibility_from.get_or_insert(next);
    game.wonderful_instant_from.get_or_insert(next);
    game.final_objectives_from.get_or_insert(next);
    game.battle_objectives_from.get_or_insert(next);
    game.great_battle_retreat_from.get_or_insert(next);
    game.retreat_objectives_from.get_or_insert(next);
    game.roads_retreat_from.get_or_insert(next);
    game.ship_conversion_movement_from.get_or_insert(next);
    game.synergy_ship_construction_from.get_or_insert(next);
    game.pandemics_contributions_from.get_or_insert(next);
    game.legacy_obelisk_color_from.get_or_insert(next);
    game.warmonger_eligibility_from.get_or_insert(next);
    game.brutus_rules_from.get_or_insert(next);
    game.action_modifier_scope_from.get_or_insert(next);
    game.cultural_influence_validation_from.get_or_insert(next);
    game.trade_route_markets_from.get_or_insert(next);
    game.plague_rules_from.get_or_insert(next);
    game.great_person_discard_from.get_or_insert(next);
    game.mausoleum_draws_from.get_or_insert(next);
    game.draft_objective_from.get_or_insert(next);
    game.map_regions_from.get_or_insert(next);
    let active_events = game.events.len();
    let player = game.active_player();
    let origin = action_origin(&item, game.player(player)).clone();
    let i = game.log_index;
    if current_turn_log(game).actions.len() > i {
        // A fresh action replaces the undone future. Redo bypasses this path and
        // must retain the recorded format boundary for deterministic history.
        clamp_format_boundaries(game, next);
    }
    let l = &mut current_turn_log_mut(game).actions;
    remove_redo_actions(l, i);
    l.push(ActionLogAction::new(item, player, origin, active_events));
    game.log_index += 1;
}

/// Discard continuations whose saved prompt was removed by a live-load repair.
/// Keeping them enabled would let Redo address a missing or different handler.
pub(crate) fn discard_incompatible_redo(game: &mut Game) {
    let cursor = game.log_index;
    if current_turn_log(game).actions.len() > cursor {
        let next = crate::game_api::log_length(game).saturating_add(1);
        clamp_format_boundaries(game, next);
        current_turn_log_mut(game).actions.truncate(cursor);
    }
}

fn clamp_format_boundaries(game: &mut Game, next: usize) {
    game.asynchronous_combat_from = game.asynchronous_combat_from.map(|from| from.min(next));
    game.finalized_combat_from = game.finalized_combat_from.map(|from| from.min(next));
    game.routing_casualties_from = game.routing_casualties_from.map(|from| from.min(next));
    game.china_cancellation_from = game.china_cancellation_from.map(|from| from.min(next));
    game.immortals_payment_from = game.immortals_payment_from.map(|from| from.min(next));
    game.great_architect_action_cost_from = game
        .great_architect_action_cost_from
        .map(|from| from.min(next));
    game.aggressor_eligibility_from = game.aggressor_eligibility_from.map(|from| from.min(next));
    game.provinces_from = game.provinces_from.map(|from| from.min(next));
    game.barbarian_movement_from = game.barbarian_movement_from.map(|from| from.min(next));
    game.barbarian_reinforcement_from =
        game.barbarian_reinforcement_from.map(|from| from.min(next));
    game.wonderful_eligibility_from = game.wonderful_eligibility_from.map(|from| from.min(next));
    game.wonderful_instant_from = game.wonderful_instant_from.map(|from| from.min(next));
    game.final_objectives_from = game.final_objectives_from.map(|from| from.min(next));
    game.battle_objectives_from = game.battle_objectives_from.map(|from| from.min(next));
    game.great_battle_retreat_from = game.great_battle_retreat_from.map(|from| from.min(next));
    game.retreat_objectives_from = game.retreat_objectives_from.map(|from| from.min(next));
    game.roads_retreat_from = game.roads_retreat_from.map(|from| from.min(next));
    game.ship_conversion_movement_from = game
        .ship_conversion_movement_from
        .map(|from| from.min(next));
    game.synergy_ship_construction_from = game
        .synergy_ship_construction_from
        .map(|from| from.min(next));
    game.pandemics_contributions_from =
        game.pandemics_contributions_from.map(|from| from.min(next));
    game.legacy_obelisk_color_from = game.legacy_obelisk_color_from.map(|from| from.min(next));
    game.warmonger_eligibility_from = game.warmonger_eligibility_from.map(|from| from.min(next));
    game.brutus_rules_from = game.brutus_rules_from.map(|from| from.min(next));
    game.action_modifier_scope_from = game.action_modifier_scope_from.map(|from| from.min(next));
    game.cultural_influence_validation_from = game
        .cultural_influence_validation_from
        .map(|from| from.min(next));
    game.trade_route_markets_from = game.trade_route_markets_from.map(|from| from.min(next));
    game.plague_rules_from = game.plague_rules_from.map(|from| from.min(next));
    game.great_person_discard_from = game.great_person_discard_from.map(|from| from.min(next));
    game.mausoleum_draws_from = game.mausoleum_draws_from.map(|from| from.min(next));
    game.draft_objective_from = game.draft_objective_from.map(|from| from.min(next));
    game.map_regions_from = game.map_regions_from.map(|from| from.min(next));
}

fn action_origin(a: &Action, player: &Player) -> Option<EventOrigin> {
    match a {
        Action::Playing(p) => Some(p.playing_action_type(player).origin(player).clone()),
        Action::Movement(_) => Some(move_event_origin()),
        Action::Undo => panic!("Unexpected undo in log"),
        Action::Redo => panic!("Unexpected redo in log"),
        Action::Trade(_)
        | Action::CalendarBury { .. }
        | Action::QueueMoves { .. }
        | Action::QueueChoice { .. }
        | Action::StartTurn
        | Action::Response(_)
        | Action::ChooseCivilization(_) => None,
    }
}

fn remove_redo_actions(l: &mut Vec<ActionLogAction>, action_log_index: usize) {
    l.truncate(action_log_index);
}

pub(crate) fn add_action_log_item(
    game: &mut Game,
    player: usize,
    entry: ActionLogEntry,
    origin: EventOrigin,
    modifiers: Vec<EventOrigin>,
) {
    current_action_log_mut(game)
        .items
        .push(ActionLogItem::new(player, entry, origin, modifiers));
}

pub(crate) fn add_start_turn_action_if_needed(game: &mut Game, player: usize) {
    let p = current_turn_log_mut(game);
    if p.actions.is_empty() {
        p.actions
            .push(ActionLogAction::new(Action::StartTurn, player, None, 0));
        game.log_index += 1;
        game.lock_undo();
    }
}

#[must_use]
pub(crate) fn current_turn_log_without_redo(game: &Game) -> ActionLogTurn {
    let mut log = current_turn_log(game).clone();
    remove_redo_actions(&mut log.actions, game.log_index);
    log
}

///
/// # Panics
/// Panics if the log entry does not exist
#[must_use]
pub(crate) fn current_turn_log(game: &Game) -> &ActionLogTurn {
    game.log
        .last()
        .expect("state should exist")
        .rounds
        .last()
        .expect("state should exist")
        .turns
        .last()
        .expect("state should exist")
}

///
/// # Panics
/// Panics if the log entry does not exist
pub fn current_turn_log_mut(game: &mut Game) -> &mut ActionLogTurn {
    game.log
        .last_mut()
        .expect("age log should exist")
        .rounds
        .last_mut()
        .expect("round log should exist")
        .turns
        .last_mut()
        .expect("player log should exist")
}

pub(crate) fn current_action_log_mut(game: &mut Game) -> &mut ActionLogAction {
    let index = game.log_index.checked_sub(1).expect("actions empty");
    current_turn_log_mut(game)
        .actions
        .get_mut(index)
        .expect("current action should exist")
}

pub(crate) fn add_round_log(game: &mut Game, round: u32) {
    game.log
        .last_mut()
        .expect("action log should exist")
        .rounds
        .push(ActionLogRound::new(round));
}

pub(crate) fn add_turn_log(game: &mut Game, turn_type: TurnType) {
    game.log_index = 0;
    game.undo_limit = 0;
    game.log
        .last_mut()
        .expect("action log should exist")
        .rounds
        .last_mut()
        .expect("round should exist")
        .turns
        .push(ActionLogTurn::new(turn_type));
}
