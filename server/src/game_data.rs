use crate::advance;
use crate::advance::{Advance, is_special_advance_active};
use crate::cache::Cache;
use crate::city::{City, CityData};
use crate::city_pieces::{DestroyedStructures, DestroyedStructuresData};
use crate::content::ability;
use crate::content::ability::Ability;
use crate::content::custom_actions::SpecialAction;
use crate::content::effects::PermanentEffect;
use crate::content::incidents::trojan::restore_missing_anarchy_cubes;
use crate::content::persistent_events::PersistentEventState;
use crate::game::{Game, GameContext, GameMessage, GameOptions, GameState, UIElement};
use crate::leader::Leader;
use crate::log::ActionLogAge;
use crate::map::{Map, MapData};
use crate::objective_card::{CompletedObjective, init_objective_card};
use crate::player::{Data, Player, PlayerSettings};
use crate::player_events::PlayerEvents;
use crate::resource_pile::ResourcePile;
use crate::unit::{Unit, UnitData};
use crate::utils::Rng;
use crate::utils::sorted_map;
use crate::victory_points::SpecialVictoryPoints;
use crate::wonder::{Wonder, init_wonder};
use enumset::EnumSet;
use itertools::Itertools;
use num::Zero;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::mem;

#[derive(Serialize, Deserialize, PartialEq)]
pub struct GameData {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trade_offers: Vec<crate::team_trading::TradeOffer>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trade_marks: Vec<crate::team_trading::TradeMark>,
    #[serde(default, skip_serializing_if = "u64::is_zero")]
    pub next_trade_id: u64,
    #[serde(default, skip_serializing_if = "u8::is_zero")]
    pub trade_asks_this_turn: u8,
    // Preserve execution mode through Game::clone, but never trust it from JSON.
    #[serde(skip)]
    historical_actions: bool,
    #[serde(default)]
    #[serde(skip_serializing_if = "GameOptions::is_default")]
    pub options: GameOptions,
    #[serde(default)]
    #[serde(skip_serializing_if = "u16::is_zero")]
    version: u16,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cancelled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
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
    #[serde(default)]
    #[serde(skip_serializing_if = "String::is_empty")]
    seed: String,
    state: GameState,
    #[serde(default)]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    events: Vec<PersistentEventState>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    early_choices: Vec<crate::early_choices::SavedChoice>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    early_choice_update: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    uncommitted_calendar: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    calendar_knowledge: Option<crate::calendar_knowledge::CalendarKnowledge>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    secrets_stripped: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    action_plan: Option<crate::action_queue::Plan>,
    players: Vec<PlayerData>,
    map: MapData,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    civilization_draft: Option<crate::game_setup::CivilizationDraft>,
    starting_player_index: usize,
    current_player_index: usize,
    #[serde(default)]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub log: Vec<ActionLogAge>,
    #[serde(
        default,
        skip_serializing_if = "crate::board_history::BoardHistory::is_empty"
    )]
    board_history: crate::board_history::BoardHistory,
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "crate::timing::deserialize_counters"
    )]
    time_increments: Vec<u64>,
    log_index: usize,
    undo_limit: usize,
    actions_left: u32,
    #[serde(default)]
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    successful_cultural_influence: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    variable_end: Option<crate::game::VariableEnd>,
    round: u32,
    age: u32,
    messages: Vec<GameMessage>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    dice_roll_outcomes: Vec<u8>, // for testing purposes
    #[serde(default)]
    #[serde(skip_serializing_if = "is_string_zero")]
    rng: String,
    #[serde(default)]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    dice_roll_log: Vec<u8>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    dropped_players: Vec<usize>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    withdrawals: Vec<(usize, usize)>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    wonders_left: Vec<Wonder>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    destroyed_wonders: Vec<Wonder>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    action_cards_left: Vec<u8>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    action_cards_discarded: Vec<u8>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    objective_cards_left: Vec<u8>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    objective_cards_discarded: Vec<u8>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    wonders_discarded: Vec<Wonder>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    incidents_left: Vec<u8>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    incidents_discarded: Vec<u8>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    permanent_effects: Vec<PermanentEffect>,
    #[serde(default)]
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    custom_ui_elements: HashMap<String, UIElement>,
}

