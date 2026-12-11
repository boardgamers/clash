use crate::ability_initializer::{AbilityInitializerBuilder, AbilityListeners};
use crate::action::pay_action;
use crate::advance::Advance;
use crate::card::{HandCard, HandCardLocation, draw_card_from_pile, log_card_transfer};
use crate::city::{City, MoodState, activate_city};
use crate::construct::can_construct_anything;
use crate::consts::WONDER_VICTORY_POINTS;
use crate::content::ability::Ability;
use crate::content::effects::PermanentEffect;
use crate::content::persistent_events::{PaymentRequest, PersistentEventType, PositionRequest};
use crate::events::{EventOrigin, EventPlayer};
use crate::log::{ActionLogBalance, add_start_turn_action_if_needed};
use crate::payment::PaymentOptions;
use crate::player::{CostTrigger, Player};
use crate::player_events::CostInfo;
use crate::resource_pile::ResourcePile;
use crate::structure::{Structure, log_structure};
use crate::utils::remove_element;
use crate::{ability_initializer::AbilityInitializerSetup, game::Game, position::Position};
use enumset::EnumSetType;
use itertools::Itertools;
use serde::{Deserialize, Serialize};
use std::fmt::Display;
use std::sync::Arc;

const DRAW_REPLACEMENT_WONDER: &str = "draw_replacement_wonder";

type PlacementChecker = Arc<dyn Fn(Position, &Game) -> bool + Sync + Send>;

#[derive(EnumSetType, Serialize, Deserialize, Debug, Ord, PartialOrd, Hash)]
pub enum Wonder {
    Colosseum = 0,
    Pyramids,
    GreatGardens,
    GreatLibrary,
    GreatLighthouse,
    GreatMausoleum,
    GreatStatue,
    GreatWall,
    Hidden,
}

impl Wonder {
    #[must_use]
    pub fn info<'a>(&self, game: &'a Game) -> &'a WonderInfo {
        game.cache.get_wonder(*self)
    }

    #[must_use]
    pub fn id(&self) -> String {
        format!("{self:?}")
    }

    #[must_use]
    pub fn name(&self) -> String {
        self.to_string()
    }
}

impl Display for Wonder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Wonder::Colosseum => write!(f, "Great Arena"),
            Wonder::Pyramids => write!(f, "Great Pyramid"),
            Wonder::GreatGardens => write!(f, "Great Gardens"),
            Wonder::GreatLibrary => write!(f, "Great Library"),
            Wonder::GreatLighthouse => write!(f, "Great Lighthouse"),
            Wonder::GreatMausoleum => write!(f, "Great Mausoleum"),
            Wonder::GreatStatue => write!(f, "Great Statue"),
            Wonder::GreatWall => write!(f, "Great Wall"),
            Wonder::Hidden => write!(f, "Hidden"),
        }
    }
}

#[derive(Clone)]
pub struct WonderInfo {
    pub wonder: Wonder,
    pub description: String,
    pub cost: PaymentOptions,
    pub required_advance: Advance,
    pub placement_requirement: Option<PlacementChecker>,
    pub listeners: AbilityListeners,
    pub owned_victory_points: u8,
    pub built_victory_points: f32,
}

impl WonderInfo {
    #[must_use]
    pub fn builder(
        wonder: Wonder,
        description: &str,
        cost: ResourcePile,
        required_advance: Advance,
    ) -> WonderBuilder {
        WonderBuilder::new(
            wonder,
            description,
            PaymentOptions::fixed_resources(cost, EventOrigin::Wonder(wonder)),
            required_advance,
        )
    }

    #[must_use]
    pub fn name(&self) -> String {
        self.wonder.name()
    }
}

pub struct WonderBuilder {
    wonder: Wonder,
    description: String,
    cost: PaymentOptions,
    required_advance: Advance,
    placement_requirement: Option<PlacementChecker>,
    builder: AbilityInitializerBuilder,
    pub owned_victory_points: u8,
    pub built_victory_points: f32,
}

