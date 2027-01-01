use crate::map::Map;
use crate::map::Terrain::{Fertile, Forest, Mountain, Unexplored};
use crate::resource_pile::ResourcePile;
use crate::unit::{Unit, UnitType, Units, set_unit_position, ship_capacity};
use std::collections::HashSet;

use crate::action::pay_action;
use crate::combat::move_with_possible_combat_on_route;
use crate::consts::{ARMY_MOVEMENT_REQUIRED_ADVANCE, MOVEMENT_ACTIONS};
use crate::content::civilizations::vikings::is_ship_construction_move;
use crate::content::persistent_events::{PaymentRequest, PersistentEventType};
use crate::events::{EventOrigin, EventPlayer};
use crate::explore::move_to_unexplored_tile;
use crate::game::GameState::Movement;
use crate::game::{Game, GameContext, GameState};
use crate::log::ActionLogEntry;
use crate::move_routes::{MoveRoute, move_routes};
use crate::movement::MovementAction::{Move, Stop};
use crate::payment::PaymentOptions;
use crate::player::Player;
use crate::player_events::MoveInfo;
use crate::position::Position;
use crate::resource::pay_cost;
use crate::special_advance::SpecialAdvance;
use crate::unit::{carried_units, get_current_move};
use crate::wonder::Wonder;
use itertools::Itertools;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct MoveUnits {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub boarding: Vec<MoveUnits>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub attack_pirates: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub embark_pirate: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub city: Option<Position>,
    pub units: Vec<u32>,
    pub destination: Position,
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub embark_carrier_id: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transport_units: Option<Vec<u32>>,
    #[serde(default)]
    #[serde(skip_serializing_if = "ResourcePile::is_empty")]
    pub payment: ResourcePile,
}