///
///
/// # Panics
///
/// Panics if any wonder does not exist
#[must_use]
pub fn from_data(data: GameData, mut cache: Cache, context: GameContext) -> Game {
    if data.options.variant == crate::game::GameVariant::Builder
        && data.aggressor_eligibility_from != Some(0)
    {
        cache.retain_legacy_builder_aggressor();
    }
    let mut game = Game {
        trade_offers: data.trade_offers,
        trade_marks: data.trade_marks,
        next_trade_id: data.next_trade_id,
        trade_asks_this_turn: data.trade_asks_this_turn,
        action_plan: data.action_plan,
        early_choices: data
            .early_choices
            .into_iter()
            .filter(|c| !c.key.ends_with("/tactics"))
            .collect(),
        early_choice_update: data.early_choice_update,
        uncommitted_calendar: data.uncommitted_calendar,
        calendar_knowledge: data.calendar_knowledge,
        secrets_stripped: data.secrets_stripped,
        historical_actions: data.historical_actions || context == GameContext::Replay,
        context,
        cache,
        options: data.options,
        version: data.version,
        cancelled: data.cancelled,
        asynchronous_combat_from: data.asynchronous_combat_from,
        finalized_combat_from: data.finalized_combat_from,
        routing_casualties_from: data.routing_casualties_from,
        china_cancellation_from: data.china_cancellation_from,
        immortals_payment_from: data.immortals_payment_from,
        great_architect_action_cost_from: data.great_architect_action_cost_from,
        aggressor_eligibility_from: data.aggressor_eligibility_from,
        provinces_from: data.provinces_from,
        barbarian_movement_from: data.barbarian_movement_from,
        barbarian_reinforcement_from: data.barbarian_reinforcement_from,
        wonderful_eligibility_from: data.wonderful_eligibility_from,
        wonderful_instant_from: data.wonderful_instant_from,
        final_objectives_from: data.final_objectives_from,
        battle_objectives_from: data.battle_objectives_from,
        great_battle_retreat_from: data.great_battle_retreat_from,
        retreat_objectives_from: data.retreat_objectives_from,
        roads_retreat_from: data.roads_retreat_from,
        ship_conversion_movement_from: data.ship_conversion_movement_from,
        synergy_ship_construction_from: data.synergy_ship_construction_from,
        pandemics_contributions_from: data.pandemics_contributions_from,
        legacy_obelisk_color_from: data.legacy_obelisk_color_from,
        warmonger_eligibility_from: data.warmonger_eligibility_from,
        brutus_rules_from: data.brutus_rules_from,
        action_modifier_scope_from: data.action_modifier_scope_from,
        cultural_influence_validation_from: data.cultural_influence_validation_from,
        trade_route_markets_from: data.trade_route_markets_from,
        plague_rules_from: data.plague_rules_from,
        great_person_discard_from: data.great_person_discard_from,
        mausoleum_draws_from: data.mausoleum_draws_from,
        draft_objective_from: data.draft_objective_from,
        map_regions_from: data.map_regions_from,
        home_layout: data.home_layout,
        six_player_layout: data.six_player_layout,
        state: data.state,
        players: Vec::new(),
        map: Map::from_data(data.map),
        civilization_draft: data.civilization_draft,
        starting_player_index: data.starting_player_index,
        current_player_index: data.current_player_index,
        actions_left: data.actions_left,
        successful_cultural_influence: data.successful_cultural_influence,
        log: data.log,
        board_history: data.board_history,
        time_increments: data.time_increments,
        timing_revealed: false,
        calendar_incident_undo: None,
        log_index: data.log_index,
        undo_limit: data.undo_limit,
        variable_end: data.variable_end,
        round: data.round,
        age: data.age,
        messages: data.messages,
        seed: data.seed,
        rng: Rng::from_seed_string(&data.rng),
        dice_roll_outcomes: data.dice_roll_outcomes,
        dice_roll_log: data.dice_roll_log,
        dropped_players: data.dropped_players,
        withdrawals: data.withdrawals,
        wonders_left: data.wonders_left,
        destroyed_wonders: data.destroyed_wonders,
        action_cards_left: data.action_cards_left,
        action_cards_discarded: data.action_cards_discarded,
        objective_cards_left: data.objective_cards_left,
        objective_cards_discarded: data.objective_cards_discarded,
        wonders_discarded: data.wonders_discarded,
        incidents_left: data.incidents_left,
        incidents_discarded: data.incidents_discarded,
        permanent_effects: data.permanent_effects,
        events: data.events,
        custom_ui_elements: data.custom_ui_elements,
    };
    // Old unrestricted saves have no reliable information-reveal boundary.
    // Seal that existing history once; subsequent safe actions can be undone.
    if game.options.legacy_undo.take().as_deref() == Some("SamePlayer") {
        game.undo_limit = game.log_index;
        if !game.log.is_empty() {
            game.lock_undo();
        }
    }
    for player_data in data.players {
        game.players.push(player_from_data(player_data, &game));
    }
    crate::content::incidents::great_persons::normalize_great_person_discards(&mut game);
    crate::content::action_cards::cultural_takeover::normalize_cultural_takeover(&mut game);
    restore_missing_anarchy_cubes(&mut game);
    let all = game.cache.get_abilities().clone();
    for player_index in 0..game.players.len() {
        initialize_player(player_index, &mut game, &all);
    }
    crate::objective_card::revalidate_pending_warmonger(&mut game);
    game.reconcile_dropped_banking();
    if !game.historical_actions {
        crate::objective_card::present_current_condition_objectives(&mut game);
    }
    game
}

