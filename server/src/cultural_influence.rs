use crate::ability_initializer::AbilityInitializerSetup;
use crate::city::{City, gain_city, lose_city};
use crate::city_pieces::{Building, gain_building};
use crate::consts::INFLUENCE_MIN_ROLL;
use crate::content::ability::Ability;
use crate::content::custom_actions::custom_action_modifier_event_origin;
use crate::content::persistent_events::{PaymentRequest, PersistentEventType, SelectedStructure};
use crate::events::{EventOrigin, EventPlayer};
use crate::game::Game;
use crate::log::ActionLogEntry;
use crate::payment::PaymentOptions;
use crate::player::Player;
use crate::player_events::ActionInfo;
use crate::playing_actions::{PlayingActionType, base_or_modified_available};
use crate::position::Position;
use crate::resource_pile::ResourcePile;
use crate::special_advance::SpecialAdvance;
use crate::structure::Structure;
use crate::wonder::Wonder;
use itertools::Itertools;
use pathfinding::prelude::astar;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, PartialEq, Eq, Clone, Debug)]
pub struct InfluenceUnit {
    pub player: usize,
    pub unit: u32,
}

#[derive(Serialize, Deserialize, PartialEq, Eq, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct InfluenceCultureAttempt {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_unit: Option<InfluenceUnit>,
    pub selected_structure: SelectedStructure,
    pub action_type: PlayingActionType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub starting_position: Option<Position>,
}

impl InfluenceCultureAttempt {
    #[must_use]
    pub fn new(selected_structure: SelectedStructure, action_type: PlayingActionType) -> Self {
        Self {
            target_unit: None,
            selected_structure,
            action_type,
            starting_position: None,
        }
    }
}

#[derive(Serialize, Deserialize, PartialEq, Eq, Clone, Debug)]
pub struct InfluenceCultureAttemptInfo {
    pub target_player: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_unit: Option<InfluenceUnit>,
    pub structure: Structure,
    pub prevent_boost: bool,
    pub range_boost_cost: PaymentOptions,
    pub(crate) info: ActionInfo,
    pub roll_boost: u8,
    pub position: Position,
    pub starting_city_position: Position,
    pub barbarian_takeover: bool,
}

impl InfluenceCultureAttemptInfo {
    #[must_use]
    pub(crate) fn new(
        range_boost_cost: PaymentOptions,
        info: ActionInfo,
        position: Position,
        structure: Structure,
        starting_city_position: Position,
        barbarian_takeover: bool,
        target_player: usize,
    ) -> InfluenceCultureAttemptInfo {
        InfluenceCultureAttemptInfo {
            target_unit: None,
            prevent_boost: false,
            structure,
            range_boost_cost,
            info,
            roll_boost: 0,
            position,
            starting_city_position,
            barbarian_takeover,
            target_player,
        }
    }

    pub fn set_no_boost(&mut self) {
        self.prevent_boost = true;
    }

    #[must_use]
    pub(crate) fn player(&self, player: usize) -> EventPlayer {
        EventPlayer::new(player, self.info.origin.clone())
    }

    #[must_use]
    pub(crate) fn is_defender(&self, player: usize) -> bool {
        self.target_player == player && self.info.player != player
    }
}

#[derive(Serialize, Deserialize, PartialEq, Eq, Clone, Debug)]
pub struct InfluenceCultureBoostInfo {
    pub attempt: InfluenceCultureAttemptInfo,
    pub roll: u8,
    pub roll_boost_cost: PaymentOptions,
}

impl InfluenceCultureBoostInfo {
    #[must_use]
    pub(crate) fn new(attempt: InfluenceCultureAttemptInfo) -> InfluenceCultureBoostInfo {
        InfluenceCultureBoostInfo {
            attempt,
            roll: 0,
            roll_boost_cost: PaymentOptions::free(),
        }
    }
}

#[derive(Clone, PartialEq)]
pub struct InfluenceCultureOutcome {
    pub success: bool,
    /// True only for an eligible settlement takeover, checked before city ownership changes.
    pub barbarian_takeover: bool,
    pub player: usize,
    pub position: Position,
}

