use crate::ability_initializer::AbilityInitializerSetup;
use crate::ability_initializer::{
    AbilityInitializerBuilder, AbilityListeners, SelectedMultiChoice, SelectedSingleChoice,
    SelectedWithoutChoices,
};
use crate::action_card::ActionCard;
use crate::advance::Advance;
use crate::barbarians::{barbarians_move, barbarians_spawn};
use crate::card::{HandCard, discard_card, draw_card_from_pile};
use crate::city::{MoodState, decrease_city_mood, is_valid_city_terrain, set_city_mood};
use crate::content::incidents::great_persons::GREAT_PERSON_OFFSET;
use crate::content::persistent_events::{
    HandCardsRequest, PaymentRequest, PersistentEventType, PlayerRequest, PositionRequest,
    ResourceRewardRequest, SelectedStructure, StructuresRequest, TriggerPersistentEventParams,
    UnitsRequest, trigger_persistent_event_with_listener,
};
use crate::events::{EventOrigin, EventPlayer};
use crate::game::Game;
use crate::log::{ActionLogEntry, ActionLogItem};
use crate::map::Terrain;
use crate::payment::{PaymentConversion, PaymentConversionType};
use crate::pirates::pirates_spawn_and_raid;
use crate::player::Player;
use crate::player_events::{IncidentInfo, IncidentPlayerInfo, IncidentTarget};
use crate::position::Position;
use crate::resource::ResourceType;
use crate::resource_pile::ResourcePile;
use crate::special_advance::SpecialAdvance;
use crate::wonder::Wonder;
use itertools::Itertools;
use serde::{Deserialize, Serialize};

pub(crate) const BASE_EFFECT_PRIORITY: i32 = 100;

///
/// An incident represents a Game Event that is triggered for every third advance.
/// We use the term incident to differentiate it from the events system to avoid confusion.
#[derive(Clone)]
pub struct Incident {
    pub id: u8,
    pub name: String,
    description: String,
    pub(crate) protection_advance: Option<Advance>,
    pub(crate) protection_special_advance: Option<SpecialAdvance>,
    pub base_effect: IncidentBaseEffect,
    pub(crate) targets: Vec<IncidentTarget>,
    pub listeners: AbilityListeners,
    pub(crate) action_card: Option<ActionCard>,
}

impl Incident {
    #[must_use]
    pub(crate) fn builder(
        id: u8,
        name: &str,
        description: &str,
        base_effect: IncidentBaseEffect,
    ) -> IncidentBuilder {
        IncidentBuilder::new(id, name, description, base_effect)
    }

    #[must_use]
    pub fn description(&self, game: &Game) -> Vec<String> {
        let mut h = vec![];

        if !matches!(self.base_effect, IncidentBaseEffect::None) {
            h.push(match self.base_effect {
                IncidentBaseEffect::GoldDeposits => "Gold deposits: Gain 2 gold.".to_string(),
                _ => self.base_effect.to_string(),
            });
        }
        if let Some(p) = &self.protection_advance {
            h.push(format!("Protection advance: {}", p.name(game)));
        }
        if let Some(p) = &self.protection_special_advance {
            h.push(format!("Protection advance: {}", p.name(game)));
        }
        h.push(self.description.clone());
        h
    }
}

#[derive(Clone)]
pub enum IncidentBaseEffect {
    None,
    BarbariansSpawn,
    BarbariansMove,
    PiratesSpawnAndRaid,
    ExhaustedLand,
    GoldDeposits,
}