#[must_use]
pub fn data(game: Game) -> GameData {
    GameData {
        trade_offers: game.trade_offers,
        trade_marks: game.trade_marks,
        next_trade_id: game.next_trade_id,
        trade_asks_this_turn: game.trade_asks_this_turn,
        historical_actions: game.historical_actions,
        options: game.options,
        version: game.version,
        cancelled: game.cancelled,
        asynchronous_combat_from: game.asynchronous_combat_from,
        finalized_combat_from: game.finalized_combat_from,
        routing_casualties_from: game.routing_casualties_from,
        china_cancellation_from: game.china_cancellation_from,
        immortals_payment_from: game.immortals_payment_from,
        great_architect_action_cost_from: game.great_architect_action_cost_from,
        aggressor_eligibility_from: game.aggressor_eligibility_from,
        provinces_from: game.provinces_from,
        barbarian_movement_from: game.barbarian_movement_from,
        barbarian_reinforcement_from: game.barbarian_reinforcement_from,
        wonderful_eligibility_from: game.wonderful_eligibility_from,
        wonderful_instant_from: game.wonderful_instant_from,
        final_objectives_from: game.final_objectives_from,
        battle_objectives_from: game.battle_objectives_from,
        great_battle_retreat_from: game.great_battle_retreat_from,
        retreat_objectives_from: game.retreat_objectives_from,
        roads_retreat_from: game.roads_retreat_from,
        ship_conversion_movement_from: game.ship_conversion_movement_from,
        synergy_ship_construction_from: game.synergy_ship_construction_from,
        pandemics_contributions_from: game.pandemics_contributions_from,
        legacy_obelisk_color_from: game.legacy_obelisk_color_from,
        warmonger_eligibility_from: game.warmonger_eligibility_from,
        brutus_rules_from: game.brutus_rules_from,
        action_modifier_scope_from: game.action_modifier_scope_from,
        cultural_influence_validation_from: game.cultural_influence_validation_from,
        trade_route_markets_from: game.trade_route_markets_from,
        plague_rules_from: game.plague_rules_from,
        great_person_discard_from: game.great_person_discard_from,
        mausoleum_draws_from: game.mausoleum_draws_from,
        draft_objective_from: game.draft_objective_from,
        map_regions_from: game.map_regions_from,
        home_layout: game.home_layout,
        six_player_layout: game.six_player_layout,
        state: game.state,
        events: game.events,
        action_plan: game.action_plan,
        early_choices: game.early_choices,
        early_choice_update: game.early_choice_update,
        uncommitted_calendar: game.uncommitted_calendar,
        calendar_knowledge: game.calendar_knowledge.clone(),
        secrets_stripped: game.secrets_stripped,
        players: game.players.into_iter().map(player_data).collect(),
        map: game.map.data(),
        civilization_draft: game.civilization_draft,
        starting_player_index: game.starting_player_index,
        current_player_index: game.current_player_index,
        log: game.log,
        board_history: game.board_history,
        time_increments: game.time_increments,
        log_index: game.log_index,
        undo_limit: game.undo_limit,
        actions_left: game.actions_left,
        successful_cultural_influence: game.successful_cultural_influence,
        variable_end: game.variable_end.clone(),
        round: game.round,
        age: game.age,
        messages: game.messages,
        seed: game.seed,
        rng: game.rng.seed.to_string(),
        dice_roll_outcomes: game.dice_roll_outcomes,
        dice_roll_log: game.dice_roll_log,
        dropped_players: game.dropped_players,
        withdrawals: game.withdrawals,
        wonders_left: game.wonders_left,
        destroyed_wonders: game.destroyed_wonders,
        action_cards_left: game.action_cards_left,
        action_cards_discarded: game.action_cards_discarded,
        objective_cards_left: game.objective_cards_left,
        objective_cards_discarded: game.objective_cards_discarded,
        wonders_discarded: game.wonders_discarded,
        incidents_left: game.incidents_left,
        incidents_discarded: game.incidents_discarded,
        permanent_effects: game.permanent_effects,
        custom_ui_elements: game.custom_ui_elements,
    }
}