impl InfluenceCultureOutcome {
    #[must_use]
    pub fn new(success: bool, player: usize, position: Position) -> InfluenceCultureOutcome {
        InfluenceCultureOutcome {
            success,
            barbarian_takeover: false,
            player,
            position,
        }
    }
}

pub(crate) fn execute_influence_culture_attempt(
    game: &mut Game,
    player_index: usize,
    i: &InfluenceCultureAttempt,
) -> Result<(), String> {
    if i.target_unit.is_some() {
        let info = unit_influence_cost(game, player_index, i, false)?;
        info.player(player_index).log(
            game,
            &format!(
                "Attempt to influence an army unit at {} from {}",
                info.position, info.starting_city_position
            ),
        );
        on_cultural_influence(game, player_index, InfluenceCultureBoostInfo::new(info));
        return Ok(());
    }
    let s = &i.selected_structure;
    let info = influence_culture_boost_cost_from(
        game,
        player_index,
        s,
        &i.action_type,
        false,
        false,
        game.try_get_any_city(s.position)
            .ok_or("Target city does not exist")?
            .player_index,
        i.starting_position,
    )?;

    info.player(player_index)
        .add_log_entry(game, ActionLogEntry::InfluenceCultureAttempt(info.clone()));
    on_cultural_influence(game, player_index, InfluenceCultureBoostInfo::new(info));
    Ok(())
}

pub(crate) fn on_cultural_influence(
    game: &mut Game,
    player_index: usize,
    info: InfluenceCultureBoostInfo,
) {
    let _ = game.trigger_persistent_event(
        &[player_index],
        |e| &mut e.influence_culture_boost,
        info,
        PersistentEventType::InfluenceCultureBoost,
    );
}

pub(crate) fn use_cultural_influence() -> Ability {
    Ability::builder("Influence Culture", "")
        .add_payment_request_listener(
            |e| &mut e.influence_culture_boost,
            2,
            |game, p, info| {
                let cost = &info.attempt.range_boost_cost;
                if cost.is_free() {
                    info.roll_boost_cost = range_boost_cost(game, info, p.index);
                    return None;
                }

                Some(vec![PaymentRequest::mandatory(
                    cost.clone(),
                    &format!("Pay {cost} to increase the range of the influence"),
                )])
            },
            |game, s, info| {
                info.roll_boost_cost = range_boost_cost(game, info, s.player_index);
            },
        )
        .add_payment_request_listener(
            |e| &mut e.influence_culture_boost,
            0,
            roll_boost_payment,
            |game, s, info| roll_boost_paid(game, s.player_index, &s.choice[0], info),
        )
        .build()
}

fn roll_boost_paid(
    game: &mut Game,
    player_index: usize,
    payment: &ResourcePile,
    boost: &mut InfluenceCultureBoostInfo,
) {
    let info = &mut boost.attempt;
    let player = info.player(player_index);
    if payment.is_empty() {
        player.log(game, "Declined to pay to increase the dice roll");
        attempt_failed(game, player_index, info.position);
        return;
    }

    player.log(game, "pays to increase the dice roll");
    influence_culture(game, player_index, info);
}

fn influence_roll_label(info: &InfluenceCultureBoostInfo) -> String {
    let bonus = info.attempt.roll_boost;
    if bonus == 0 {
        info.roll.to_string()
    } else {
        format!("{} (+{bonus})", info.roll - bonus)
    }
}

fn roll_boost_payment(
    game: &mut Game,
    p: &EventPlayer,
    info: &mut InfluenceCultureBoostInfo,
) -> Option<Vec<PaymentRequest>> {
    let cost = &info.roll_boost_cost;
    if cost.is_free() {
        return None;
    }

    let roll = influence_roll_label(info);
    if !p.get(game).can_afford(cost) {
        p.log(
            game,
            &format!("rolls a {roll} and does not have enough resources to increase the roll"),
        );
        info.attempt.info.execute(game);
        attempt_failed(game, p.index, info.attempt.position);
        return None;
    }

    info.attempt.info.execute(game);
    p.log(
        game,
        &format!(
            "rolls a {roll} and now has the option to pay {cost} to \
            increase the dice roll and proceed with the cultural influence",
        ),
    );

    Some(vec![PaymentRequest::optional(
        cost.clone(),
        &format!("Pay {cost} to increase the dice roll"),
    )])
}