impl std::fmt::Display for IncidentBaseEffect {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            IncidentBaseEffect::None => write!(f, "No base effect."),
            IncidentBaseEffect::BarbariansSpawn => write!(f, "Barbarians spawn."),
            IncidentBaseEffect::BarbariansMove => write!(f, "Barbarians move."),
            IncidentBaseEffect::PiratesSpawnAndRaid => write!(f, "Pirates spawn."),
            IncidentBaseEffect::ExhaustedLand => write!(f, "Exhausted land."),
            IncidentBaseEffect::GoldDeposits => write!(f, "Gold deposits."),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub enum PassedIncident {
    NewPlayer(usize),
    AlreadyPassed,
}

#[derive(Clone)]
pub(crate) struct IncidentFilter {
    role: IncidentTarget,
    priority: i32,
    protection_advance: Option<Advance>,
    protection_special_advance: Option<SpecialAdvance>,
}

impl IncidentFilter {
    pub fn new(
        role: IncidentTarget,
        priority: i32,
        protection_advance: Option<Advance>,
        protection_special_advance: Option<SpecialAdvance>,
    ) -> Self {
        Self {
            role,
            priority,
            protection_advance,
            protection_special_advance,
        }
    }

    #[must_use]
    pub fn is_active(&self, game: &Game, i: &IncidentInfo, player: usize) -> bool {
        is_active(
            &self.protection_advance,
            &self.protection_special_advance,
            self.priority,
            game,
            i,
            self.role,
            player,
        )
    }
}

#[derive(Clone, Copy)]
pub(crate) enum MoodModifier {
    Decrease,
    MakeAngry,
}

pub(crate) struct DecreaseMood {
    pub choices: Vec<Position>,
    pub needed: u8,
}

impl DecreaseMood {
    #[must_use]
    pub fn new(possible: Vec<Position>, needed: u8) -> Self {
        Self {
            needed: needed.min(possible.len() as u8),
            choices: possible,
        }
    }

    #[must_use]
    pub fn none() -> Self {
        Self {
            choices: vec![],
            needed: 0,
        }
    }
}

pub(crate) struct IncidentBuilder {
    id: u8,
    pub name: String,
    description: String,
    base_effect: IncidentBaseEffect,
    protection_advance: Option<Advance>,
    protection_special_advance: Option<SpecialAdvance>,
    action_card: Option<ActionCard>,
    builder: AbilityInitializerBuilder,
    targets: Vec<IncidentTarget>,
}

impl IncidentBuilder {
    #[must_use]
    fn new(id: u8, name: &str, description: &str, base_effect: IncidentBaseEffect) -> Self {
        Self {
            id,
            name: name.to_string(),
            description: description.to_string(),
            base_effect,
            builder: AbilityInitializerBuilder::new(),
            targets: Vec::new(),
            protection_advance: None,
            protection_special_advance: None,
            action_card: None,
        }
    }

    #[must_use]
    pub fn build(self) -> Incident {
        Self::new_incident(match self.base_effect {
            IncidentBaseEffect::None => self,
            IncidentBaseEffect::BarbariansSpawn => barbarians_spawn(self),
            IncidentBaseEffect::BarbariansMove => barbarians_move(self),
            IncidentBaseEffect::PiratesSpawnAndRaid => pirates_spawn_and_raid(self),
            IncidentBaseEffect::ExhaustedLand => exhausted_land(self),
            IncidentBaseEffect::GoldDeposits => gold_deposits(self),
        })
    }

    fn new_incident(builder: IncidentBuilder) -> Incident {
        Incident {
            id: builder.id,
            name: builder.name,
            description: builder.description,
            base_effect: builder.base_effect,
            targets: builder.targets,
            listeners: builder.builder.build(),
            protection_advance: builder.protection_advance,
            protection_special_advance: builder.protection_special_advance,
            action_card: builder.action_card,
        }
    }

    #[must_use]
    pub fn with_protection_advance(mut self, advance: Advance) -> Self {
        self.protection_advance = Some(advance);
        self
    }

    #[must_use]
    pub fn with_protection_special_advance(mut self, advance: SpecialAdvance) -> Self {
        self.protection_special_advance = Some(advance);
        self
    }

    #[must_use]
    pub fn with_action_card(mut self, action_card: ActionCard) -> Self {
        self.action_card = Some(action_card);
        self
    }

