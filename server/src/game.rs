use crate::action::lose_action;
use crate::cache::Cache;
use crate::combat_roll::{COMBAT_DIE_SIDES, CombatDieRoll};
use crate::consts::ACTIONS;
use crate::content::custom_actions::{SpecialActionExecution, SpecialActionInfo};
use crate::content::effects::PermanentEffect;
use crate::content::persistent_events::{
    PersistentEventHandler, PersistentEventState, PersistentEventType,
    TriggerPersistentEventParams, trigger_persistent_event_ext,
};
use crate::events::{Event, EventOrigin, EventPlayer};
use crate::game_data::GameData;
use crate::log::{
    ActionLogAge, ActionLogEntry, ActionLogItem, TurnType, add_round_log,
    add_start_turn_action_if_needed, add_turn_log, current_action_log_mut, current_turn_log,
    current_turn_log_mut,
};
use crate::movement::MoveState;
use crate::player::{CostTrigger, end_turn};
use crate::player_events::{
    PersistentEvent, PersistentEvents, TransientEvents, trigger_event_with_game_value,
};
use crate::resource::check_for_waste;
use crate::status_phase::enter_status_phase;
use crate::utils::Rng;
use crate::victory_points::compare_score;
use crate::wonder::Wonder;
use crate::{city::City, game_data, map::Map, player::Player, position::Position};
use itertools::Itertools;
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::HashMap;

#[derive(Serialize, Deserialize, PartialEq, Eq, Clone, Default)]
pub enum CivSetupOption {
    #[default]
    Random,
    ChooseCivilization,
    DraftThree,
    DraftTwo,
    DraftFour,
}

impl CivSetupOption {
    #[must_use]
    pub fn is_default(&self) -> bool {
        self == &CivSetupOption::Random
    }

    /// Number of civilizations offered to each player in a draft.
    #[must_use]
    pub fn draft_size(&self) -> Option<usize> {
        match self {
            Self::DraftTwo => Some(2),
            Self::DraftThree => Some(3),
            Self::DraftFour => Some(4),
            Self::Random | Self::ChooseCivilization => None,
        }
    }
}

#[derive(Serialize, Deserialize, PartialEq, Eq, Clone, Default)]
pub enum PatchOption {
    #[default]
    Standard,
    BalancePatch,
}

impl PatchOption {
    #[must_use]
    pub fn is_default(&self) -> bool {
        self == &PatchOption::Standard
    }
}

#[derive(Serialize, Deserialize, PartialEq, Eq, Clone, Default)]
pub enum GameLength {
    #[default]
    Standard,
    Epic,
    Shorter,
    RollToEnd,
    WonderfulEnding,
}

impl GameLength {
    #[must_use]
    pub fn ages(&self) -> u32 {
        match self {
            Self::Standard => crate::consts::AGES,
            Self::Epic => 8,
            Self::Shorter => 4,
            Self::RollToEnd | Self::WonderfulEnding => 7,
        }
    }

    #[must_use]
    pub fn is_default(&self) -> bool {
        self == &Self::Standard
    }
}

/// The printed seven-age track's final five rounds.
#[must_use]
pub fn variable_end_threshold(age: u32, round: u32) -> Option<u8> {
    match (age, round) {
        (6, 2) => Some(6),
        (6, 3) => Some(5),
        (7, 1) => Some(4),
        (7, 2) => Some(3),
        (7, 3) => Some(2),
        _ => None,
    }
}

#[derive(Serialize, Deserialize, PartialEq, Eq, Clone, Debug)]
pub enum VariableEnd {
    RollToEnd,
    WonderfulEnding,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(untagged)]
pub enum GameMessage {
    Text(String),
    Keyed { id: String, text: String },
}

impl GameMessage {
    #[must_use]
    pub fn keyed(id: impl Into<String>, text: impl Into<String>) -> Self {
        Self::Keyed {
            id: id.into(),
            text: text.into(),
        }
    }
}

impl From<String> for GameMessage {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

impl From<&str> for GameMessage {
    fn from(text: &str) -> Self {
        Self::Text(text.to_string())
    }
}

#[derive(Serialize, Deserialize, PartialEq, Clone, Default)]
pub struct GameOptions {
    #[serde(default, skip_serializing_if = "crate::map::MapPreset::is_default")]
    pub map: crate::map::MapPreset,
    // Read old saves only. Cleared on load; unrestricted undo is no longer a rule.
    #[serde(default, rename = "undo", skip_serializing)]
    pub legacy_undo: Option<String>,
    #[serde(default)]
    #[serde(skip_serializing_if = "CivSetupOption::is_default")]
    pub civilization: CivSetupOption,
    #[serde(default)]
    #[serde(skip_serializing_if = "PatchOption::is_default")]
    pub patch: PatchOption,
    #[serde(default, skip_serializing_if = "GameLength::is_default")]
    pub length: GameLength,
    #[serde(default, skip_serializing_if = "GameVariant::is_default")]
    pub variant: GameVariant,
    #[serde(default, skip_serializing_if = "TeamMode::is_default")]
    pub teams: TeamMode,
}

/// Team seating choice. Lobby seats remain AABB; only home positions differ.
#[derive(Serialize, PartialEq, Eq, Clone, Copy, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum TeamMode {
    #[default]
    None,
    Opposite,
    Adjacent,
}