impl WonderBuilder {
    fn new(
        wonder: Wonder,
        description: &str,
        cost: PaymentOptions,
        required_advance: Advance,
    ) -> Self {
        Self {
            wonder,
            description: description.to_string(),
            cost,
            required_advance,
            placement_requirement: None,
            builder: AbilityInitializerBuilder::new(),
            built_victory_points: WONDER_VICTORY_POINTS as f32 / 2.0,
            owned_victory_points: WONDER_VICTORY_POINTS / 2,
        }
    }

    #[must_use]
    pub fn placement_requirement(mut self, placement_requirement: PlacementChecker) -> Self {
        self.placement_requirement = Some(placement_requirement);
        self
    }

    #[must_use]
    pub fn built_victory_points(mut self, points: f32) -> Self {
        self.built_victory_points = points;
        self
    }

    #[must_use]
    pub fn owned_victory_points(mut self, points: u8) -> Self {
        self.owned_victory_points = points;
        self
    }

    #[must_use]
    pub fn build(self) -> WonderInfo {
        WonderInfo {
            wonder: self.wonder,
            description: self.description,
            cost: self.cost,
            required_advance: self.required_advance,
            placement_requirement: self.placement_requirement,
            listeners: self.builder.build(),
            owned_victory_points: self.owned_victory_points,
            built_victory_points: self.built_victory_points,
        }
    }
}

impl AbilityInitializerSetup for WonderBuilder {
    fn builder(&mut self) -> &mut AbilityInitializerBuilder {
        &mut self.builder
    }

    fn get_key(&self) -> EventOrigin {
        EventOrigin::Wonder(self.wonder)
    }

    fn name(&self) -> String {
        self.wonder.name()
    }

    fn description(&self) -> String {
        self.description.clone()
    }
}

pub(crate) fn draw_wonder_card(game: &mut Game, player: &EventPlayer) {
    on_draw_wonder_card(
        game,
        player.index,
        DrawWonderCard {
            origin: player.origin.clone(),
            drawn: false,
        },
    );
}

pub(crate) fn on_draw_wonder_card(game: &mut Game, player_index: usize, draw: DrawWonderCard) {
    let _ = game.trigger_persistent_event(
        &[player_index],
        |e| &mut e.draw_wonder_card,
        draw,
        PersistentEventType::DrawWonderCard,
    );
}

pub(crate) fn draw_wonder_from_pile(game: &mut Game, player: &EventPlayer) -> Option<Wonder> {
    draw_card_from_pile(
        game,
        player,
        "Wonders",
        |game| &mut game.wonders_left,
        |_| Vec::new(),
        |_| vec![], // not used since wonders are not shuffled
    )
}