#[must_use]
pub fn cloned_data(game: &Game) -> GameData {
    cloned_data_with_log(game, true)
}

// Undo diffs never restore history. Avoid copying it in the first place: during
// replay it grows on every action and may itself contain previous undo patches.
pub(crate) fn cloned_data_without_log(game: &Game) -> GameData {
    cloned_data_with_log(game, false)
}

fn cloned_data_with_log(game: &Game, include_log: bool) -> GameData {
    GameData {
        trade_offers: game.trade_offers.clone(),
        trade_marks: game.trade_marks.clone(),
        next_trade_id: game.next_trade_id,
        trade_asks_this_turn: game.trade_asks_this_turn,
        historical_actions: game.historical_actions,
        options: game.options.clone(),
        version: game.version,
        cancelled: game.cancelled,
        asynchronous_combat_from: game.asynchronous_combat_from,
        finalized_combat_from: game.finalized_combat_from,
        routing_casualties_from: game.routing_casualties_from,
        china_cancellation_from: game.china_cancellation_from,
        immortals_payment_from: game.immortals_payment_from,
        great_architect_action_cost_from: game.great_architect_action_cost_from,
        aggressor_eligibility_from: game.aggressor_eligibility_from,
        provinces_from: game.provinces_from,
        barbarian_movement_from: game.barbarian_movement_from,
        barbarian_reinforcement_from: game.barbarian_reinforcement_from,
        wonderful_eligibility_from: game.wonderful_eligibility_from,
        wonderful_instant_from: game.wonderful_instant_from,
        final_objectives_from: game.final_objectives_from,
        battle_objectives_from: game.battle_objectives_from,
        great_battle_retreat_from: game.great_battle_retreat_from,
        retreat_objectives_from: game.retreat_objectives_from,
        roads_retreat_from: game.roads_retreat_from,
        ship_conversion_movement_from: game.ship_conversion_movement_from,
        synergy_ship_construction_from: game.synergy_ship_construction_from,
        pandemics_contributions_from: game.pandemics_contributions_from,
        legacy_obelisk_color_from: game.legacy_obelisk_color_from,
        warmonger_eligibility_from: game.warmonger_eligibility_from,
        brutus_rules_from: game.brutus_rules_from,
        action_modifier_scope_from: game.action_modifier_scope_from,
        cultural_influence_validation_from: game.cultural_influence_validation_from,
        trade_route_markets_from: game.trade_route_markets_from,
        plague_rules_from: game.plague_rules_from,
        great_person_discard_from: game.great_person_discard_from,
        mausoleum_draws_from: game.mausoleum_draws_from,
        draft_objective_from: game.draft_objective_from,
        map_regions_from: game.map_regions_from,
        home_layout: game.home_layout,
        six_player_layout: game.six_player_layout,
        state: game.state.clone(),
        events: game.events.clone(),
        action_plan: game.action_plan.clone(),
        early_choices: game.early_choices.clone(),
        early_choice_update: game.early_choice_update,
        uncommitted_calendar: game.uncommitted_calendar,
        calendar_knowledge: game.calendar_knowledge.clone(),
        secrets_stripped: game.secrets_stripped,
        players: game.players.iter().map(cloned_player_data).collect(),
        map: game.map.cloned_data(),
        civilization_draft: game.civilization_draft.clone(),
        starting_player_index: game.starting_player_index,
        current_player_index: game.current_player_index,
        log: if include_log {
            game.log.clone()
        } else {
            Vec::new()
        },
        board_history: game.board_history.clone(),
        time_increments: game.time_increments.clone(),
        log_index: game.log_index,
        undo_limit: game.undo_limit,
        actions_left: game.actions_left,
        successful_cultural_influence: game.successful_cultural_influence,
        variable_end: game.variable_end.clone(),
        round: game.round,
        age: game.age,
        messages: game.messages.clone(),
        seed: game.seed.clone(),
        rng: game.rng.seed.to_string(),
        dice_roll_outcomes: game.dice_roll_outcomes.clone(),
        dice_roll_log: game.dice_roll_log.clone(),
        dropped_players: game.dropped_players.clone(),
        withdrawals: game.withdrawals.clone(),
        wonders_left: game.wonders_left.clone(),
        destroyed_wonders: game.destroyed_wonders.clone(),
        action_cards_left: game.action_cards_left.clone(),
        action_cards_discarded: game.action_cards_discarded.clone(),
        objective_cards_left: game.objective_cards_left.clone(),
        objective_cards_discarded: game.objective_cards_discarded.clone(),
        wonders_discarded: game.wonders_discarded.clone(),
        incidents_left: game.incidents_left.clone(),
        incidents_discarded: game.incidents_discarded.clone(),
        permanent_effects: game.permanent_effects.clone(),
        custom_ui_elements: game.custom_ui_elements.clone(),
    }
}