impl TeamMode {
    #[must_use]
    pub fn is_default(&self) -> bool {
        *self == Self::None
    }

    #[must_use]
    pub fn is_enabled(self) -> bool {
        self != Self::None
    }
}

impl<'de> Deserialize<'de> for TeamMode {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ModeVisitor;

        impl serde::de::Visitor<'_> for ModeVisitor {
            type Value = TeamMode;

            fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                formatter.write_str("a team mode (none, opposite, adjacent) or legacy boolean")
            }

            fn visit_bool<E: serde::de::Error>(self, value: bool) -> Result<Self::Value, E> {
                Ok(if value {
                    TeamMode::Opposite
                } else {
                    TeamMode::None
                })
            }

            fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<Self::Value, E> {
                match value {
                    "none" | "None" => Ok(TeamMode::None),
                    "opposite" | "Opposite" => Ok(TeamMode::Opposite),
                    "adjacent" | "Adjacent" => Ok(TeamMode::Adjacent),
                    _ => Err(E::unknown_variant(value, &["none", "opposite", "adjacent"])),
                }
            }
        }

        deserializer.deserialize_any(ModeVisitor)
    }
}

#[derive(Serialize, Deserialize, PartialEq, Eq, Clone, Default)]
pub enum GameVariant {
    #[default]
    Standard,
    Builder,
}

impl GameVariant {
    #[must_use]
    pub fn is_default(&self) -> bool {
        self == &Self::Standard
    }
}

impl GameOptions {
    #[must_use]
    pub fn is_default(&self) -> bool {
        self == &GameOptions::default()
    }
}

/// Team ID per human seat index (`0..player_count`) when team mode is active.
/// Groups consecutive lobby seats per team (`["A", "A", "B", "B"]` for 4p 2v2,
/// `["A", "A", "B", "B", "C", "C"]` for 6p 2v2v2).
#[must_use]
pub fn team_assignments_for(player_count: usize, teams: TeamMode) -> Option<Vec<&'static str>> {
    if !teams.is_enabled() {
        return None;
    }
    match player_count {
        4 => Some(vec!["A", "A", "B", "B"]),
        6 => Some(vec!["A", "A", "B", "B", "C", "C"]),
        _ => None,
    }
}

