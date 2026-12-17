use crate::ability_initializer::AbilityListeners;
use crate::action::execute_custom_phase_action;
use crate::action_card::ActionCardInfo;
use crate::advance::Advance;
use crate::card::HandCard;
use crate::collect::CollectInfo;
use crate::combat::Combat;
use crate::combat_listeners::{CombatRoundEnd, CombatRoundStart};
use crate::combat_stats::CombatStats;
use crate::construct::ConstructInfo;
pub use crate::content::civilizations::aztecs::Captive;
use crate::content::custom_actions::CustomActionActivation;
use crate::cultural_influence::InfluenceCultureBoostInfo;
use crate::events::EventOrigin;
use crate::explore::{ExploreResolutionState, ShipExploreDestination};
use crate::game::Game;
use crate::log::ActionLogItem;
use crate::map::Rotation;
use crate::objective_card::{SelectObjectivesInfo, present_instant_objective_cards};
use crate::payment::{PaymentOptions, ResourceReward};
use crate::player_events::{
    IncidentInfo, OnAdvanceInfo, PersistentEvent, PersistentEvents, trigger_event_with_game_value,
};
use crate::playing_actions::ActionPayment;
use crate::position::Position;
use crate::recruit::Recruit;
use crate::resource_pile::ResourcePile;
use crate::status_phase::{ChangeGovernment, StatusPhaseState};
use crate::structure::Structure;
use crate::unit::UnitType;
use crate::wonder::{DrawWonderCard, WonderCardInfo};
use itertools::Itertools;
use serde::{Deserialize, Serialize};
use std::ops::RangeInclusive;

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub enum PersistentEventRequest {
    Payment(Vec<PaymentRequest>),
    ResourceReward(ResourceRewardRequest),
    SelectAdvance(AdvanceRequest),
    SelectPlayer(PlayerRequest),
    SelectPlayers(PlayersRequest),
    SelectPositions(PositionRequest),
    SelectUnitType(UnitTypeRequest),
    SelectUnits(UnitsRequest),
    SelectCaptives(MultiRequest<crate::content::civilizations::aztecs::Captive>),
    SelectStructures(StructuresRequest),
    SelectHandCards(HandCardsRequest),
    BoolRequest(String),
    ChangeGovernment,
    ExploreResolution,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub enum EventResponse {
    Payment(Vec<ResourcePile>),
    ResourceReward(ResourcePile),
    SelectAdvance(Advance),
    SelectPlayer(usize),
    SelectPlayers(Vec<usize>),
    SelectPositions(Vec<Position>),
    SelectUnitType(UnitType),
    SelectUnits(Vec<u32>),
    SelectCaptives(Vec<crate::content::civilizations::aztecs::Captive>),
    SelectHandCards(Vec<HandCard>),
    SelectStructures(Vec<SelectedStructure>),
    Bool(bool),
    ChangeGovernmentType(ChangeGovernment),
    ExploreResolution(Rotation),
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct PersistentEventHandler {
    pub priority: i32,
    pub request: PersistentEventRequest,
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub response: Option<EventResponse>,
    pub origin: EventOrigin,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct PersistentEventPlayer {
    #[serde(rename = "player")]
    pub index: usize,

    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_priority_used: Option<i32>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub handler: Option<PersistentEventHandler>,
}

impl PersistentEventPlayer {
    #[must_use]
    pub fn new(current_player: usize) -> Self {
        Self {
            index: current_player,
            last_priority_used: None,
            handler: None,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub enum PersistentEventType {
    Collect(CollectInfo),
    ExploreResolution(ExploreResolutionState),
    ShipExploreDestination(ShipExploreDestination),
    InfluenceCultureBoost(InfluenceCultureBoostInfo),
    UnitsKilled(KilledUnits),
    CombatStart(Combat),
    CombatRoundStart(CombatRoundStart),
    CombatRoundEnd(CombatRoundEnd),
    CombatEnd(CombatStats),
    StatusPhase(StatusPhaseState),
    TurnStart,
    PayAction(ActionPayment),
    Advance(OnAdvanceInfo),
    Construct(ConstructInfo),
    Recruit(Recruit),
    FoundCity(Position),
    Incident(IncidentInfo),
    StopBarbarianMovement(Vec<Position>),
    ReinforceBarbarians(Vec<Position>),
    ActionCard(ActionCardInfo),
    DeclareActionCard(crate::content::civilizations::japan::CardAnnouncement),
    WonderCard(WonderCardInfo),
    DrawWonderCard(DrawWonderCard),
    SelectObjectives(SelectObjectivesInfo),
    CustomAction(CustomActionActivation),
    ChooseActionCard,
    ChooseIncident(IncidentInfo),
    CityActivated(Position),
    CityActivationMoodDecreased(Position),
    ShipConstructionConversion(Vec<u32>),
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct PersistentEventState {
    pub event_type: PersistentEventType,
    /// Retain the city-choice rules for a reinforcement opened before the history boundary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub barbarian_reinforcement_legacy: Option<bool>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origin_override: Option<EventOrigin>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub players_used: Vec<usize>,
    #[serde(flatten)]
    pub player: PersistentEventPlayer,
}

impl PersistentEventState {
    #[must_use]
    pub fn new(
        current_player: usize,
        event_type: PersistentEventType,
        origin_override: Option<EventOrigin>,
    ) -> Self {
        Self {
            event_type,
            barbarian_reinforcement_legacy: None,
            players_used: vec![],
            player: PersistentEventPlayer::new(current_player),
            origin_override,
        }
    }

    #[must_use]
    pub fn active_player(&self) -> Option<&usize> {
        self.players_used.first()
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct KilledUnits {
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub killer: Option<usize>,
    pub position: Position,
}

impl KilledUnits {
    #[must_use]
    pub fn new(position: Position, killer: Option<usize>) -> Self {
        Self { killer, position }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct PaymentRequest {
    pub cost: PaymentOptions,
    pub name: String,
    pub optional: bool,
}

impl PaymentRequest {
    #[must_use]
    fn new(cost: PaymentOptions, name: &str, optional: bool) -> Self {
        Self {
            cost,
            name: name.to_string(),
            optional,
        }
    }

    #[must_use]
    pub fn mandatory(cost: PaymentOptions, name: &str) -> Self {
        Self::new(cost, name, false)
    }

    #[must_use]
    pub fn optional(cost: PaymentOptions, name: &str) -> Self {
        Self::new(cost, name, true)
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct ResourceRewardRequest {
    pub reward: ResourceReward,
    pub name: String,
}

impl ResourceRewardRequest {
    #[must_use]
    pub fn new(reward: ResourceReward, name: String) -> Self {
        Self { reward, name }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct AdvanceRequest {
    pub choices: Vec<Advance>,
}

impl AdvanceRequest {
    #[must_use]
    pub fn new(mut choices: Vec<Advance>) -> Self {
        choices.sort();
        choices.dedup();
        Self { choices }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub struct SelectedStructure {
    pub position: Position,
    pub structure: Structure,
}

impl SelectedStructure {
    #[must_use]
    pub fn new(position: Position, structure: Structure) -> Self {
        Self {
            position,
            structure,
        }
    }
}

pub type StructuresRequest = MultiRequest<SelectedStructure>;

///
/// If a player does not own a hand card, then it means that it's a swap card from another player
pub type HandCardsRequest = MultiRequest<HandCard>;

#[must_use]
pub fn is_selected_structures_valid(game: &Game, selected: &[SelectedStructure]) -> bool {
    selected
        .iter()
        .chunk_by(|s| s.position)
        .into_iter()
        .all(|(p, g)| {
            let v = g.collect_vec();
            v.len() == game.get_any_city(p).size()
                || !v
                    .iter()
                    .any(|s| matches!(s.structure, Structure::CityCenter))
        })
}

pub type PositionRequest = MultiRequest<Position>;
pub type PlayersRequest = MultiRequest<usize>;

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct UnitTypeRequest {
    pub choices: Vec<UnitType>,
    pub player_index: usize,
    pub description: String,
}

impl UnitTypeRequest {
    #[must_use]
    pub fn new(choices: Vec<UnitType>, player_index: usize, description: &str) -> Self {
        Self {
            choices,
            player_index,
            description: description.to_string(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct UnitsRequest {
    pub player: usize,
    #[serde(flatten)]
    pub request: MultiRequest<u32>,
}

impl UnitsRequest {
    #[must_use]
    pub fn new(
        player: usize,
        choices: Vec<u32>,
        needed: RangeInclusive<u8>,
        description: &str,
    ) -> Self {
        Self {
            player,
            request: MultiRequest::new(choices, needed, description),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct MultiRequest<T> {
    pub choices: Vec<T>,
    pub needed: RangeInclusive<u8>,
    pub description: String,
}

impl<T: PartialEq + Ord> MultiRequest<T> {
    #[must_use]
    pub fn new(mut choices: Vec<T>, needed: RangeInclusive<u8>, description: &str) -> Self {
        choices.sort();
        choices.dedup();

        Self {
            choices,
            needed,
            description: description.to_string(),
        }
    }

    #[must_use]
    pub fn is_valid(&self, selected: &[T]) -> bool {
        self.needed.contains(&(selected.len() as u8))
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct PlayerRequest {
    pub choices: Vec<usize>,
    pub description: String,
}

impl PlayerRequest {
    #[must_use]
    pub fn new(choices: Vec<usize>, description: &str) -> Self {
        Self {
            choices,
            description: description.to_string(),
        }
    }
}

impl EventResponse {
    pub(crate) fn redo(self, game: &mut Game, player_index: usize) -> Result<(), String> {
        let Some(s) = game.current_event_handler_mut() else {
            panic!("current custom phase event should be set")
        };
        s.response = Some(self);
        let details = game.current_event().event_type.clone();
        let actor = game.current_event().player.index;
        let _ = player_index;
        execute_custom_phase_action(game, actor, details)
    }
}

#[derive(Debug, Clone)]
pub struct TriggerPersistentEventParams<V> {
    pub log: Option<ActionLogItem>,
    pub next_player: fn(&mut V) -> (),
    pub origin_override: Option<EventOrigin>,
}

impl<V> Default for TriggerPersistentEventParams<V> {
    fn default() -> Self {
        Self {
            log: None,
            next_player: |_| {},
            origin_override: None,
        }
    }
}

fn remaining_persistent_event_players(
    players: &[usize],
    state: &PersistentEventState,
) -> Vec<usize> {
    let mut remaining = players
        .iter()
        .filter(|p| !state.players_used.contains(p))
        .copied()
        .collect_vec();
    // A withdrawal may change the participant list while an event is paused.
    // Its outstanding response still belongs to the saved actor, never the next
    // survivor. Finish that transaction before advancing to the remaining list.
    if state.player.handler.is_some() && !remaining.contains(&state.player.index) {
        remaining.insert(0, state.player.index);
    }
    remaining
}

#[must_use]
pub(crate) fn trigger_persistent_event_ext<V>(
    game: &mut Game,
    players: &[usize],
    event: fn(&mut PersistentEvents) -> &mut PersistentEvent<V>,
    mut value: V,
    to_event_type: impl Fn(V) -> PersistentEventType,
    params: TriggerPersistentEventParams<V>,
) -> Option<V>
where
    V: Clone + PartialEq,
{
    let current_event_type = to_event_type(value.clone());
    if game
        .events
        .last()
        .is_none_or(|s| s.event_type != current_event_type)
    {
        if let Some(log) = params.log {
            game.add_log_item(log);
        }
        game.events.push(PersistentEventState::new(
            players[0],
            current_event_type,
            params.origin_override,
        ));
    }

    let event_index = game.events.len() - 1;

    for player_index in remaining_persistent_event_players(players, game.current_event()) {
        trigger_event_with_game_value(
            game,
            player_index,
            move |e| event(&mut e.persistent),
            &(),
            &(),
            &mut value,
        );

        if game.current_event().player.handler.is_some() {
            game.events[event_index].event_type = to_event_type(value);
            return None;
        }
        let state = game.current_event_mut();
        state.players_used.push(player_index);
        if let Some(&p) = remaining_persistent_event_players(players, state).first() {
            state.player = PersistentEventPlayer::new(p);
            (params.next_player)(&mut value);
        }
    }
    crate::early_choices::expire_current_event(game);
    let completed = game.events.pop().expect("completed event");
    let combat_turn_owner = match completed.event_type {
        PersistentEventType::CombatEnd(stats) if stats.result.is_some() => {
            Some(stats.attacker.player)
        }
        PersistentEventType::SelectObjectives(info) => info.combat_turn_owner,
        _ => None,
    };

    present_instant_objective_cards(game, combat_turn_owner);

    Some(value)
}

pub(crate) fn trigger_persistent_event_with_listener<V>(
    game: &mut Game,
    players: &[usize],
    event: fn(&mut PersistentEvents) -> &mut PersistentEvent<V>,
    listeners: &AbilityListeners,
    event_type: V,
    store_type: impl Fn(V) -> PersistentEventType,
    params: TriggerPersistentEventParams<V>,
) -> Option<V>
where
    V: Clone + PartialEq,
{
    let mut initialized = players.to_vec();
    if let Some(state) = game.events.last()
        && state.player.handler.is_some()
        && !initialized.contains(&state.player.index)
    {
        initialized.push(state.player.index);
    }
    for p in &initialized {
        listeners.init(game, *p);
    }

    let result = trigger_persistent_event_ext(game, players, event, event_type, store_type, params);

    for p in &initialized {
        listeners.deinit(game, *p);
    }
    result
}