fn is_string_zero(s: &String) -> bool {
    s == "0"
}

#[derive(Serialize, Deserialize, PartialEq)]
pub struct PlayerData {
    #[serde(default, skip_serializing_if = "PlayerSettings::is_empty")]
    settings: PlayerSettings,
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    id: usize,
    #[serde(default)]
    #[serde(skip_serializing_if = "ResourcePile::is_empty")]
    resources: ResourcePile,
    #[serde(default)]
    #[serde(skip_serializing_if = "ResourcePile::is_empty")]
    resource_limit: ResourcePile,
    #[serde(default)]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    cities: Vec<CityData>,
    #[serde(default)]
    #[serde(skip_serializing_if = "DestroyedStructuresData::is_empty")]
    destroyed_structures: DestroyedStructuresData,
    #[serde(default)]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    units: Vec<UnitData>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    captives: Vec<crate::content::civilizations::aztecs::Captive>,
    #[serde(default, skip_serializing_if = "crate::unit::Units::is_empty")]
    held_units: crate::unit::Units,
    civilization: String,
    #[serde(default)]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    available_leaders: Vec<Leader>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    recruited_leaders: Vec<Leader>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    advances: Vec<Advance>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    great_library_advance: Option<Advance>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    wonders_built: Vec<Wonder>,
    #[serde(default)]
    #[serde(skip_serializing_if = "u8::is_zero")]
    incident_tokens: u8,
    #[serde(default)]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    completed_objectives: Vec<CompletedObjective>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    captured_leaders: Vec<Leader>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    special_victory_points: Vec<SpecialVictoryPoints>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    wonder_cards: Vec<Wonder>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    action_cards: Vec<u8>,
    #[serde(default, skip_serializing_if = "u8::is_zero")]
    great_mausoleum_action_cards: u8,
    #[serde(default)]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    objective_cards: Vec<u8>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    objective_opportunities: Vec<String>,
    next_unit_id: u32,
    #[serde(default)]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    played_once_per_turn_actions: Vec<SpecialAction>,
    #[serde(default)]
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    #[serde(serialize_with = "sorted_map")]
    event_info: HashMap<String, String>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    secrets: Vec<String>,
    #[serde(default)]
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    custom_data: HashMap<String, Data>,
}