    #[must_use]
    pub fn add_simple_incident_listener<F>(
        mut self,
        role: IncidentTarget,
        priority: i32,
        listener: F,
    ) -> Self
    where
        F: Fn(&mut Game, &EventPlayer, &mut IncidentInfo) + 'static + Clone + Sync + Send,
    {
        let f = self.new_filter(role, priority);
        self.add_simple_persistent_event_listener(
            |event| &mut event.incident,
            priority,
            move |game, p, i| {
                if f.is_active(game, i, p.index) {
                    listener(game, p, i);
                }
            },
        )
    }

    #[must_use]
    pub(crate) fn add_incident_position_request(
        mut self,
        role: IncidentTarget,
        priority: i32,
        request: impl Fn(&mut Game, &EventPlayer, &mut IncidentInfo) -> Option<PositionRequest>
        + 'static
        + Clone
        + Sync
        + Send,
        gain_reward: impl Fn(&mut Game, &SelectedMultiChoice<Vec<Position>>, &mut IncidentInfo)
        + 'static
        + Clone
        + Sync
        + Send,
    ) -> Self {
        let f = self.new_filter(role, priority);
        self.add_position_request(
            |event| &mut event.incident,
            priority,
            move |game, p, i| {
                if f.is_active(game, i, p.index) {
                    request(game, p, i)
                } else {
                    None
                }
            },
            move |game, s, i| {
                gain_reward(game, s, i);
            },
        )
    }

    #[must_use]
    pub(crate) fn add_incident_units_request(
        mut self,
        role: IncidentTarget,
        priority: i32,
        request: impl Fn(&mut Game, &EventPlayer, &mut IncidentInfo) -> Option<UnitsRequest>
        + 'static
        + Clone
        + Sync
        + Send,
        gain_reward: impl Fn(&mut Game, &SelectedMultiChoice<Vec<u32>>, &mut IncidentInfo)
        + 'static
        + Clone
        + Sync
        + Send,
    ) -> Self {
        let f = self.new_filter(role, priority);
        self.add_units_request(
            |event| &mut event.incident,
            priority,
            move |game, p, i| {
                if f.is_active(game, i, p.index) {
                    request(game, p, i)
                } else {
                    None
                }
            },
            move |game, s, i| {
                gain_reward(game, s, i);
            },
        )
    }

    #[must_use]
    pub(crate) fn add_incident_structures_request(
        mut self,
        role: IncidentTarget,
        priority: i32,
        request: impl Fn(&mut Game, &EventPlayer, &IncidentInfo) -> Option<StructuresRequest>
        + 'static
        + Clone
        + Sync
        + Send,
        structures_selected: impl Fn(
            &mut Game,
            &SelectedMultiChoice<Vec<SelectedStructure>>,
            &mut IncidentInfo,
        )
        + 'static
        + Clone
        + Sync
        + Send,
    ) -> Self {
        let f = self.new_filter(role, priority);
        self.add_structures_request(
            |event| &mut event.incident,
            priority,
            move |game, p, i| {
                if f.is_active(game, i, p.index) {
                    request(game, p, i)
                } else {
                    None
                }
            },
            move |game, s, i| {
                structures_selected(game, s, i);
            },
        )
    }

    #[must_use]
    pub(crate) fn add_incident_resource_request(
        mut self,
        role: IncidentTarget,
        priority: i32,
        request: impl Fn(&mut Game, &EventPlayer, &IncidentInfo) -> Option<ResourceRewardRequest>
        + 'static
        + Clone
        + Sync
        + Send,
    ) -> Self {
        let f = self.new_filter(role, priority);
        self.add_resource_request(
            |event| &mut event.incident,
            priority,
            move |game, p, i| {
                if f.is_active(game, i, p.index) {
                    request(game, p, i)
                } else {
                    None
                }
            },
        )
    }

    fn new_filter(&mut self, role: IncidentTarget, priority: i32) -> IncidentFilter {
        if priority < BASE_EFFECT_PRIORITY && !self.targets.contains(&role) {
            self.targets.push(role);
        }
        IncidentFilter::new(
            role,
            priority,
            self.protection_advance,
            self.protection_special_advance,
        )
    }