fn range_boost_cost(
    game: &mut Game,
    info: &mut InfluenceCultureBoostInfo,
    player_index: usize,
) -> PaymentOptions {
    info.roll = game.next_dice_roll().value + info.attempt.roll_boost;
    if info.roll < INFLUENCE_MIN_ROLL
        && crate::content::civilizations::india::buddhism_available(
            game,
            player_index,
            &info.attempt,
        )
    {
        // Buddhism resolves the reroll choice before success, failure or a boost.
        return PaymentOptions::free();
    }
    resolve_influence_roll(game, info, player_index)
}

pub(crate) fn resolve_influence_roll(
    game: &mut Game,
    info: &mut InfluenceCultureBoostInfo,
    player_index: usize,
) -> PaymentOptions {
    let a = &info.attempt;
    let p = a.player(player_index);
    let roll = info.roll;
    let success = roll >= INFLUENCE_MIN_ROLL;
    let roll_label = influence_roll_label(info);
    if success {
        p.log(
            game,
            &format!("Cultural influence succeeded (rolls {roll_label})"),
        );
        a.info.execute(game);
        influence_culture(game, player_index, a);
        return PaymentOptions::free();
    }

    if (a.starting_city_position == a.position) || a.prevent_boost {
        p.log(
            game,
            &format!("Cultural influence failed (rolls {roll_label})"),
        );
        a.info.execute(game);
        attempt_failed(game, player_index, a.position);
        return PaymentOptions::free();
    }

    PaymentOptions::resources(
        game.player(player_index),
        p.origin.clone(),
        ResourcePile::culture_tokens(INFLUENCE_MIN_ROLL - roll),
    )
}

fn influence_distance(game: &Game, src: Position, dst: Position) -> u8 {
    astar(
        &src,
        |p| {
            p.neighbors()
                .into_iter()
                .filter(|p| game.map.is_inside(*p) && !game.map.is_unexplored(*p))
                .map(|n| (n, 1))
        },
        |p| p.distance(dst),
        |&p| p == dst,
    )
    .map_or(u8::MAX, |(_path, len)| len as u8)
}

///
/// # Errors
///
/// This function returns an error if the target can't be influenced.
pub fn influence_culture_boost_cost(
    game: &Game,
    player_index: usize,
    selected: &SelectedStructure,
    action_type: &PlayingActionType,
    add_action_cost: bool,
    barbarian_takeover: bool,
    target_player: usize,
) -> Result<InfluenceCultureAttemptInfo, String> {
    influence_culture_boost_cost_from(
        game,
        player_index,
        selected,
        action_type,
        add_action_cost,
        barbarian_takeover,
        target_player,
        None,
    )
}

pub fn influence_culture_boost_cost_from(
    game: &Game,
    player_index: usize,
    selected: &SelectedStructure,
    action_type: &PlayingActionType,
    add_action_cost: bool,
    barbarian_takeover: bool,
    target_player: usize,
    starting_position: Option<Position>,
) -> Result<InfluenceCultureAttemptInfo, String> {
    influence_cost_from(
        game,
        player_index,
        selected,
        action_type,
        add_action_cost,
        barbarian_takeover,
        target_player,
        starting_position,
        false,
    )
}

/// Standard public rule reference, independent of turn use and available payment.
pub(crate) fn influence_reference_cost_from(
    game: &Game,
    player: usize,
    selected: &SelectedStructure,
    starting_position: Option<Position>,
) -> Result<InfluenceCultureAttemptInfo, String> {
    influence_cost_from(
        game,
        player,
        selected,
        &PlayingActionType::InfluenceCultureAttempt,
        false,
        false,
        game.try_get_any_city(selected.position)
            .ok_or("Target city does not exist")?
            .player_index,
        starting_position,
        true,
    )
}

