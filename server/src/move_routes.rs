use crate::advance::Advance;
use crate::content::action_cards::negotiation::negotiations_partner;
use crate::content::incidents::great_diplomat::{DIPLOMAT_ID, diplomatic_relations_partner};
use crate::events::EventOrigin;
use crate::game::Game;
use crate::map::Map;
use crate::movement::move_event_origin;
use crate::payment::PaymentOptions;
use crate::player::Player;
use crate::position::Position;
use crate::resource_pile::ResourcePile;
use crate::special_advance::SpecialAdvance;
use itertools::Itertools;
use pathfinding::prelude::astar;

#[derive(Debug, Clone)]
pub struct MoveRoute {
    pub destination: Position,
    pub cost: PaymentOptions,
    pub ignore_terrain_movement_restrictions: bool,
    /// The last legal intermediate tile of a two-step Roads attack, selected
    /// alongside the route rather than recomputed when combat ends.
    pub roads_retreat_position: Option<Position>,
}

impl MoveRoute {
    fn new(
        destination: Position,
        player: &Player,
        cost: ResourcePile,
        modifiers: Vec<EventOrigin>,
    ) -> Self {
        let mut options = PaymentOptions::resources(player, move_event_origin(), cost);
        options.modifiers = modifiers;
        Self {
            destination,
            cost: options,
            ignore_terrain_movement_restrictions: false,
            roads_retreat_position: None,
        }
    }
}

#[must_use]
pub(crate) fn move_routes(
    starting: Position,
    player: &Player,
    units: &[u32],
    game: &Game,
    embark_carrier_id: Option<u32>,
    stack_size: usize,
) -> Vec<MoveRoute> {
    let mut base: Vec<MoveRoute> = starting
        .neighbors()
        .iter()
        .filter(|&n| game.map.is_inside(*n))
        .map(|&n| MoveRoute::new(n, player, ResourcePile::empty(), vec![]))
        .collect();
    if units.iter().all(|id| player.get_unit(*id).is_ship()) {
        base.extend(sea_routes(player, units, game, starting));
    }
    if player.can_use_advance(Advance::Roads) && embark_carrier_id.is_none() {
        base.extend(reachable_with_roads(player, units, game, stack_size));
    }
    add_diplomatic_relations(player, game, &mut base);
    add_negotiations(player, game, &mut base);
    for route in &mut base {
        if let Some(city) = game.try_get_any_city(route.destination) {
            if city.player_index != player.index {
                let count = crate::content::civilizations::egypt::protection(
                    game.player(city.player_index),
                    city.position,
                );
                if count > 0 {
                    route.cost.default += ResourcePile::culture_tokens(count);
                    route
                        .cost
                        .modifiers
                        .push(EventOrigin::LeaderAbility("Beloved".to_string()));
                }
            }
        }
    }
    base
}

fn add_diplomatic_relations(player: &Player, game: &Game, base: &mut Vec<MoveRoute>) {
    if let Some(partner) = diplomatic_relations_partner(game, player.index) {
        let partner = game.player(partner);
        for r in base {
            if !partner.get_units(r.destination).is_empty()
                || partner.try_get_city(r.destination).is_some()
            {
                r.cost.default += ResourcePile::culture_tokens(2);
                r.cost.modifiers.push(EventOrigin::Incident(DIPLOMAT_ID));
            }
        }
    }
}

fn add_negotiations(player: &Player, game: &Game, base: &mut Vec<MoveRoute>) {
    if let Some(partner) = negotiations_partner(game, player.index) {
        let partner = game.player(partner);
        base.retain(|r| {
            partner.get_units(r.destination).is_empty()
                && !partner
                    .cities
                    .iter()
                    .any(|city| city.position == r.destination)
        });
    }
}