///
///
/// # Panics
///
/// Panics if elements like wonders or advances don't exist
fn initialize_player(player_index: usize, game: &mut Game, builtin_abilities: &[Ability]) {
    ability::init_player(game, player_index, builtin_abilities);
    advance::init_player(game, player_index);
    advance::init_great_library(game, player_index);

    if let Some(leader) = game.player(player_index).active_leader() {
        Player::with_leader(leader, game, player_index, |game, leader| {
            leader.listeners.init(game, player_index);
        });
    }

    for id in game.player(player_index).objective_cards.clone() {
        if id == 0 {
            // hidden
            continue;
        }
        init_objective_card(game, player_index, id);
    }

    let mut cities = mem::take(&mut game.players[player_index].cities);
    for city in &mut cities {
        for wonder in &city.pieces.wonders {
            init_wonder(game, player_index, *wonder);
        }
    }
    game.players[player_index].cities = cities;
}

fn player_from_data(data: PlayerData, game: &Game) -> Player {
    let units = data
        .units
        .into_iter()
        .flat_map(|u| Unit::from_data(data.id, u))
        .collect_vec();
    units
        .iter()
        .into_group_map_by(|unit| unit.id)
        .iter()
        .for_each(|(id, units)| {
            assert_eq!(
                units.len(),
                1,
                "player data {} should not contain duplicate units {id}",
                data.id
            );
        });
    let cities = data
        .cities
        .into_iter()
        .map(|d| City::from_data(d, data.id))
        .collect_vec();
    let advances = EnumSet::from_iter(data.advances);
    let civilization = game.cache.get_civilization(&data.civilization);
    Player {
        name: data.name,
        settings: data.settings,
        index: data.id,
        resources: data.resources,
        resource_limit: data.resource_limit,
        wasted_resources: ResourcePile::empty(),
        events: PlayerEvents::new(),
        destroyed_structures: DestroyedStructures::from_data(data.destroyed_structures),
        units,
        available_leaders: data.available_leaders,
        recruited_leaders: data.recruited_leaders,
        great_library_advance: data.great_library_advance,
        special_advances: civilization
            .special_advances
            .iter()
            .filter(|s| is_special_advance_active(s.advance, advances, game))
            .map(|s| s.advance)
            .collect(),
        civilization,
        advances,
        wonders_built: data.wonders_built,
        wonders_owned: cities
            .iter()
            .flat_map(|city| city.pieces.wonders.iter().copied())
            .collect(),
        cities,
        incident_tokens: data.incident_tokens,
        completed_objectives: data.completed_objectives,
        captured_leaders: data.captured_leaders,
        captives: data.captives,
        held_units: data.held_units,
        special_victory_points: data.special_victory_points,
        special_actions: HashMap::new(),
        wonder_cards: data.wonder_cards,
        action_cards: data.action_cards,
        objective_cards: data.objective_cards,
        next_unit_id: data.next_unit_id,
        played_once_per_turn_actions: data.played_once_per_turn_actions,
        event_info: data.event_info,
        secrets: data.secrets,
        custom_data: data.custom_data,
        objective_opportunities: data.objective_opportunities,
        great_mausoleum_action_cards: data.great_mausoleum_action_cards,
    }
}