#[allow(clippy::too_many_arguments)]
fn influence_cost_from(
    game: &Game,
    player_index: usize,
    selected: &SelectedStructure,
    action_type: &PlayingActionType,
    add_action_cost: bool,
    barbarian_takeover: bool,
    target_player: usize,
    starting_position: Option<Position>,
    reference: bool,
) -> Result<InfluenceCultureAttemptInfo, String> {
    let target_city_position = selected.position;
    let structure = &selected.structure;
    let target_city = game
        .try_get_any_city(target_city_position)
        .ok_or("Target city does not exist")?;
    let target_city_owner = target_city.player_index;
    let target_owner = match structure {
        Structure::CityCenter => Some(target_city_owner),
        Structure::Building(b) => target_city.pieces.building_owner(*b),
        Structure::Wonder(_) => return Err("Wonder can't be influenced".into()),
    };
    if target_owner.is_none() {
        return Err("Target building does not exist".into());
    }

    if target_owner == Some(player_index) {
        return Err("Target is already owned".to_string());
    }

    if target_owner.is_some_and(|owner| game.are_teammates(player_index, owner)) {
        return Err("Teams: you cannot exert Cultural Influence against a teammate".into());
    }

    if matches!(structure, Structure::Building(Building::Obelisk)) {
        return Err("Obelisk can't be influenced".to_string());
    }

    if matches!(structure, Structure::Building(Building::Port))
        && crate::content::civilizations::phoenicia::independent_port(game, target_owner)
    {
        return Err("City Independence protects this Port".into());
    }

    if !reference && game.successful_cultural_influence {
        return Err("Cultural influence already used".to_string());
    }

    let attacker = game.player(player_index);
    let target_player_index = target_city.player_index;

    let (start, range_boost) = start_position_cost(
        game,
        player_index,
        target_city,
        action_type,
        add_action_cost,
        starting_position,
        reference,
    )?;

    let origin = influence_event_origin(action_type, attacker);
    let info = InfluenceCultureAttemptInfo::new(
        PaymentOptions::resources(
            attacker,
            origin.clone(),
            ResourcePile::culture_tokens(range_boost),
        ),
        ActionInfo::new(attacker, origin),
        target_city_position,
        structure.clone(),
        start,
        barbarian_takeover,
        target_player,
    );
    // Only placing a Druidic marker consumes no replacement piece. A takeover
    // (including the card's eligibility preview) still needs a city center.
    let no_piece_needed = !barbarian_takeover && places_influence_marker(game, &info);
    if !no_piece_needed && !structure.is_available(attacker, game) {
        return Err("Structure is not available".to_string());
    }
    let mut info = Ok(info);
    attacker.trigger_event(
        |e| &e.on_influence_culture_attempt,
        &mut info,
        target_city,
        game,
    );

    info = Ok(info?);

    // Reclaiming targets our own city: apply our attempt listeners only once.
    if target_player_index != attacker.index {
        game.player(target_player_index).trigger_event(
            |e| &e.on_influence_culture_attempt,
            &mut info,
            target_city,
            game,
        );
    }

    let i = info?;
    if i.prevent_boost && range_boost > 0 {
        return Err("Range boost not allowed".to_string());
    }

    Ok(i)
}

#[must_use]
pub fn available_influence_culture(
    game: &Game,
    player: usize,
    action_type: &PlayingActionType,
) -> Vec<(
    SelectedStructure,
    Result<InfluenceCultureAttemptInfo, String>,
)> {
    game.players
        .iter()
        .flat_map(|p| {
            p.cities
                .iter()
                .flat_map(|city| {
                    structures(city)
                        .into_iter()
                        .map(|s| {
                            let result = influence_culture_boost_cost(
                                game,
                                player,
                                &s,
                                action_type,
                                true,
                                false,
                                city.player_index,
                            );
                            (s, result)
                        })
                        .collect_vec()
                })
                .collect_vec()
        })
        .collect_vec()
}

pub(crate) fn structures(city: &City) -> Vec<SelectedStructure> {
    let mut structures: Vec<SelectedStructure> =
        vec![SelectedStructure::new(city.position, Structure::CityCenter)];
    for b in city.pieces.buildings(None) {
        structures.push(SelectedStructure::new(
            city.position,
            Structure::Building(b),
        ));
    }
    structures
}