#[must_use]
fn reachable_with_roads(
    player: &Player,
    units: &[u32],
    game: &Game,
    stack_size: usize,
) -> Vec<MoveRoute> {
    let start = units.iter().find_map(|&id| {
        let unit = player.get_unit(id);
        if unit.is_land_based() {
            Some(unit.position)
        } else {
            None
        }
    });

    if let Some(start) = start {
        let map = &game.map;
        if map.is_sea(start) {
            // not for disembarking
            return vec![];
        }

        let moving_xerxes = units.iter().any(|id| {
            player.get_unit(*id).unit_type
                == crate::unit::UnitType::Leader(crate::leader::Leader::Xerxes)
        });
        let roman_roads = player.has_special_advance(SpecialAdvance::RomanRoads);
        let mut routes: Vec<MoveRoute> =
            next_road_step(player, game, start, stack_size, moving_xerxes, |_| false)
                .into_iter()
                .flat_map(|middle| {
                    next_road_step(player, game, middle, stack_size, moving_xerxes, |_| true)
                        .into_iter()
                        .map(move |destination| (destination, Some(middle)))
                })
                .chain(
                    next_road_step(player, game, start, stack_size, moving_xerxes, |_| true)
                        .into_iter()
                        .map(|destination| (destination, None)),
                )
                // Preserve the existing destination-first route ordering. The
                // predecessor comes from that same validated two-step path.
                .unique_by(|(destination, _)| *destination)
                .filter_map(|(destination, middle)| {
                    let mut route = road_route(
                        player,
                        start,
                        destination,
                        roman_roads,
                        vec![EventOrigin::Advance(Advance::Roads)],
                    )?;
                    // A paid Roads attack on an adjacent tile retreats to its
                    // real origin, even if a two-step detour was enumerated first.
                    if !start.is_neighbor(destination) {
                        route.roads_retreat_position = middle;
                    }
                    Some(route)
                })
                .collect();

        if roman_roads {
            routes.extend(roman_roads_routes(
                player,
                game,
                start,
                stack_size,
                moving_xerxes,
            ));
        }

        return routes;
    }
    vec![]
}

const ROMAN_ROADS_LENGTH: u8 = 4;

fn roman_roads_routes(
    player: &Player,
    game: &Game,
    start: Position,
    stack_size: usize,
    moving_xerxes: bool,
) -> Vec<MoveRoute> {
    if game.try_get_any_city(start).is_none() {
        return vec![];
    }

    player
        .cities
        .iter()
        .filter_map(|city| {
            let distance = city.position.distance(start) as u8;
            if distance > ROMAN_ROADS_LENGTH {
                return None;
            }
            let dst = city.position;

            let len = astar(
                &start,
                |p| {
                    next_road_step(player, game, *p, stack_size, moving_xerxes, |p| *p == dst)
                        .iter()
                        .map(|&n| (n, 1))
                        .collect_vec()
                },
                |p| p.distance(dst),
                |&p| p == dst,
            )
            .map_or(u8::MAX, |(_path, len)| len as u8);
            if len > ROMAN_ROADS_LENGTH {
                return None;
            }
            road_route(
                player,
                start,
                dst,
                false,
                vec![EventOrigin::SpecialAdvance(SpecialAdvance::RomanRoads)],
            )
        })
        .collect()
}

fn road_route(
    player: &Player,
    start: Position,
    destination: Position,
    ignore_city_to_city: bool,
    modifiers: Vec<EventOrigin>,
) -> Option<MoveRoute> {
    if destination == start {
        // A Roads move must actually change spaces.
        return None;
    }

    // but can stop on enemy units

    let from_city = player.try_get_city(start).is_some();
    let to_city = player.try_get_city(destination).is_some();
    if !from_city && !to_city {
        return None;
    }
    if from_city && to_city && ignore_city_to_city {
        return None;
    }

    let mut route = MoveRoute::new(
        destination,
        player,
        ResourcePile::ore(1) + ResourcePile::food(1),
        modifiers,
    );
    route.ignore_terrain_movement_restrictions = true;
    Some(route)
}