    #[must_use]
    pub(crate) fn add_incident_payment_request(
        mut self,
        role: IncidentTarget,
        priority: i32,
        request: impl Fn(&mut Game, &EventPlayer, &mut IncidentInfo) -> Option<Vec<PaymentRequest>>
        + 'static
        + Clone
        + Sync
        + Send,
        gain_reward: impl Fn(&mut Game, &SelectedWithoutChoices<Vec<ResourcePile>>, &mut IncidentInfo)
        + 'static
        + Clone
        + Sync
        + Send,
    ) -> Self {
        let f = self.new_filter(role, priority);
        self.add_payment_request_listener(
            |event| &mut event.incident,
            priority,
            move |game, p, i| {
                if f.is_active(game, i, p.index) {
                    request(game, p, i)
                } else {
                    None
                }
            },
            move |game, s, i| {
                gain_reward(game, s, i);
            },
        )
    }

    #[must_use]
    pub(crate) fn add_incident_hand_card_request(
        mut self,
        role: IncidentTarget,
        priority: i32,
        request: impl Fn(&mut Game, &EventPlayer, &IncidentInfo) -> Option<HandCardsRequest>
        + 'static
        + Clone
        + Sync
        + Send,
        cards_selected: impl Fn(&mut Game, &SelectedMultiChoice<Vec<HandCard>>, &mut IncidentInfo)
        + 'static
        + Clone
        + Sync
        + Send,
    ) -> Self {
        let f = self.new_filter(role, priority);
        self.add_hand_card_request(
            |event| &mut event.incident,
            priority,
            move |game, p, i| {
                if f.is_active(game, i, p.index) {
                    request(game, p, i)
                } else {
                    None
                }
            },
            move |game, s, i| {
                cards_selected(game, s, i);
            },
        )
    }

    #[must_use]
    pub(crate) fn add_incident_player_request(
        mut self,
        target: IncidentTarget,
        description: &str,
        player_pred: impl Fn(&Player, &Game, &IncidentInfo) -> bool + 'static + Clone + Sync + Send,
        priority: i32,
        gain_reward: impl Fn(&mut Game, &SelectedSingleChoice<usize>, &mut IncidentInfo)
        + 'static
        + Clone
        + Sync
        + Send,
    ) -> Self {
        let f = self.new_filter(target, priority);
        let d = description.to_string();
        self.add_player_request(
            |event| &mut event.incident,
            priority,
            move |game, player, i| {
                if f.is_active(game, i, player.index) {
                    let choices = game
                        .players
                        .iter()
                        .filter(|p| {
                            p.is_human() && p.index != player.index && player_pred(p, game, i)
                        })
                        .map(|p| p.index)
                        .collect_vec();

                    if choices.is_empty() {
                        None
                    } else {
                        Some(PlayerRequest::new(choices, &d))
                    }
                } else {
                    None
                }
            },
            move |game, s, i| {
                gain_reward(game, s, i);
            },
        )
    }

    pub(crate) fn add_decrease_mood(
        self,
        target: IncidentTarget,
        mood_modifier: MoodModifier,
        cities: impl Fn(&Player, &Game, &IncidentInfo) -> DecreaseMood + 'static + Clone + Sync + Send,
    ) -> Self {
        let cities2 = cities.clone();
        self.add_myths_payment(target, mood_modifier, move |g, p, i| cities(p, g, i).needed)
            .decrease_mood(target, mood_modifier, cities2)
    }

