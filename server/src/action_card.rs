use crate::ability_initializer::{
    AbilityInitializerBuilder, AbilityInitializerSetup, AbilityListeners,
};
use crate::action_cost::{ActionCost, ActionCostBuilder, ActionCostOncePerTurn};
use crate::advance::Advance;
use crate::card::{
    HandCard, HandCardLocation, discard_card, draw_card_from_pile, log_card_transfer,
};
use crate::combat_stats::CombatStats;
use crate::content::persistent_events::{
    PersistentEventType, TriggerPersistentEventParams, trigger_persistent_event_with_listener,
};
use crate::content::tactics_cards::TacticsCardFactory;
use crate::events::{EventOrigin, EventPlayer};
use crate::game::Game;
use crate::log::{current_turn_log_mut, current_turn_log_without_redo};
use crate::player::Player;
use crate::position::Position;
use crate::tactics_card::TacticsCard;
use crate::utils::remove_element_by;
use crate::wonder::Wonder;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub type CanPlayCard = Arc<dyn Fn(&Game, &Player, &ActionCardInfo) -> bool + Sync + Send>;
pub type CombatRequirement = Arc<dyn Fn(&CombatStats, &Player) -> bool + Sync + Send>;

#[derive(PartialEq, Eq, Copy, Clone)]
pub enum CivilCardTarget {
    ActivePlayer,
    AllPlayers,
}

#[derive(Clone)]
pub struct CivilCard {
    pub name: String,
    pub description: String,
    pub can_play: CanPlayCard,
    pub listeners: AbilityListeners,
    pub action_type: ActionCost,
    pub combat_requirement: Option<CombatRequirement>,
    pub(crate) target: CivilCardTarget,
    pub(crate) target_choices: Option<
        Arc<
            dyn Fn(&Game, usize) -> Option<crate::content::persistent_events::PlayerRequest>
                + Send
                + Sync,
        >,
    >,
}

#[derive(Clone)]
pub struct ActionCard {
    pub id: u8,
    pub civil_card: CivilCard,
    pub tactics_card: Option<TacticsCard>,
    pub public: bool,
}

impl ActionCard {
    #[must_use]
    fn new(id: u8, civil_card: CivilCard, tactics_card: Option<TacticsCard>, public: bool) -> Self {
        Self {
            id,
            civil_card,
            tactics_card,
            public,
        }
    }

    #[must_use]
    pub(crate) fn builder<F>(
        id: u8,
        name: &str,
        description: &str,
        cost: impl Fn(ActionCostBuilder) -> ActionCostOncePerTurn + Send + Sync + 'static,
        can_play: F,
    ) -> ActionCardBuilder
    where
        F: Fn(&Game, &Player, &ActionCardInfo) -> bool + 'static + Sync + Send,
    {
        ActionCardBuilder {
            id,
            name: name.to_string(),
            description: description.to_string(),
            can_play: Arc::new(can_play),
            combat_requirement: None,
            builder: AbilityInitializerBuilder::new(),
            tactics_card: None,
            action_cost: cost(ActionCostBuilder::new(None)).cost,
            target: CivilCardTarget::ActivePlayer,
            target_choices: None,
            public: false,
        }
    }

    #[must_use]
    pub fn name(&self) -> String {
        if let Some(tactics_card) = &self.tactics_card {
            format!("{}/{}", self.civil_card.name, tactics_card.name)
        } else {
            self.civil_card.name.clone()
        }
    }
}

pub struct ActionCardBuilder {
    id: u8,
    name: String,
    description: String,
    action_cost: ActionCost,
    can_play: CanPlayCard,
    combat_requirement: Option<CombatRequirement>,
    public: bool,
    tactics_card: Option<TacticsCard>,
    builder: AbilityInitializerBuilder,
    target: CivilCardTarget,
    target_choices: Option<
        Arc<
            dyn Fn(&Game, usize) -> Option<crate::content::persistent_events::PlayerRequest>
                + Send
                + Sync,
        >,
    >,
}