impl MoveUnits {
    #[must_use]
    pub fn new(
        units: Vec<u32>,
        destination: Position,
        embark_carrier_id: Option<u32>,
        payment: ResourcePile,
    ) -> Self {
        Self {
            boarding: vec![],
            city: None,
            attack_pirates: false,
            embark_pirate: None,
            units,
            destination,
            embark_carrier_id,
            transport_units: None,
            payment,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub enum MovementAction {
    Move(MoveUnits),
    Stop,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Hash)]
pub enum MovementRestriction {
    Battle,
    Navigator,
    Mountain,
    Forest,
    Fertile,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub enum CurrentMove {
    #[default]
    None,
    Embark {
        source: Position,
        destination: Position,
    },
    Fleet {
        units: Vec<u32>,
    },
}

impl CurrentMove {
    #[must_use]
    pub fn is_none(&self) -> bool {
        matches!(self, CurrentMove::None)
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct MoveState {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unit_only: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub moved_cities: Vec<Position>,
    pub movement_actions_left: u32,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[serde(default)]
    pub moved_units: Vec<u32>,
    #[serde(default)]
    #[serde(skip_serializing_if = "CurrentMove::is_none")]
    pub current_move: CurrentMove,
    #[serde(default)]
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub great_warlord_used: bool,
}

impl Default for MoveState {
    fn default() -> Self {
        Self::new()
    }
}

impl MoveState {
    #[must_use]
    pub fn new() -> Self {
        MoveState {
            moved_cities: Vec::new(),
            unit_only: false,
            movement_actions_left: MOVEMENT_ACTIONS,
            moved_units: Vec::new(),
            current_move: CurrentMove::None,
            great_warlord_used: false,
        }
    }
}

pub(crate) fn stop_current_move(game: &mut Game) {
    if let Movement(move_state) = &mut game.state {
        move_state.current_move = CurrentMove::None;

        if move_state.movement_actions_left == 0 {
            game.state = GameState::Playing;
        }
    }
}

pub(crate) fn move_units(
    game: &mut Game,
    player_index: usize,
    units: &[u32],
    to: Position,
    embark_carrier_id: Option<u32>,
) {
    move_units_with_terrain(game, player_index, units, to, embark_carrier_id, false);
}

pub(crate) fn move_units_with_terrain(
    game: &mut Game,
    player_index: usize,
    units: &[u32],
    to: Position,
    embark_carrier_id: Option<u32>,
    ignore_terrain: bool,
) {
    let p = game.player(player_index);
    let nomad = p
        .event_info
        .get("Nomads moving")
        .map(|s| Position::from_offset(s));
    if units.is_empty() {
        if let Some(from) = nomad {
            crate::content::civilizations::huns::finish_city_move(game, player_index, from, to);
        }
        return;
    }
    crate::content::civilizations::carthage::record_move(game, player_index, units);
    let from = game.player(player_index).get_unit(units[0]).position;
    let info = MoveInfo::new(units.to_vec(), from, to);
    game.trigger_transient_event_with_game_value(player_index, |e| &mut e.before_move, &info, &());

    let hannibal = crate::content::civilizations::carthage::ignores_mountains(
        game.player(player_index),
        units,
    );
    let terracing = game
        .player(player_index)
        .has_special_advance(SpecialAdvance::Terracing);
    let mut ask_conversion = vec![]; // from ship construction
    let mut to_ship = Units::empty();

    for unit_id in units {
        set_unit_position(player_index, *unit_id, to, game);
        let unit = game.players[player_index].get_unit_mut(*unit_id);
        if unit.is_ship() && game.map.is_land(to) {
            ask_conversion.push(*unit_id);
        } else if !unit.is_ship() && game.map.is_sea(to) && embark_carrier_id.is_none() {
            // from ship construction
            to_ship += &unit.unit_type;
            unit.unit_type = UnitType::Ship;
        }
        unit.carrier_id = embark_carrier_id;

        // Landings apply terrain after the final unit types are known.
        if !ask_conversion.contains(unit_id)
            && let Some(terrain) = terrain_movement_restriction(
                &game.map,
                to,
                unit,
                ignore_terrain,
                hannibal,
                terracing,
            )
        {
            unit.movement_restrictions.push(terrain);
        }

        for id in carried_units(*unit_id, &game.players[player_index]) {
            set_unit_position(player_index, id, to, game);
        }
    }

    if let Some(from) = nomad {
        crate::content::civilizations::huns::finish_city_move(game, player_index, from, to);
    }
    if !to_ship.is_empty() {
        game.log(
            player_index,
            &EventOrigin::SpecialAdvance(SpecialAdvance::ShipConstruction),
            &format!("Convert {} to ships", to_ship.to_string(None)),
        );
        if let Movement(move_state) = &mut game.state {
            move_state.current_move = CurrentMove::Embark {
                source: from,
                destination: to,
            };
        } else {
            panic!("expected movement state, but got: {:?}", game.state)
        }
    }

    if !ask_conversion.is_empty() {
        on_ship_construction_conversion(game, player_index, ask_conversion);
    }
}

/// Finish only a Ship Construction landing, not ordinary sea transport.
pub(crate) fn complete_ship_construction_landing(
    game: &mut Game,
    player_index: usize,
    ships: &[u32],
    unloaded: &[u32],
) {
    let landed = ships.iter().chain(unloaded).copied().unique().collect_vec();
    let player = game.player(player_index);
    let hannibal = crate::content::civilizations::carthage::ignores_mountains(player, &landed);
    let terracing = player.has_special_advance(SpecialAdvance::Terracing);
    for id in landed {
        let unit = game.players[player_index].get_unit_mut(id);
        // Sea-to-land Ship Construction cannot use a Roads route. Apply the
        // ordinary arrival policy to the final types, including army cargo.
        if let Some(terrain) =
            terrain_movement_restriction(&game.map, unit.position, unit, false, hannibal, terracing)
            && !unit.movement_restrictions.contains(&terrain)
        {
            unit.movement_restrictions.push(terrain);
        }
    }
    if let Movement(state) = &mut game.state {
        for id in unloaded {
            if !state.moved_units.contains(id) {
                state.moved_units.push(*id);
            }
        }
    }
}

pub(crate) fn on_ship_construction_conversion(
    game: &mut Game,
    player_index: usize,
    ask_conversion: Vec<u32>,
) {
    let _ = game.trigger_persistent_event(
        &[player_index],
        |events| &mut events.ship_construction_conversion,
        ask_conversion,
        PersistentEventType::ShipConstructionConversion,
    );
}

#[derive(Clone, Debug)]
pub enum MoveDestination {
    Tile(Position, PaymentOptions),
    Carrier(u32),
}

#[derive(Clone, Debug)]
pub struct MoveDestinations {
    pub list: Vec<MoveDestination>,
    pub modifiers: HashSet<EventOrigin>,
}

impl MoveDestinations {
    #[must_use]
    pub fn new(list: Vec<MoveDestination>, modifiers: HashSet<EventOrigin>) -> Self {
        MoveDestinations { list, modifiers }
    }

    #[must_use]
    pub fn empty() -> Self {
        MoveDestinations::new(Vec::new(), HashSet::new())
    }
}

#[must_use]
pub fn possible_move_destinations(
    game: &Game,
    player_index: usize,
    units: &[u32],
    start: Position,
) -> MoveDestinations {
    let player = game.player(player_index);
    let mut modifiers = HashSet::new();

    let mut res = possible_move_routes(player, game, units, start, None)
        .unwrap_or_default()
        .into_iter()
        .map(|route| {
            modifiers.extend(route.cost.modifiers.clone());
            MoveDestination::Tile(route.destination, route.cost)
        })
        .collect_vec();

    player.units.iter().for_each(|u| {
        if u.is_ship()
            && possible_move_routes(player, game, units, start, Some(u.id))
                .is_ok_and(|v| v.iter().any(|route| route.destination == u.position))
        {
            res.push(MoveDestination::Carrier(u.id));
        }
    });
    MoveDestinations::new(res, modifiers)
}

/// # Errors
///
/// Will return `Err` if the unit cannot move.
///
/// # Panics
///
/// Panics if destination tile does not exist
pub fn possible_move_routes(
    player: &Player,
    game: &Game,
    unit_ids: &[u32],
    start: Position,
    embark_carrier_id: Option<u32>,
) -> Result<Vec<MoveRoute>, String> {
    let destinations = move_units_destinations(player, game, unit_ids, start, embark_carrier_id)?;

    if destinations.is_empty() {
        return Err("no valid destinations".to_string());
    }
    Ok(destinations
        .into_iter()
        .filter_map(|(route, r)| r.is_ok().then_some(route))
        .collect_vec())
}

fn assign_sea_cargo_to_ships(player: &mut Player, ships: &[u32], cargo: &[u32], cap: usize) {
    if cargo.is_empty() {
        return;
    }
    let mut ordered_ships: Vec<u32> = ships.to_vec();
    ordered_ships.sort_by_key(|&id| (!player.get_unit(id).pirate, id));
    let mut counts = vec![0usize; ordered_ships.len()];
    let mut cargo_iter = cargo.iter().copied();
    // Put at least one unit onto any departing pirate ship first so Carthage
    // guard_moves sees an escorted pirate when moving pirates alone.
    for (i, &ship_id) in ordered_ships.iter().enumerate() {
        if !player.get_unit(ship_id).pirate || counts[i] >= cap {
            continue;
        }
        if let Some(unit_id) = cargo_iter.next() {
            player.get_unit_mut(unit_id).carrier_id = Some(ship_id);
            counts[i] += 1;
        }
    }
    let mut ship_idx = 0;
    for unit_id in cargo_iter {
        while counts[ship_idx] >= cap {
            ship_idx += 1;
        }
        let ship_id = ordered_ships[ship_idx];
        player.get_unit_mut(unit_id).carrier_id = Some(ship_id);
        counts[ship_idx] += 1;
    }
}

/// Reassigns `carrier_id` for all transported land units in a sea space so `ships`
/// carry `cargo` and staying ships carry the remaining transported land units.
///
/// # Errors
///
/// Returns `Err` if `ships` or `cargo` are invalid, duplicate, not at the same
/// sea tile, or exceed departing/staying ship capacity.
pub fn reassign_sea_cargo(
    game: &mut Game,
    player: usize,
    ships: &[u32],
    cargo: &[u32],
) -> Result<(), String> {
    let invalid = || "Invalid sea transport assignment".to_string();
    if ships.is_empty() {
        return Err(invalid());
    }
    let p = game.player(player);
    let start = p.try_get_unit(ships[0]).ok_or_else(invalid)?.position;
    if !game.map.is_sea(start) {
        return Err(invalid());
    }
    let mut ship_set = HashSet::with_capacity(ships.len());
    for &id in ships {
        let u = p.try_get_unit(id).ok_or_else(invalid)?;
        if !ship_set.insert(id) || !u.is_ship() || u.position != start {
            return Err(invalid());
        }
    }
    let mut cargo_set = HashSet::with_capacity(cargo.len());
    for &id in cargo {
        let u = p.try_get_unit(id).ok_or_else(invalid)?;
        if !cargo_set.insert(id) || u.position != start || !u.is_land_based() || !u.is_transported()
        {
            return Err(invalid());
        }
    }
    let cap = usize::from(ship_capacity(p));
    let departing_cap = ships.len() * cap;
    let staying_ships: Vec<u32> = p
        .units
        .iter()
        .filter(|u| u.is_ship() && u.position == start && !ship_set.contains(&u.id))
        .map(|u| u.id)
        .collect();
    let staying_cap = staying_ships.len() * cap;
    let all_land: Vec<u32> = p
        .units
        .iter()
        .filter(|u| u.position == start && u.is_land_based() && u.is_transported())
        .map(|u| u.id)
        .collect();
    if cargo.len() > departing_cap {
        return Err("Selected ships cannot carry that many units".into());
    }
    if all_land.len() - cargo.len() > staying_cap {
        return Err("Remaining ships cannot carry the units left behind".into());
    }
    let remaining: Vec<u32> = all_land
        .into_iter()
        .filter(|id| !cargo_set.contains(id))
        .collect();
    let p_mut = game.player_mut(player);
    assign_sea_cargo_to_ships(p_mut, ships, cargo, cap);
    assign_sea_cargo_to_ships(p_mut, &staying_ships, &remaining, cap);
    Ok(())
}

pub(crate) fn validate_transport_move_fields(m: &MoveUnits) -> Result<(), String> {
    if m.embark_carrier_id.is_some()
        || m.embark_pirate.is_some()
        || !m.boarding.is_empty()
        || m.city.is_some()
        || m.attack_pirates
    {
        return Err("Invalid sea transport assignment".into());
    }
    Ok(())
}

pub(crate) fn execute_movement_action(
    game: &mut Game,
    action: MovementAction,
    player_index: usize,
) -> Result<(), String> {
    // Match the movement preview's action gate before boarding or payment.
    // A raw move must not bypass a pending influence/collection continuation.
    if game.state == GameState::Playing && game.context != GameContext::Replay {
        crate::playing_actions::PlayingActionType::MoveUnits.is_available(game, player_index)?;
    }
    if let Move(m) = &action {
        if !m.boarding.is_empty() {
            return execute_boarding(game, player_index, m);
        }
        if let Some(cargo) = &m.transport_units {
            validate_transport_move_fields(m)?;
            let mut preview = game.clone();
            reassign_sea_cargo(&mut preview, player_index, &m.units, cargo)?;
        }
    }
    let player = EventPlayer::new(player_index, move_event_origin());
    match &action {
        Move(m) if m.city.is_some() => player.log(
            game,
            &format!("Move city {} to {}", m.city.unwrap(), m.destination),
        ),
        Move(m) if m.units.is_empty() => {
            player.log(game, "Used a movement actions but moved no units");
        }
        Move(m) => {
            player.add_log_entry(game, ActionLogEntry::move_units(player.get(game), m));
        }
        Stop => player.log(game, "End the movement action"),
    }

    let p = &EventPlayer::new(player_index, move_event_origin());
    if let GameState::Playing = game.state {
        if game.actions_left == 0 && game.context != GameContext::Replay {
            return Err("No actions left".to_string());
        }
        pay_action(game, p);
        reset_cartography(game, player_index);
        game.state = Movement(MoveState::new());
    }

    match action {
        Move(mut m) => {
            crate::content::civilizations::carthage::prepare_move(game, player_index, &mut m)?;
            if m.city.is_some() {
                crate::content::civilizations::huns::execute_city_move(game, p, &m)?;
            } else {
                execute_move_action(game, p, &m)?;
            }

            if !has_any_moves_left(game) {
                game.state = GameState::Playing;
            }
        }
        Stop => {
            game.state = GameState::Playing;
        }
    }

    Ok(())
}

fn can_pirate_ship_sail_with_pool(game: &Game, player: &Player, ship: &Unit) -> bool {
    if !ship.is_ship() || !ship.pirate || !game.map.is_sea(ship.position) {
        return false;
    }
    let Some(land) = player
        .units
        .iter()
        .find(|u| u.position == ship.position && u.is_land_based() && u.is_transported())
    else {
        return false;
    };
    let mut preview = game.clone();
    if reassign_sea_cargo(&mut preview, player.index, &[ship.id], &[land.id]).is_err() {
        return false;
    }
    possible_move_routes(
        preview.player(player.index),
        &preview,
        &[ship.id],
        ship.position,
        None,
    )
    .is_ok_and(|r| !r.is_empty())
}

fn has_any_moves_left(game: &mut Game) -> bool {
    if let Movement(state) = &game.state {
        let p = game.player(game.current_player_index);

        if let CurrentMove::Fleet { units } = &state.current_move
            && !possible_move_destinations(game, p.index, units, p.get_unit(units[0]).position)
                .list
                .is_empty()
        {
            return true;
        }

        crate::content::civilizations::huns::has_city_moves_left(game, p)
            || p.units.iter().any(|unit| {
                let result = possible_move_routes(p, game, &[unit.id], unit.position, None);
                result.is_ok_and(|r| !r.is_empty())
                    || can_embark(game, p, unit)
                    || can_pirate_ship_sail_with_pool(game, p, unit)
            })
    } else {
        false
    }
}

// Validate and execute on a disposable state: no payment, claims or partial loads
// survive a rejected fleet assignment. Carrier namespaces remain distinct.
fn execute_boarding(game: &mut Game, player: usize, m: &MoveUnits) -> Result<(), String> {
    let invalid = || "Invalid fleet boarding assignment".to_string();
    if m.city.is_some()
        || m.attack_pirates
        || m.embark_pirate.is_some()
        || m.embark_carrier_id.is_some()
        || m.transport_units.is_some()
        || !m.payment.is_empty()
        || m.units.is_empty()
    {
        return Err(invalid());
    }
    let p = game.player(player);
    let start = p.try_get_unit(m.units[0]).ok_or_else(invalid)?.position;
    if !game.map.is_land(start)
        || !game.map.is_sea(m.destination)
        || !start.is_neighbor(m.destination)
    {
        return Err(invalid());
    }
    let mut seen = HashSet::new();
    for group in &m.boarding {
        if !group.boarding.is_empty()
            || group.city.is_some()
            || group.attack_pirates
            || group.transport_units.is_some()
            || !group.payment.is_empty()
            || group.destination != m.destination
            || group.units.is_empty()
            || (group.embark_carrier_id.is_some() == group.embark_pirate.is_some())
        {
            return Err(invalid());
        }
        for id in &group.units {
            let u = p.try_get_unit(*id).ok_or_else(invalid)?;
            if !seen.insert(*id)
                || !u.is_land_based()
                || u.carrier_id.is_some()
                || u.position != start
            {
                return Err(invalid());
            }
        }
        if let Some(id) = group.embark_carrier_id {
            let ship = p.try_get_unit(id).ok_or_else(invalid)?;
            if !ship.is_ship() || ship.position != m.destination {
                return Err(invalid());
            }
        }
    }
    if seen.len() != m.units.len() || m.units.iter().any(|id| !seen.remove(id)) {
        return Err(invalid());
    }
    let mut preview = game.clone();
    let mut claimed = std::collections::HashMap::new();
    if m.boarding.iter().any(|g| g.embark_pirate.is_some()) {
        if !p.has_special_advance(SpecialAdvance::PirateAllies) {
            return Err(invalid());
        }
        let pirates = crate::content::civilizations::carthage::pirate_player(game);
        let ships: Vec<_> = game
            .player(pirates)
            .units
            .iter()
            .filter(|u| u.is_ship() && u.position == m.destination)
            .map(|u| u.id)
            .collect();
        if m.boarding
            .iter()
            .filter_map(|g| g.embark_pirate)
            .any(|id| !ships.contains(&id))
        {
            return Err(invalid());
        }
        if p.units.iter().filter(|u| u.is_ship()).count() + ships.len() > 8
            || p.units
                .iter()
                .filter(|u| u.is_ship() && u.position == m.destination)
                .count()
                + ships.len()
                > 4
        {
            return Err(invalid());
        }
        for id in ships {
            claimed.insert(
                id,
                crate::content::civilizations::carthage::claim_pirate(&mut preview, player, id),
            );
        }
    }
    for group in &m.boarding {
        let mut group = group.clone();
        if let Some(id) = group.embark_pirate.take() {
            group.embark_carrier_id = Some(claimed[&id]);
        }
        execute_movement_action(&mut preview, Move(group), player)?;
    }
    *game = preview;
    Ok(())
}

fn execute_move_action(game: &mut Game, player: &EventPlayer, m: &MoveUnits) -> Result<(), String> {
    let (starting_position, dest) = if let Some(cargo) = &m.transport_units {
        validate_transport_move_fields(m)?;
        let mut preview = game.clone();
        reassign_sea_cargo(&mut preview, player.index, &m.units, cargo)?;
        let preview_p = preview.player(player.index);
        if preview_p.event_info.contains_key("Navigator active")
            && !preview_p
                .units
                .iter()
                .find(|u| u.unit_type == UnitType::Leader(crate::leader::Leader::Hanno))
                .is_some_and(|h| cargo.contains(&h.id))
        {
            return Err("Navigator must move ships from Hanno's sea space".into());
        }
        let starting_position = preview_p.get_unit(m.units[0]).position;
        let destinations = move_units_destinations(
            preview_p,
            &preview,
            &m.units,
            starting_position,
            m.embark_carrier_id,
        )?;
        let (dest, result) = destinations
            .iter()
            .find(|(route, result)| {
                route.destination == m.destination
                    && result.is_ok()
                    && route.cost.is_valid_payment(&m.payment)
            })
            .map_or_else(
                || {
                    Err(format!(
                        "destination {} not found in {:?}",
                        m.destination, destinations
                    ))
                },
                |(dest, r)| Ok((dest.clone(), r.clone())),
            )?;
        result?;
        reassign_sea_cargo(game, player.index, &m.units, cargo)?;
        (starting_position, dest)
    } else {
        let p = player.get(game);
        let starting_position = p
            .get_unit(*m.units.first().expect(
                "instead of providing no units to move a stop movement actions should be done",
            ))
            .position;
        let destinations =
            move_units_destinations(p, game, &m.units, starting_position, m.embark_carrier_id)?;
        let (dest, result) = destinations
            .iter()
            .find(|(route, result)| {
                route.destination == m.destination
                    && result.is_ok()
                    && route.cost.is_valid_payment(&m.payment)
            })
            .map_or_else(
                || {
                    Err(format!(
                        "destination {} not found in {:?}",
                        m.destination, destinations
                    ))
                },
                |(dest, r)| Ok((dest.clone(), r.clone())),
            )?;
        result?;
        (starting_position, dest)
    };

    let ignore_terrain = dest.ignore_terrain_movement_restrictions;
    let c = &dest.cost;
    if c.is_free() {
        assert_eq!(m.payment, ResourcePile::empty(), "payment should be empty");
    } else {
        pay_cost(
            game,
            player.index,
            &PaymentRequest::mandatory(dest.cost.clone(), "move units"),
            &m.payment,
        );
    }

    if dest
        .cost
        .modifiers
        .contains(&EventOrigin::LeaderAbility("Beloved".to_string()))
    {
        crate::content::civilizations::egypt::remove_protection(game, m.destination);
        player.log(
            game,
            &format!("Paid Beloved protection to enter {}", m.destination),
        );
    }

    let current_move = get_current_move(
        game,
        &m.units,
        starting_position,
        m.destination,
        m.embark_carrier_id,
    );
    let Movement(move_state) = &mut game.state else {
        return Err("no move state".to_string());
    };
    move_state.moved_units.extend(m.units.iter());
    move_state.moved_units = move_state.moved_units.iter().unique().copied().collect();

    let legacy_fleet_conversion = game.context == GameContext::Replay
        && matches!(&move_state.current_move, CurrentMove::Fleet { units }
            if *units == m.units.iter().sorted().copied().collect::<Vec<_>>())
        && game.map.is_land(m.destination);
    if !legacy_fleet_conversion
        && (matches!(current_move, CurrentMove::None) || move_state.current_move != current_move)
    {
        move_state.movement_actions_left -= 1;
        move_state.current_move = current_move;
    } else if legacy_fleet_conversion {
        move_state.current_move = CurrentMove::None;
    }
    if !starting_position.is_neighbor(m.destination) {
        // roads move and navigation end the current move
        move_state.current_move = CurrentMove::None;
    }

    // A fleet commits its Move before exploration changes the visible sea areas.
    // Cartography deduplicates per action, including the later physical move.
    if m.units
        .iter()
        .all(|id| game.player(player.index).get_unit(*id).is_ship())
    {
        let info = MoveInfo::new(m.units.clone(), starting_position, m.destination);
        game.trigger_transient_event_with_game_value(
            player.index,
            |e| &mut e.before_move,
            &info,
            &(),
        );
    }

    let dest_terrain = game
        .map
        .get(m.destination)
        .expect("destination should be a valid tile")
        .clone();

    if game
        .player(player.index)
        .event_info
        .contains_key("Navigator active")
    {
        game.player_mut(player.index).event_info.insert(
            "Navigator fleet".into(),
            serde_json::to_string(&m.units).unwrap(),
        );
    }
    if dest_terrain == Unexplored {
        move_to_unexplored_tile(game, player, &m.units, starting_position, m.destination);
    } else if ignore_terrain && game.enemy_player(player.index, m.destination).is_none() {
        // Roads ignore the arrival penalty too, not only existing restrictions
        // while validating the route. Battles still impose their own stop.
        move_units_with_terrain(
            game,
            player.index,
            &m.units,
            m.destination,
            m.embark_carrier_id,
            true,
        );
    } else {
        move_with_possible_combat_on_route(game, player.index, m, dest.roads_retreat_position);
    }

    Ok(())
}

pub(crate) type MoveRoutes = Vec<(MoveRoute, Result<(), String>)>;

fn move_units_destinations(
    player: &Player,
    game: &Game,
    unit_ids: &[u32],
    start: Position,
    embark_carrier_id: Option<u32>,
) -> Result<MoveRoutes, String> {
    let (moved_units, movement_actions_left, current_move) = if let Movement(m) = &game.state {
        (&m.moved_units, m.movement_actions_left, &m.current_move)
    } else {
        (&vec![], 1, &CurrentMove::None)
    };

    let units = unit_ids
        .iter()
        .map(|id| player.get_unit(*id))
        .collect::<Vec<_>>();

    if units.is_empty() {
        return Err("no units to move".to_string());
    }
    if embark_carrier_id.is_some_and(|id| {
        let player_index = player.index;
        (carried_units(id, &game.players[player_index]).len() + units.len()) as u8
            > ship_capacity(player)
    }) {
        return Err("carrier capacity exceeded".to_string());
    }

    let carrier_position = embark_carrier_id.map(|id| player.get_unit(id).position);

    let mut stack_size = 0;
    let mut movement_restrictions = vec![];

    for unit in &units {
        movement_restrictions.extend(unit.movement_restrictions.iter().filter(|r| {
            !(**r == MovementRestriction::Mountain
                && (crate::content::civilizations::carthage::ignores_mountains(player, unit_ids)
                    || player.has_special_advance(SpecialAdvance::Terracing)
                        && (unit.is_settler() || unit.unit_type.is_leader())))
        }));
        check_can_move(game, player, start, embark_carrier_id, unit)?;
        if unit.is_army_unit() {
            stack_size += 1;
        }
    }

    Ok({
        let mut routes = move_routes(start, player, unit_ids, game, embark_carrier_id, stack_size);
        if player.event_info.contains_key("Attack Pirates")
            && game
                .players
                .iter()
                .any(|p| p.civilization.is_pirates() && !p.get_units(start).is_empty())
        {
            routes.push(crate::move_routes::MoveRoute {
                destination: start,
                cost: PaymentOptions::free(),
                ignore_terrain_movement_restrictions: false,
                roads_retreat_position: None,
            });
        }
        routes
    }
    .into_iter()
    .map(|route| {
        let result = move_route_result(
            player,
            game,
            unit_ids,
            start,
            embark_carrier_id,
            moved_units,
            movement_actions_left,
            current_move,
            &units,
            carrier_position,
            stack_size,
            &mut movement_restrictions,
            &route,
        );
        (route, result)
    })
    .collect_vec())
}

#[allow(clippy::too_many_arguments)]
fn move_route_result(
    player: &Player,
    game: &Game,
    unit_ids: &[u32],
    start: Position,
    embark_carrier_id: Option<u32>,
    moved_units: &[u32],
    movement_actions_left: u32,
    current_move: &CurrentMove,
    units: &Vec<&Unit>,
    carrier_position: Option<Position>,
    stack_size: usize,
    movement_restrictions: &mut Vec<&MovementRestriction>,
    route: &MoveRoute,
) -> Result<(), String> {
    if !player.can_afford(&route.cost) {
        return Err("not enough resources".to_string());
    }

    is_move_restricted(player, game, stack_size, movement_restrictions, route)?;

    let dest = route.destination;
    if !crate::content::civilizations::carthage::guard_moves(player, unit_ids) {
        return Err("Allied pirates must move with one of your colored units".into());
    }
    if player.event_info.contains_key("Navigator active")
        && !crate::content::civilizations::carthage::navigator_can_move_with(player, unit_ids)
    {
        return Err("Navigator must move ships from Hanno's sea space".into());
    }
    if game.map.is_sea(dest)
        && player.civilization.name == "Carthage"
        && embark_carrier_id.is_none()
    {
        let own = player
            .get_units(dest)
            .iter()
            .filter(|u| u.is_ship() && !unit_ids.contains(&u.id))
            .count();
        let neutral = if player.has_special_advance(SpecialAdvance::PirateAllies)
            && !player.event_info.contains_key("Attack Pirates")
        {
            game.players
                .iter()
                .filter(|p| p.civilization.is_pirates())
                .map(|p| p.get_units(dest).len())
                .sum()
        } else {
            0
        };
        if own + neutral + units.iter().filter(|u| u.is_ship()).count() > 4 {
            return Err("Carthage may have at most 4 Ships in one space".into());
        }
    }
    if (game.map.is_land(start) || (!game.map.is_sea(dest) && game.context != GameContext::Replay))
        && stack_size > 0
        && player
            .get_units(dest)
            .iter()
            .filter(|unit| unit.is_army_unit() && !unit.is_transported())
            .count()
            + stack_size
            > if units
                .iter()
                .any(|u| u.unit_type == UnitType::Leader(crate::leader::Leader::Xerxes))
            {
                5
            } else {
                crate::content::civilizations::persia::stack_limit(player, dest)
            }
    {
        return Err("stack limit exceeded".to_string());
    }

    is_valid_movement_type(game, units, carrier_position, dest)?;

    // Embarking is still a land unit's move, even when several ships share
    // one group allocation. Only a continuing fleet may move the same units.
    if embark_carrier_id.is_some() && unit_ids.iter().any(|id| moved_units.contains(id)) {
        return Err("some units already moved".to_string());
    }

    let next_move = get_current_move(game, unit_ids, start, dest, embark_carrier_id);
    let legacy_fleet_conversion = game.context == GameContext::Replay
        && matches!(current_move, CurrentMove::Fleet { units: fleet_units }
            if *fleet_units == unit_ids.iter().sorted().copied().collect::<Vec<_>>())
        && is_ship_construction_move(game, units, dest);
    if !legacy_fleet_conversion
        && (matches!(current_move, CurrentMove::None) || *current_move != next_move)
    {
        if movement_actions_left == 0 {
            return Err("no movement actions left".to_string());
        }

        if unit_ids.iter().any(|id| moved_units.contains(id)) {
            return Err("some units already moved".to_string());
        }
    } else if !legacy_fleet_conversion
        && let CurrentMove::Fleet { units: fleet_units } = current_move
    {
        // Prevent infinite free-move ping-pong cycles (e.g. A -> B -> A -> B) that could
        // grow `game.log` / `board_history` without bound in a single continuous Fleet move.
        if fleet_edge_already_sailed(game, player.index, fleet_units, start, dest) {
            return Err("fleet already sailed this route in the current move".to_string());
        }
    }
    Ok(())
}

/// Returns `true` if `fleet_units` already sailed the directed edge `(start -> dest)`
/// during the current unbroken `CurrentMove::Fleet` streak in the active turn.
fn fleet_edge_already_sailed(
    game: &Game,
    player_index: usize,
    fleet_units: &[u32],
    start: Position,
    dest: Position,
) -> bool {
    let Some(turn) = game
        .log
        .last()
        .and_then(|age| age.rounds.last())
        .and_then(|round| round.turns.last())
    else {
        return false;
    };
    for (rev_idx, entry) in turn.actions.iter().rev().enumerate() {
        if entry.player != player_index {
            break;
        }
        let crate::action::Action::Movement(MovementAction::Move(prev)) = &entry.action else {
            break;
        };
        let mut prev_sorted = prev.units.clone();
        prev_sorted.sort_unstable();
        if prev_sorted != fleet_units {
            break;
        }
        let prev_start = entry.items.iter().find_map(|item| {
            if let ActionLogEntry::Move(m) = &item.entry {
                Some(m.start)
            } else {
                None
            }
        });
        // `execute_movement_action` appends the current Move's log item before calling
        // `execute_move_action` -> `validate_move_units`, so skip that in-progress tail entry
        // (its `start` is the ship's current position before the move happens).
        if rev_idx == 0 && prev_start == Some(start) && prev.destination == dest {
            continue;
        }
        if prev_start == Some(start) && prev.destination == dest {
            return true;
        }
    }
    false
}

fn is_move_restricted(
    player: &Player,
    game: &Game,
    stack_size: usize,
    movement_restrictions: &Vec<&MovementRestriction>,
    route: &MoveRoute,
) -> Result<(), String> {
    if movement_restrictions.contains(&&MovementRestriction::Navigator) {
        return Err("These units cannot move again this turn".into());
    }
    if movement_restrictions.contains(&&MovementRestriction::Battle) {
        return Err("battle movement restriction".to_string());
    }
    let dest = route.destination;
    let enemy = game.enemy_player(player.index, dest);
    if let Some(defender) = enemy
        && !game.can_attack_player(player.index, defender)
    {
        return Err(if game.are_teammates(player.index, defender) {
            "Teams: you cannot attack a teammate's units or cities".into()
        } else {
            "Builder: you cannot attack another player's units or cities".into()
        });
    }
    let attack = enemy.is_some();
    if attack && game.map.is_land(dest) && stack_size == 0 {
        return Err("no army units to attack".to_string());
    }

    if !route.ignore_terrain_movement_restrictions {
        if movement_restrictions
            .iter()
            .contains(&&MovementRestriction::Mountain)
        {
            return Err("mountain movement restriction".to_string());
        }
        if attack
            && movement_restrictions
                .iter()
                .contains(&&MovementRestriction::Forest)
        {
            return Err("forest movement attack restriction".to_string());
        }
    }
    // this restriction can't be ignored
    if attack
        && game
            .try_get_any_city(dest)
            .is_some_and(|city| city.pieces.wonders.contains(&Wonder::GreatGardens))
        && movement_restrictions.contains(&(&MovementRestriction::Fertile))
    {
        return Err("fertile movement attack great gardens restriction".to_string());
    }
    Ok(())
}

fn check_can_move(
    game: &Game,
    player: &Player,
    start: Position,
    embark_carrier_id: Option<u32>,
    unit: &Unit,
) -> Result<(), String> {
    if unit.position != start {
        return Err("the unit should be at the starting position".to_string());
    }
    if let Some(embark_carrier_id) = embark_carrier_id {
        if !unit.is_land_based() {
            return Err("the unit should be land-based to embark".to_string());
        }
        if game.context != GameContext::Replay
            && (unit.is_transported() || !game.map.is_land(start))
        {
            return Err("units aboard a ship cannot embark onto another ship".to_string());
        }
        let carrier = player.get_unit(embark_carrier_id);
        if !carrier.is_ship() {
            return Err("the carrier should be a ship".to_string());
        }
    }
    if unit.is_army_unit() && !player.can_use_advance(ARMY_MOVEMENT_REQUIRED_ADVANCE) {
        return Err("army movement advance missing".to_string());
    }
    Ok(())
}

fn is_valid_movement_type(
    game: &Game,
    units: &Vec<&Unit>,
    embark_position: Option<Position>,
    dest: Position,
) -> Result<(), String> {
    if let Some(embark_position) = embark_position {
        return if dest == embark_position {
            Ok(())
        } else {
            Err("the destination should be the carrier position".to_string())
        };
    }

    if !is_ship_construction_move(game, units, dest) {
        for unit in units {
            if unit.is_land_based() && game.map.is_sea(dest) {
                return Err("the destination should be land".to_string());
            }
            if unit.is_ship() && game.map.is_land(dest) {
                return Err("the destination should be sea".to_string());
            }
        }
    }
    Ok(())
}

fn terrain_movement_restriction(
    map: &Map,
    destination: Position,
    unit: &Unit,
    ignore_terrain: bool,
    hannibal: bool,
    terracing: bool,
) -> Option<MovementRestriction> {
    let terrain = map
        .get(destination)
        .expect("the destination position should exist on the map");
    match terrain.movement_terrain() {
        Fertile => Some(MovementRestriction::Fertile),
        Mountain => Some(MovementRestriction::Mountain),
        Forest if unit.is_army_unit() => Some(MovementRestriction::Forest),
        _ => None,
    }
    .filter(|terrain| {
        !(ignore_terrain
            && matches!(
                terrain,
                MovementRestriction::Mountain | MovementRestriction::Forest
            ))
            && !(hannibal && *terrain == MovementRestriction::Mountain)
            && !(terracing
                && *terrain == MovementRestriction::Mountain
                && (unit.is_settler() || unit.unit_type.is_leader()))
    })
}

#[must_use]
fn can_embark(game: &Game, player: &Player, unit: &Unit) -> bool {
    if !unit.is_land_based()
        || (game.context != GameContext::Replay
            && (unit.is_transported() || !game.map.is_land(unit.position)))
    {
        return false;
    }
    if player.units.iter().filter(|u| u.is_ship()).any(|ship| {
        possible_move_routes(player, game, &[unit.id], unit.position, Some(ship.id))
            .is_ok_and(|r| !r.is_empty())
    }) {
        return true;
    }
    if player.has_special_advance(crate::special_advance::SpecialAdvance::PirateAllies) {
        let pirates = crate::content::civilizations::carthage::pirate_player(game);
        for ship in &game.player(pirates).units {
            let mut preview = game.clone();
            let carrier = crate::content::civilizations::carthage::claim_pirate(
                &mut preview,
                player.index,
                ship.id,
            );
            if possible_move_routes(
                preview.player(player.index),
                &preview,
                &[unit.id],
                unit.position,
                Some(carrier),
            )
            .is_ok_and(|r| !r.is_empty())
            {
                return true;
            }
        }
    }
    false
}

#[must_use]
pub fn move_event_origin() -> EventOrigin {
    EventOrigin::Ability("Move".to_string())
}

// A free Move action is distinct even when the action-point count is unchanged.
pub(crate) fn reset_cartography(game: &mut Game, player: usize) {
    for key in ["Cartography", "Cartography-navigation"] {
        game.player_mut(player).event_info.remove(key);
    }
}