    pub(crate) fn add_myths_payment(
        self,
        target: IncidentTarget,
        mood_modifier: MoodModifier,
        amount: impl Fn(&Game, &Player, &IncidentInfo) -> u8 + 'static + Clone + Sync + Send,
    ) -> Self {
        self.add_incident_payment_request(
            target,
            10,
            move |game, player, i| {
                let p = player.get(game);
                if p.can_use_advance(Advance::Myths) {
                    let needed = amount(game, p, i);
                    if needed == 0 {
                        return None;
                    }
                    let mut options = player
                        .with_origin(EventOrigin::Advance(Advance::Myths))
                        .payment_options()
                        .sum(p, needed, &[ResourceType::MoodTokens]);
                    options
                        .conversions
                        .push(PaymentConversion::resource_options(
                            vec![ResourcePile::mood_tokens(1)],
                            ResourcePile::empty(),
                            PaymentConversionType::MayOverpay(needed),
                        ));

                    let action = match mood_modifier {
                        MoodModifier::Decrease => "mood loss",
                        MoodModifier::MakeAngry => "becoming Angry",
                    };

                    // mandatory - but may be 0
                    Some(vec![PaymentRequest::mandatory(
                        options,
                        &if needed == 1 {
                            format!("Pay 1 mood token to protect your affected city from {action}, or pay nothing")
                        } else {
                            format!("Pay up to {needed} mood tokens: 1 per city you protect from {action}, or pay nothing")
                        },
                    )])
                } else {
                    None
                }
            },
            move |game, s, i| {
                let pile = &s.choice[0];
                i.player.myths_payment = pile.amount();
                s.player()
                    .with_origin(EventOrigin::Advance(Advance::Myths))
                    .log(game, "Avoid mood change");
            },
        )
    }

    fn decrease_mood(
        self,
        target: IncidentTarget,
        mood_modifier: MoodModifier,
        cities: impl Fn(&Player, &Game, &IncidentInfo) -> DecreaseMood + 'static + Clone + Sync + Send,
    ) -> Self {
        self.add_incident_position_request(
            target,
            9,
            move |game, p, i| {
                let d = cities(p.get(game), game, i);
                let mut needed = d.needed;
                needed -= i.player.myths_payment;

                let action = match mood_modifier {
                    MoodModifier::Decrease => "decrease the mood",
                    MoodModifier::MakeAngry => "make Angry",
                };

                let needed1 = needed..=needed;
                let description = &format!("Select a city to {action}");
                Some(PositionRequest::new(d.choices, needed1, description))
            },
            move |game, s, _| {
                decrease_mod_and_log(game, s, mood_modifier);
            },
        )
    }
}

impl AbilityInitializerSetup for IncidentBuilder {
    fn builder(&mut self) -> &mut AbilityInitializerBuilder {
        &mut self.builder
    }

    fn get_key(&self) -> EventOrigin {
        EventOrigin::Incident(self.id)
    }

    fn name(&self) -> String {
        self.name.clone()
    }