fn influence_culture(game: &mut Game, influencer_index: usize, info: &InfluenceCultureAttemptInfo) {
    let city_position = info.position;
    let new = &info.player(influencer_index);
    if let Some(target) = &info.target_unit {
        let unit = crate::player::remove_unit(target.player, target.unit, game);
        game.log(
            target.player,
            &new.origin,
            &format!(
                "{} at {city_position} converted by Cultural Influence",
                unit.unit_type.non_leader_name()
            ),
        );
        let id = new.get(game).next_unit_id;
        crate::player::gain_unit(game, new, city_position, unit.unit_type);
        game.successful_cultural_influence = true;
        influence_success(game, influencer_index, info, false);
        if game
            .player(target.player)
            .units
            .iter()
            .any(|u| u.position == city_position)
        {
            if crate::content::incidents::great_diplomat::diplomatic_relations_partner(
                game,
                influencer_index,
            ) == Some(target.player)
            {
                let paid = game
                    .player(influencer_index)
                    .resources
                    .culture_tokens
                    .min(2);
                if paid > 0 {
                    crate::resource::lose_resources(
                        game,
                        influencer_index,
                        ResourcePile::culture_tokens(paid),
                        EventOrigin::Ability("Diplomatic Relations".into()),
                        vec![EventOrigin::Incident(
                            crate::content::incidents::great_diplomat::DIPLOMAT_ID,
                        )],
                        crate::log::ActionLogBalance::Pay,
                    );
                }
            }
            crate::combat::initiate_combat(
                game,
                target.player,
                city_position,
                influencer_index,
                vec![id],
                false,
            );
        }
        return;
    }
    // The attempt's barbarian_takeover flag is a legality-preview override, not
    // evidence of a real takeover. Check the target before transferring ownership.
    let barbarian_takeover =
        crate::content::action_cards::cultural_takeover::is_barbarian_takeover(game, info);
    let city_owner = game.get_any_city(city_position).player_index;
    match info.structure {
        Structure::CityCenter if places_influence_marker(game, info) => {
            game.get_any_city_mut(city_position).influence_marker = Some(influencer_index);
            new.log(
                game,
                &format!("Placed an influence marker at {city_position} · 1 objective VP"),
            );
        }
        Structure::CityCenter => {
            let wonders = game.get_any_city(city_position).pieces.wonders.clone();
            let old_owner = info.player(city_owner);
            let city = lose_city(game, &old_owner, city_position);
            gain_city(game, new, city);
            for wonder in wonders {
                crate::wonder::lose_wonder(game, &old_owner, wonder, city_position);
                crate::wonder::gain_wonder(game, new, wonder, city_position);
                crate::wonder::init_wonder(game, new.index, wonder);
            }
        }
        Structure::Building(b) => gain_building(game, new, b, city_position),
        Structure::Wonder(_) => panic!("Wonder is not allowed here"),
    }
    game.successful_cultural_influence = true;
    influence_success(game, influencer_index, info, barbarian_takeover);
}

/// Shared by legality and resolution so the supply exemption matches the outcome.
fn places_influence_marker(game: &Game, info: &InfluenceCultureAttemptInfo) -> bool {
    if !matches!(info.structure, Structure::CityCenter)
        || !crate::content::civilizations::celts::can_mark_city(
            game,
            info.info.player,
            info.position,
        )
    {
        return false;
    }
    !crate::content::action_cards::cultural_takeover::is_barbarian_takeover(game, info)
}

/// Rewards that depend on the selected source, not on the target or the roll.
/// Shared by successful resolution and the read-only source preview; universal
/// success rewards such as Conversion remain in their resolve listeners.
pub(crate) fn source_success_rewards(
    game: &Game,
    player: usize,
    starting_position: Position,
) -> Vec<(EventOrigin, ResourcePile)> {
    if crate::content::civilizations::phoenicia::leader_at(
        game.player(player),
        crate::leader::Leader::Darius,
        starting_position,
    ) {
        vec![(
            EventOrigin::LeaderAbility("Cultural Unity".into()),
            ResourcePile::mood_tokens(1),
        )]
    } else {
        vec![]
    }
}

fn influence_success(
    game: &mut Game,
    influencer_index: usize,
    info: &InfluenceCultureAttemptInfo,
    barbarian_takeover: bool,
) {
    for (origin, resources) in
        source_success_rewards(game, influencer_index, info.starting_city_position)
    {
        info.player(influencer_index)
            .with_origin(origin)
            .gain_resources(game, resources);
    }
    let mut outcome = InfluenceCultureOutcome::new(true, influencer_index, info.position);
    outcome.barbarian_takeover = barbarian_takeover;
    game.trigger_transient_event_with_game_value(
        influencer_index,
        |e| &mut e.on_influence_culture_resolve,
        &outcome,
        &(),
    );
}