impl ActionCardBuilder {
    /// Announce a target before Subterfuge resolves, then reuse it in the card's effect.
    pub(crate) fn add_target_player_request(
        mut self,
        priority: i32,
        request: impl Fn(
            &mut Game,
            &EventPlayer,
            &mut ActionCardInfo,
        ) -> Option<crate::content::persistent_events::PlayerRequest>
        + Clone
        + Send
        + Sync
        + 'static,
        apply: impl Fn(
            &mut Game,
            &crate::ability_initializer::SelectedSingleChoice<usize>,
            &mut ActionCardInfo,
        ) + Clone
        + Send
        + Sync
        + 'static,
    ) -> Self {
        let id = self.id;
        let preview = request.clone();
        let target = self.target;
        self.target_choices = Some(Arc::new(move |game, player| {
            let mut game = game.clone();
            let p = EventPlayer::new(player, EventOrigin::CivilCard(id));
            let mut info = ActionCardInfo::new(
                id,
                None,
                (target == CivilCardTarget::AllPlayers).then_some(player),
            );
            preview(&mut game, &p, &mut info)
        }));
        self.add_player_request(
            |e| &mut e.play_action_card,
            priority,
            move |game, p, info| {
                let mut choices = request(game, p, info)?;
                if let Some(value) = p.get_mut(game).event_info.remove("Announced card target") {
                    let (card, target): (u8, usize) = serde_json::from_str(&value).unwrap();
                    if card == info.id && choices.choices.contains(&target) {
                        choices.choices = vec![target];
                    }
                }
                Some(choices)
            },
            apply,
        )
    }

    #[must_use]
    pub fn public(mut self, public: bool) -> Self {
        self.public = public;
        self
    }

    #[must_use]
    pub fn tactics_card(mut self, tactics_card: TacticsCardFactory) -> Self {
        self.tactics_card = Some(tactics_card(self.id));
        self
    }

    #[must_use]
    pub fn combat_requirement(mut self, requirement: CombatRequirement) -> Self {
        self.combat_requirement = Some(requirement);
        self
    }

    #[must_use]
    pub fn target(mut self, target: CivilCardTarget) -> Self {
        self.target = target;
        self
    }

    #[must_use]
    pub fn build(self) -> ActionCard {
        ActionCard::new(
            self.id,
            CivilCard {
                name: self.name,
                description: self.description,
                can_play: self.can_play,
                combat_requirement: self.combat_requirement,
                listeners: self.builder.build(),
                action_type: self.action_cost,
                target: self.target,
                target_choices: self.target_choices,
            },
            self.tactics_card,
            self.public,
        )
    }
}

impl AbilityInitializerSetup for ActionCardBuilder {
    fn builder(&mut self) -> &mut AbilityInitializerBuilder {
        &mut self.builder
    }

    fn get_key(&self) -> EventOrigin {
        EventOrigin::CivilCard(self.id)
    }

    fn name(&self) -> String {
        self.name.clone()
    }

    fn description(&self) -> String {
        self.description.clone()
    }
}

pub(crate) fn play_action_card(game: &mut Game, player_index: usize, id: u8) {
    let card = game.cache.get_civil_card(id).clone();

    let mut satisfying_action: Option<usize> = None;
    let civil_card_target = card.target;
    if let Some(r) = &card.combat_requirement
        && let Some(action_log_index) = combat_requirement_met(game, player_index, id, r)
    {
        satisfying_action = Some(action_log_index);
        current_turn_log_mut(game).actions[action_log_index]
            .combat_stats
            .as_mut()
            .expect("combat stats")
            .claimed_action_cards
            .push(id);
    }
    let mut info = ActionCardInfo::new(
        id,
        satisfying_action,
        (civil_card_target == CivilCardTarget::AllPlayers).then_some(player_index),
    );
    if matches!(id, 33 | 34) {
        info.synergy_ship_construction =
            Some(crate::content::action_cards::synergies::uses_ship_construction_eligibility(game));
    }
    on_play_action_card(game, player_index, info);
}

pub(crate) fn on_play_action_card(game: &mut Game, player_index: usize, i: ActionCardInfo) {
    let players = match &game.cache.get_civil_card(i.id).target {
        CivilCardTarget::ActivePlayer => vec![player_index],
        CivilCardTarget::AllPlayers => game.human_players_sorted(player_index),
    };

    let _ = trigger_persistent_event_with_listener(
        game,
        &players,
        |e| &mut e.play_action_card,
        &game.cache.get_civil_card(i.id).listeners.clone(),
        i,
        PersistentEventType::ActionCard,
        TriggerPersistentEventParams::default(),
    );
}

pub(crate) fn gain_action_card_from_pile(game: &mut Game, player: &EventPlayer) {
    let controller = crate::content::civilizations::celts::delegated_player(game, player.index);
    if controller != player.index {
        let p = EventPlayer::new(controller, player.origin.clone());
        return gain_action_card_from_pile(game, &p);
    }
    if player
        .get(game)
        .wonders_owned
        .contains(Wonder::GreatMausoleum)
    {
        player.get_mut(game).great_mausoleum_action_cards += 1;
    } else {
        do_gain_action_card_from_pile(game, player);
    }
}

pub(crate) fn do_gain_action_card_from_pile(game: &mut Game, player: &EventPlayer) {
    if let Some(c) = draw_action_card_from_pile(game, player) {
        gain_action_card(game, player, c, HandCardLocation::DrawPile);
    }
}