#[must_use]
pub fn player_data(player: Player) -> PlayerData {
    let units = player
        .units
        .iter()
        // Surviving ships contain their passengers; stranded passengers must also persist.
        .filter(|unit| {
            unit.carrier_id
                .is_none_or(|id| player.try_get_unit(id).is_none())
        })
        .sorted_by_key(|unit| unit.id)
        .map(|u| u.data(&player))
        .collect();
    PlayerData {
        name: player.name,
        settings: player.settings,
        id: player.index,
        resources: player.resources,
        resource_limit: player.resource_limit,
        cities: player.cities.into_iter().map(City::data).collect(),
        destroyed_structures: player.destroyed_structures.data(),
        units,
        civilization: player.civilization.name,
        available_leaders: player.available_leaders,
        recruited_leaders: player.recruited_leaders,
        advances: player.advances.iter().sorted_by_key(Advance::id).collect(),
        great_library_advance: player.great_library_advance,
        wonders_built: player.wonders_built,
        incident_tokens: player.incident_tokens,
        completed_objectives: player.completed_objectives,
        captured_leaders: player.captured_leaders,
        captives: player.captives,
        held_units: player.held_units,
        special_victory_points: player.special_victory_points,
        wonder_cards: player.wonder_cards,
        action_cards: player.action_cards,
        great_mausoleum_action_cards: player.great_mausoleum_action_cards,
        objective_cards: player.objective_cards,
        objective_opportunities: player.objective_opportunities,
        next_unit_id: player.next_unit_id,
        played_once_per_turn_actions: player.played_once_per_turn_actions,
        event_info: player.event_info,
        secrets: player.secrets,
        custom_data: player.custom_data,
    }
}

pub fn cloned_player_data(player: &Player) -> PlayerData {
    let units = player
        .units
        .iter()
        // Surviving ships contain their passengers; stranded passengers must also persist.
        .filter(|unit| {
            unit.carrier_id
                .is_none_or(|id| player.try_get_unit(id).is_none())
        })
        .sorted_by_key(|unit| unit.id)
        .map(|u| u.data(player))
        .collect();
    PlayerData {
        name: player.name.clone(),
        settings: player.settings.clone(),
        id: player.index,
        resources: player.resources.clone(),
        resource_limit: player.resource_limit.clone(),
        cities: player.cities.iter().map(City::cloned_data).collect(),
        destroyed_structures: player.destroyed_structures.cloned_data(),
        units,
        civilization: player.civilization.name.clone(),
        available_leaders: player.available_leaders.clone(),
        recruited_leaders: player.recruited_leaders.clone(),
        advances: player.advances.iter().sorted_by_key(Advance::id).collect(),
        great_library_advance: player.great_library_advance,
        wonders_built: player.wonders_built.clone(),
        incident_tokens: player.incident_tokens,
        completed_objectives: player.completed_objectives.clone(),
        captured_leaders: player.captured_leaders.clone(),
        captives: player.captives.clone(),
        held_units: player.held_units.clone(),
        special_victory_points: player.special_victory_points.clone(),
        wonder_cards: player.wonder_cards.clone(),
        action_cards: player.action_cards.clone(),
        great_mausoleum_action_cards: player.great_mausoleum_action_cards,
        objective_cards: player.objective_cards.clone(),
        objective_opportunities: player.objective_opportunities.clone(),
        next_unit_id: player.next_unit_id,
        played_once_per_turn_actions: player.played_once_per_turn_actions.clone(),
        event_info: player.event_info.clone(),
        secrets: player.secrets.clone(),
        custom_data: player.custom_data.clone(),
    }
}