    fn description(&self) -> String {
        self.description.clone()
    }
}

pub(crate) fn trigger_incident(game: &mut Game, player_index: usize, origin: EventOrigin) {
    // Once per new event, not when a pending incident resumes. This also covers
    // drawing from the discard pile through the Great Mausoleum.
    crate::content::incidents::famine::expire_pestilence(game, player_index);
    if game
        .player(player_index)
        .wonders_owned
        .contains(Wonder::GreatMausoleum)
        || game
            .player(player_index)
            .special_advances
            .contains(crate::special_advance::SpecialAdvance::StarCatalogues)
    {
        on_choose_incident(
            game,
            player_index,
            IncidentInfo::new(0, player_index, origin),
        );
    } else {
        let info = IncidentInfo::new(
            draw_and_discard_incident_card_from_pile(
                game,
                &EventPlayer::new(player_index, origin.clone()),
            ),
            player_index,
            origin,
        );
        on_trigger_incident(game, info);
    }
}

pub(crate) fn on_choose_incident(game: &mut Game, player_index: usize, info: IncidentInfo) {
    if let Some(mut info) = game.trigger_persistent_event(
        &[player_index],
        |events| &mut events.choose_incident,
        info,
        PersistentEventType::ChooseIncident,
    ) {
        if info.incident_id == 0 {
            info.incident_id = draw_and_discard_incident_card_from_pile(
                game,
                &EventPlayer::new(player_index, info.cause.clone()),
            );
        }
        on_trigger_incident(game, info);
    }
}

pub(crate) fn on_trigger_incident(game: &mut Game, mut info: IncidentInfo) {
    loop {
        let log: Option<ActionLogItem> = play_base_effect(&info).then_some(ActionLogItem::new(
            info.active_player,
            ActionLogEntry::message(format!(
                "triggers the event {}",
                game.cache.get_incident(info.incident_id).name
            )),
            info.cause.clone(),
            vec![],
        ));
        info = match trigger_persistent_event_with_listener(
            game,
            &game.human_players_sorted(info.active_player),
            |events| &mut events.incident,
            &game.cache.get_incident(info.incident_id).listeners.clone(),
            info,
            PersistentEventType::Incident,
            TriggerPersistentEventParams {
                log,
                next_player: |i| i.player = IncidentPlayerInfo::new(),
                ..Default::default()
            },
        ) {
            Some(p) => p,
            None => return,
        };

        if !game
            .events
            .iter()
            .any(|e| matches!(e.event_type, PersistentEventType::Incident(_)))
        {
            if info.replaced_by_sacrifice {
                let id = draw_and_discard_incident_card_from_pile(
                    game,
                    &EventPlayer::new(info.active_player, info.cause.clone()),
                );
                info = IncidentInfo::new(id, info.active_player, info.cause.clone());
                continue;
            }
            if passed_to_player(game, &mut info) {
                continue;
            }
            break;
        }
    }
}

/// Snapshot only knowledge available before the action, not Calendar newly
/// unlocked by that action. A later/replacement incident is not the top card
/// the player could have inspected before starting the current incident.
pub(crate) fn calendar_undo_candidate(game: &Game, player: usize) -> Option<u8> {
    if game.state != crate::game::GameState::Playing
        || player != game.current_player_index
        || !game
            .player(player)
            .has_special_advance(SpecialAdvance::Calendar)
        || game.events.iter().any(|event| match &event.event_type {
            PersistentEventType::Incident(_) => true,
            // A wonder may defer the draw to a response whose immediate origin
            // is the wonder, but Calendar was still acquired by this incident's
            // triggering research and could not preview it beforehand.
            PersistentEventType::ChooseIncident(info) => {
                info.cause == EventOrigin::Advance(Advance::Astronomy)
            }
            PersistentEventType::Advance(info) => info.advance == Advance::Astronomy,
            _ => false,
        })
    {
        return None;
    }
    // Replenishment is a new random draw, not an already available top card.
    game.incidents_left.first().copied()
}

pub(crate) fn draw_and_discard_incident_card_from_pile(
    game: &mut Game,
    player: &EventPlayer,
) -> u8 {
    let calendar_known = game.calendar_incident_undo.is_some()
        && game.calendar_incident_undo.as_ref() == game.incidents_left.first()
        && player.index == game.current_player_index
        // Astronomy can leave a ChooseIncident prompt before drawing, so the
        // action-start ownership check alone is not enough in that case.
        && player.origin != EventOrigin::Advance(Advance::Astronomy);
    let id = if calendar_known {
        game.calendar_incident_undo = None;
        // This is equivalent to peeking immediately before the triggering
        // action, never to erasing a lock from dice, another card or a player.
        let floor = if crate::calendar_knowledge::known(game, player.index).is_some() {
            game.undo_limit
        } else {
            game.log_index.saturating_sub(1)
        };
        game.undo_limit = game.undo_limit.max(floor);
        for action in crate::log::current_turn_log_mut(game)
            .actions
            .iter_mut()
            .take(floor)
        {
            action.undo.clear();
        }
        // The incident itself disclosed this card too. Keep that identity across
        // Undo, without disclosing the replacement now at the top.
        crate::calendar_knowledge::remember(game, player.index);
        game.incidents_left.remove(0)
    } else {
        draw_card_from_pile(
            game,
            player,
            "Events",
            |g| &mut g.incidents_left,
            |g| {
                g.cache
                    .get_incidents()
                    .iter()
                    .filter(|i| {
                        !g.action_cards_discarded
                            .contains(&(i.id + GREAT_PERSON_OFFSET))
                    })
                    .map(|i| i.id)
                    .collect_vec()
            },
            |p| {
                p.action_cards
                    .iter()
                    .filter_map(|a| {
                        if *a >= GREAT_PERSON_OFFSET {
                            Some(a - GREAT_PERSON_OFFSET)
                        } else {
                            None
                        }
                    })
                    .collect()
            },
        )
        .expect("incident should exist")
    };

    discard_card(|g| &mut g.incidents_discarded, id, player.index, game);
    id
}

pub(crate) fn play_base_effect(i: &IncidentInfo) -> bool {
    i.passed.is_none()
}

fn passed_to_player(game: &mut Game, i: &mut IncidentInfo) -> bool {
    if let Some(PassedIncident::NewPlayer(p)) = i.passed {
        game.log(
            i.active_player,
            &i.origin(),
            &format!("Pass the event to {}", game.player_name(p)),
        );
        i.passed = Some(PassedIncident::AlreadyPassed);
        i.active_player = p;
        return true;
    }
    false
}

#[must_use]
pub fn is_active(
    protection_advance: &Option<Advance>,
    protection_special_advance: &Option<SpecialAdvance>,
    priority: i32,
    game: &Game,
    i: &IncidentInfo,
    role: IncidentTarget,
    player: usize,
) -> bool {
    // Claiming a Great Person ends the card offer, not the icon's effects on
    // later players. A sacrificed/replaced event still cancels its icon too.
    let mut base_info;
    let i = if priority >= BASE_EFFECT_PRIORITY
        && i.consumed
        && i.selected_player.is_some()
        && !i.replaced_by_sacrifice
    {
        base_info = i.clone();
        base_info.consumed = false;
        &base_info
    } else {
        i
    };
    if !i.is_active_ignoring_protection(role, player) {
        return false;
    }
    if priority >= BASE_EFFECT_PRIORITY {
        return play_base_effect(i);
    }
    // protection advance does not protect against base effects
    if let Some(advance) = protection_advance
        && game.player(player).can_use_advance(*advance)
    {
        return false;
    }
    if let Some(advance) = protection_special_advance
        && game.player(player).has_special_advance(*advance)
    {
        return false;
    }
    true
}

#[must_use]
fn exhausted_land(builder: IncidentBuilder) -> IncidentBuilder {
    builder.add_incident_position_request(
        IncidentTarget::ActivePlayer,
        BASE_EFFECT_PRIORITY,
        |game, p, _incident| {
            let p = game.player(p.index);
            let positions = p
                .cities
                .iter()
                .flat_map(|c| c.position.neighbors())
                .filter(|pos| {
                    game.try_get_any_city(*pos).is_none()
                        && !units_present(game, *pos)
                        && game.map.get(*pos).is_some_and(is_valid_city_terrain)
                })
                .collect_vec();
            let needed = 1..=1;
            Some(PositionRequest::new(
                positions,
                needed,
                "Select a land position to exhaust",
            ))
        },
        |game, s, _| {
            let pos = s.choice[0];
            s.log(game, &format!("Exhausted the land in position {pos}",));
            let t = game.map.tiles.get_mut(&pos).expect("tile should exist");
            *t = Terrain::Exhausted(Box::new(t.clone()));
        },
    )
}

fn gold_deposits(b: IncidentBuilder) -> IncidentBuilder {
    b.add_simple_incident_listener(
        IncidentTarget::ActivePlayer,
        BASE_EFFECT_PRIORITY,
        |game, p, _incident| {
            p.with_origin(EventOrigin::Ability("Gold deposits".to_string()))
                .gain_resources(game, ResourcePile::gold(2));
        },
    )
}

pub(crate) fn decrease_mod_and_log(
    game: &mut Game,
    s: &SelectedMultiChoice<Vec<Position>>,
    mood_modifier: MoodModifier,
) {
    for &pos in &s.choice {
        match mood_modifier {
            MoodModifier::Decrease => decrease_city_mood(game, pos, &s.origin),
            MoodModifier::MakeAngry => set_city_mood(game, pos, &s.origin, MoodState::Angry),
        }
    }
}

fn units_present(game: &Game, pos: Position) -> bool {
    game.players
        .iter()
        .any(|p| p.units.iter().any(|u| u.position == pos))
}