fn gain_wonder_card(game: &mut Game, player: &EventPlayer, wonder: Wonder, from: HandCardLocation) {
    player.get_mut(game).wonder_cards.push(wonder);
    log_card_transfer(
        game,
        &HandCard::Wonder(wonder),
        from,
        HandCardLocation::Hand(player.index),
        &player.origin,
    );
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct DrawWonderCard {
    pub origin: EventOrigin,
    pub drawn: bool,
}

pub(crate) fn draw_wonder_card_handler() -> Ability {
    Ability::builder("Draw Wonder Card", "Draw a wonder card")
        .add_bool_request(
            |e| &mut e.draw_wonder_card,
            0,
            |game, p, draw| {
                if draw.drawn {
                    return None;
                }

                let public_wonder = find_public_wonder(game);
                if let Some(public_wonder) = public_wonder {
                    Some(format!(
                        "Do you want to draw the public wonder card {}?",
                        public_wonder.name()
                    ))
                } else {
                    gain_wonder_from_pile(game, &p.with_origin(draw.origin.clone()));
                    None
                }
            },
            |game, s, draw| {
                if s.choice {
                    let name = *find_public_wonder(game).expect("public wonder card not found");
                    gain_wonder_card(game, &s.player(), name, HandCardLocation::Public);
                    remove_public_wonder(game);
                } else {
                    gain_wonder_from_pile(game, &s.player().with_origin(draw.origin.clone()));
                }
            },
        )
        .build()
}

pub(crate) fn force_draw_wonder_from_anywhere(
    game: &mut Game,
    player: &EventPlayer,
    wonder: Wonder,
) -> bool {
    if remove_element(&mut game.wonders_left, &wonder).is_some() {
        gain_specific_wonder(game, player, wonder, HandCardLocation::DrawPile);
        game.information_revealed();
        true
    } else if remove_element(&mut game.wonders_discarded, &wonder).is_some() {
        gain_specific_wonder(game, player, wonder, HandCardLocation::DiscardPile);
        true
    } else if find_public_wonder(game).is_some_and(|w| w == &wonder) {
        gain_specific_wonder(game, player, wonder, HandCardLocation::Public);
        remove_public_wonder(game);
        draw_public_wonder(game, player);
        true
    } else if let Some(last_player) = player_with_wonder_card(game, wonder) {
        gain_specific_wonder(
            game,
            player,
            wonder,
            HandCardLocation::RevealedHand(last_player),
        );

        let p = game.player_mut(last_player);
        remove_element(&mut p.wonder_cards, &wonder);
        p.event_info
            .insert(DRAW_REPLACEMENT_WONDER.to_string(), "true".to_string());
        if last_player != player.index {
            game.information_revealed();
        }
        true
    } else if game
        .players
        .iter()
        .any(|p| p.wonders_built.contains(&wonder))
    {
        false
    } else {
        // Old saves cannot recover destructions which predate destroyed_wonders.
        // Treat an unavailable expert wonder as an ordinary draw rather than panic.
        false
    }
}

fn gain_specific_wonder(
    game: &mut Game,
    player: &EventPlayer,
    wonder: Wonder,
    from: HandCardLocation,
) {
    gain_wonder_card(game, player, wonder, from);
}

fn player_with_wonder_card(game: &Game, wonder: Wonder) -> Option<usize> {
    game.players
        .iter()
        .position(|p| p.wonder_cards.iter().any(|w| w == &wonder))
}

fn gain_wonder_from_pile(game: &mut Game, player: &EventPlayer) {
    if let Some(w) = draw_wonder_from_pile(game, player) {
        gain_wonder_card(game, player, w, HandCardLocation::DrawPile);
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct WonderCardInfo {
    pub wonder: Wonder,
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected_position: Option<Position>,
    pub cost: CostInfo,
    pub origin: EventOrigin,
}

impl WonderCardInfo {
    #[must_use]
    pub fn new(wonder: Wonder, cost: CostInfo, origin: EventOrigin) -> Self {
        Self {
            wonder,
            cost,
            selected_position: None,
            origin,
        }
    }
}

pub(crate) struct WonderBuildInfo {
    pub wonder: Wonder,
    pub city_position: Position,
    pub player: usize,
}

impl WonderBuildInfo {
    #[must_use]
    pub fn new(wonder: Wonder, city_position: Position, player: usize) -> Self {
        Self {
            wonder,
            city_position,
            player,
        }
    }
}

pub(crate) fn can_construct_wonder(
    city: &City,
    wonder: Wonder,
    player: &Player,
    game: &Game,
    mut cost: CostInfo,
    trigger: CostTrigger,
) -> Result<CostInfo, String> {
    if crate::content::incidents::famine::uses_plague_rules(game) {
        crate::content::incidents::famine::check_pestilence_construction(game, player)?;
    }
    can_construct_anything(city, player, true)?;

    if !player.wonder_cards.contains(&wonder) {
        return Err("Wonder card not owned".to_string());
    }
    let info = wonder.info(game);

    if city.effective_mood() != MoodState::Happy {
        return Err("City is not happy".to_string());
    }
    if !player.can_use_advance(Advance::Engineering) {
        return Err("Engineering advance missing".to_string());
    }
    if let Some(placement_requirement) = &info.placement_requirement
        && !placement_requirement(city.position, game)
    {
        return Err("Placement requirement not met".to_string());
    }
    // City-scoped cost modifiers (such as Acamapichtli's Growth) use this context.
    cost.city_position = Some(city.position);
    let cost = player.trigger_cost_event(
        |e| &e.wonder_cost,
        cost,
        &WonderBuildInfo::new(wonder, city.position, player.index),
        game,
        trigger,
    );

    if !cost.ignore_required_advances {
        let a = info.required_advance;
        if !player.can_use_advance(a) {
            return Err(format!("Advance missing: {a:?}"));
        }
    }

    if !player.can_afford(&cost.cost) {
        return Err("Not enough resources".to_string());
    }

    if game.actions_left == 0 && !cost.ignore_action_cost {
        return Err("Not enough actions left".to_string());
    }

    Ok(cost)
}

pub(crate) fn on_play_wonder_card(game: &mut Game, player_index: usize, i: WonderCardInfo) {
    let _ = game.trigger_persistent_event(
        &[player_index],
        |e| &mut e.play_wonder_card,
        i,
        PersistentEventType::WonderCard,
    );
}

pub(crate) fn build_wonder_handler() -> Ability {
    Ability::builder("Build Wonder", "Build a wonder")
        .add_position_request(
            |e| &mut e.play_wonder_card,
            11,
            move |game, p, i| {
                Some(PositionRequest::new(
                    cities_for_wonder(i.wonder, game, p.get(game), i.cost.clone()),
                    1..=1,
                    "Select city to build wonder",
                ))
            },
            |_game, s, i| {
                i.selected_position = Some(s.choice[0]);
            },
        )
        .add_payment_request_listener(
            |e| &mut e.play_wonder_card,
            10,
            move |game, player, i| {
                let p = player.get(game);
                let city = p.get_city(i.selected_position.expect("city not selected"));
                let cost = can_construct_wonder(
                    city,
                    i.wonder,
                    p,
                    game,
                    i.cost.clone(),
                    game.execute_cost_trigger(),
                )
                .expect("can't construct wonder");

                i.cost = cost.clone();

                if !cost.ignore_action_cost {
                    pay_action(game, player);
                }

                Some(vec![PaymentRequest::mandatory(
                    cost.cost,
                    "Pay to build wonder",
                )])
            },
            |game, s, i| {
                let pos = i.selected_position.expect("city not selected");
                let name = i.wonder;

                i.cost.info.execute(game);
                remove_element(&mut game.player_mut(s.player_index).wonder_cards, &name);
                construct_wonder(game, &s.player().with_origin(i.origin.clone()), name, pos);
            },
        )
        .build()
}

pub(crate) fn cities_for_wonder(
    wonder: Wonder,
    game: &Game,
    p: &Player,
    cost: CostInfo,
) -> Vec<Position> {
    p.cities
        .iter()
        .filter_map(move |c| {
            can_construct_wonder(c, wonder, p, game, cost.clone(), CostTrigger::NoModifiers)
                .ok()
                .map(|_| c.position)
        })
        .collect_vec()
}

pub(crate) fn construct_wonder(
    game: &mut Game,
    player: &EventPlayer,
    wonder: Wonder,
    city_position: Position,
) {
    if game.options.length == crate::game::GameLength::WonderfulEnding
        && crate::game::variable_end_threshold(game.age, game.round).is_some()
        && game.variable_end.is_none()
    {
        game.variable_end = Some(crate::game::VariableEnd::WonderfulEnding);
        player.log(
            game,
            "Wonderful Ending: finish this round, then complete objectives",
        );
    }
    player.get_mut(game).wonders_built.push(wonder);
    activate_city(city_position, game, &EventOrigin::Wonder(wonder));
    log_card_transfer(
        game,
        &HandCard::Wonder(wonder),
        HandCardLocation::Hand(player.index),
        HandCardLocation::PlayToKeep,
        &player.origin,
    );
    gain_wonder(game, player, wonder, city_position);
    game.add_keyed_message(
        &format!("wonder-{}-{wonder:?}", player.index),
        &format!("{} built the {wonder}", game.player_name(player.index)),
    );
    game.cache
        .get_wonder(wonder)
        .listeners
        .clone()
        .init_first(game, player.index);
}

pub(crate) fn gain_wonder(
    game: &mut Game,
    player: &EventPlayer,
    wonder: Wonder,
    city_position: Position,
) {
    log_structure(
        game,
        player,
        Structure::Wonder(wonder),
        ActionLogBalance::Gain,
        city_position,
        None,
    );
    let p = player.get_mut(game);
    p.get_city_mut(city_position).pieces.wonders.push(wonder);
    p.wonders_owned.insert(wonder);
}

pub(crate) fn destroy_wonder(
    game: &mut Game,
    player: &EventPlayer,
    wonder: Wonder,
    position: Position,
) {
    if !game.destroyed_wonders.contains(&wonder) {
        game.destroyed_wonders.push(wonder);
    }
    lose_wonder(game, player, wonder, position);
    for p in &mut game.players {
        remove_element(&mut p.wonders_built, &wonder);
    }
}

pub(crate) fn lose_wonder(
    game: &mut Game,
    player: &EventPlayer,
    wonder: Wonder,
    city_position: Position,
) {
    assert!(
        player.get(game).wonders_owned.contains(wonder),
        "Player does not own the wonder to lose it"
    );

    log_structure(
        game,
        player,
        Structure::Wonder(wonder),
        ActionLogBalance::Loss,
        city_position,
        None,
    );

    game.player_mut(player.index).wonders_owned.remove(wonder);

    // Conquest transfers the city before transferring its wonders. The piece
    // is still at this position, even though the old owner has lost the city.
    game.get_any_city_mut(city_position)
        .pieces
        .wonders
        .retain(|w| *w != wonder);

    deinit_wonder(game, player.index, wonder);
}

#[must_use]
pub(crate) fn wonders_owned_points(player: &Player, game: &Game) -> u8 {
    player
        .wonders_owned
        .iter()
        .map(|wonder| wonder.info(game).owned_victory_points)
        .sum::<u8>()
}

#[must_use]
pub(crate) fn wonders_built_points(player: &Player, game: &Game) -> f32 {
    player
        .wonders_built
        .iter()
        .map(|wonder| wonder.info(game).built_victory_points)
        .sum::<f32>()
}

pub(crate) fn init_wonder(game: &mut Game, owner: usize, name: Wonder) {
    let wonder = game.cache.get_wonder(name);
    wonder.listeners.clone().init(game, owner);
}

pub(crate) fn deinit_wonder(game: &mut Game, owner: usize, name: Wonder) {
    let wonder = game.cache.get_wonder(name);
    wonder.listeners.clone().deinit(game, owner);
}

fn remove_public_wonder(game: &mut Game) {
    game.permanent_effects
        .retain(|e| !matches!(e, PermanentEffect::PublicWonderCard(_)));
}

pub(crate) fn draw_public_wonder(game: &mut Game, player: &EventPlayer) {
    if let Some(wonder) = draw_wonder_from_pile(game, player) {
        player.log(
            game,
            &format!("{} is now available to be taken by anyone", wonder.name()),
        );
        game.permanent_effects
            .push(PermanentEffect::PublicWonderCard(wonder));
    } else {
        player.log(game, "No wonders left to draw as public wonder card");
    }
}

fn find_public_wonder(game: &Game) -> Option<&Wonder> {
    game.permanent_effects.iter().find_map(|e| match e {
        PermanentEffect::PublicWonderCard(name) => Some(name),
        _ => None,
    })
}

pub(crate) fn use_draw_replacement_wonder() -> Ability {
    Ability::builder(
        "Wonder replacement",
        "A leader ability took a wonder card away from you. \
        You can draw a replacement wonder card.",
    )
    .add_simple_persistent_event_listener(
        |e| &mut e.turn_start,
        3,
        |game, p, ()| {
            let player = p.get_mut(game);
            if player.event_info.remove(DRAW_REPLACEMENT_WONDER).is_some() {
                add_start_turn_action_if_needed(game, game.active_player());
                p.log(game, "Draw a replacement wonder card");
                draw_wonder_card(game, p);
            }
        },
    )
    .build()
}

pub(crate) fn wonder_cost(game: &Game, player: &Player, w: Wonder) -> CostInfo {
    CostInfo::new(
        player,
        w.info(game)
            .cost
            .clone()
            .add_extra_options(player, EventOrigin::Wonder(w)),
    )
}

#[cfg(test)]
mod destroyed_wonder_tests {
    use super::Wonder;
    use crate::action::Action;
    use crate::advance::Advance;
    use crate::cache::Cache;
    use crate::content::persistent_events::{EventResponse, SelectedStructure};
    use crate::game::{Game, GameContext};
    use crate::game_api;
    use crate::game_data::GameData;
    use crate::leader::Leader;
    use crate::playing_actions::PlayingAction::WonderCard;
    use crate::position::Position;
    use crate::resource_pile::ResourcePile;
    use crate::structure::Structure;
    use crate::unit::UnitType;

    fn game() -> Game {
        let data: GameData = serde_json::from_str(include_str!(
            "../tests/test_games/civilizations/china/great_wall.json"
        ))
        .unwrap();
        let cache = Cache::new(&data.options);
        Game::from_data(data, cache, GameContext::Play)
    }

    fn response(game: Game, response: EventResponse) -> Game {
        game_api::execute(game, Action::Response(response), 0)
    }

    fn destroyed_wonder_expert_game(wonder: Wonder, civilization: &str) -> Game {
        let city = Position::from_offset("D1");
        let mut game = game();
        game.players[0].civilization = game.cache.get_civilization(civilization);
        let leader = if civilization == "China" {
            Leader::Qin
        } else {
            Leader::Hammurabi
        };
        game.players[0].units[0].unit_type = UnitType::Leader(leader);
        game.players[0].recruited_leaders = vec![leader];
        game.players[0].wonder_cards = vec![wonder];
        game.players[0].resources = ResourcePile::new(9, 9, 9, 9, 9, 9, 9);
        game.players[0]
            .cities
            .push(crate::city::City::new(0, Position::from_offset("C1")));
        game.players[0].advances.insert(Advance::Engineering);
        game.players[0].advances.insert(Advance::Irrigation);
        game.players[0].advances.insert(Advance::Math);
        game.players[0].advances.insert(Advance::Astronomy);
        let mut game = game.clone();
        game.wonders_left.retain(|w| *w != wonder);
        game.players[1].wonder_cards.clear();
        let mut game = game_api::execute(game, Action::Playing(WonderCard(wonder)), 0);
        let payment = if wonder == Wonder::GreatWall {
            ResourcePile::new(3, 2, 7, 0, 0, 0, 3)
        } else {
            ResourcePile::new(5, 5, 2, 0, 0, 0, 5)
        };
        game = response(game, EventResponse::Payment(vec![payment]));
        assert!(
            game.players[0]
                .get_city(city)
                .pieces
                .wonders
                .contains(&wonder)
        );
        game.player_mut(0).special_advances.clear();
        game.player_mut(0).incident_tokens = 1;
        game.incidents_left = vec![30];
        game.wonders_left.retain(|w| *w != Wonder::Pyramids);
        game.wonders_left.push(Wonder::Pyramids);
        game.permanent_effects.clear();
        game.actions_left = 1;
        game = game_api::execute(
            game,
            Action::Playing(crate::playing_actions::PlayingAction::Advance(
                crate::advance::AdvanceAction::new(Advance::Storage, ResourcePile::food(2)),
            )),
            0,
        );
        assert!(game.cache.get_incident(30).name == "Earthquake");
        response(
            game,
            EventResponse::SelectStructures(vec![SelectedStructure::new(
                city,
                Structure::Wonder(wonder),
            )]),
        )
    }

    fn ordinary_engineering_draw(mut game: Game) -> Game {
        game.player_mut(0).advances.remove(Advance::Roads);
        game.player_mut(0).advances.remove(Advance::Engineering);
        let cache = game.cache.clone();
        game = Game::from_data(game.cloned_data(), cache, GameContext::Play);
        game_api::execute(
            game,
            Action::Playing(crate::playing_actions::PlayingAction::Advance(
                crate::advance::AdvanceAction::new(Advance::Engineering, ResourcePile::empty()),
            )),
            0,
        )
    }

    #[test]
    fn forced_wonder_retrieval_removes_the_public_discard_but_normal_draws_do_not_recycle_it() {
        let mut game = game();
        game.log[0].rounds[0].turns[0]
            .actions
            .push(crate::log::ActionLogAction::new(
                crate::action::Action::StartTurn,
                0,
                None,
                0,
            ));
        game.log_index = 1;
        let wonder = Wonder::GreatWall;
        let player =
            crate::events::EventPlayer::new(0, crate::events::EventOrigin::Ability("Test".into()));
        game.wonders_left.clear();
        for p in &mut game.players {
            p.wonder_cards.clear();
        }
        game.wonders_discarded.push(wonder);
        assert_eq!(super::draw_wonder_from_pile(&mut game, &player), None);
        assert_eq!(game.wonders_discarded, vec![wonder]);
        assert!(super::force_draw_wonder_from_anywhere(
            &mut game, &player, wonder
        ));
        assert!(game.wonders_discarded.is_empty());
        assert_eq!(game.players[0].wonder_cards, vec![wonder]);
        for seat in [Some(0), Some(1), None] {
            let public = game_api::strip_secret(game.clone(), seat);
            assert!(public.wonders_discarded.is_empty());
            // Retrieval from a public pile remains public in the journal.
            assert!(public.log.iter().flat_map(|a| &a.rounds).flat_map(|r| &r.turns)
                .flat_map(|t| &t.actions).flat_map(|a| &a.items).any(|item|
                    matches!(&item.entry, crate::log::ActionLogEntry::HandCard {
                        card: crate::card::HandCard::Wonder(w), from: crate::card::HandCardLocation::DiscardPile, ..
                    } if *w == wonder)));
        }
    }

    #[test]
    fn destroyed_wonders_are_public_unique_and_legacy_compatible() {
        let data = game().cloned_data();
        let value = serde_json::to_value(&data).unwrap();
        assert!(value.get("destroyed_wonders").is_none());
        let legacy: GameData = serde_json::from_value(value).unwrap();
        let legacy = Game::from_data(legacy, game().cache, GameContext::Play);
        assert!(legacy.destroyed_wonders.is_empty());

        let game = destroyed_wonder_expert_game(Wonder::GreatWall, "China");
        let cache = game.cache.clone();
        let roundtrip = Game::from_data(game.cloned_data(), cache, GameContext::Play);
        assert!(roundtrip.cloned_data() == game.cloned_data());
        for seat in [Some(0), Some(1), None] {
            let public = crate::game_api::strip_secret(game.clone(), seat);
            assert_eq!(public.destroyed_wonders, vec![Wonder::GreatWall]);
        }
        assert_eq!(game.destroyed_wonders, vec![Wonder::GreatWall]);
    }

    #[test]
    fn destroyed_great_wall_is_not_forced_back_by_qin_engineering() {
        let city = Position::from_offset("D1");
        let mut game = destroyed_wonder_expert_game(Wonder::GreatWall, "China");
        assert_eq!(game.destroyed_wonders, vec![Wonder::GreatWall]);
        assert!(game.players[0].wonders_built.is_empty());
        assert!(game.players[0].get_city(city).pieces.wonders.is_empty());
        game.actions_left = 1;
        let game = ordinary_engineering_draw(game);
        assert_eq!(game.players[0].wonder_cards.len(), 1);
        assert_ne!(game.players[0].wonder_cards[0], Wonder::GreatWall);
        assert!(game.players[0].wonders_built.is_empty());
        assert!(game.players[0].get_city(city).pieces.wonders.is_empty());
        for seat in [Some(0), Some(1), None] {
            let public = crate::game_api::strip_secret(game.clone(), seat);
            assert_eq!(public.destroyed_wonders, vec![Wonder::GreatWall]);
        }
    }

    #[test]
    fn babylonia_also_skips_destroyed_great_gardens() {
        let mut game = destroyed_wonder_expert_game(Wonder::GreatGardens, "Babylonia");
        game.actions_left = 1;
        let game = ordinary_engineering_draw(game);
        assert_eq!(game.players[0].wonder_cards.len(), 1);
        assert_ne!(game.players[0].wonder_cards[0], Wonder::GreatGardens);
        for seat in [Some(0), Some(1), None] {
            let public = crate::game_api::strip_secret(game.clone(), seat);
            assert_eq!(public.destroyed_wonders, vec![Wonder::GreatGardens]);
        }
    }
}