fn attempt_failed(game: &mut Game, player: usize, city_position: Position) {
    game.trigger_transient_event_with_game_value(
        player,
        |e| &mut e.on_influence_culture_resolve,
        &InfluenceCultureOutcome::new(false, player, city_position),
        &(),
    );
}

/// Returns the position of the starting city and the cost to boost the influence range.
///
/// # Errors
/// This function returns an error if no starting city is available or
/// if the player can't afford the boost.
///
/// # Panics
/// This function panics in an inconsistent state
pub fn affordable_start_city(
    game: &Game,
    player_index: usize,
    target_city: &City,
    action_type: &PlayingActionType,
    add_action_cost: bool,
) -> Result<(Position, u8), String> {
    affordable_start_position(
        game,
        player_index,
        target_city,
        action_type,
        add_action_cost,
        None,
    )
}

fn affordable_start_position(
    game: &Game,
    player_index: usize,
    target_city: &City,
    action_type: &PlayingActionType,
    add_action_cost: bool,
    selected: Option<Position>,
) -> Result<(Position, u8), String> {
    start_position_cost(
        game,
        player_index,
        target_city,
        action_type,
        add_action_cost,
        selected,
        false,
    )
}

fn start_position_cost(
    game: &Game,
    player_index: usize,
    target_city: &City,
    action_type: &PlayingActionType,
    add_action_cost: bool,
    selected: Option<Position>,
    reference: bool,
) -> Result<(Position, u8), String> {
    // Preserve self-targeting as the default, but allow another eligible origin
    // to reclaim an influenced building using normal range and roll boosts.
    if target_city.player_index == player_index
        && selected.is_none_or(|p| p == target_city.position)
    {
        Ok((target_city.position, 0))
    } else {
        let player = game.player(player_index);

        let available = &player.resources;
        let arena = player.wonders_owned.contains(Wonder::Colosseum);
        let tokens = u16::from(available.culture_tokens)
            + if arena {
                u16::from(available.mood_tokens)
            } else {
                0
            };
        // Include interchangeable mood before reserving the action fee.
        let action_cost = if add_action_cost {
            action_type.payment_options(game, player_index).default
        } else {
            ResourcePile::empty()
        };
        let fee = u16::from(action_cost.culture_tokens)
            + if arena {
                u16::from(action_cost.mood_tokens)
            } else {
                0
            };
        let tokens = if reference {
            u16::MAX
        } else {
            tokens
                .checked_sub(fee)
                .ok_or("Cannot afford influence action")?
        };

        let start = influence_start_positions(game, player);
        start
            .iter()
            .filter(|(position, _)| selected.is_none_or(|p| p == *position))
            .filter_map(|&(position, size)| {
                let min_cost = position
                    .distance(target_city.position)
                    .saturating_sub(size as u32) as u8;

                if u16::from(min_cost) > tokens {
                    // avoid unnecessary calculations
                    return None;
                }

                let distance = influence_distance(game, position, target_city.position);
                if distance == u8::MAX {
                    return None;
                }
                let boost_cost = distance.saturating_sub(size as u8);
                if u16::from(boost_cost) > tokens {
                    return None;
                }
                Some((position, boost_cost))
            })
            .min_by_key(|(_, boost)| *boost)
            .ok_or("No influence origin available within range".to_string())
    }
}