/// Clockwise turn-order ring of human seat indices (`0..player_count`).
/// In both team modes, interleaves teams so turns alternate (`[0, 2, 1, 3]`
/// for 4p 2v2). Map seating is separate: only Opposite mode uses this order
/// for home placement.
#[must_use]
pub fn turn_order_ring_for(player_count: usize, teams: TeamMode) -> Vec<usize> {
    let Some(assignments) = team_assignments_for(player_count, teams) else {
        return (0..player_count).collect();
    };
    let mut team_order: Vec<&'static str> = Vec::new();
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for (seat, team) in assignments.into_iter().enumerate() {
        if let Some(idx) = team_order.iter().position(|&t| t == team) {
            groups[idx].push(seat);
        } else {
            team_order.push(team);
            groups.push(vec![seat]);
        }
    }
    let max_group_len = groups.iter().map(Vec::len).max().unwrap_or(0);
    let mut ring = Vec::with_capacity(player_count);
    for slot in 0..max_group_len {
        for group in &groups {
            if let Some(&seat) = group.get(slot) {
                ring.push(seat);
            }
        }
    }
    ring
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum GameContext {
    CombatPreview,
    Play,
    AI,
    Replay,
}

pub struct Game {
    pub trade_offers: Vec<crate::team_trading::TradeOffer>,
    pub trade_marks: Vec<crate::team_trading::TradeMark>,
    pub next_trade_id: u64,
    pub trade_asks_this_turn: u8,
    pub cache: Cache,
    pub context: GameContext, // transient
    pub options: GameOptions,
    pub asynchronous_combat_from: Option<usize>,
    pub finalized_combat_from: Option<usize>,
    /// First action whose battles resolve Routing after casualties (including Protector).
    pub routing_casualties_from: Option<usize>,
    pub china_cancellation_from: Option<usize>,
    pub immortals_payment_from: Option<usize>,
    pub great_architect_action_cost_from: Option<usize>,
    pub aggressor_eligibility_from: Option<usize>,
    pub provinces_from: Option<usize>,
    pub barbarian_movement_from: Option<usize>,
    pub barbarian_reinforcement_from: Option<usize>,
    pub wonderful_eligibility_from: Option<usize>,
    pub wonderful_instant_from: Option<usize>,
    pub final_objectives_from: Option<usize>,
    pub battle_objectives_from: Option<usize>,
    /// First action whose retreat-ended battles can offer Great Battle.
    pub great_battle_retreat_from: Option<usize>,
    /// First action whose retreat-ended battles trigger the other scoped listeners.
    pub retreat_objectives_from: Option<usize>,
    pub roads_retreat_from: Option<usize>,
    /// First action with corrected Viking ship landing terrain and unloaded-cargo movement.
    pub ship_conversion_movement_from: Option<usize>,
    pub synergy_ship_construction_from: Option<usize>,
    pub pandemics_contributions_from: Option<usize>,
    pub legacy_obelisk_color_from: Option<usize>,
    pub warmonger_eligibility_from: Option<usize>,
    pub brutus_rules_from: Option<usize>,
    pub action_modifier_scope_from: Option<usize>,
    /// Target existence and piece-supply validation for newly declared influence attempts.
    pub cultural_influence_validation_from: Option<usize>,
    pub trade_route_markets_from: Option<usize>,
    pub plague_rules_from: Option<usize>,
    /// Great People return to the event discard; preserves pre-fix card history.
    pub great_person_discard_from: Option<usize>,
    /// First action whose Mausoleum queues and resolves every draw.
    pub mausoleum_draws_from: Option<usize>,
    pub draft_objective_from: Option<usize>,
    /// Original-seat region lookup for Alexander; preserves pre-fix Standard history.
    pub map_regions_from: Option<usize>,
    /// Executing retained history, never supplied by a serialized live save.
    pub(crate) historical_actions: bool,
    pub home_layout: crate::map::HomeLayout,
    pub six_player_layout: crate::map::SixPlayerLayout,
    pub version: u16, // JSON schema version
    pub state: GameState,
    /// Set only when an explicit platform drop cancels the game during Age I.
    pub cancelled: bool,
    pub events: Vec<PersistentEventState>,
    pub early_choices: Vec<crate::early_choices::SavedChoice>,
    pub early_choice_update: bool,
    /// A private Calendar prompt, not yet part of the committed action history.
    pub uncommitted_calendar: bool,
    /// Live private disclosure; not restored by undo patches.
    pub calendar_knowledge: Option<crate::calendar_knowledge::CalendarKnowledge>,
    /// Filtered states must never create knowledge from shuffled hidden piles.
    pub secrets_stripped: bool,
    pub action_plan: Option<crate::action_queue::Plan>,
    // in turn order starting from starting_player_index and wrapping around
    pub players: Vec<Player>,
    pub map: Map,
    pub civilization_draft: Option<crate::game_setup::CivilizationDraft>,
    pub starting_player_index: usize,
    pub current_player_index: usize,
    pub log: Vec<ActionLogAge>,
    pub board_history: crate::board_history::BoardHistory,
    /// Monotonic platform credits; deliberately outside the undoable position.
    pub(crate) time_increments: Vec<u64>,
    /// Transient signal for one saved atomic action, not a persisted undo cursor.
    pub(crate) timing_revealed: bool,
    /// One top incident Calendar could inspect before this atomic action; never saved.
    pub(crate) calendar_incident_undo: Option<u8>,
    // index for the next action log
    pub log_index: usize,
    pub undo_limit: usize,
    pub actions_left: u32,
    pub successful_cultural_influence: bool,
    /// Set by a variable ending; `WonderfulEnding` waits until this round completes.
    pub variable_end: Option<VariableEnd>,
    pub round: u32, // starts at 1
    pub age: u32,   // starts at 1
    pub messages: Vec<GameMessage>,
    pub seed: String,
    pub rng: Rng,
    pub dice_roll_outcomes: Vec<u8>, // for testing
    pub dice_roll_log: Vec<u8>,
    pub dropped_players: Vec<usize>,
    pub withdrawals: Vec<(usize, usize)>,
    pub wonders_left: Vec<Wonder>,
    /// Public history of wonders removed permanently from this game.
    pub destroyed_wonders: Vec<Wonder>,
    pub action_cards_left: Vec<u8>,
    pub action_cards_discarded: Vec<u8>,
    pub objective_cards_left: Vec<u8>,
    /// Public discards recorded since this save began tracking them.
    pub objective_cards_discarded: Vec<u8>,
    pub wonders_discarded: Vec<Wonder>,
    pub incidents_left: Vec<u8>,
    pub incidents_discarded: Vec<u8>,
    pub permanent_effects: Vec<PermanentEffect>,
    pub custom_ui_elements: HashMap<String, UIElement>,
}

impl Clone for Game {
    fn clone(&self) -> Self {
        Self::from_data(self.cloned_data(), self.cache.clone(), self.context.clone())
    }
}

impl PartialEq for Game {
    fn eq(&self, other: &Self) -> bool {
        self.cloned_data() == other.cloned_data()
    }
}

impl Game {
    #[must_use]
    pub fn from_data(data: GameData, cache: Cache, context: GameContext) -> Self {
        game_data::from_data(data, cache, context)
    }

    #[must_use]
    pub fn data(self) -> GameData {
        game_data::data(self)
    }

    #[must_use]
    pub fn cloned_data(&self) -> GameData {
        game_data::cloned_data(self)
    }

    #[must_use]
    pub fn player(&self, player_index: usize) -> &Player {
        &self.players[player_index]
    }

    #[must_use]
    pub fn player_name(&self, player_index: usize) -> String {
        self.player(player_index).get_name()
    }

    #[must_use]
    pub fn player_mut(&mut self, player_index: usize) -> &mut Player {
        &mut self.players[player_index]
    }

    ///
    ///
    /// # Panics
    ///
    /// Panics if the city does not exist
    ///
    /// if you want to get an option instead, use `Player::get_city` function
    #[must_use]
    pub fn city(&self, player_index: usize, position: Position) -> &City {
        self.player(player_index).get_city(position)
    }

    ///
    /// # Panics
    /// Panics if the city does not exist
    #[must_use]
    pub fn get_any_city(&self, position: Position) -> &City {
        self.try_get_any_city(position).expect("city not found")
    }

    #[must_use]
    pub(crate) fn get_any_city_mut(&mut self, position: Position) -> &mut City {
        self.players
            .iter_mut()
            .find_map(|player| player.try_get_city_mut(position))
            .expect("city not found")
    }

    #[must_use]
    pub fn try_get_any_city(&self, position: Position) -> Option<&City> {
        self.players
            .iter()
            .find_map(|player| player.try_get_city(position))
    }

    pub(crate) fn information_revealed(&mut self) {
        self.timing_revealed = true;
        self.lock_undo();
    }

    pub(crate) fn player_changed(&mut self) {
        self.lock_undo();
    }

    pub(crate) fn lock_undo(&mut self) {
        if self.context != GameContext::AI {
            self.undo_limit = self.log_index;
            current_turn_log_mut(self).clear_undo();
        }
    }

    ///
    /// # Panics
    /// Panics if the player does not have events
    #[must_use]
    pub fn current_event(&self) -> &PersistentEventState {
        self.events.last().expect("state should exist")
    }

    #[must_use]
    pub(crate) fn current_event_mut(&mut self) -> &mut PersistentEventState {
        self.events.last_mut().expect("state should exist")
    }

    #[must_use]
    pub fn current_event_handler(&self) -> Option<&PersistentEventHandler> {
        self.events.last().and_then(|s| s.player.handler.as_ref())
    }

    pub fn current_event_handler_mut(&mut self) -> Option<&mut PersistentEventHandler> {
        self.events
            .last_mut()
            .and_then(|s| s.player.handler.as_mut())
    }

    #[must_use]
    pub(crate) fn trigger_persistent_event<V>(
        &mut self,
        players: &[usize],
        event: fn(&mut PersistentEvents) -> &mut PersistentEvent<V>,
        value: V,
        to_event_type: impl Fn(V) -> PersistentEventType,
    ) -> Option<V>
    where
        V: Clone + PartialEq,
    {
        trigger_persistent_event_ext(
            self,
            players,
            event,
            value,
            to_event_type,
            TriggerPersistentEventParams::default(),
        )
    }

    pub(crate) fn trigger_transient_event_with_game_value<U: Clone, V: Clone>(
        &mut self,
        player_index: usize,
        event: fn(&mut TransientEvents) -> &mut Event<Game, U, V>,
        info: &U,
        details: &V,
    ) {
        trigger_event_with_game_value(
            self,
            player_index,
            move |e| event(&mut e.transient),
            info,
            details,
            &mut (),
        );
    }

    #[must_use]
    pub(crate) fn execute_cost_trigger(&self) -> CostTrigger {
        if self.context == GameContext::AI {
            CostTrigger::NoModifiers
        } else {
            CostTrigger::WithModifiers
        }
    }

    #[must_use]
    pub fn can_undo(&self) -> bool {
        self.context != GameContext::AI
            && (self.uncommitted_calendar
                || (self.undo_limit < self.log_index
                    && self
                        .log
                        .last()
                        .and_then(|age| age.rounds.last())
                        .and_then(|round| round.turns.last())
                        .and_then(|turn| turn.actions.get(self.log_index - 1))
                        .is_none_or(|a| !matches!(a.action, crate::action::Action::StartTurn))))
    }

    #[must_use]
    pub fn can_redo(&self) -> bool {
        self.context != GameContext::AI
            && !self.uncommitted_calendar
            && self.log_index < current_turn_log(self).actions.len()
            && match &current_turn_log(self).actions[self.log_index].action {
                crate::action::Action::Trade(trade) => {
                    crate::team_trading::can_redo_recorded(self, trade)
                }
                _ => true,
            }
    }

    pub(crate) fn is_pirate_zone(&self, position: Position) -> bool {
        if self.map.is_sea(position) {
            let Some(pirate) = self.players.iter().find(|p| p.civilization.is_pirates()) else {
                return false;
            };
            if !pirate.get_units(position).is_empty() {
                return true;
            }
            return position
                .neighbors()
                .iter()
                .any(|n| !pirate.get_units(*n).is_empty());
        }
        false
    }

    #[must_use]
    pub fn enemy_player(&self, player_index: usize, position: Position) -> Option<usize> {
        self.players.iter().position(|player| {
            player.index != player_index
                && !(player.civilization.is_pirates()
                    && self
                        .player(player_index)
                        .has_special_advance(crate::special_advance::SpecialAdvance::PirateAllies)
                    && !self
                        .player(player_index)
                        .event_info
                        .contains_key("Attack Pirates"))
                && (!player.get_units(position).is_empty()
                    || player.try_get_city(position).is_some())
        })
    }

    #[must_use]
    pub fn total_human_players(&self) -> usize {
        self.players.iter().filter(|p| p.is_human()).count()
    }

    #[must_use]
    pub fn is_team_game(&self) -> bool {
        team_assignments_for(self.total_human_players(), self.options.teams).is_some()
    }

    /// Team identifier for a human seat (`["A", "A", "B", "B"]` in 4p 2v2).
    #[must_use]
    pub fn player_team(&self, player_index: usize) -> Option<&'static str> {
        if !self.players.get(player_index).is_some_and(Player::is_human) {
            return None;
        }
        team_assignments_for(self.total_human_players(), self.options.teams)?
            .get(player_index)
            .copied()
    }

    #[must_use]
    pub fn are_teammates(&self, a: usize, b: usize) -> bool {
        a != b
            && self
                .player_team(a)
                .is_some_and(|team| self.player_team(b) == Some(team))
    }

    #[must_use]
    pub fn team_ids(&self) -> Vec<&'static str> {
        let Some(assignments) =
            team_assignments_for(self.total_human_players(), self.options.teams)
        else {
            return vec![];
        };
        let mut ids = Vec::new();
        for team in assignments {
            if !ids.contains(&team) {
                ids.push(team);
            }
        }
        ids
    }

    /// Clockwise turn-order ring of all human seats (independent of drops).
    /// Interleaves teams (`[0, 2, 1, 3]` for 4p `["A", "A", "B", "B"]`)
    /// regardless of whether teammates sit opposite or adjacent on the board.
    #[must_use]
    pub fn turn_order_ring(&self) -> Vec<usize> {
        turn_order_ring_for(self.total_human_players(), self.options.teams)
    }

    #[must_use]
    pub fn next_seat_in_ring(&self, seat: usize) -> usize {
        let ring = self.turn_order_ring();
        if ring.is_empty() {
            return seat;
        }
        let pos = ring.iter().position(|&s| s == seat).unwrap_or(0);
        ring[(pos + 1) % ring.len()]
    }

    #[must_use]
    pub fn next_active_seat_in_ring(&self, seat: usize) -> Option<usize> {
        let ring = self.turn_order_ring();
        if ring.is_empty() {
            return None;
        }
        let pos = ring.iter().position(|&s| s == seat).unwrap_or(0);
        (1..ring.len())
            .map(|offset| ring[(pos + offset) % ring.len()])
            .find(|s| !self.dropped_players.contains(s))
    }

    /// Seat indices of all human players on `team` (including dropped seats).
    #[must_use]
    pub fn team_members(&self, team: &str) -> Vec<usize> {
        self.players
            .iter()
            .filter(|p| self.player_team(p.index) == Some(team))
            .map(|p| p.index)
            .collect()
    }

    /// Teams with at least one active (non-dropped) human player.
    #[must_use]
    pub fn active_teams(&self) -> Vec<&'static str> {
        self.team_ids()
            .into_iter()
            .filter(|team| {
                self.team_members(team)
                    .into_iter()
                    .any(|seat| !self.dropped_players.contains(&seat))
            })
            .collect()
    }

    #[must_use]
    pub fn can_attack_player(&self, attacker: usize, defender: usize) -> bool {
        if self.are_teammates(attacker, defender) {
            return false;
        }
        self.options.variant != GameVariant::Builder
            || !self.player(attacker).is_human()
            || !self.player(defender).is_human()
    }

    pub fn add_log_item(&mut self, item: ActionLogItem) {
        current_action_log_mut(self).items.push(item);
    }

    pub fn log(&mut self, player: usize, origin: &EventOrigin, message: &str) {
        self.add_log_item(ActionLogItem::new(
            player,
            ActionLogEntry::message(message.to_string()),
            origin.clone(),
            vec![],
        ));
    }

    pub(crate) fn start_turn(&mut self) {
        let player = self.current_player_index;
        add_turn_log(self, TurnType::Player(player));
        self.start_turn_after_log();
    }

    fn start_turn_after_log(&mut self) {
        let player = self.current_player_index;
        self.actions_left = ACTIONS;
        self.trade_asks_this_turn = 0;
        let lost_action = self
            .permanent_effects
            .iter()
            .position(|e| matches!(e, PermanentEffect::RevolutionLoseAction(p) if *p == player))
            .map(|i| self.permanent_effects.remove(i));
        if lost_action.is_some() {
            add_start_turn_action_if_needed(self, player);
            lose_action(
                self,
                &EventPlayer::new(player, EventOrigin::Ability("Revolution".to_string())),
            );
        }
        self.successful_cultural_influence = false;

        self.on_start_turn();
    }

    pub(crate) fn on_start_turn(&mut self) {
        let _ = self.trigger_persistent_event(
            &[self.current_player_index],
            |e| &mut e.turn_start,
            (),
            |()| PersistentEventType::TurnStart,
        );
        crate::objective_card::present_current_condition_objectives(self);
    }

    pub fn skip_dropped_players(&mut self) {
        if self.human_players_count() == 0 {
            return;
        }
        while self.dropped_players.contains(&self.current_player_index)
            && self.current_player_index != self.starting_player_index
        {
            self.increment_player_index();
        }
    }

    pub fn increment_player_index(&mut self) {
        // Seat indices remain stable when a player drops; follow the clockwise turn ring.
        self.current_player_index = self.next_seat_in_ring(self.current_player_index);
        self.trade_asks_this_turn = 0;
    }

    #[must_use]
    pub fn active_player(&self) -> usize {
        if let Some(e) = &self.events.last() {
            return crate::content::civilizations::celts::delegated_player(self, e.player.index);
        }
        self.current_player_index
    }

    /// All players who may submit now; setup choices and Ask now prompts are multi-seat.
    #[must_use]
    pub fn active_players(&self) -> Vec<usize> {
        if let Some(prompt) = crate::team_trading::prompt(self) {
            return vec![prompt.from, prompt.to];
        }
        if let Some(draft) = &self.civilization_draft {
            return draft
                .ready
                .iter()
                .enumerate()
                .filter_map(|(i, ready)| (!ready).then_some(i))
                .collect();
        }
        vec![self.active_player()]
    }

    #[must_use]
    pub(crate) fn human_players_count(&self) -> usize {
        self.players
            .iter()
            .enumerate()
            .filter_map(|(i, p)| self.is_active_human(i, p))
            .count()
    }

    ///
    /// # Panics
    /// Panics if the player is not human
    #[must_use]
    pub fn human_players_sorted(&self, first: usize) -> Vec<usize> {
        let mut ring = self.turn_order_ring();
        if let Some(pos) = ring.iter().position(|&p| p == first) {
            ring.rotate_left(pos);
        } else if let Some(pos) = ring.iter().position(|&p| p >= first) {
            ring.rotate_left(pos);
        }
        ring.into_iter()
            .filter(|&i| {
                self.players
                    .get(i)
                    .and_then(|p| self.is_active_human(i, p))
                    .is_some()
            })
            .collect()
    }

    #[must_use]
    pub fn human_player_ids(&self) -> Vec<usize> {
        self.players
            .iter()
            .enumerate()
            .filter_map(|(i, p)| self.is_active_human(i, p))
            .collect_vec()
    }

    fn is_active_human(&self, i: usize, p: &Player) -> Option<usize> {
        if p.civilization.is_human() && !self.dropped_players.contains(&i) {
            Some(i)
        } else {
            None
        }
    }

    pub fn next_turn(&mut self) {
        // End Turn is the safe forfeit path for pending influence/collection,
        // including legacy saves with no legal continuation remaining.
        if crate::log::uses_scoped_action_modifiers(self) {
            self.permanent_effects.retain(|effect| {
                !matches!(
                    effect,
                    PermanentEffect::CulturalTakeover
                        | PermanentEffect::CulturalTakeoverPending(_)
                        | PermanentEffect::Collect(_)
                )
            });
        }
        end_turn(self, self.current_player_index);
        for i in &mut current_turn_log_mut(self).actions {
            i.undo.clear();
        }
        check_for_waste(self);
        let withdrawing_first = self.current_player_index == self.starting_player_index
            && self.dropped_players.contains(&self.current_player_index);
        self.increment_player_index();
        self.skip_dropped_players();
        if withdrawing_first {
            self.starting_player_index = self.current_player_index;
            self.start_turn();
        } else if self.current_player_index == self.starting_player_index {
            self.next_round();
        } else {
            self.start_turn();
        }
    }

    fn next_round(&mut self) {
        if self.variable_end == Some(VariableEnd::WonderfulEnding) {
            enter_status_phase(self);
            return;
        }
        self.round += 1;
        self.skip_dropped_players();
        if self.round > 3 {
            enter_status_phase(self);
            return;
        }
        add_round_log(self, self.round);
        if self.options.length == GameLength::RollToEnd
            && let Some(threshold) = variable_end_threshold(self.age, self.round)
        {
            // Establish the log before rolling, but do not run any turn-start abilities.
            add_turn_log(self, TurnType::Player(self.current_player_index));
            add_start_turn_action_if_needed(self, self.current_player_index);
            let roll = self.next_dice_roll().value;
            let text = if threshold == 6 {
                format!("Roll to End: {roll} (end on 6)")
            } else {
                format!("Roll to End: {roll} (end on {threshold}–6)")
            };
            self.log(
                self.current_player_index,
                &EventOrigin::Ability("Roll to End".into()),
                &text,
            );
            if roll >= threshold {
                self.variable_end = Some(VariableEnd::RollToEnd);
                enter_status_phase(self);
            } else {
                self.start_turn_after_log();
            }
            // Final-status / turn-start logging can replace the current turn.
            // Keep the reveal barrier in that new log too (including when the
            // first-player chooser is also the next active player).
            self.lock_undo();
            return;
        }
        self.start_turn();
    }

    pub fn next_age(&mut self) {
        self.age += 1;
        self.round = 0;
        self.current_player_index = self.starting_player_index;
        self.add_keyed_message(
            &format!("age-{}", self.age),
            &format!("Age {} has started", self.age),
        );
        self.log.push(ActionLogAge::new(self.age));
        self.next_round();
    }

    pub(crate) fn end_game(&mut self) {
        self.trade_offers.clear();
        self.trade_marks.clear();
        self.trade_asks_this_turn = 0;
        add_start_turn_action_if_needed(self, 0);
        if self.is_team_game() {
            let teams = self.team_ids();
            let best_team = *teams
                .iter()
                .max_by(|a, b| crate::victory_points::compare_team_score(a, b, self))
                .expect("team game should have at least one team");
            let winners: Vec<&'static str> = teams
                .into_iter()
                .filter(|team| {
                    crate::victory_points::compare_team_score(team, best_team, self)
                        == std::cmp::Ordering::Equal
                })
                .collect();
            let seat = self
                .team_members(winners[0])
                .into_iter()
                .next()
                .unwrap_or(0);
            if winners.len() == 1 {
                EventPlayer::new(
                    seat,
                    EventOrigin::Ability("having the most team points".to_string()),
                )
                .log(self, &format!("Team {} wins the game", winners[0]));
            } else {
                let names = winners
                    .iter()
                    .map(|t| format!("Team {t}"))
                    .collect::<Vec<_>>()
                    .join(" and ");
                EventPlayer::new(
                    seat,
                    EventOrigin::Ability("having tied team points".to_string()),
                )
                .log(self, &format!("{names} tie the game"));
            }
            self.state = GameState::Finished;
            return;
        }
        let winner_player_index = self
            .players
            .iter()
            .enumerate()
            .max_by(|(_, player), (_, other)| compare_score(player, other, self))
            .expect("there should be at least one player in the game")
            .0;
        EventPlayer::new(
            winner_player_index,
            EventOrigin::Ability("having the most points".to_string()),
        )
        .log(self, "wins the game");
        self.state = GameState::Finished;
    }

    pub(crate) fn next_dice_roll(&mut self) -> CombatDieRoll {
        self.information_revealed();
        let dice_roll = if self.dice_roll_outcomes.is_empty() {
            self.rng.range(0, 12) as u8
        } else {
            // only for testing
            self.dice_roll_outcomes
                .pop()
                .expect("dice roll outcomes should not be empty")
        };
        self.dice_roll_log.push(dice_roll);
        COMBAT_DIE_SIDES[dice_roll as usize].clone()
    }

    pub(crate) fn add_keyed_message(&mut self, id: &str, text: &str) {
        self.messages.push(GameMessage::keyed(id, text));
    }

    /// Public effect announcements use the recorded action cursor, not a random
    /// id or the pending-message count. BGS can deduplicate Undo/Redo after it
    /// drains messages, while a later use of the same card gets a fresh id.
    /// Callers include affected seats in `effect` when an action has many targets.
    pub(crate) fn add_effect_message(&mut self, effect: &str, text: &str) {
        self.add_keyed_message(
            &format!("effect-{}-{effect}", crate::game_api::log_length(self)),
            text,
        );
    }

    /// End by withdrawal independently of points or pending choices.
    pub(crate) fn finish_after_drop(&mut self) -> bool {
        if self.cancelled {
            self.events.clear();
            self.state = GameState::Finished;
            return true;
        }
        if self.dropped_players.is_empty() {
            return false;
        }
        if self.is_team_game() {
            let active_teams = self.active_teams();
            if active_teams.len() > 1 {
                return false;
            }
            if matches!(self.state, GameState::Finished) {
                return true;
            }
            self.events.clear();
            if let Some(winning_team) = active_teams.first().copied() {
                if let Some(winner) = self
                    .team_members(winning_team)
                    .into_iter()
                    .find(|seat| !self.dropped_players.contains(seat))
                {
                    self.current_player_index = winner;
                }
                self.add_keyed_message(
                    &format!("drop-win-team-{winning_team}"),
                    &format!("Team {winning_team} wins: all opposing players have left the game"),
                );
            }
            self.state = GameState::Finished;
            self.trade_offers.clear();
            self.trade_marks.clear();
            self.trade_asks_this_turn = 0;
            return true;
        }
        if self.human_players_count() > 1 {
            return false;
        }
        if matches!(self.state, GameState::Finished) {
            return true;
        }
        self.events.clear();
        if let Some(winner) = self.human_player_ids().first().copied() {
            self.current_player_index = winner;
            self.add_keyed_message(
                &format!("drop-win-{winner}"),
                &format!(
                    "{} wins: all other players have left the game",
                    self.player_name(winner)
                ),
            );
        }
        self.state = GameState::Finished;
        true
    }

    /// Recognize only the legacy standalone Banking shape. Other turn-start
    /// handlers and nested continuations do not qualify for load-time repair.
    fn dropped_banking_player(&self) -> Option<usize> {
        use crate::content::persistent_events::PersistentEventRequest;
        use crate::special_advance::SpecialAdvance;
        let [event] = self.events.as_slice() else {
            return None;
        };
        let handler = event.player.handler.as_ref()?;
        (matches!(self.state, GameState::Playing)
            && matches!(event.event_type, PersistentEventType::TurnStart)
            && event.origin_override.is_none()
            && event.players_used.is_empty()
            && handler.priority == 5
            && self.dropped_players.contains(&event.player.index)
            && handler.origin == EventOrigin::SpecialAdvance(SpecialAdvance::Banking)
            && matches!(handler.request, PersistentEventRequest::ResourceReward(_))
            && handler.response.is_none())
        .then_some(event.player.index)
    }

    /// Repair the old withdrawal shape: the seat pointer advanced, but Banking
    /// still belongs to the departed seat and the successor has not started.
    /// Restore the proven owner before completing the mandatory reward through
    /// the recorded boundary. Equal owner pointers do not re-enter this repair.
    pub(crate) fn reconcile_dropped_banking(&mut self) {
        let Some(player) = self.dropped_banking_player() else {
            return;
        };
        if self.human_players_count() <= 1 || self.current_player_index == player {
            return;
        }
        let next = self.next_active_seat_in_ring(player);
        // The old code entered next_round at the boundary. Do not guess whether
        // that round's effects have already run; only repair the confirmed shape.
        if next != Some(self.current_player_index)
            || self.current_player_index == self.starting_player_index
            || self.log.is_empty()
            || current_turn_log(self).turn_type != TurnType::Player(player)
        {
            return;
        }
        self.current_player_index = player;
        let clocks = self.time_increments.clone();
        *self = crate::board_history::settle(self.clone())
            .expect("could not complete legacy withdrawn Banking reward");
        self.time_increments = clocks;
    }

    /// Remove a player while keeping surviving seat indices and round order stable.
    ///
    /// # Panics
    /// Panics if the saved human-seat layout is inconsistent with its active players.
    pub fn drop_player(&mut self, player_index: usize) {
        if self.cancelled {
            return;
        }
        self.trade_offers
            .retain(|o| o.from != player_index && o.to != player_index);
        self.trade_marks.retain(|m| m.player != player_index);
        if self.civilization_draft.is_some() {
            crate::game_setup::drop_draft_player(self, player_index);
            crate::withdrawal::discard_plans(self);
            let should_finish = if self.is_team_game() {
                self.active_teams().len() <= 1
            } else {
                self.human_players_count() <= 1
            };
            if should_finish {
                self.civilization_draft = None;
                self.finish_after_drop();
            }
            return;
        }
        assert!(
            self.players.get(player_index).is_some_and(Player::is_human),
            "Invalid dropped seat"
        );
        if !self.dropped_players.contains(&player_index) {
            self.withdrawals
                .push((crate::game_api::log_length(self), player_index));
        }
        self.apply_withdrawal(player_index);
        if self.age == 1 {
            self.cancel_after_early_drop();
            return;
        }
        if self.finish_after_drop() {
            return;
        }
        // Do not move the turn pointer past a suspended action. Its continuation
        // may still need the turn owner even when the responder is another seat.
        let clocks = self.time_increments.clone();
        *self =
            crate::board_history::settle(self.clone()).expect("could not settle withdrawn player");
        // The platform quit transaction preserves all existing deadlines. Even
        // a living queued plan resumed here must not award quit-time credits.
        self.time_increments = clocks;
    }

    /// Cancel without scoring or declaring a withdrawal winner. Shared by the
    /// authoritative drop and replay at the same recorded action boundary.
    pub(crate) fn cancel_after_early_drop(&mut self) {
        self.cancelled = true;
        self.events.clear();
        self.trade_offers.clear();
        self.trade_marks.clear();
        self.trade_asks_this_turn = 0;
        self.state = GameState::Finished;
    }

    /// Apply recorded platform bookkeeping without generating any responses.
    /// Replay calls this at the saved action boundary before playing the recorded
    /// automatic responses, so skipped future turns reconstruct identically.
    pub(crate) fn apply_withdrawal(&mut self, player_index: usize) {
        self.trade_offers
            .retain(|o| o.from != player_index && o.to != player_index);
        self.trade_marks.retain(|m| m.player != player_index);
        if !self.dropped_players.contains(&player_index) {
            self.dropped_players.push(player_index);
            self.add_keyed_message(
                &format!("drop-{player_index}"),
                &format!("{} has left the game", self.player_name(player_index)),
            );
            if !self.log.is_empty() {
                self.lock_undo();
            }
        }
        crate::withdrawal::discard_plans(self);
        if self.human_players_count() > 0
            && self.dropped_players.contains(&self.starting_player_index)
            && self.current_player_index != self.starting_player_index
        {
            self.starting_player_index = self
                .next_active_seat_in_ring(self.starting_player_index)
                .expect("an active player remains");
        }
    }

    #[must_use]
    pub fn available_custom_actions(&self, player_index: usize) -> Vec<SpecialActionInfo> {
        self.player(player_index)
            .special_actions
            .values()
            .filter(|&c| {
                if matches!(c.execution, SpecialActionExecution::Modifier(_)) {
                    // returned as part of "base_or_modified_available"
                    return false;
                }

                c.action
                    .playing_action_type()
                    .is_available(self, player_index)
                    .is_ok()
            })
            .cloned()
            .collect_vec()
    }

    #[must_use]
    pub fn is_update_patch(&self) -> bool {
        matches!(self.options.patch, PatchOption::BalancePatch)
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub enum GameState {
    ChooseCivilization,
    Playing,
    Movement(MoveState),
    Finished,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct UIElement {
    text: String,
    tooltip: String,
    priority: u8,
}