fn next_road_step(
    player: &Player,
    game: &Game,
    from: Position,
    stack_size: usize,
    moving_xerxes: bool,
    allow_enemy: impl Fn(&Position) -> bool,
) -> Vec<Position> {
    // don't move over enemy units or cities
    from.neighbors()
        .into_iter()
        .filter(|to| {
            let on_target = player
                .get_units(*to)
                .iter()
                .filter(|unit| unit.is_army_unit())
                .count();
            game.map.is_land(*to)
                && (allow_enemy(to) || game.enemy_player(player.index, *to).is_none())
                && on_target + stack_size
                    <= if moving_xerxes {
                        5
                    } else {
                        crate::content::civilizations::persia::stack_limit(player, *to)
                    }
        })
        .collect_vec()
}

/// A fleet may cross its connected sea area, use one Navigation passage, then
/// cross the destination sea area. Enemy ships and unexplored regions are endpoints.
pub(crate) fn sea_routes(
    player: &Player,
    units: &[u32],
    game: &Game,
    start: Position,
) -> Vec<MoveRoute> {
    use std::collections::{HashSet, VecDeque};
    let mut seen = HashSet::new();
    let mut queue = VecDeque::from([(start, false)]);
    let mut routes = vec![];
    while let Some((position, navigation)) = queue.pop_front() {
        if !seen.insert((position, navigation)) {
            continue;
        }
        if position != start {
            routes.push(MoveRoute::new(
                position,
                player,
                ResourcePile::empty(),
                if navigation {
                    vec![EventOrigin::Advance(Advance::Navigation)]
                } else {
                    vec![]
                },
            ));
            if game.map.is_unexplored(position)
                || game.enemy_player(player.index, position).is_some()
            {
                continue;
            }
            // Passing through a space must respect the same fleet stacking limit.
            if player.civilization.name == "Carthage" {
                let ships = player
                    .get_units(position)
                    .iter()
                    .filter(|u| u.is_ship() && !units.contains(&u.id))
                    .count();
                let pirates = if player.has_special_advance(SpecialAdvance::PirateAllies) {
                    game.players
                        .iter()
                        .filter(|p| p.civilization.is_pirates())
                        .map(|p| p.get_units(position).len())
                        .sum()
                } else {
                    0
                };
                if ships + pirates + units.len() > 4 {
                    continue;
                }
            }
            // Do not silently traverse diplomatic tolls or forbidden spaces.
            if diplomatic_relations_partner(game, player.index)
                .is_some_and(|p| !game.player(p).get_units(position).is_empty())
                || negotiations_partner(game, player.index)
                    .is_some_and(|p| !game.player(p).get_units(position).is_empty())
            {
                continue;
            }
        }
        for next in position.neighbors() {
            if game.map.is_sea(next) || game.map.is_unexplored(next) {
                queue.push_back((next, navigation));
            }
        }
        if !navigation && player.can_use_advance(Advance::Navigation) {
            for next in navigation_destinations(&game.map, position) {
                if next != position {
                    queue.push_back((next, true));
                }
            }
        }
    }
    // A direct sea route takes precedence over a Navigation route to the same space.
    routes.sort_by_key(|r| !r.cost.modifiers.is_empty());
    routes
        .into_iter()
        .filter(|r| r.destination != start)
        .unique_by(|r| r.destination)
        .collect()
}

fn connected_sea_area(map: &Map, start: Position) -> std::collections::HashSet<Position> {
    use std::collections::{HashSet, VecDeque};
    let mut area = HashSet::new();
    if !map.is_sea(start) {
        return area;
    }
    let mut queue = VecDeque::from([start]);
    while let Some(pos) = queue.pop_front() {
        if !area.insert(pos) {
            continue;
        }
        for next in pos.neighbors() {
            if map.is_sea(next) && !area.contains(&next) {
                queue.push_back(next);
            }
        }
    }
    area
}