pub(crate) fn influence_start_positions(game: &Game, player: &Player) -> Vec<(Position, usize)> {
    let mut start = player
        .cities
        .iter()
        .filter_map(|c| (!c.influenced()).then_some((c.position, c.size())))
        .collect_vec();
    if player.has_special_advance(SpecialAdvance::HellenisticCulture) {
        for city in game.players.iter().flat_map(|p| &p.cities) {
            if !city.pieces.buildings(Some(player.index)).is_empty()
                && !start.iter().any(|(pos, _)| *pos == city.position)
            {
                start.push((city.position, city.size()));
            }
        }
    }
    if player.has_special_advance(SpecialAdvance::Proselytism) {
        for (position, range) in &mut start {
            *range += player
                .units
                .iter()
                .filter(|u| u.is_settler() && u.position == *position)
                .count();
        }
        for unit in player.units.iter().filter(|u| u.is_settler()) {
            if game.try_get_any_city(unit.position).is_none()
                && !start.iter().any(|(pos, _)| *pos == unit.position)
            {
                let count = player
                    .units
                    .iter()
                    .filter(|u| u.is_settler() && u.position == unit.position)
                    .count();
                start.push((unit.position, count + 1));
            }
        }
    }
    if player.active_leader() == Some(crate::leader::Leader::Cleopatra) {
        let position = crate::leader::leader_position(player);
        if player.try_get_city(position).is_some() {
            for (pos, range) in &mut start {
                if *pos == position {
                    *range += 1;
                }
            }
        }
    }
    start
}

#[must_use]
pub fn available_influence_actions(game: &Game, player: usize) -> Vec<PlayingActionType> {
    base_or_modified_available(game, player, &PlayingActionType::InfluenceCultureAttempt)
}

pub(crate) fn influence_event_origin(
    action_type: &PlayingActionType,
    player: &Player,
) -> EventOrigin {
    custom_action_modifier_event_origin(influence_base_origin(), action_type, player)
}

pub(crate) fn influence_base_origin() -> EventOrigin {
    EventOrigin::Ability("Influence Culture".to_string())
}

pub(crate) fn unit_influence_cost(
    game: &Game,
    player: usize,
    attempt: &InfluenceCultureAttempt,
    add_action_cost: bool,
) -> Result<InfluenceCultureAttemptInfo, String> {
    let p = game.player(player);
    if !p.has_special_advance(SpecialAdvance::Zoroastrianism) {
        return Err("Requires Zoroastrianism".into());
    }
    if game.successful_cultural_influence {
        return Err("Cultural influence already succeeded this turn".into());
    }
    let target = attempt.target_unit.as_ref().ok_or("Choose an army unit")?;
    let owner = game.players.get(target.player).ok_or("Unknown player")?;
    let unit = owner
        .units
        .iter()
        .find(|u| u.id == target.unit)
        .ok_or("Unknown unit")?;
    if owner.index == player
        || !unit.is_army_unit()
        || unit.unit_type.is_leader()
        || !game.map.is_land(unit.position)
        || game.try_get_any_city(unit.position).is_some()
    {
        return Err("Choose an enemy non-leader army unit on land without a city".into());
    }
    if p.available_units().get_amount(&unit.unit_type) == 0
        || !crate::player::can_add_army_unit(p, unit.position)
    {
        return Err("No matching unit available".into());
    }
    if game.are_teammates(player, owner.index) {
        return Err("Teams: you cannot exert Cultural Influence against a teammate".into());
    }
    if owner.get_units(unit.position).len() > 1 {
        if !game.can_attack_player(player, owner.index) {
            return Err("Builder: this conversion would start a battle with another player".into());
        }
        if crate::content::action_cards::negotiation::negotiations_partner(game, player)
            == Some(owner.index)
        {
            return Err(
                "Negotiations: this conversion would start a battle with this player".into(),
            );
        }
    }
    let dummy_city = City::new(target.player, unit.position);
    let (start, boost) = affordable_start_position(
        game,
        player,
        &dummy_city,
        &attempt.action_type,
        add_action_cost,
        attempt.starting_position,
    )?;
    if owner.get_units(unit.position).len() > 1
        && crate::content::incidents::great_diplomat::diplomatic_relations_partner(game, player)
            == Some(owner.index)
        && p.resources.culture_tokens < boost + 2
    {
        return Err("Not enough culture tokens to break Great Diplomat".into());
    }
    let origin = influence_event_origin(&attempt.action_type, p);
    let mut info = InfluenceCultureAttemptInfo::new(
        PaymentOptions::resources(p, origin.clone(), ResourcePile::culture_tokens(boost)),
        ActionInfo::new(p, origin),
        unit.position,
        Structure::CityCenter,
        start,
        false,
        owner.index,
    );
    info.target_unit = Some(target.clone());
    let mut result = Ok(info);
    p.trigger_event(
        |e| &e.on_influence_culture_attempt,
        &mut result,
        &dummy_city,
        game,
    );
    result
}