fn draw_action_card_from_pile(game: &mut Game, player: &EventPlayer) -> Option<u8> {
    draw_card_from_pile(
        game,
        player,
        "Action Card",
        |g| &mut g.action_cards_left,
        |g| g.cache.get_action_cards().iter().map(|c| c.id).collect(),
        |p| p.action_cards.clone(),
    )
}

pub(crate) fn gain_action_card(
    game: &mut Game,
    player: &EventPlayer,
    action_card: u8,
    from: HandCardLocation,
) {
    let controller = crate::content::civilizations::celts::delegated_player(game, player.index);
    if controller != player.index {
        let p = EventPlayer::new(controller, player.origin.clone());
        return gain_action_card(game, &p, action_card, from);
    }
    player.get_mut(game).action_cards.push(action_card);
    log_card_transfer(
        game,
        &HandCard::ActionCard(action_card),
        from,
        HandCardLocation::Hand(player.index),
        &player.origin,
    );
}

pub(crate) fn discard_action_card(
    game: &mut Game,
    player: usize,
    card: u8,
    origin: &EventOrigin,
    to: HandCardLocation,
) {
    let card = remove_element_by(&mut game.player_mut(player).action_cards, |&id| id == card)
        .unwrap_or_else(|| panic!("action card not found {card}"));
    if crate::content::incidents::great_persons::uses_event_discard(game)
        && let Some(incident) =
            crate::content::incidents::great_persons::incident_for_card(game, card)
    {
        discard_card(|g| &mut g.incidents_discarded, incident, player, game);
    } else {
        discard_card(|g| &mut g.action_cards_discarded, card, player, game);
    }
    log_card_transfer(
        game,
        &HandCard::ActionCard(card),
        HandCardLocation::Hand(player),
        to,
        origin,
    );
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct ActionCardInfo {
    pub id: u8,
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected_position: Option<Position>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected_advance: Option<Advance>,
    /// Freeze Synergies first-choice rules when the card is played, even across a live load.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub synergy_ship_construction: Option<bool>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub selected_positions: Vec<Position>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub moved_units: Vec<u32>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected_player: Option<usize>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub answer: Option<bool>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub satisfying_action: Option<usize>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_player: Option<usize>, // only set when all players are playing the action card
}

impl ActionCardInfo {
    #[must_use]
    pub fn new(id: u8, satisfying_action: Option<usize>, active_player: Option<usize>) -> Self {
        Self {
            id,
            selected_position: None,
            selected_positions: Vec::new(),
            moved_units: Vec::new(),
            selected_player: None,
            selected_advance: None,
            synergy_ship_construction: None,
            answer: None,
            satisfying_action,
            active_player,
        }
    }
}

#[must_use]
pub fn combat_requirement_met(
    game: &Game,
    player: usize,
    action_card_id: u8,
    requirement: &CombatRequirement,
) -> Option<usize> {
    let sister_card = if action_card_id.is_multiple_of(2) {
        action_card_id - 1
    } else {
        action_card_id + 1
    };

    current_turn_log_without_redo(game)
        .actions
        .iter()
        .position(|a| {
            if let Some(stats) = &a.combat_stats
                && (stats.attacker.player == player || stats.defender.player == player)
                && requirement(stats, game.player(player))
                && !stats.claimed_action_cards.contains(&sister_card)
            {
                return true;
            }
            false
        })
}

pub(crate) fn can_play_civil_card(game: &Game, p: &Player, id: u8) -> Result<(), String> {
    if !p.action_cards.contains(&id) {
        return Err("Action card not available".to_string());
    }

    if id
        == crate::content::incidents::great_diplomat::DIPLOMAT_ID
            + crate::content::incidents::great_persons::GREAT_PERSON_OFFSET
        && game.context != crate::game::GameContext::Replay
    {
        return Err("Custom action cannot be played".into());
    }
    let civil_card = game.cache.get_civil_card(id);
    let mut satisfying_action: Option<usize> = None;
    if let Some(r) = &civil_card.combat_requirement {
        if let Some(action_log_index) = combat_requirement_met(game, p.index, id, r) {
            satisfying_action = Some(action_log_index);
        } else {
            return Err("Requirement not met".to_string());
        }
    }
    // Shogunate can start an action-cost card at zero actions. Its normal action
    // allowance must also be visible to prerequisites for follow-up actions.
    let mut preview;
    let eligibility_game = if game.actions_left == 0
        && !civil_card.action_type.free
        && crate::content::civilizations::japan::shogunate_available(p)
    {
        preview = game.clone();
        preview.actions_left = 1;
        &preview
    } else {
        game
    };
    if !(civil_card.can_play)(
        eligibility_game,
        p,
        &ActionCardInfo::new(id, satisfying_action, None),
    ) {
        return Err("Cannot play action card".to_string());
    }
    Ok(())
}