/// Edge tiles reachable via one Navigation deep-sea passage in one perimeter direction.
/// Exiting from any edge tile of the starting sea group bypasses enemies on other edge tiles
/// of that group, crosses land in deep sea, and may enter the next sea group at any of its
/// edge tiles (or stop at the first unexplored edge tile).
fn navigation_targets_in_direction(
    map: &Map,
    start: Position,
    start_area: &std::collections::HashSet<Position>,
    perimeter_dir: impl Iterator<Item = Position>,
) -> Vec<Position> {
    let mut targets = Vec::new();
    let mut left_start_area = false;
    let mut target_area: Option<std::collections::HashSet<Position>> = None;

    for tile in perimeter_dir {
        if tile == start {
            break;
        }
        if !left_start_area {
            if start_area.contains(&tile) {
                // Edge tiles of the starting sea group can also be re-entered from deep sea
                // (e.g. bypassing an enemy ship along the same coast) while continuing toward
                // the next sea group or unexplored edge tile.
                targets.push(tile);
                continue;
            }
            left_start_area = true;
        }
        if let Some(area) = &target_area {
            if map.is_unexplored(tile) {
                break;
            }
            if map.is_sea(tile) {
                if area.contains(&tile) {
                    targets.push(tile);
                } else {
                    break;
                }
            }
        } else if map.is_unexplored(tile) {
            targets.push(tile);
            break;
        } else if map.is_sea(tile) {
            let area = connected_sea_area(map, tile);
            targets.push(tile);
            target_area = Some(area);
        }
    }
    targets
}

/// All edge destinations reachable from `start` via one Navigation passage along the map edge.
pub(crate) fn navigation_destinations(map: &Map, start: Position) -> Vec<Position> {
    if !start.neighbors().iter().any(|p| map.is_outside(*p)) {
        return vec![];
    }
    let perimeter = find_perimeter(map, start);
    if perimeter.len() <= 1 {
        return vec![];
    }
    let start_area = connected_sea_area(map, start);
    let mut targets =
        navigation_targets_in_direction(map, start, &start_area, perimeter.iter().skip(1).copied());
    targets.extend(navigation_targets_in_direction(
        map,
        start,
        &start_area,
        perimeter.iter().skip(1).rev().copied(),
    ));
    targets.into_iter().unique().collect()
}

/// Visible perimeter paths, ending at the first sea or unexplored tile in each direction.
pub(crate) fn navigation_paths(map: &Map, start: Position) -> Vec<Vec<Position>> {
    if !start.neighbors().iter().any(|p| map.is_outside(*p)) {
        return vec![];
    }
    let perimeter = find_perimeter(map, start);
    let target =
        |(_, p): &(usize, &Position)| **p != start && (map.is_sea(**p) || map.is_unexplored(**p));
    let first = perimeter.iter().enumerate().skip(1).find(target);
    let last = perimeter.iter().enumerate().skip(1).rfind(target);
    let mut paths = vec![];
    if let Some((i, _)) = first {
        paths.push(perimeter[..=i].to_vec());
    }
    if let Some((i, _)) = last {
        paths.push(
            std::iter::once(start)
                .chain(perimeter[i..].iter().rev().copied())
                .collect(),
        );
    }
    paths
}

pub fn find_perimeter(map: &Map, start_tile: Position) -> Vec<Position> {
    let is_inside = |pos: Position| map.is_inside(pos);

    // 1. Find initial facing so that right side is outside
    let mut facing = 0;
    for (dir_idx, nb) in start_tile.neighbors().iter().enumerate() {
        if !is_inside(*nb) {
            // Turn left so right side is outside
            facing = (dir_idx + 1) % 6;
            break;
        }
    }

    let mut path = Vec::new();
    let mut tile = start_tile;

    loop {
        path.push(tile);

        let neighs = tile.neighbors();

        // Try turning right
        let right_dir = (facing + 5) % 6;
        if is_inside(neighs[right_dir]) {
            tile = neighs[right_dir];
            facing = right_dir;
        }
        // Try going straight
        else if is_inside(neighs[facing]) {
            tile = neighs[facing];
        }
        // Turn left until we find an inside tile
        else {
            for _ in 1..6 {
                facing = (facing + 1) % 6;
                if is_inside(neighs[facing]) {
                    tile = neighs[facing];
                    break;
                }
            }
        }

        // Stop when back at starting state
        if tile == start_tile {
            break;
        }
    }

    path
}
