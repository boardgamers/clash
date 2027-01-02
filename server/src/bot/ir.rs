use crate::action::Action;
use crate::advance::Advance;
use crate::ai_collect::total_collect;
use crate::bot::params::BotParams;
use crate::card::HandCard;
use crate::city::{City, MoodState, is_valid_city_terrain_for_player};
use crate::city_pieces::Building;
use crate::content::persistent_events::{
    EventResponse, PersistentEventRequest, PersistentEventType,
};
use crate::events::EventOrigin;
use crate::game::{Game, GameState};
use crate::map::Terrain;
use crate::movement::MovementAction;
use crate::player::Player;
use crate::playing_actions::PlayingAction;
use crate::position::Position;
use crate::resource::ResourceType;
use crate::resource_pile::ResourcePile;
use crate::special_advance::{SpecialAdvance, SpecialAdvanceRequirement};
use crate::unit::{Unit, UnitType};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum GamePhaseIR {
    Early,
    Mid,
    Late,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ActionKindIR {
    FoundCity,
    Collect,
    Advance,
    Construct,
    Recruit,
    Move,
    Happiness,
    Influence,
    ActionCard,
    WonderCard,
    CustomAction,
    ChooseCivilization,
    Response,
    StopMovement,
    EndTurn,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum StrategicTag {
    EarlyExpansion,
    CoreEconomy,
    CityGrowth,
    MoodRecovery,
    MilitaryBuild,
    FavorableAttack,
    UnfavorableAttack,
    Defense,
    Exploration,
    Objective,
    Wonder,
    Tactics,
    SelfHarm,
    Pass,
}

/// Snapshot of strategic board/economy facts computed once per bot decision.
#[derive(Clone, Debug)]
pub struct GameContextIR {
    pub player_index: usize,
    /// Number of rival human opponents (1 = zero-sum 1v1; >=2 = multiplayer).
    pub human_opponents_count: usize,
    pub age: u32,
    pub round: u32,
    pub phase: GamePhaseIR,
    pub actions_left: u32,
    pub cities_count: usize,
    pub target_cities: usize,
    pub settlers_count: usize,
    pub army_count: usize,
    pub target_army: f64,
    pub ships_count: usize,
    pub ports_count: usize,
    pub academies_count: usize,
    pub has_ship_construction: bool,
    pub next_advance_triggers_event: bool,
    pub undefended_adjacent_barbarians: bool,
    /// Minimum `incident_tokens` remaining across all human players (Barbarians only move
    /// when an Event triggers, so high `min_incident_tokens` means Barbarians aren't urgent yet!).
    pub min_incident_tokens: u8,
    pub barbarian_immediacy: f64,
    pub has_advance_card: bool,
    pub needs_culture_for_card: bool,
    pub has_leader: bool,
    pub has_government: bool,
    pub has_tactics: bool,
    /// Count of distinct economic building trees unlocked (Writing/Academy, Bartering/Market,
    /// Myths/Temple, Fishing/Port on coast, Astronomy/Observatory). Drives tree diversity!
    pub econ_building_techs_count: usize,
    pub has_econ_building_tech: bool,
    /// Cities facing an immediate human enemy or adjacent Barbarian army (warrants Fortress).
    pub fortress_needed_cities: Vec<Position>,
    /// Number of Fortresses currently built in non-threatened cities (enforces diminishing returns).
    pub safe_fortresses_count: usize,
    /// True for maritime/coastal civilizations (Vikings, Phoenicia, Carthage, Greece, Japan)
    /// or empires with 2+ coastal cities.
    pub is_water_civ: bool,
    pub coastal_cities: usize,
    pub fertile_adjacent: usize,
    pub barren_adjacent: usize,
    pub mountain_forest_adjacent: usize,
    pub near_resource_cap: bool,
    pub resources: ResourcePile,
    pub resource_limit: ResourcePile,
    /// Dynamic multiplier per resource type based on scarcity & storage headroom.
    pub resource_need: HashMap<ResourceType, f64>,
    /// Valid revealed city founding sites paired with site quality score.
    pub city_sites: Vec<(Position, f64)>,
    /// Own cities that are undefended or near enemy units / Barbarian spawn cities.
    pub threatened_cities: Vec<Position>,
    /// Amphibious sea-raid threat strength against each coastal own city (from rival human
    /// Ships carrying or adjacent to land army units that can contest its adjacent sea hex!).
    pub coastal_sea_threats: BTreeMap<Position, f64>,
    /// Number of held objective cards asking for a Government advance (`"Government"`).
    pub objective_government_count: usize,
    /// True if holding `"Happy Population"` objective card.
    pub objective_wants_happy_cities: bool,
    /// Advance groups (`Culture` / `Science` / `Education`) boosted by held objective cards.
    pub objective_advance_groups: Vec<crate::content::advances::AdvanceGroup>,
    /// Barbarian cities within threat radius of any own city.
    pub nearby_barbarian_cities: Vec<Position>,
    /// Enemy/barbarian cities with a Fortress within distance 4 of own empire.
    pub nearby_enemy_fortresses: usize,
    /// Pirate ships within distance 3 of any own city (hunting opportunity for Port + Ship,
    /// NOT a land threat that warrants building a Fortress!).
    pub nearby_pirate_ships: usize,
    /// Enemy (human or barbarian) cities: `(position, is_barbarian, defender_strength)`.
    pub enemy_cities: Vec<(Position, bool, f64)>,
    /// Enemy LAND armies on the map: `(position, is_barbarian, strength)`.
    /// Ships/Pirates are tracked separately because ships cannot capture land cities!
    pub enemy_stacks: Vec<(Position, bool, f64)>,
    /// Advances that directly unlock one of this civilization's locked special advances.
    pub civ_special_unlocks: Vec<Advance>,
    /// Early-economy/water/collection special unlocks (extra early-game pull).
    pub civ_early_econ_unlocks: Vec<Advance>,
    /// Direct prerequisite advances leading into `civ_special_unlocks`.
    pub civ_special_prereqs: Vec<Advance>,
    /// True if a locked special advance requires `AnyGovernment`.
    pub civ_wants_government: bool,
    /// Advances needed by Wonders currently held in hand.
    pub wonder_prereq_advances: Vec<Advance>,
}

/// Intermediary representation of any candidate `Action` (playing, movement,
/// setup, or event response) so `BotParams` heuristics apply uniformly.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ActionIR {
    pub kind: ActionKindIR,
    pub resources_gained: ResourcePile,
    pub resources_spent: ResourcePile,
    pub wasted_resources: u8,
    pub mood_delta: f64,
    pub vp_gain: f64,
    pub economic_value: f64,
    pub military_delta: f64,
    pub exploration_value: f64,
    pub card_value: f64,
    pub control_delta: f64,
    pub tags: Vec<StrategicTag>,
}

impl ActionIR {
    #[must_use]
    pub fn new(kind: ActionKindIR) -> Self {
        Self {
            kind,
            resources_gained: ResourcePile::empty(),
            resources_spent: ResourcePile::empty(),
            wasted_resources: 0,
            mood_delta: 0.0,
            vp_gain: 0.0,
            economic_value: 0.0,
            military_delta: 0.0,
            exploration_value: 0.0,
            card_value: 0.0,
            control_delta: 0.0,
            tags: Vec::new(),
        }
    }

    pub fn tag(&mut self, tag: StrategicTag) {
        if !self.tags.contains(&tag) {
            self.tags.push(tag);
        }
    }
}

/// Estimate the combat strength of a slice of units (for tactical attack/defense heuristics).
#[must_use]
pub fn stack_combat_strength(units: &[&Unit]) -> f64 {
    units
        .iter()
        .map(|u| unit_combat_strength(u.unit_type))
        .sum()
}

#[must_use]
pub fn unit_combat_strength(unit_type: UnitType) -> f64 {
    match unit_type {
        UnitType::Infantry => 1.0,
        UnitType::Cavalry => 1.35,
        UnitType::Elephant => 1.65,
        UnitType::Ship => 1.2,
        UnitType::Leader(_) => 1.75,
        UnitType::Settler => 0.0,
    }
}

/// Estimate defending strength at `pos` against `attacker_player` (includes city Fortress).
#[must_use]
pub fn defender_strength_at(
    game: &Game,
    attacker: usize,
    pos: Position,
) -> Option<(usize, bool, f64)> {
    for enemy in &game.players {
        if enemy.index == attacker || are_teammates(game, attacker, enemy.index) {
            continue;
        }
        let units: Vec<&Unit> = enemy
            .units
            .iter()
            .filter(|u| u.position == pos && !u.is_transported())
            .collect();
        let city = enemy.try_get_city(pos);
        if units.is_empty() && city.is_none() {
            continue;
        }
        let mut strength = stack_combat_strength(&units);
        if let Some(c) = city {
            if c.pieces.fortress.is_some() {
                strength += 1.4;
            }
            if c.pieces.wonders.contains(&crate::wonder::Wonder::GreatWall) {
                strength += 0.9;
            }
        }
        let is_npc = !enemy.is_human();
        return Some((enemy.index, is_npc, strength));
    }
    None
}

/// Score a land tile as a prospective city founding site based on its surrounding
/// revealed resources and distance from existing cities.
#[must_use]
pub fn score_city_site(game: &Game, player: &Player, pos: Position) -> f64 {
    let Some(center) = game.map.get(pos) else {
        return -10.0;
    };
    if !is_valid_city_terrain_for_player(center, player) {
        return -10.0;
    }
    if game.try_get_any_city(pos).is_some() {
        return -10.0;
    }

    let mut score = 0.0;
    let mut fertile = 0u8;
    let mut forest = 0u8;
    let mut mountain = 0u8;
    let mut water = 0u8;
    let mut unexplored = 0u8;

    for tile_pos in std::iter::once(pos).chain(pos.neighbors()) {
        match game.map.get(tile_pos) {
            Some(Terrain::Fertile) => {
                fertile += 1;
                score += 1.15;
            }
            Some(Terrain::Forest) => {
                forest += 1;
                score += 1.05;
            }
            Some(Terrain::Mountain) => {
                mountain += 1;
                score += 1.0;
            }
            Some(Terrain::Water) => {
                water += 1;
                score += 0.45;
            }
            Some(Terrain::Unexplored) => {
                unexplored += 1;
                score += 0.3;
            }
            _ => {}
        }
    }

    // Bonus for resource diversity (having food + wood + ore nearby is huge in Clash).
    if fertile > 0 && forest > 0 {
        score += 1.2;
    }
    if mountain > 0 && (fertile > 0 || forest > 0) {
        score += 0.8;
    }
    if water > 0 {
        score += 0.35;
    }
    if unexplored > 0 {
        score += 0.25;
    }

    // Avoid crowding right next to our own existing cities (tile overlap wastes collection).
    let min_own_dist = player
        .cities
        .iter()
        .map(|c| c.position.distance(pos))
        .min()
        .unwrap_or(4);
    if min_own_dist <= 1 {
        // Adjacent cities starve each other of collectible tiles (unless running Taxes).
        score -= if player.has_advance(Advance::Taxes) {
            2.5
        } else {
            6.0
        };
    } else if min_own_dist == 2 {
        score += 1.2;
    } else if min_own_dist == 3 {
        score += 1.0;
    } else if min_own_dist >= 4 {
        // Prefer compact, defensible expansion over marching a Settler across the map.
        score -= f64::from(min_own_dist - 3) * 0.75;
    }

    // Avoid founding right next to an enemy army stack or enemy capital.
    let close_enemy_city = game.players.iter().any(|other| {
        other.index != player.index
            && !are_teammates(game, player.index, other.index)
            && other.cities.iter().any(|c| c.position.distance(pos) <= 2)
    });
    if close_enemy_city {
        score -= 1.8;
    }

    // Avoid founding right next to an enemy army stack.
    let adjacent_enemy = game.players.iter().any(|other| {
        other.index != player.index
            && !are_teammates(game, player.index, other.index)
            && other
                .units
                .iter()
                .any(|u| u.unit_type.is_army_unit() && u.position.distance(pos) <= 1)
    });
    if adjacent_enemy {
        score -= 3.5;
    }

    score
}

/// Build the once-per-decision `GameContextIR` for `player_index`.
#[must_use]
pub fn analyze_game(game: &Game, player_index: usize, params: &BotParams) -> GameContextIR {
    let player = game.player(player_index);
    let phase = if game.age <= params.early_age_limit {
        GamePhaseIR::Early
    } else if game.age >= params.late_vp_age {
        GamePhaseIR::Late
    } else {
        GamePhaseIR::Mid
    };

    let human_opponents_count = game
        .players
        .iter()
        .filter(|o| {
            o.is_human() && o.index != player_index && !are_teammates(game, player_index, o.index)
        })
        .count();
    let target_cities = if phase == GamePhaseIR::Early {
        params.target_cities_early
    } else {
        params.target_cities_late
    };

    let cities_count = player.cities.len();
    let settlers_count = player.units.iter().filter(|u| u.is_settler()).count();
    let army_count = player
        .units
        .iter()
        .filter(|u| u.unit_type.is_army_unit())
        .count();
    let ships_count = player.units.iter().filter(|u| u.is_ship()).count();
    let ports_count = player
        .cities
        .iter()
        .filter(|c| c.pieces.port.is_some())
        .count();
    let academies_count = player
        .cities
        .iter()
        .filter(|c| c.pieces.academy.is_some())
        .count();
    let has_ship_construction = player.has_special_advance(SpecialAdvance::ShipConstruction);
    let next_advance_triggers_event = player.incident_tokens == 1;
    let min_incident_tokens = game
        .players
        .iter()
        .filter(|p| p.is_human())
        .map(|p| p.incident_tokens)
        .min()
        .unwrap_or(3);
    // In Round 3 (end of Age), Status Phase grants a free Advance that consumes 1 event token,
    // so vulnerable units/cities next to Barbarians need protection before the Age ends!
    let effective_min_tokens = if game.round >= 3 {
        min_incident_tokens.saturating_sub(1)
    } else {
        min_incident_tokens
    };
    let barbarian_immediacy = match effective_min_tokens {
        0 | 1 => 1.0,
        2 => 0.4,
        _ => 0.15,
    };
    let has_advance_card = player
        .action_cards
        .iter()
        .any(|id| game.cache.get_action_card(*id).civil_card.name == "Quick Advance");
    let needs_culture_for_card = player.resources.culture_tokens == 0
        && player.action_cards.iter().any(|id| {
            matches!(
                &game.cache.get_action_card(*id).civil_card.action_type.cost,
                crate::action_cost::ActionResourceCost::Resources(p) if p.culture_tokens > 0
            )
        });
    let has_leader = player.units.iter().any(|u| u.is_leader());
    let has_government = game
        .cache
        .get_governments()
        .iter()
        .any(|g| g.advances.iter().any(|a| player.has_advance(a.advance)));
    let has_tactics = player.can_use_advance(Advance::Tactics);
    let econ_building_techs_count = usize::from(player.has_advance(Advance::Writing))
        + usize::from(player.has_advance(Advance::Bartering))
        + usize::from(player.has_advance(Advance::Myths))
        + usize::from(player.has_advance(Advance::Fishing))
        + usize::from(player.has_advance(Advance::Astronomy));
    let has_econ_building_tech = econ_building_techs_count > 0;
    let target_army = (cities_count.max(1) as f64) * params.target_army_per_city;

    // Terrain context around own cities (drives Fishing/Navigation/Ports, Farming, Irrigation, Mining).
    let mut coastal_cities = 0usize;
    let mut fertile_adjacent = 0usize;
    let mut barren_adjacent = 0usize;
    let mut mountain_forest_adjacent = 0usize;
    for city in &player.cities {
        let mut is_coastal = false;
        for tile_pos in std::iter::once(city.position).chain(city.position.neighbors()) {
            match game.map.get(tile_pos) {
                Some(Terrain::Water) => is_coastal = true,
                Some(Terrain::Fertile) => fertile_adjacent += 1,
                Some(Terrain::Barren) => barren_adjacent += 1,
                Some(Terrain::Mountain | Terrain::Forest) => mountain_forest_adjacent += 1,
                _ => {}
            }
        }
        if is_coastal {
            coastal_cities += 1;
        }
    }

    let owned_econ_buildings: usize = player
        .cities
        .iter()
        .flat_map(|c| c.pieces.buildings(Some(player_index)))
        .filter(|b| *b != Building::Fortress)
        .count();
    let behind_on_buildings =
        has_econ_building_tech && player.advances.len() >= 4 + owned_econ_buildings * 2;
    let behind_on_army = (army_count as f64) + 1.0 < target_army && game.age >= 2;

    let mut resource_need = HashMap::new();
    let mut base_near_cap_count = 0usize;
    let mut any_at_or_near_cap = false;
    for r in ResourceType::all() {
        let have_u8 = player.resources.get(&r);
        let limit_u8 = player.resource_limit.get(&r);
        if matches!(
            r,
            ResourceType::Food | ResourceType::Wood | ResourceType::Ore | ResourceType::Ideas
        ) {
            if have_u8.saturating_add(1) >= limit_u8 {
                any_at_or_near_cap = true;
            }
            if have_u8.saturating_add(2) >= limit_u8 {
                base_near_cap_count += 1;
            }
        }
        let have = f64::from(have_u8);
        let limit = match r {
            ResourceType::MoodTokens | ResourceType::CultureTokens | ResourceType::Captives => 6.0,
            _ => f64::from(limit_u8).max(1.0),
        };
        let fill_ratio = (have / limit).clamp(0.0, 1.0);
        // Low stock -> 1 + scarcity_bonus; near cap -> drops toward 0.35.
        let mut need = 1.0 + params.scarcity_bonus * (1.0 - fill_ratio) - 0.65 * fill_ratio;
        // Dynamically pull Wood & Ore when behind on city buildings or military so Collect
        // actually gathers construction/recruit resources instead of endlessly collecting Ideas!
        if behind_on_buildings {
            match r {
                ResourceType::Wood => need += 0.75,
                ResourceType::Ore => need += 0.55,
                ResourceType::Ideas => need -= 0.35,
                _ => {}
            }
        }
        if behind_on_army && matches!(r, ResourceType::Ore | ResourceType::Food) {
            need += 0.3;
        }
        resource_need.insert(r, need.max(0.25));
    }
    // Pull the exact missing resources (typically Ore/Wood/Food/Gold) needed to build a held
    // Wonder whose advances (`Engineering` + `required_advance`) are already unlocked!
    if player.has_advance(Advance::Engineering) {
        for &wonder in &player.wonder_cards {
            let info = game.cache.get_wonder(wonder);
            if !player.has_advance(info.required_advance) {
                continue;
            }
            let has_room = player.cities.iter().any(|c| {
                c.pieces.amount() < crate::consts::MAX_CITY_PIECES
                    && c.size() < player.cities.len()
                    && info
                        .placement_requirement
                        .as_ref()
                        .is_none_or(|req| req(c.position, game))
            });
            if !has_room {
                continue;
            }
            for r in ResourceType::all() {
                let want = info.cost.default.get(&r);
                if want > 0 && player.resources.get(&r) < want {
                    let cap = match r {
                        ResourceType::MoodTokens
                        | ResourceType::CultureTokens
                        | ResourceType::Captives => 99,
                        _ => player.resource_limit.get(&r),
                    };
                    if player.resources.get(&r) < cap {
                        *resource_need.entry(r).or_insert(1.0) += 0.95;
                    } else if matches!(
                        r,
                        ResourceType::Food | ResourceType::Wood | ResourceType::Ore
                    ) {
                        // Gold substitutes for Food/Wood/Ore beyond storage cap (no Storage needed!).
                        *resource_need.entry(ResourceType::Gold).or_insert(1.0) += 0.95;
                    }
                }
            }
        }
    }
    let near_resource_cap = any_at_or_near_cap || base_near_cap_count >= 2;

    // Collect revealed valid founding sites if we still want cities or have settlers.
    let mut city_sites = Vec::new();
    if cities_count < target_cities || settlers_count > 0 {
        for (&pos, terrain) in &game.map.tiles {
            if is_valid_city_terrain_for_player(terrain, player)
                && game.try_get_any_city(pos).is_none()
            {
                let quality = score_city_site(game, player, pos);
                if quality > 0.0 {
                    city_sites.push((pos, quality));
                }
            }
        }
        city_sites.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        city_sites.truncate(12);
    }

    // Scan enemy cities and stacks once (BTreeMap guarantees cross-process determinism).
    let mut enemy_cities = Vec::new();
    let mut enemy_stacks = Vec::new();
    let mut nearby_enemy_fortresses = 0usize;
    let mut nearby_barbarian_cities = Vec::new();
    let mut nearby_pirate_ships = 0usize;
    for other in &game.players {
        if other.index == player_index || are_teammates(game, player_index, other.index) {
            continue;
        }
        let is_npc = !other.is_human();
        let is_barbarian = other.civilization.is_barbarian();
        let is_pirates = other.civilization.is_pirates();
        for city in &other.cities {
            let strength =
                defender_strength_at(game, player_index, city.position).map_or(0.0, |(_, _, s)| s);
            enemy_cities.push((city.position, is_npc, strength));
            let min_dist = player
                .cities
                .iter()
                .map(|own| own.position.distance(city.position))
                .min()
                .unwrap_or(99);
            if is_barbarian && min_dist <= params.barbarian_city_threat_distance {
                nearby_barbarian_cities.push(city.position);
            }
            if city.pieces.fortress.is_some() && min_dist <= 4 {
                nearby_enemy_fortresses += 1;
            }
        }
        let mut by_pos: BTreeMap<Position, f64> = BTreeMap::new();
        for u in &other.units {
            if u.is_transported() {
                continue;
            }
            if is_pirates && u.is_ship() {
                let near_own = player
                    .cities
                    .iter()
                    .any(|own| own.position.distance(u.position) <= 3);
                if near_own {
                    nearby_pirate_ships += 1;
                }
                continue;
            }
            // Only land army units threaten land cities / land Settlers!
            if u.unit_type.is_army_unit() {
                *by_pos.entry(u.position).or_default() += unit_combat_strength(u.unit_type);
            }
        }
        for (pos, str_val) in by_pos {
            enemy_stacks.push((pos, is_npc, str_val));
        }
    }

    // Amphibious coastal threat model: rival HUMAN fleets with embarked armies (or land armies
    // adjacent to their ships) can sail into an adjacent sea hex and snipe an empty coastal city
    // in a single Move action! Pirate ships cannot carry land units and are excluded.
    let mut coastal_sea_threats: BTreeMap<Position, f64> = BTreeMap::new();
    let own_war_ships = player.has_advance(Advance::WarShips);
    for other in &game.players {
        if other.index == player_index
            || !other.is_human()
            || are_teammates(game, player_index, other.index)
        {
            continue;
        }
        let ship_positions: Vec<Position> = other
            .units
            .iter()
            .filter(|u| u.is_ship())
            .map(|u| u.position)
            .collect();
        if ship_positions.is_empty() {
            continue;
        }
        let cap = usize::from(crate::unit::ship_capacity(other));
        let max_carry = (ship_positions.len() * cap).min(4);
        let embarked: Vec<f64> = other
            .units
            .iter()
            .filter(|u| u.is_transported() && u.unit_type.is_army_unit())
            .map(|u| unit_combat_strength(u.unit_type))
            .collect();
        let has_embarked = !embarked.is_empty();
        let mut coastal_land: Vec<f64> = other
            .units
            .iter()
            .filter(|u| {
                !u.is_transported()
                    && u.unit_type.is_army_unit()
                    && ship_positions.iter().any(|sp| sp.distance(u.position) <= 1)
            })
            .map(|u| unit_combat_strength(u.unit_type))
            .collect();
        coastal_land.sort_by(|a, b| b.total_cmp(a));
        let mut strike_units = embarked;
        strike_units.extend(coastal_land);
        strike_units.sort_by(|a, b| b.total_cmp(a));
        let strike_strength: f64 = strike_units.into_iter().take(max_carry).sum();
        if strike_strength <= 0.0 {
            continue;
        }
        let enemy_nav = other.has_advance(Advance::Navigation)
            && ship_positions
                .iter()
                .any(|&sp| water_body_info(game, other.index, sp).touches_edge);
        let enemy_fleet_power = (ship_positions.len() as f64)
            * if other.has_advance(Advance::WarShips) {
                1.35
            } else {
                1.0
            };

        for city in &player.cities {
            let mut city_sea_threat: f64 = 0.0;
            for sea in city.position.neighbors() {
                if !game.map.is_sea(sea) {
                    continue;
                }
                let sea_body = water_body_info(game, player_index, sea);
                // Navigation ONLY connects map-edge sea bodies; landlocked inland ships can only
                // reach cities touching their own connected water body!
                let reachable = (enemy_nav && sea_body.touches_edge)
                    || ship_positions
                        .iter()
                        .any(|&sp| sp.distance(sea) <= 3 && sea_body.contains_tile(game, sp));
                if !reachable {
                    continue;
                }
                let own_ships_here = player
                    .units
                    .iter()
                    .filter(|u| u.is_ship() && u.position == sea)
                    .count();
                let own_screen = (own_ships_here as f64) * if own_war_ships { 1.35 } else { 1.0 };
                // Enemy can contest or sail unopposed into `sea` unless our blocking fleet
                // clearly outmatches them!
                if enemy_fleet_power >= own_screen * 0.85 {
                    let urgency = if has_embarked { 1.25 } else { 0.95 };
                    let screen_factor = if own_screen == 0.0 {
                        1.0
                    } else {
                        (enemy_fleet_power / (enemy_fleet_power + own_screen)).clamp(0.45, 1.0)
                    };
                    city_sea_threat =
                        city_sea_threat.max(strike_strength * urgency * screen_factor);
                }
            }
            if city_sea_threat > 0.0 {
                *coastal_sea_threats.entry(city.position).or_default() += city_sea_threat;
            }
        }
    }

    // Identify threatened own cities and check for undefended cities directly adjacent
    // to a Barbarian army (which attacks immediately if an Event triggers!).
    let mut undefended_adjacent_barbarians = false;
    let threatened_cities = player
        .cities
        .iter()
        .filter(|city| {
            let mut defenders: f64 = player
                .units
                .iter()
                .filter(|u| u.position == city.position && u.unit_type.is_army_unit())
                .map(|u| unit_combat_strength(u.unit_type))
                .sum();
            if city.pieces.fortress.is_some() {
                defenders += 1.2;
            }
            let adjacent_barb_threat: f64 = enemy_stacks
                .iter()
                .filter(|(pos, is_npc, _)| *is_npc && pos.distance(city.position) <= 1)
                .map(|(_, _, s)| *s)
                .sum();
            if adjacent_barb_threat > defenders {
                undefended_adjacent_barbarians = true;
            }
            let nearby_stack_threat: f64 = enemy_stacks
                .iter()
                .filter(|(pos, _, _)| pos.distance(city.position) <= 2)
                .map(|(_, _, s)| *s)
                .sum();
            let sea_threat = coastal_sea_threats
                .get(&city.position)
                .copied()
                .unwrap_or(0.0);
            let nearby_barb_city_threat = nearby_barbarian_cities
                .iter()
                .any(|pos| pos.distance(city.position) <= params.barbarian_city_threat_distance);
            let nearby_enemy_city_threat = enemy_cities
                .iter()
                .any(|(pos, is_npc, _)| !*is_npc && pos.distance(city.position) <= 2);

            nearby_stack_threat + sea_threat > defenders
                || ((nearby_stack_threat > 0.0 || sea_threat > 0.0) && defenders < 1.0)
                || (nearby_barb_city_threat && defenders < 1.5)
                || (nearby_enemy_city_threat && defenders < 1.5)
        })
        .map(|c| c.position)
        .collect();

    // Fortresses are only genuinely needed when a human enemy is within 2 tiles, an active
    // Barbarian army is adjacent / imminent, or a sizeable coastal city faces an enemy fleet!
    let fortress_needed_cities: Vec<Position> = player
        .cities
        .iter()
        .filter(|city| {
            let human_near = enemy_stacks
                .iter()
                .any(|(pos, is_npc, _)| !*is_npc && pos.distance(city.position) <= 2)
                || enemy_cities
                    .iter()
                    .any(|(pos, is_npc, _)| !*is_npc && pos.distance(city.position) <= 2);
            let sea_near = city.size() >= 3
                && coastal_sea_threats
                    .get(&city.position)
                    .copied()
                    .unwrap_or(0.0)
                    >= 0.8;
            let imminent_barb = enemy_stacks
                .iter()
                .any(|(pos, is_npc, _)| *is_npc && pos.distance(city.position) <= 1)
                || nearby_barbarian_cities
                    .iter()
                    .any(|pos| pos.distance(city.position) <= 2);
            human_near || sea_near || imminent_barb
        })
        .map(|c| c.position)
        .collect();

    let safe_fortresses_count = player
        .cities
        .iter()
        .filter(|c| c.pieces.fortress.is_some() && !fortress_needed_cities.contains(&c.position))
        .count();
    let is_water_civ = coastal_cities >= 2
        || matches!(
            player.civilization.name.as_str(),
            "Vikings" | "Phoenicia" | "Carthage" | "Greece" | "Japan"
        );

    // Civilization-specific special advance unlock & prerequisite tree (auto-derived from
    // `player.civilization.special_advances` — works for all 15 playable civilizations!).
    let mut civ_special_unlocks = Vec::new();
    let mut civ_early_econ_unlocks = Vec::new();
    let mut civ_special_prereqs = Vec::new();
    let mut civ_wants_government = false;
    for special in &player.civilization.special_advances {
        if player.has_special_advance(special.advance) {
            continue;
        }
        match special.requirement {
            SpecialAdvanceRequirement::AnyGovernment => {
                civ_wants_government = true;
            }
            SpecialAdvanceRequirement::Advance(req) => {
                if !player.has_advance(req) {
                    if !civ_special_unlocks.contains(&req) {
                        civ_special_unlocks.push(req);
                    }
                    if is_early_econ_special(special.advance)
                        && !civ_early_econ_unlocks.contains(&req)
                    {
                        civ_early_econ_unlocks.push(req);
                    }
                    // Walk prerequisite chain (1–2 steps) so the bot climbs toward its civ's unlocks.
                    let mut cur = game.cache.get_advance(req).required;
                    while let Some(prereq) = cur {
                        if !player.has_advance(prereq) && !civ_special_prereqs.contains(&prereq) {
                            civ_special_prereqs.push(prereq);
                        }
                        cur = game.cache.get_advance(prereq).required;
                    }
                }
            }
        }
    }

    // Wonder prerequisite advances from hand + public wonders: EVERY Wonder in Clash requires
    // BOTH `Advance::Engineering` AND its printed `required_advance` (plus their prereq chain!).
    let mut wonder_prereq_advances: Vec<Advance> = Vec::new();
    let held_or_public_wonders: Vec<crate::wonder::Wonder> = player
        .wonder_cards
        .iter()
        .copied()
        .chain(game.permanent_effects.iter().filter_map(|e| {
            if let crate::content::effects::PermanentEffect::PublicWonderCard(w) = e {
                Some(*w)
            } else {
                None
            }
        }))
        .collect();
    if !held_or_public_wonders.is_empty() {
        let mut push_chain = |target: Advance| {
            let mut cur = Some(target);
            while let Some(adv) = cur {
                if !player.has_advance(adv) && !wonder_prereq_advances.contains(&adv) {
                    wonder_prereq_advances.push(adv);
                }
                cur = game.cache.get_advance(adv).required;
            }
        };
        push_chain(Advance::Engineering);
        for w in held_or_public_wonders {
            push_chain(game.cache.get_wonder(w).required_advance);
        }
    }

    // Held-objective guidance: steer Government, Happiness, and Advance-tree objectives
    // so the bot actively converts held objective cards into VP instead of leaving 5+ uncompleted!
    let mut objective_government_count = 0usize;
    let mut objective_wants_happy_cities = false;
    use crate::content::advances::AdvanceGroup;
    let mut objective_advance_groups: Vec<AdvanceGroup> = Vec::new();
    for &card_id in &player.objective_cards {
        let card = game.cache.get_objective_card(card_id);
        for obj in &card.objectives {
            match obj.name.as_str() {
                "Government" => objective_government_count += 1,
                "Happy Population" => objective_wants_happy_cities = true,
                "Culture Focus" | "Culture Power" => {
                    if !objective_advance_groups.contains(&AdvanceGroup::Culture) {
                        objective_advance_groups.push(AdvanceGroup::Culture);
                    }
                }
                "Science Focus" | "Star Gazers" => {
                    if !objective_advance_groups.contains(&AdvanceGroup::Science) {
                        objective_advance_groups.push(AdvanceGroup::Science);
                    }
                }
                "Education Lead" => {
                    if !objective_advance_groups.contains(&AdvanceGroup::Education) {
                        objective_advance_groups.push(AdvanceGroup::Education);
                    }
                }
                "Seafarer" | "Large Fleet" => {
                    if !objective_advance_groups.contains(&AdvanceGroup::Seafaring) {
                        objective_advance_groups.push(AdvanceGroup::Seafaring);
                    }
                }
                _ => {}
            }
        }
    }

    GameContextIR {
        player_index,
        human_opponents_count,
        age: game.age,
        round: game.round,
        phase,
        actions_left: game.actions_left,
        cities_count,
        target_cities,
        settlers_count,
        army_count,
        target_army,
        ships_count,
        ports_count,
        academies_count,
        has_ship_construction,
        next_advance_triggers_event,
        undefended_adjacent_barbarians,
        min_incident_tokens,
        barbarian_immediacy,
        has_advance_card,
        needs_culture_for_card,
        has_leader,
        has_government,
        has_tactics,
        econ_building_techs_count,
        has_econ_building_tech,
        fortress_needed_cities,
        safe_fortresses_count,
        is_water_civ,
        coastal_cities,
        fertile_adjacent,
        barren_adjacent,
        mountain_forest_adjacent,
        near_resource_cap,
        resources: player.resources.clone(),
        resource_limit: player.resource_limit.clone(),
        resource_need,
        city_sites,
        threatened_cities,
        coastal_sea_threats,
        objective_government_count,
        objective_wants_happy_cities,
        objective_advance_groups,
        nearby_barbarian_cities,
        nearby_enemy_fortresses,
        nearby_pirate_ships,
        enemy_cities,
        enemy_stacks,
        civ_special_unlocks,
        civ_early_econ_unlocks,
        civ_special_prereqs,
        civ_wants_government,
        wonder_prereq_advances,
    }
}

/// Compute how many resources in `gain` would overflow storage limits.
#[must_use]
pub fn count_wasted_resources(player: &Player, gain: &ResourcePile) -> u8 {
    let mut wasted = 0u8;
    for r in ResourceType::all() {
        let amt = gain.get(&r);
        if amt == 0
            || matches!(
                r,
                ResourceType::MoodTokens | ResourceType::CultureTokens | ResourceType::Captives
            )
        {
            continue;
        }
        let limit = player.resource_limit.get(&r);
        let have = player.resources.get(&r);
        let overflow = have.saturating_add(amt).saturating_sub(limit);
        wasted = wasted.saturating_add(overflow);
    }
    wasted
}

/// Value a `ResourcePile` using `BotParams` weights and `GameContextIR` scarcity multipliers.
#[must_use]
pub fn value_resources(pile: &ResourcePile, ctx: &GameContextIR, params: &BotParams) -> f64 {
    ResourceType::all()
        .into_iter()
        .map(|r| {
            let amt = f64::from(pile.get(&r));
            if amt == 0.0 {
                return 0.0;
            }
            let base = params.resource_weight(r);
            let need = ctx.resource_need.get(&r).copied().unwrap_or(1.0);
            amt * base * need
        })
        .sum()
}

/// Lower any candidate `Action` into its uniform `ActionIR`.
#[must_use]
pub fn extract_ir(
    game: &Game,
    player_index: usize,
    action: &Action,
    ctx: &GameContextIR,
    params: &BotParams,
) -> ActionIR {
    let player = game.player(player_index);
    match action {
        Action::ChooseCivilization(name) => extract_choose_civ_ir(name),
        Action::Playing(playing) => extract_playing_ir(game, player, playing, ctx, params),
        Action::Movement(movement) => extract_movement_ir(game, player, movement, ctx, params),
        Action::Response(response) => extract_response_ir(game, player, response, ctx, params),
        _ => {
            let mut ir = ActionIR::new(ActionKindIR::EndTurn);
            ir.control_delta = -params.self_harm_penalty;
            ir.tag(StrategicTag::Pass);
            ir
        }
    }
}

/// Connected water-body geometry around a sea tile (distinguishes map-edge oceans that unlock
/// `Navigation` & global reach from tiny landlocked 1–2 hex inland puddles!).
#[derive(Clone, Debug)]
pub(crate) struct WaterBodyInfo {
    pub tiles: usize,
    pub touches_edge: bool,
    pub touches_unexplored: bool,
    pub own_ships: usize,
    pub enemy_ships: usize,
    pub enemy_coastal_cities: usize,
    members: Vec<Position>,
}

impl WaterBodyInfo {
    #[must_use]
    pub(crate) fn is_tiny_puddle(&self) -> bool {
        !self.touches_edge && !self.touches_unexplored && self.tiles <= 2
    }

    #[must_use]
    pub(crate) fn contains_tile(&self, _game: &Game, pos: Position) -> bool {
        self.members.contains(&pos)
    }
}

#[must_use]
pub(crate) fn water_body_info(game: &Game, player_index: usize, start: Position) -> WaterBodyInfo {
    let mut visited: Vec<Position> = Vec::new();
    let mut queue: std::collections::VecDeque<Position> = std::collections::VecDeque::new();
    if game.map.is_sea(start) {
        visited.push(start);
        queue.push_back(start);
    }
    let mut touches_edge = false;
    let mut touches_unexplored = false;
    let mut coastal_land: Vec<Position> = Vec::new();

    while let Some(cur) = queue.pop_front() {
        for n in cur.neighbors() {
            if game.map.is_outside(n) {
                touches_edge = true;
            } else if game.map.is_sea(n) {
                if !visited.contains(&n) {
                    visited.push(n);
                    queue.push_back(n);
                }
            } else if matches!(game.map.get(n), Some(Terrain::Unexplored)) {
                touches_unexplored = true;
            } else if game.map.is_land(n) && !coastal_land.contains(&n) {
                coastal_land.push(n);
            }
        }
    }

    let mut own_ships = 0usize;
    let mut enemy_ships = 0usize;
    let mut enemy_coastal_cities = 0usize;
    for p in &game.players {
        let is_friendly = p.index == player_index || are_teammates(game, player_index, p.index);
        for u in &p.units {
            if u.is_ship() && visited.contains(&u.position) {
                if is_friendly {
                    own_ships += 1;
                } else {
                    enemy_ships += 1;
                }
            }
        }
        if !is_friendly {
            for c in &p.cities {
                if coastal_land.contains(&c.position) {
                    enemy_coastal_cities += 1;
                }
            }
        }
    }

    WaterBodyInfo {
        tiles: visited.len(),
        touches_edge,
        touches_unexplored,
        own_ships,
        enemy_ships,
        enemy_coastal_cities,
        members: visited,
    }
}

pub(crate) fn are_teammates(game: &Game, a: usize, b: usize) -> bool {
    game.player_team(a)
        .is_some_and(|team_a| game.player_team(b) == Some(team_a))
}

fn extract_choose_civ_ir(name: &str) -> ActionIR {
    let mut ir = ActionIR::new(ActionKindIR::ChooseCivilization);
    // Slight preference for straightforward economic/all-round civilizations when drafting.
    ir.economic_value = match name {
        "Rome" | "Greece" | "Egypt" | "China" | "Babylonia" => 2.0,
        "Vikings" | "Persia" | "Japan" | "Maya" => 1.5,
        _ => 1.0,
    };
    ir
}

fn extract_playing_ir(
    game: &Game,
    player: &Player,
    playing: &PlayingAction,
    ctx: &GameContextIR,
    params: &BotParams,
) -> ActionIR {
    match playing {
        PlayingAction::FoundCity { settler } => {
            let mut ir = ActionIR::new(ActionKindIR::FoundCity);
            let pos = player
                .try_get_unit(*settler)
                .map_or(Position::from_offset("A1"), |u| u.position);
            let site_quality = score_city_site(game, player, pos).max(0.0);
            ir.vp_gain = 1.0;
            ir.economic_value =
                params.found_city_base + site_quality * params.city_site_quality_weight;
            if ctx.cities_count < ctx.target_cities {
                ir.economic_value += params.found_city_early_bonus;
                ir.tag(StrategicTag::EarlyExpansion);
            }
            ir
        }
        PlayingAction::Collect(collect) => {
            let mut ir = ActionIR::new(ActionKindIR::Collect);
            let gained = total_collect(&collect.collections);
            ir.wasted_resources = count_wasted_resources(player, &gained);
            ir.resources_gained = gained;
            if let Some(city) = player.try_get_city(collect.city_position) {
                ir.mood_delta = city_activation_mood_delta(city, params);
            }
            ir.tag(StrategicTag::CoreEconomy);
            ir
        }
        PlayingAction::Advance(adv) => {
            let mut ir = ActionIR::new(ActionKindIR::Advance);
            ir.resources_spent = adv.payment.clone();
            ir.vp_gain = 0.5;
            let (econ, tag) = score_advance_context(game, adv.advance, ctx, params);
            ir.economic_value = econ;
            if let Some(t) = tag {
                ir.tag(t);
            }
            ir
        }
        PlayingAction::Construct(c) => {
            let mut ir = ActionIR::new(ActionKindIR::Construct);
            ir.resources_spent = c.payment.clone();
            ir.vp_gain = 1.0;
            let mut econ = params.construct_base + params.building_weight(c.city_piece);
            if c.city_piece == Building::Fortress {
                if ctx.fortress_needed_cities.contains(&c.city_position) {
                    econ += params.fortress_threat_bonus * ctx.barbarian_immediacy.max(0.45);
                    ir.tag(StrategicTag::Defense);
                } else if ctx.safe_fortresses_count == 0 {
                    // A 1st safe Fortress still adds city size/capacity, but ranks clearly below
                    // unlocking Writing or building Academy / Observatory / Market / Temple / Port.
                    econ -= 4.2;
                } else {
                    // Strong diminishing returns: never spam Fortresses across multiple safe cities!
                    econ -= 8.8;
                }
            }
            if c.city_piece == Building::Port {
                if ctx.ports_count == 0 && ctx.coastal_cities > 0 {
                    econ += params.advance_coastal_fishing_bonus * 0.45;
                    if ctx.is_water_civ {
                        econ += 2.0;
                    }
                    if ctx.nearby_pirate_ships > 0 {
                        // A Port + Ship hunts nearby Pirates for Gold/Culture/Mood tokens!
                        econ += 3.0;
                    }
                } else if ctx.ports_count == 1 && ctx.is_water_civ && ctx.coastal_cities >= 2 {
                    // Maritime civs benefit from a 2nd Port for sea mobility & trade.
                    econ += 0.5;
                } else if ctx.ports_count >= 1 {
                    // Diminishing returns on spamming extra Ports across every city.
                    econ -= params.port_weight * 0.65;
                }
            }
            if c.city_piece == Building::Academy && player.has_advance(Advance::PublicEducation) {
                econ += 3.2;
            }
            if c.city_piece == Building::Port
                && let Some(port_sea) = c.port_position
            {
                let wb = water_body_info(game, player.index, port_sea);
                if wb.touches_edge {
                    // Map-edge Ports unlock Navigation perimeter travel, Cartography edge Culture,
                    // and global amphibious reach!
                    econ += 2.8;
                } else if wb.tiles >= 4 {
                    econ += 1.2;
                } else if wb.is_tiny_puddle() && wb.enemy_coastal_cities == 0 && wb.enemy_ships == 0
                {
                    // A 1-2 hex landlocked puddle can never sail to the ocean or use Navigation!
                    econ -= 3.0;
                }
            }
            if c.city_piece == Building::Market
                && (player.has_advance(Advance::TradeRoutes)
                    || player.has_advance(Advance::Currency))
            {
                // Markets earn +1 Gold trade-route income and unlock Cavalry/Elephants!
                econ += 2.4;
            }
            if let Some(city) = player.try_get_city(c.city_position) {
                let is_spam_fortress = c.city_piece == Building::Fortress
                    && !ctx.fortress_needed_cities.contains(&c.city_position)
                    && (ctx.safe_fortresses_count >= 1 || !ctx.has_econ_building_tech);
                if city.size() < 4 && !is_spam_fortress {
                    econ += params.city_size_growth_bonus;
                    ir.tag(StrategicTag::CityGrowth);
                }
                // Prefer constructing in already-Happy cities (avoids raising the Mood token
                // cost of making a Neutral city Happy later!).
                match city.mood_state {
                    MoodState::Happy => econ += 2.2,
                    MoodState::Neutral => econ -= 1.4,
                    MoodState::Angry => econ -= 2.5,
                }
                ir.mood_delta = city_activation_mood_delta(city, params);
            }
            ir.economic_value = econ;
            ir
        }
        PlayingAction::Recruit(r) => {
            let mut ir = ActionIR::new(ActionKindIR::Recruit);
            ir.resources_spent = r.payment.clone();
            let mut value = params.recruit_base;
            let mut military = 0.0;
            if r.units.settlers > 0 {
                let slots_needed = ctx
                    .target_cities
                    .saturating_sub(ctx.cities_count + ctx.settlers_count);
                let wanted = (r.units.settlers as usize).min(slots_needed) as f64;
                let surplus = f64::from(r.units.settlers) - wanted;
                if wanted > 0.0 {
                    // If we already have an active un-founded Settler on the map, strongly
                    // prefer founding/moving existing units instead of recruiting a lone 2nd Settler!
                    let concurrent_scale =
                        if ctx.settlers_count >= 1 && r.units.amount() == r.units.settlers {
                            0.4
                        } else {
                            1.0
                        };
                    value += wanted
                        * (params.settler_unit_value + params.settler_early_bonus)
                        * concurrent_scale;
                    ir.tag(StrategicTag::EarlyExpansion);
                }
                if surplus > 0.0 {
                    // Don't waste activations/mood recruiting surplus Settlers we don't need
                    // (especially when under Barbarian/enemy threat!).
                    let surplus_penalty = if ctx.threatened_cities.is_empty() {
                        -2.0
                    } else {
                        -6.0
                    };
                    value += surplus * surplus_penalty;
                }
            }
            let army_need = ((ctx.target_army - ctx.army_count as f64) / ctx.target_army.max(1.0))
                .clamp(0.2, 1.5);
            let mut land_military = 0.0;
            land_military += f64::from(r.units.infantry) * params.infantry_unit_value * army_need;
            land_military += f64::from(r.units.cavalry) * params.cavalry_unit_value * army_need;
            land_military += f64::from(r.units.elephants) * params.elephant_unit_value * army_need;
            // Combat dice-effect diversity bonus: mixing Infantry + Cavalry + Elephant in a
            // stack unlocks multiple special combat-die faces simultaneously (e.g. Cavalry +1
            // hit + Elephant special face) instead of only rolling one unit type's symbol.
            let local_units = player.get_units(r.city_position);
            let prev_inf = local_units.iter().any(|u| u.is_infantry());
            let prev_cav = local_units.iter().any(|u| u.unit_type == UnitType::Cavalry);
            let prev_ele = local_units
                .iter()
                .any(|u| u.unit_type == UnitType::Elephant);
            let has_inf = r.units.infantry > 0 || prev_inf;
            let has_cav = r.units.cavalry > 0 || prev_cav;
            let has_ele = r.units.elephants > 0 || prev_ele;
            let prev_kinds = usize::from(prev_inf) + usize::from(prev_cav) + usize::from(prev_ele);
            let next_kinds = usize::from(has_inf) + usize::from(has_cav) + usize::from(has_ele);
            if next_kinds > prev_kinds && next_kinds >= 2 {
                land_military += (next_kinds - prev_kinds.max(1)) as f64 * 1.15;
            }
            let threatened = ctx.threatened_cities.contains(&r.city_position);
            // Without Tactics, land army units (including Leaders!) cannot leave their city:
            // damp over-recruiting in safe, already-garrisoned cities so Tactics comes first.
            if !ctx.has_tactics && !threatened && land_military > 0.0 {
                let local_army = player
                    .units
                    .iter()
                    .filter(|u| u.position == r.city_position && u.unit_type.is_army_unit())
                    .count();
                if local_army >= 2 {
                    land_military *= params.immobile_army_recruit_damping;
                }
            }
            military += land_military;
            if r.units.ships > 0 {
                let port_pos = player
                    .try_get_city(r.city_position)
                    .and_then(|c| c.port_position);
                let wb = port_pos.map(|pp| water_body_info(game, player.index, pp));
                let ship_need = if ctx.ships_count < 2 { 1.1 } else { 0.45 };
                let sea_mult = match &wb {
                    Some(w) if w.touches_edge => 1.25,
                    Some(w) if w.tiles >= 4 || w.touches_unexplored => 1.0,
                    Some(w) if w.is_tiny_puddle() => {
                        if w.enemy_ships == 0 && w.enemy_coastal_cities == 0 {
                            0.2
                        } else {
                            0.55
                        }
                    }
                    _ => 0.85,
                };
                military +=
                    f64::from(r.units.ships) * params.ship_unit_value * ship_need * sea_mult;
                // Never spam 3+ ships into a tiny 1-2 hex landlocked inland sea!
                if let Some(ref w) = wb
                    && w.is_tiny_puddle()
                {
                    let total_after = w.own_ships + usize::from(r.units.ships);
                    let useful_cap = if w.enemy_ships > 0 {
                        (w.enemy_ships + 1).min(2)
                    } else if w.enemy_coastal_cities > 0 {
                        1
                    } else {
                        0
                    };
                    if total_after > useful_cap {
                        let excess = (total_after - useful_cap) as f64;
                        military -= excess * 4.5;
                    }
                }
                let port_blocked_by_pirate = port_pos.is_some_and(|port_pos| {
                    game.players.iter().any(|other| {
                        other.civilization.is_pirates()
                            && other
                                .units
                                .iter()
                                .any(|u| u.position == port_pos && u.is_ship())
                    })
                });
                let pirates_reachable = wb.as_ref().is_none_or(|w| {
                    w.enemy_ships > 0
                        || (w.touches_edge && player.can_use_advance(Advance::Navigation))
                });
                if port_blocked_by_pirate {
                    if player.has_special_advance(SpecialAdvance::PirateAllies) {
                        // Carthage `PirateAllies` peacefully allies the Pirate ship in its Port!
                        military += 6.5;
                    } else if r.units.ships >= 2 {
                        // Recruiting 2 Ships directly onto a Harbor-blocking Pirate gives ~84%
                        // dice-advantage win, clears the Port, and earns Pirate Gold!
                        military += 7.5;
                    } else if player.can_use_advance(Advance::WarShips)
                        || player.has_special_advance(SpecialAdvance::Biremes)
                    {
                        military += 4.2;
                    } else {
                        // Avoid throwing 1 lone Ship into a risky 40/20/40 coin-flip vs a Pirate;
                        // save up for 2 Ships (or WarShips)!
                        military -= 2.5;
                    }
                } else if ctx.nearby_pirate_ships > 0 && pirates_reachable && ctx.ships_count < 2 {
                    // Farming (or allying!) reachable Pirates yields free ships/tokens and stops raids!
                    military += if player.has_special_advance(SpecialAdvance::PirateAllies) {
                        5.0
                    } else {
                        3.5
                    };
                }
            }
            if r.units.elephants > 0 && player.has_special_advance(SpecialAdvance::Warbeasts) {
                military += f64::from(r.units.elephants) * 1.4;
            }
            if r.units.has_leader() {
                let mut leader_val = params.leader_unit_value;
                if !ctx.has_tactics && !threatened {
                    leader_val *= params.leader_without_tactics_damping;
                } else if ctx.age <= 1 && ctx.cities_count < 2 && !threatened {
                    leader_val *= params.leader_early_age_damping;
                }
                // Carthage Hannibal + Elephants combo (ignores Mountains + caps enemy combat bonus!).
                if r.units.leader == Some(crate::leader::Leader::Hannibal)
                    && (r.units.elephants > 0
                        || player
                            .units
                            .iter()
                            .any(|u| u.unit_type == UnitType::Elephant))
                {
                    leader_val += 2.8;
                }
                military += leader_val;
            }
            if threatened && military > 0.0 {
                military += params.defend_threatened_city_bonus * 0.7;
                ir.tag(StrategicTag::Defense);
            }
            // Multi-unit batch recruitment bonus (move & city-activation economy: recruiting
            // 2-3 useful units in ONE action saves future actions and mood drops!).
            let slots_needed = ctx
                .target_cities
                .saturating_sub(ctx.cities_count + ctx.settlers_count);
            let useful_settlers = (r.units.settlers as usize).min(slots_needed);
            let military_units = usize::from(r.units.infantry)
                + usize::from(r.units.cavalry)
                + usize::from(r.units.elephants)
                + usize::from(r.units.ships)
                + usize::from(r.units.has_leader());
            let useful_total = useful_settlers + military_units;
            if useful_total >= 2 {
                value += ((useful_total - 1) as f64) * params.recruit_batch_bonus;
            }
            if military > 0.0 {
                ir.tag(StrategicTag::MilitaryBuild);
            }
            if let Some(city) = player.try_get_city(r.city_position) {
                ir.mood_delta = city_activation_mood_delta(city, params);
            }
            ir.economic_value = value;
            ir.military_delta = military;
            ir
        }
        PlayingAction::IncreaseHappiness(h) => {
            let mut ir = ActionIR::new(ActionKindIR::Happiness);
            ir.resources_spent = h.payment.clone();
            let mut gain = 0.0;
            for &(pos, steps) in &h.happiness_increases {
                if let Some(city) = player.try_get_city(pos) {
                    let size = (city.size() as f64).min(5.0);
                    let size_factor = size * 0.45 + 0.55;
                    gain += f64::from(steps) * params.happiness_per_step * size_factor;
                    if city.mood_state == MoodState::Angry {
                        // Curing Angry restores full city size output on future Collect/Recruit actions!
                        gain += params.happiness_angry_cure_bonus * (0.6 + 0.35 * size);
                    }
                    let reaches_happy = match city.mood_state {
                        MoodState::Happy => false,
                        MoodState::Neutral => steps >= 1,
                        MoodState::Angry => steps >= 2,
                    };
                    if reaches_happy {
                        // Happy cities yield +1 on Collect/Recruit AND can double-activate safely!
                        gain += params.happiness_action_economy_bonus * size;
                    }
                }
            }
            // Multi-city IncreaseHappiness batching saves whole action points!
            if h.happiness_increases.len() >= 2 {
                gain += ((h.happiness_increases.len() - 1) as f64) * 2.2;
            } else if h.happiness_increases.len() == 1
                && ctx.age <= 2
                && ctx.settlers_count > 0
                && h.happiness_increases[0].1 == 1
                && player
                    .try_get_city(h.happiness_increases[0].0)
                    .is_some_and(|c| c.mood_state == MoodState::Neutral && c.size() == 1)
            {
                // Avoid burning an early action to boost a single size-1 Neutral city when a
                // Settler is about to found city #2 so we can batch two cities in 1 action!
                gain -= 1.4;
            }
            if ctx.objective_wants_happy_cities {
                let already_happy = player
                    .cities
                    .iter()
                    .filter(|c| c.mood_state == MoodState::Happy)
                    .count();
                let newly_happy = h
                    .happiness_increases
                    .iter()
                    .filter(|&&(pos, steps)| {
                        player.try_get_city(pos).is_some_and(|c| {
                            (c.mood_state == MoodState::Neutral && steps >= 1)
                                || (c.mood_state == MoodState::Angry && steps >= 2)
                        })
                    })
                    .count();
                if already_happy < 2 && already_happy + newly_happy >= 2 {
                    gain += 3.5;
                }
            }
            ir.mood_delta = gain;
            ir.tag(StrategicTag::MoodRecovery);
            ir
        }
        PlayingAction::InfluenceCultureAttempt(attempt) => {
            let mut ir = ActionIR::new(ActionKindIR::Influence);
            let pos = attempt.selected_structure.position;
            let target_city = game.try_get_any_city(pos);
            let is_reclaiming_own_city =
                target_city.is_some_and(|c| c.player_index == player.index);
            let targets_rival_human = target_city.is_some_and(|c| {
                c.player_index != player.index && game.player(c.player_index).is_human()
            }) || attempt
                .target_unit
                .as_ref()
                .is_some_and(|u| u.player != player.index && game.player(u.player).is_human());
            let mut p_win = 1.0 / 3.0;
            if let Some(target_city) = target_city
                && let Ok(info) = crate::cultural_influence::influence_culture_boost_cost_from(
                    game,
                    player.index,
                    &attempt.selected_structure,
                    &attempt.action_type,
                    true,
                    false,
                    target_city.player_index,
                    attempt.starting_position,
                )
            {
                let range_fee = info.range_boost_cost.default.amount();
                let spare = player.resources.culture_tokens.saturating_sub(range_fee);
                let boost_cap = if info.prevent_boost { 0 } else { spare.min(3) };
                let wins = (1u8..=6u8)
                    .filter(|&d| d.saturating_add(info.roll_boost).saturating_add(boost_cap) >= 5)
                    .count();
                p_win = (wins as f64) / 6.0;
                ir.economic_value += f64::from(info.roll_boost) * 2.0
                    - f64::from(range_fee) * 1.8
                    - if info.prevent_boost && info.roll_boost == 0 {
                        4.5
                    } else {
                        0.0
                    };
            }
            ir.vp_gain = p_win
                * if targets_rival_human && ctx.human_opponents_count == 1 {
                    1.0
                } else {
                    0.6
                };
            ir.economic_value += params.influence_culture_base * p_win;
            if p_win <= 0.35 {
                // Raw unboostable 33% rolls rarely justify burning an action point!
                ir.economic_value -= 4.5;
            } else if targets_rival_human {
                ir.economic_value += if ctx.human_opponents_count == 1 {
                    2.0
                } else {
                    1.2
                };
            }
            // Researching `Arts` (1 FREE Cultural Influence every turn!) is almost always better
            // than burning a paid main action influencing directly without `Arts` — especially
            // when reclaiming a 1-VP piece in our own city that an opponent with `Arts` can flip
            // right back for free!
            let is_paid_main_action = matches!(
                attempt.action_type,
                crate::playing_actions::PlayingActionType::InfluenceCultureAttempt
            );
            let is_final_round = ctx.age >= 6 && ctx.round >= 3;
            let is_city_takeover = matches!(
                attempt.selected_structure.structure,
                crate::structure::Structure::CityCenter
            );
            if is_paid_main_action && !is_final_round && !is_city_takeover {
                if !player.can_use_advance(Advance::Arts) {
                    ir.economic_value -= 3.6;
                }
                if is_reclaiming_own_city
                    && let crate::structure::Structure::Building(bld) =
                        attempt.selected_structure.structure
                {
                    let piece_owner_has_arts = target_city
                        .and_then(|c| c.pieces.building_owner(bld))
                        .is_some_and(|owner_idx| {
                            owner_idx != player.index
                                && game.player(owner_idx).has_advance(Advance::Arts)
                        });
                    if piece_owner_has_arts {
                        ir.economic_value -= 4.5;
                    }
                }
            }
            ir
        }
        PlayingAction::ActionCard(card_id) => {
            let mut ir = ActionIR::new(ActionKindIR::ActionCard);
            ir.card_value = params.action_card_base;
            let card_name = game
                .cache
                .get_action_card(*card_id)
                .civil_card
                .name
                .as_str();
            // High-tempo civil Action Cards should be PLAYED rather than discarded via Bartering!
            if card_name == "Quick Advance" {
                ir.card_value += 5.5;
            } else if matches!(card_name, "Mass Production" | "Production Focus") {
                // Wait to play Mass Production / Production Focus until we can immediately
                // Collect from a strong city (rich surrounding tiles + storage headroom) so we
                // harvest the full +2 tiles instead of wasting it on a tiny early city or full cap!
                let storage_headroom: u32 = [
                    ResourceType::Food,
                    ResourceType::Wood,
                    ResourceType::Ore,
                    ResourceType::Ideas,
                ]
                .into_iter()
                .map(|rt| {
                    u32::from(
                        player
                            .resource_limit
                            .get(&rt)
                            .saturating_sub(player.resources.get(&rt)),
                    )
                })
                .sum();
                let best_collect_ready = ctx.actions_left >= 1
                    && player.cities.iter().any(|c| {
                        c.mood_state != MoodState::Angry
                            && (c.activations == 0 || c.mood_state == MoodState::Happy)
                            && (c.size() >= 3
                                || (c.size() >= 2 && c.mood_state == MoodState::Happy))
                            && std::iter::once(c.position)
                                .chain(c.position.neighbors())
                                .filter(|&p| {
                                    matches!(
                                        game.map.get(p),
                                        Some(
                                            Terrain::Fertile
                                                | Terrain::Forest
                                                | Terrain::Mountain
                                                | Terrain::Water
                                        )
                                    )
                                })
                                .count()
                                >= 4
                    });
                let is_final_round = ctx.age >= 6 && ctx.round >= 3;
                if best_collect_ready && storage_headroom >= 4 {
                    ir.card_value += 5.0;
                } else if !is_final_round && player.action_cards.len() <= 4 {
                    ir.card_value -= 3.5;
                } else if ctx.actions_left == 0 {
                    ir.card_value -= 4.0;
                }
            } else if matches!(
                card_name,
                "City Development"
                    | "Synergies"
                    | "Great Ideas"
                    | "Ideas"
                    | "New Ideas"
                    | "Explorer"
                    | "Inspiration"
                    | "Hero General"
                    | "Heroic General"
                    | "Great Athlete"
            ) {
                ir.card_value += 3.5;
            }
            // Hold reactive spawn cards (`Militia` / `Mercenaries`) until there is an actual
            // threat or a mobile army (`has_tactics`) to reinforce instead of burning Culture
            // on a lone immobile Infantry before seeing where Barbarians spawn!
            if matches!(card_name, "Militia" | "Mercenaries")
                && !ctx.has_tactics
                && ctx.threatened_cities.is_empty()
                && ctx.nearby_barbarian_cities.is_empty()
                && player.action_cards.len() <= 4
            {
                ir.card_value -= 2.0;
            }
            // Slightly prefer playing cards when hand is filling up.
            if player.action_cards.len() >= 4 {
                ir.card_value += 2.0;
            }
            // Great People (100+) are high impact.
            if *card_id >= 100 {
                ir.card_value += 3.5;
            }
            ir
        }
        PlayingAction::WonderCard(wonder) => {
            let mut ir = ActionIR::new(ActionKindIR::WonderCard);
            let info = game.cache.get_wonder(*wonder);
            ir.resources_spent = info.cost.default.clone();
            ir.vp_gain =
                f64::from(info.owned_victory_points) + f64::from(info.built_victory_points);
            ir.economic_value = params.wonder_base * 1.5;
            ir.tag(StrategicTag::Wonder);
            ir
        }
        PlayingAction::Custom(custom) => {
            let mut ir = ActionIR::new(ActionKindIR::CustomAction);
            ir.economic_value = match custom.action {
                crate::content::custom_actions::CustomActionType::Bartering => {
                    // Curb Bartering spam: only proactively attractive when hand is genuinely
                    // overflowing (6+ cards); otherwise let lookahead pick it ONLY when that
                    // 1 Gold/Culture immediately unlocks a bigger play this turn!
                    let total_cards = player.action_cards.len()
                        + player.objective_cards.len()
                        + player.wonder_cards.len();
                    if total_cards >= 6 { 1.5 } else { -1.2 }
                }
                crate::content::custom_actions::CustomActionType::Sports => {
                    // Sports raises any city's mood by 1-2 steps for 1 Culture/step regardless
                    // of city size — huge value on Size 3-5 cities!
                    let city_size =
                        custom
                            .city
                            .and_then(|pos| player.try_get_city(pos))
                            .map_or(2.0, |c| {
                                let sz = (c.size() as f64).min(5.0);
                                if c.mood_state == MoodState::Angry {
                                    sz * 1.4 + 2.0
                                } else {
                                    sz * 1.1
                                }
                            });
                    params.custom_action_base + city_size * 1.6
                }
                crate::content::custom_actions::CustomActionType::Hegemony
                | crate::content::custom_actions::CustomActionType::HegemonyFounder => {
                    // Carthage `Hegemony`: sacrifice a Ship to found a coastal city directly!
                    let base = if ctx.cities_count < ctx.target_cities {
                        params.found_city_base * 0.7
                    } else {
                        params.custom_action_base + 2.5
                    };
                    if custom.action
                        == crate::content::custom_actions::CustomActionType::HegemonyFounder
                    {
                        base + 3.0
                    } else {
                        base
                    }
                }
                crate::content::custom_actions::CustomActionType::NewColonies => {
                    // Vikings Erik `New Colonies`: FREE disembark from ships (may start a battle
                    // or explore!) — strong tempo bonus when carrying armies!
                    let aboard_armies = player
                        .units
                        .iter()
                        .filter(|u| u.is_transported() && u.unit_type.is_army_unit())
                        .count();
                    params.custom_action_base + (aboard_armies.min(4) as f64) * 1.6
                }
                _ => params.custom_action_base,
            };
            ir
        }
        PlayingAction::EndTurn => {
            let mut ir = ActionIR::new(ActionKindIR::EndTurn);
            if ctx.actions_left > 0 {
                ir.control_delta =
                    -params.end_turn_penalty_per_action_left * f64::from(ctx.actions_left);
            } else {
                ir.control_delta = 0.5;
            }
            ir.tag(StrategicTag::Pass);
            ir
        }
    }
}

fn extract_movement_ir(
    game: &Game,
    player: &Player,
    movement: &MovementAction,
    ctx: &GameContextIR,
    params: &BotParams,
) -> ActionIR {
    match movement {
        MovementAction::Stop => {
            let mut ir = ActionIR::new(ActionKindIR::StopMovement);
            ir.control_delta = -params.stop_movement_penalty;
            ir.tag(StrategicTag::Pass);
            ir
        }
        MovementAction::Move(mv) => {
            let mut ir = ActionIR::new(ActionKindIR::Move);
            ir.resources_spent = mv.payment.clone();
            let dest = mv.destination;
            let moving_units: Vec<&Unit> = mv
                .units
                .iter()
                .filter_map(|id| player.try_get_unit(*id))
                .collect();
            if moving_units.is_empty() {
                return ir;
            }
            let start = moving_units[0].position;
            let has_settler = moving_units.iter().any(|u| u.is_settler());
            let has_ship = moving_units.iter().any(|u| u.is_ship());
            let is_solo_leader = moving_units.len() == 1 && moving_units[0].is_leader();
            let army_units: Vec<&Unit> = moving_units
                .iter()
                .copied()
                .filter(|u| u.unit_type.is_army_unit())
                .collect();
            let attack_str = stack_combat_strength(&moving_units);

            // Paying Roads to cross an adjacent Mountain/Forest keeps the unit able to move/fight
            // again in the same Move action (springboarding through terrain) — give it a small
            // tempo credit so beam lookahead explores the continuation!
            if !mv.payment.is_empty()
                && !army_units.is_empty()
                && player.can_use_advance(Advance::Roads)
                && matches!(
                    game.map.get(dest).map(Terrain::movement_terrain),
                    Some(Terrain::Mountain | Terrain::Forest)
                )
            {
                ir.military_delta += 1.5;
            }

            // Move-action opportunity cost vs. parallel move economy inside an active Move action.
            let mut continuing_same_group = false;
            match &game.state {
                GameState::Playing => {
                    // Starting a brand-new Move action costs 1 of the turn's 3 actions.
                    ir.control_delta -= params.move_action_start_cost;
                }
                GameState::Movement(ms) => {
                    continuing_same_group =
                        moving_units.iter().any(|u| ms.moved_units.contains(&u.id));
                    if !continuing_same_group && !ms.moved_units.is_empty() {
                        // Prefer moving a fresh group (e.g. Settler + Infantry in one Move action)
                        // rather than chaining extra steps on a single unit.
                        ir.control_delta += params.move_fresh_group_bonus;
                    }
                }
                _ => {}
            }

            // 1. Exploring an unexplored tile (with diminishing returns when chaining extra
            //    explores on the same unit that is already standing on a valid founding site).
            if matches!(game.map.get(dest), Some(Terrain::Unexplored)) {
                let mut exp = params.explore_base;
                if ctx.phase == GamePhaseIR::Early {
                    exp += params.explore_early_bonus;
                }
                if has_ship || (moving_units.len() == 1 && !is_solo_leader) {
                    exp += 1.5;
                }
                let settler_already_at_site = has_settler
                    && continuing_same_group
                    && moving_units
                        .iter()
                        .any(|u| u.is_settler() && u.can_found_city(game));
                if settler_already_at_site {
                    exp *= 0.3;
                } else if continuing_same_group {
                    exp *= 0.65;
                }
                ir.exploration_value += exp;
                ir.tag(StrategicTag::Exploration);
            }

            // 1b. Carthage `Hannibal ad Portas`: moving Hannibal + Elephants through a Mountain
            //     ignores the Mountain movement stop — credit mobility instead of stalling!
            if matches!(
                game.map.get(dest).map(Terrain::movement_terrain),
                Some(Terrain::Mountain)
            ) && crate::content::civilizations::carthage::ignores_mountains(player, &mv.units)
            {
                ir.military_delta += 2.2;
            }

            // 1c. Vikings `ShipConstruction`: converting land unit -> Ship (onto Water) or
            //     Ship -> Infantry/Settler (onto Land) unlocks instant amphibious reach and
            //     cheap Settler <-> Infantry morphing!
            if player.has_special_advance(SpecialAdvance::ShipConstruction) {
                let start_land = game.map.is_land(start);
                let dest_sea = game.map.is_sea(dest);
                let start_sea = game.map.is_sea(start);
                let dest_land = game.map.is_land(dest);
                if start_land && dest_sea && mv.embark_carrier_id.is_none() {
                    // Turning an Infantry/Settler into a Ship without needing a Port!
                    if ctx.ships_count < 3 {
                        ir.exploration_value += 2.6;
                    }
                } else if start_sea && dest_land && has_ship {
                    // Converting a Ship back onto land as Settler (for founding!) or Infantry!
                    if ctx.cities_count < ctx.target_cities
                        && score_city_site(game, player, dest) > 0.0
                    {
                        ir.exploration_value += 3.8;
                    } else if ctx
                        .enemy_cities
                        .iter()
                        .any(|(ep, _, _)| ep.distance(dest) <= 2)
                    {
                        ir.military_delta += 2.8;
                    }
                }
            }

            // 2. Attacking an enemy/barbarian/pirate tile — prioritize DICE ADVANTAGE and
            //    never throw a solo Leader into a risky 1-on-1 (especially vs humans: +2 VP capture!).
            //    Special case: Carthage `PirateAllies` entering a Pirate sea hex PEACEFULLY
            //    (`!mv.attack_pirates`) converts neutral Pirates into free allied Ships!
            let peaceful_pirate_ally = player.has_special_advance(SpecialAdvance::PirateAllies)
                && !mv.attack_pirates
                && game.map.is_sea(dest)
                && game.players.iter().any(|o| {
                    o.civilization.is_pirates() && o.units.iter().any(|u| u.position == dest)
                });
            if peaceful_pirate_ally {
                let allied_count = game
                    .players
                    .iter()
                    .filter(|o| o.civilization.is_pirates())
                    .flat_map(|o| o.units.iter())
                    .filter(|u| u.position == dest)
                    .count();
                ir.military_delta += (allied_count.min(3) as f64) * 4.5;
                ir.tag(StrategicTag::MilitaryBuild);
            } else if let Some((enemy_idx, is_npc, def_str)) =
                defender_strength_at(game, player.index, dest)
            {
                let on_water = matches!(game.map.get(dest), Some(Terrain::Water));
                // Phoenicia `Biremes` (+2 combat value/round on water) & Vikings `Longships`
                // (ships ignore battle movement stop and keep sailing after combat!).
                let mut attack_str = attack_str;
                if on_water && player.has_special_advance(SpecialAdvance::Biremes) {
                    attack_str += 0.9;
                }
                if on_water && player.has_special_advance(SpecialAdvance::Longships) {
                    ir.military_delta += 2.0;
                }
                let atk_dice = if on_water {
                    moving_units.iter().filter(|u| u.is_ship()).count()
                } else {
                    army_units.len()
                };
                let def_enemy = game.player(enemy_idx);
                let mut def_dice = def_enemy
                    .units
                    .iter()
                    .filter(|u| {
                        u.position == dest
                            && !u.is_transported()
                            && if on_water {
                                u.is_ship()
                            } else {
                                u.unit_type.is_army_unit()
                            }
                    })
                    .count();
                if !on_water
                    && def_enemy
                        .try_get_city(dest)
                        .is_some_and(|c| c.pieces.fortress.is_some())
                {
                    def_dice += 1;
                }

                let effective_def = def_str.max(0.45);
                let ratio = attack_str / effective_def;
                let enemy_city = ctx.enemy_cities.iter().any(|(p, _, _)| *p == dest);
                let has_leader = moving_units.iter().any(|u| u.is_leader());

                // Solo Leader attacking any real fighter (1 die vs 1+ die): very risky!
                // Against a human opponent, losing a Leader hands them +2 VP!
                if is_solo_leader && def_dice >= 1 {
                    let risk_pen = if is_npc {
                        params.attack_leader_risk_npc_penalty
                    } else {
                        params.attack_leader_risk_human_penalty
                    };
                    ir.military_delta -= risk_pen;
                    ir.tag(StrategicTag::UnfavorableAttack);
                } else if def_dice == 0
                    || (atk_dice > def_dice && ratio >= params.attack_min_strength_ratio)
                    || (atk_dice == def_dice
                        && atk_dice >= 2
                        && ratio >= params.attack_min_strength_ratio + 0.15)
                {
                    ir.military_delta += params.attack_favorable_bonus * ratio.min(2.2);
                    if atk_dice > def_dice {
                        ir.military_delta += params.attack_dice_advantage_bonus
                            * ((atk_dice - def_dice).min(3) as f64);
                    } else if atk_dice == def_dice && def_dice >= 1 {
                        // Equal-dice fights are still risky; extra caution if risking a Leader vs human.
                        ir.military_delta -= if has_leader && !is_npc { 4.5 } else { 2.0 };
                    }
                    if enemy_city {
                        ir.military_delta += params.attack_city_bonus;
                        ir.vp_gain += 1.0;
                    }
                    if is_npc {
                        ir.military_delta += params.attack_barbarian_bonus;
                    }
                    ir.tag(StrategicTag::FavorableAttack);
                } else {
                    // 1v1 coin flip or out-diced battle: penalize heavily!
                    let equal_one_pen = if atk_dice == 1 && def_dice >= 1 {
                        4.5
                    } else {
                        0.0
                    };
                    ir.military_delta -=
                        params.attack_unfavorable_penalty * (1.2 - ratio).max(0.4) + equal_one_pen;
                    ir.tag(StrategicTag::UnfavorableAttack);
                }
                // Never walk a lone Settler into an enemy stack!
                if has_settler && army_units.is_empty() {
                    ir.control_delta -= params.self_harm_penalty;
                    ir.tag(StrategicTag::SelfHarm);
                }
            }

            // 3. Settler moving toward a good founding site (and NOT away from one!).
            if has_settler && ctx.cities_count < ctx.target_cities {
                let start_can_found = moving_units
                    .iter()
                    .any(|u| u.is_settler() && u.can_found_city(game));
                let dest_quality = score_city_site(game, player, dest);
                let start_quality = score_city_site(game, player, start);

                if !start_can_found && dest_quality > 0.0 {
                    // Stepping directly onto a valid founding tile!
                    ir.exploration_value +=
                        params.settler_move_toward_site_weight * 2.2 + dest_quality * 1.2;
                    ir.tag(StrategicTag::EarlyExpansion);
                } else if !start_can_found {
                    // Moving closer to the best known founding site.
                    if let Some((best_pos, _)) = ctx.city_sites.first() {
                        let d_before = start.distance(*best_pos);
                        let d_after = dest.distance(*best_pos);
                        if d_after < d_before {
                            ir.exploration_value += params.settler_move_toward_site_weight
                                * f64::from(d_before - d_after);
                            ir.tag(StrategicTag::EarlyExpansion);
                        }
                    }
                } else if dest_quality > start_quality + 1.8 {
                    // Stepping to a significantly better founding site.
                    ir.exploration_value += (dest_quality - start_quality) * 1.2;
                } else {
                    // Already standing on a good founding site: discourage pointless wandering.
                    ir.control_delta -= 2.5;
                }
            }

            // 4. Army defending a threatened city OR marching out to conquer Barbarian / enemy cities!
            if !army_units.is_empty() && defender_strength_at(game, player.index, dest).is_none() {
                let start_under_human_threat = ctx
                    .enemy_stacks
                    .iter()
                    .any(|(ep, is_npc, _)| !*is_npc && ep.distance(start) <= 2);
                let marching_on_barb_city = army_units.len() >= 2
                    && ctx
                        .enemy_cities
                        .iter()
                        .filter(|(_, is_npc, _)| *is_npc)
                        .any(|(bp, _, _)| dest.distance(*bp) < start.distance(*bp));

                if ctx.threatened_cities.contains(&dest) && !ctx.threatened_cities.contains(&start)
                {
                    ir.military_delta += params.defend_threatened_city_bonus;
                    ir.tag(StrategicTag::Defense);
                } else if start_under_human_threat && ctx.threatened_cities.contains(&start) {
                    // Never abandon a city facing an imminent human enemy stack!
                    ir.military_delta -= params.defend_threatened_city_bonus * 0.85;
                } else if marching_on_barb_city {
                    // Freeing a 2+ unit stack to conquer a nearby Barbarian city earns a free city
                    // + Gold without spending a Settler + Move + Found!
                    ir.military_delta += 3.6;
                    ir.tag(StrategicTag::FavorableAttack);
                } else if ctx.threatened_cities.contains(&start) {
                    // Don't wander randomly away from a threatened city.
                    ir.military_delta -= params.defend_threatened_city_bonus * 0.6;
                } else if let Some((target_pos, is_npc, def_str)) = ctx
                    .enemy_cities
                    .iter()
                    .min_by_key(|(p, is_npc, _)| (usize::from(!*is_npc), p.distance(start)))
                {
                    let d_before = start.distance(*target_pos);
                    let d_after = dest.distance(*target_pos);
                    let strong_enough = if *is_npc {
                        army_units.len() >= 2
                    } else if ctx.human_opponents_count == 1 {
                        army_units.len() >= 3 || (*def_str <= 1.2 && army_units.len() >= 2)
                    } else {
                        *def_str <= 1.0 && army_units.len() >= 2
                    };
                    if d_after < d_before && strong_enough {
                        let mult = if *is_npc { 1.45 } else { 1.15 };
                        ir.military_delta += params.reposition_toward_front_weight
                            * mult
                            * f64::from(d_before - d_after);
                    }
                }
                // Moving adjacent to an unexplored region to explore next step.
                let adj_unexplored_after = dest
                    .neighbors()
                    .into_iter()
                    .filter(|n| matches!(game.map.get(*n), Some(Terrain::Unexplored)))
                    .count();
                let adj_unexplored_before = start
                    .neighbors()
                    .into_iter()
                    .filter(|n| matches!(game.map.get(*n), Some(Terrain::Unexplored)))
                    .count();
                if adj_unexplored_after > adj_unexplored_before && ctx.phase == GamePhaseIR::Early {
                    ir.exploration_value += 1.4;
                }
            }

            // 4b. Embarking onto a friendly Ship: valuable for overseas founding or coastal raids!
            if mv.embark_carrier_id.is_some() {
                let ship_near_unexplored = dest
                    .neighbors()
                    .into_iter()
                    .any(|n| matches!(game.map.get(n), Some(Terrain::Unexplored)))
                    || game
                        .map
                        .tiles
                        .iter()
                        .any(|(p, t)| *t == Terrain::Unexplored && p.distance(dest) <= 3);
                if has_settler && ctx.cities_count < ctx.target_cities && ship_near_unexplored {
                    ir.exploration_value += 3.2;
                    ir.tag(StrategicTag::EarlyExpansion);
                } else if !army_units.is_empty() && ctx.has_tactics {
                    ir.military_delta += 2.2;
                }
            }

            // 4c. Disembarking carried units onto land (overseas city founding or coastal raids!).
            let is_disembark =
                moving_units.iter().any(|u| u.is_transported()) && game.map.is_land(dest);
            if is_disembark && has_settler && ctx.cities_count < ctx.target_cities {
                let site_q = score_city_site(game, player, dest);
                if site_q > 0.0 {
                    ir.exploration_value += params.settler_move_toward_site_weight * 1.4
                        + site_q * (params.city_site_quality_weight * 0.35);
                    ir.tag(StrategicTag::EarlyExpansion);
                }
            }

            // 5. Ship sailing, Cartography (+1 Idea, +1 Culture via Navigation!), edge mapping,
            //    and amphibious cargo delivery (including ship-to-ship relays!).
            if has_ship {
                if player.can_use_advance(Advance::Cartography) {
                    // Cartography rewards every Move action with a Ship (+1 Idea) and gives
                    // +1 Culture token when using Navigation along mapped edges!
                    ir.economic_value += 1.6;
                    if player.can_use_advance(Advance::Navigation) && !start.is_neighbor(dest) {
                        ir.economic_value += 2.2;
                    }
                }
                if matches!(game.map.get(dest), Some(Terrain::Unexplored)) {
                    // Ships exploring sea/map edges unlock Cartography + Navigation flanking lanes!
                    ir.exploration_value += 2.4;
                    ir.tag(StrategicTag::Exploration);
                } else {
                    let near_unexplored = dest
                        .neighbors()
                        .into_iter()
                        .any(|n| matches!(game.map.get(n), Some(Terrain::Unexplored)));
                    if near_unexplored {
                        ir.exploration_value += 2.0;
                        ir.tag(StrategicTag::Exploration);
                    }
                }
                let carrying_passengers =
                    mv.transport_units.as_ref().is_some_and(|t| !t.is_empty())
                        || moving_units.iter().any(|u| {
                            u.is_ship() && player.units.iter().any(|c| c.carrier_id == Some(u.id))
                        });
                if carrying_passengers {
                    let adj_land_sites = dest
                        .neighbors()
                        .into_iter()
                        .filter(|n| game.map.is_land(*n) && score_city_site(game, player, *n) > 0.0)
                        .count();
                    let adj_enemy_city = dest
                        .neighbors()
                        .into_iter()
                        .any(|n| ctx.enemy_cities.iter().any(|(ep, _, _)| *ep == n));
                    if adj_enemy_city {
                        ir.military_delta += 4.5;
                    } else if adj_land_sites > 0 {
                        ir.exploration_value += 3.5;
                    }
                }
            }

            // Leaders belong with armies or defending cities, not solo-scouting across the map.
            if is_solo_leader
                && !ir.tags.contains(&StrategicTag::FavorableAttack)
                && !ir.tags.contains(&StrategicTag::Defense)
            {
                ir.control_delta -= params.solo_leader_penalty;
            }

            // Penalize chaining extra movement steps on the exact same unit when it isn't
            // landing a favorable attack, defending a city, reaching a founding site, or exploring.
            if continuing_same_group
                && !ir.tags.contains(&StrategicTag::FavorableAttack)
                && !ir.tags.contains(&StrategicTag::Defense)
                && !ir.tags.contains(&StrategicTag::EarlyExpansion)
                && !ir.tags.contains(&StrategicTag::Exploration)
            {
                ir.control_delta -= 2.5;
            }

            // Penalize pure oscillation / aimless shuffling if nothing useful happened.
            if ir.exploration_value == 0.0 && ir.military_delta == 0.0 && ir.vp_gain == 0.0 {
                ir.control_delta -= 1.8;
            }
            ir
        }
    }
}

/// Exact Clash city-activation mood economy shared by Collect, Construct, and Recruit:
/// - 1st activation of a city in a turn causes NO mood drop (Happy cities get a move-economy bonus).
/// - 2nd+ activation drops mood (`Happy -> Neutral`, or `Neutral -> Angry` which cripples future
///   Collect/Recruit capacity down to 1 until cured).
fn city_activation_mood_delta(city: &City, params: &BotParams) -> f64 {
    let size = (city.size() as f64).min(5.0);
    if !city.is_activated() {
        match city.mood_state {
            MoodState::Happy => params.happy_city_action_bonus,
            MoodState::Neutral => 0.0,
            MoodState::Angry => -params.second_activation_happy_drop_penalty * 0.5,
        }
    } else {
        match city.mood_state {
            MoodState::Happy => -params.second_activation_happy_drop_penalty * (0.7 + 0.3 * size),
            MoodState::Neutral => {
                // Pushing a productive Neutral city to Angry severely hurts future action economy!
                -params.second_activation_angry_penalty * (1.0 + 0.55 * size)
            }
            MoodState::Angry => -params.second_activation_angry_penalty * 1.2,
        }
    }
}

fn extract_response_ir(
    game: &Game,
    player: &Player,
    response: &EventResponse,
    ctx: &GameContextIR,
    params: &BotParams,
) -> ActionIR {
    let mut ir = ActionIR::new(ActionKindIR::Response);
    let Some(event) = game.events.last() else {
        return ir;
    };
    let origin = event.player.handler.as_ref().map(|h| &h.origin);
    let request = event.player.handler.as_ref().map(|h| &h.request);

    match response {
        EventResponse::ResourceReward(pile) => {
            ir.wasted_resources = count_wasted_resources(player, pile);
            ir.resources_gained = pile.clone();
        }
        EventResponse::Payment(piles) => {
            let total_paid = piles
                .iter()
                .fold(ResourcePile::empty(), |acc, p| acc + p.clone());
            ir.resources_spent = total_paid.clone();
            let is_optional = matches!(
                request,
                Some(PersistentEventRequest::Payment(reqs)) if reqs.iter().any(|r| r.optional)
            );
            if is_optional && !total_paid.is_empty() {
                // Paying Culture tokens to boost a missed Cultural Influence roll guarantees
                // converting the piece (+1 VP + stolen building), worth paying 1-3 Culture!
                if matches!(
                    event.event_type,
                    PersistentEventType::InfluenceCultureBoost(_)
                ) {
                    ir.vp_gain = 1.0;
                    ir.economic_value += 9.5;
                } else {
                    // Paying for an optional benefit (Provinces Happy, Steel Weapons, Great Person, etc.)
                    let bonus = match origin {
                        Some(EventOrigin::Advance(a))
                            if matches!(
                                a,
                                crate::advance::Advance::SteelWeapons
                                    | crate::advance::Advance::Siegecraft
                            ) =>
                        {
                            params.tactics_card_bonus
                        }
                        Some(EventOrigin::Incident(_)) => params.optional_positive_bonus * 1.4,
                        _ => params.optional_positive_bonus,
                    };
                    ir.economic_value += bonus;
                }
            }
        }
        EventResponse::SelectAdvance(adv) => {
            ir.vp_gain = 0.5;
            let (econ, tag) = score_advance_context(game, *adv, ctx, params);
            ir.economic_value = econ;
            if let Some(t) = tag {
                ir.tag(t);
            }
        }
        EventResponse::SelectUnitType(ut) => {
            ir.military_delta = match ut {
                UnitType::Settler => {
                    if ctx.cities_count < ctx.target_cities {
                        params.settler_unit_value + params.settler_early_bonus
                    } else {
                        params.settler_unit_value * 0.4
                    }
                }
                UnitType::Infantry => params.infantry_unit_value,
                UnitType::Cavalry => params.cavalry_unit_value,
                UnitType::Elephant => params.elephant_unit_value,
                UnitType::Ship => params.ship_unit_value,
                UnitType::Leader(_) => params.leader_unit_value,
            };
        }
        EventResponse::SelectHandCards(cards) => {
            let is_objective_claim = matches!(
                origin,
                Some(EventOrigin::Ability(n))
                    if n == "Select Objective Cards to Complete"
                        || n == "Select Instant Objective Cards"
            );
            let is_tactics_play = matches!(
                &event.event_type,
                PersistentEventType::CombatRoundStart(_) | PersistentEventType::CombatRoundEnd(_)
            );
            let is_discard = matches!(
                request,
                Some(PersistentEventRequest::SelectHandCards(r))
                    if r.description.to_lowercase().contains("discard")
            );

            if is_objective_claim {
                ir.vp_gain = (cards.len() as f64) * 2.0;
                ir.card_value = (cards.len() as f64) * params.complete_objective_bonus;
                ir.tag(StrategicTag::Objective);
            } else if is_tactics_play {
                if !cards.is_empty() {
                    ir.military_delta = params.tactics_card_bonus;
                    ir.tag(StrategicTag::Tactics);
                }
            } else if is_discard {
                // Strongly protect Objective & Wonder cards from being burned via Bartering!
                let discard_cost: f64 = cards
                    .iter()
                    .map(|c| match c {
                        HandCard::Wonder(_) => 8.0,
                        HandCard::ObjectiveCard(_) => 7.5,
                        HandCard::ActionCard(id) if *id >= 100 => 4.5,
                        HandCard::ActionCard(_) => 1.5,
                    })
                    .sum();
                ir.card_value = -discard_cost;
            } else {
                // General card pick (draw/swap/recover): prefer more valuable cards.
                ir.card_value = cards
                    .iter()
                    .map(|c| match c {
                        HandCard::Wonder(_) => 4.5,
                        HandCard::ObjectiveCard(_) => 4.0,
                        HandCard::ActionCard(id) if *id >= 100 => 4.2,
                        HandCard::ActionCard(_) => 2.5,
                    })
                    .sum();
            }
        }
        EventResponse::SelectPositions(positions) => {
            let is_raze = matches!(origin, Some(EventOrigin::Ability(n)) if n == "Raze city");
            let desc_lower = match request {
                Some(PersistentEventRequest::SelectPositions(r)) => r.description.to_lowercase(),
                _ => String::new(),
            };
            let is_hostile_placement = matches!(
                &event.event_type,
                PersistentEventType::Incident(inc)
                    if inc.barbarians.is_some()
                        || desc_lower.contains("barbarian")
                        || desc_lower.contains("pirate")
                        || desc_lower.contains("new city and infantry")
            );
            let is_negative_target = matches!(&event.event_type, PersistentEventType::Incident(_))
                && (desc_lower.contains("destroy")
                    || desc_lower.contains("exhaust")
                    || desc_lower.contains("reduce mood")
                    || desc_lower.contains("angry")
                    || desc_lower.contains("volcano")
                    || desc_lower.contains("earthquake")
                    || desc_lower.contains("flood")
                    || desc_lower.contains("fire"));

            if is_raze {
                if !positions.is_empty() {
                    ir.control_delta = -params.self_harm_penalty * (positions.len() as f64);
                    ir.tag(StrategicTag::SelfHarm);
                }
            } else if is_hostile_placement {
                // Placing/moving a Barbarian city/army or Pirate ship: put it as FAR from our
                // own cities & Settlers as possible, on poorer terrain (Mountain/Barren), and
                // closer to opponents!
                let mut val = 0.0;
                for &pos in positions {
                    let min_own_city_dist = player
                        .cities
                        .iter()
                        .map(|c| c.position.distance(pos))
                        .min()
                        .unwrap_or(4);
                    let min_own_unit_dist = player
                        .units
                        .iter()
                        .map(|u| u.position.distance(pos))
                        .min()
                        .unwrap_or(4);
                    val += f64::from(min_own_city_dist.min(5)) * 3.2;
                    if min_own_city_dist <= 1 {
                        val -= 10.0;
                    }
                    if min_own_unit_dist <= 1 {
                        val -= 8.0;
                    }
                    // Prefer dumping Barbarian cities on Mountain/Barren rather than eating our Fertile/Forest!
                    match game.map.get(pos) {
                        Some(Terrain::Barren | Terrain::Mountain) => val += 2.2,
                        Some(Terrain::Fertile) => val -= 1.8,
                        Some(Terrain::Forest) => val -= 1.0,
                        _ => {}
                    }
                    // Prefer placing closer to rival human cities!
                    let min_rival_dist = game
                        .players
                        .iter()
                        .filter(|o| {
                            o.is_human()
                                && o.index != player.index
                                && !are_teammates(game, player.index, o.index)
                        })
                        .flat_map(|o| o.cities.iter())
                        .map(|c| c.position.distance(pos))
                        .min();
                    if let Some(d) = min_rival_dist {
                        val -= f64::from(d.min(6)) * 1.1;
                    }
                }
                ir.military_delta = val;
            } else if is_negative_target {
                // Disaster/negative target on own empire: pick smallest/least valuable city or tile!
                let mut val = 0.0;
                for &pos in positions {
                    if let Some(city) = player.try_get_city(pos) {
                        val -= 2.0 + (city.size() as f64) * 1.5;
                    } else {
                        val -= score_city_site(game, player, pos).max(0.0);
                    }
                }
                ir.economic_value = val;
            } else {
                // Beneficial reward/placement positions.
                let is_unit_spawn = desc_lower.contains("infantry")
                    || desc_lower.contains("cavalry")
                    || desc_lower.contains("elephant")
                    || desc_lower.contains("leader")
                    || desc_lower.contains("army")
                    || desc_lower.contains("unit");
                let mut val = 0.0;
                for &pos in positions {
                    if let Some(city) = player.try_get_city(pos) {
                        if is_unit_spawn {
                            // Prefer threatened cities, cities that already hold friendly armies
                            // (stacking for dice advantage), and frontier/central cities rather
                            // than stranding a lone unit at the dead-end edge of the map!
                            val += 1.5;
                            if ctx.threatened_cities.contains(&pos) {
                                val += 5.0;
                            }
                            let existing_army = player
                                .units
                                .iter()
                                .filter(|u| u.position == pos && u.unit_type.is_army_unit())
                                .count()
                                .min(3);
                            val += (existing_army as f64) * 2.0;
                            let land_neighbors = pos
                                .neighbors()
                                .into_iter()
                                .filter(|n| game.map.get(*n).is_some_and(|t| t.is_land()))
                                .count();
                            val += (land_neighbors as f64) * 0.7;
                            if let Some(min_enemy_d) = ctx
                                .enemy_cities
                                .iter()
                                .map(|(ep, _, _)| ep.distance(pos))
                                .min()
                            {
                                val -= f64::from(min_enemy_d.min(8)) * 0.6;
                            }
                        } else {
                            val += 2.0 + (city.size() as f64) * 0.5;
                            if ctx.threatened_cities.contains(&pos) {
                                val += 2.5;
                            }
                        }
                    } else {
                        val += score_city_site(game, player, pos).max(0.5);
                    }
                }
                ir.economic_value = val;
            }
        }
        EventResponse::SelectUnits(unit_ids) => {
            let is_casualty_or_loss = matches!(
                &event.event_type,
                PersistentEventType::CombatRoundEnd(_) | PersistentEventType::Incident(_)
            ) || matches!(
                request,
                Some(PersistentEventRequest::SelectUnits(r))
                    if r.request.description.to_lowercase().contains("destroy")
                        || r.request.description.to_lowercase().contains("remove")
                        || r.request.description.to_lowercase().contains("casualt")
                        || r.request.description.to_lowercase().contains("sacrifice")
            );
            let total_str: f64 = unit_ids
                .iter()
                .filter_map(|id| game.players.iter().find_map(|p| p.try_get_unit(*id)))
                .map(|u| {
                    let s = if u.is_settler() {
                        1.4
                    } else {
                        unit_combat_strength(u.unit_type)
                    };
                    if u.player_index == player.index {
                        s
                    } else {
                        -s
                    }
                })
                .sum();
            if is_casualty_or_loss {
                // When losing own units, sacrifice weakest (lowest strength) units first!
                ir.military_delta = -total_str * 3.0;
            } else {
                ir.military_delta = total_str * 2.0;
            }
        }
        EventResponse::SelectStructures(structs) => {
            let mut val = 0.0;
            for s in structs {
                let own_city = player.try_get_city(s.position).is_some();
                val += if own_city { 1.5 } else { 2.5 };
            }
            ir.economic_value = val;
        }
        EventResponse::SelectCaptives(captives) => {
            ir.vp_gain = (captives.len() as f64) * 0.5;
            ir.economic_value = (captives.len() as f64) * params.captives_weight;
        }
        EventResponse::Bool(choice) => {
            let is_retreat = matches!(origin, Some(EventOrigin::Ability(n)) if n == "Retreat");
            if is_retreat {
                if let PersistentEventType::CombatRoundEnd(round) = &event.event_type {
                    let atk_str = stack_combat_strength(
                        &round
                            .combat
                            .fighting_units(game, round.combat.attacker())
                            .iter()
                            .filter_map(|id| game.player(round.combat.attacker()).try_get_unit(*id))
                            .collect::<Vec<_>>(),
                    );
                    let def_str = defender_strength_at(
                        game,
                        round.combat.attacker(),
                        round.combat.defender_position(),
                    )
                    .map_or(0.5, |(_, _, s)| s.max(0.5));
                    let outnumbered = atk_str / def_str < params.retreat_strength_ratio;
                    ir.military_delta = if *choice == outnumbered { 4.0 } else { -2.0 };
                }
            } else if *choice {
                ir.economic_value = params.optional_positive_bonus * 0.5;
            }
        }
        EventResponse::ExploreResolution(rotation) => {
            if let PersistentEventType::ExploreResolution(explore) = &event.event_type {
                // Score the orientation by putting richer land tiles closer to our cities!
                let tiles = explore
                    .block
                    .block
                    .tiles(&explore.block.position, *rotation);
                let mut val = 0.0;
                for (pos, terrain) in tiles {
                    let richness = match terrain {
                        Terrain::Fertile => 1.5,
                        Terrain::Forest => 1.2,
                        Terrain::Mountain => 1.1,
                        Terrain::Water => 0.4,
                        _ => 0.0,
                    };
                    let dist = player
                        .cities
                        .iter()
                        .map(|c| c.position.distance(pos))
                        .min()
                        .unwrap_or(4);
                    val += richness / (1.0 + f64::from(dist) * 0.35);
                }
                ir.exploration_value = val;
            }
        }
        EventResponse::ChangeGovernmentType(cg) => {
            ir.economic_value = params.advance_government_bonus;
            if cg.new_government == "Democracy" || cg.new_government == "Autocracy" {
                ir.economic_value += 1.0;
            }
        }
        EventResponse::SelectPlayer(target) => {
            // Prefer targeting leading opponent when picking an opponent.
            let target_vp = f64::from(game.player(*target).victory_points(game));
            ir.economic_value =
                if *target == player.index || are_teammates(game, player.index, *target) {
                    0.5
                } else {
                    1.0 + target_vp * 0.1
                };
        }
        EventResponse::SelectPlayers(targets) => {
            ir.economic_value = targets.len() as f64;
        }
    }

    ir
}

/// Score an `Advance` using civilization special-advance unlocks, map terrain,
/// threat/Tactics urgency, resource-cap pressure, and Wonder synergies.
fn score_advance_context(
    game: &Game,
    advance: Advance,
    ctx: &GameContextIR,
    params: &BotParams,
) -> (f64, Option<StrategicTag>) {
    let has_naval_infra = ctx.ships_count > 0 || ctx.ports_count > 0;
    let unusable_naval =
        matches!(advance, Advance::WarShips | Advance::Cartography) && !has_naval_infra;

    let tier_bonus = if unusable_naval {
        0.0
    } else {
        params.advance_tier_bonus(advance)
    };
    let mut econ = params.advance_base + tier_bonus;
    let mut tag = None;

    // Penalize researching naval combat/cartography techs before you even have a Port or Ship!
    if unusable_naval {
        econ -= 4.0;
    }

    // 1. Civilization-specific special advance unlocks & prerequisite chains
    //    (skip boosting unusable naval specials when we have no Ports or Ships yet;
    //    Vikings with ShipConstruction can build Ships from Settlers without a Port!).
    let can_field_ships = has_naval_infra || ctx.has_ship_construction;
    if !unusable_naval && ctx.civ_special_unlocks.contains(&advance) {
        let special_mult = if advance == Advance::Navigation && !can_field_ships {
            0.35
        } else {
            1.0
        };
        econ += params.advance_special_bonus * special_mult;
        if ctx.phase == GamePhaseIR::Early && ctx.civ_early_econ_unlocks.contains(&advance) {
            econ += params.advance_special_bonus * 0.6;
            tag = Some(StrategicTag::CoreEconomy);
        }
    } else if !unusable_naval && ctx.civ_special_prereqs.contains(&advance) {
        econ += params.advance_special_prereq_bonus;
    }

    // 2. Government unlock (escalates in Age 3+ so the bot doesn't go the whole game without
    //    a government, and boosted further for civ specials OR held `Government` objective cards!).
    if !ctx.has_government && is_government_lead(game, advance) {
        let age_mult = match ctx.age {
            0..=2 => 1.0,
            3 => 1.45,
            _ => 1.9,
        };
        econ += params.advance_government_bonus * age_mult;
        if ctx.civ_wants_government {
            econ += params.advance_special_bonus;
        }
        if ctx.objective_government_count > 0 {
            econ += (ctx.objective_government_count.min(2) as f64) * 4.5;
        }
    }
    // 2a. Permanent free-action engines (`Absolute Power`, `Free Economy`, `Arts`) and their
    //     two-way Mood-token flywheel with `Theaters` (`Arts -> Theaters <-> FreeEconomy/AbsolutePower`)!
    let early_mid = ctx.age <= 5;
    let p_cur = game.player(ctx.player_index);
    let has_token_action_engine = p_cur.can_use_advance(Advance::FreeEconomy)
        || p_cur.can_use_advance(Advance::AbsolutePower);
    let has_theaters = p_cur.can_use_advance(Advance::Theaters);
    if advance == Advance::AbsolutePower {
        econ += if early_mid { 5.5 } else { 2.5 } + if has_theaters { 2.2 } else { 0.0 };
        tag = Some(StrategicTag::CoreEconomy);
    } else if advance == Advance::FreeEconomy {
        econ += if early_mid { 5.0 } else { 2.2 } + if has_theaters { 2.2 } else { 0.0 };
        tag = Some(StrategicTag::CoreEconomy);
    } else if advance == Advance::Theaters {
        if has_token_action_engine {
            econ += if early_mid { 4.2 } else { 2.0 };
            tag = Some(StrategicTag::CoreEconomy);
        } else if early_mid && ctx.cities_count >= 2 {
            econ += 1.8;
        }
    } else if advance == Advance::Arts {
        let rival_in_range = ctx.enemy_cities.iter().any(|(ep, is_npc, _)| {
            !*is_npc && p_cur.cities.iter().any(|c| c.position.distance(*ep) <= 4)
        });
        let rival_has_arts = game
            .players
            .iter()
            .any(|o| o.index != ctx.player_index && o.is_human() && o.has_advance(Advance::Arts));
        if rival_in_range || rival_has_arts {
            econ += if early_mid { 5.0 } else { 2.5 };
            tag = Some(StrategicTag::CoreEconomy);
        } else if early_mid && ctx.age >= 2 {
            econ += 2.2;
        }
        // `Arts` is also the prerequisite to `Theaters`, fueling `Free Economy` / `Absolute Power`!
        if has_token_action_engine && early_mid {
            econ += 2.5;
            tag = Some(StrategicTag::CoreEconomy);
        }
    }
    // Held category objective synergy (Culture Focus/Power, Science Focus, Education Lead, Seafarer).
    if ctx.objective_advance_groups.iter().any(|&group| {
        game.cache
            .get_advance_group(group)
            .advances
            .iter()
            .any(|a| a.advance == advance)
    }) {
        econ += 2.2;
    }

    // 2b. Early-game engine & building-tree diversity:
    //     Each city can only build ONE copy of each building type, so opening new building
    //     trees (`Writing` -> Academy, `Bartering` -> Market, `Myths` -> Temple, `Fishing` ->
    //     Port on coast, `Astronomy` -> Observatory) is essential to grow cities to size 3-4!
    if advance == Advance::Writing && ctx.age <= 3 {
        econ += if !ctx.has_econ_building_tech {
            6.8
        } else {
            3.8
        };
        tag = Some(StrategicTag::CoreEconomy);
    } else if matches!(
        advance,
        Advance::Bartering | Advance::Myths | Advance::Astronomy
    ) || (advance == Advance::Fishing && ctx.coastal_cities > 0)
    {
        let diversity_bonus = match ctx.econ_building_techs_count {
            0 => 2.6,
            1 => 2.2,
            2 => 1.2,
            _ => 0.0,
        };
        if diversity_bonus > 0.0 {
            econ += diversity_bonus;
            tag = Some(StrategicTag::CoreEconomy);
        }
    }

    // 3. `Tactics` urgency: army units CANNOT move at all until Tactics is researched!
    if advance == Advance::Tactics && !ctx.has_tactics {
        let mut urgency = 0.0;
        if ctx.army_count >= 1 {
            urgency += 0.35 + ((ctx.army_count.min(4) as f64) * 0.2);
        }
        if !ctx.threatened_cities.is_empty() || !ctx.nearby_barbarian_cities.is_empty() {
            urgency += 0.65;
            tag = Some(StrategicTag::Defense);
        }
        if ctx.age >= 2 {
            urgency += 0.45;
        }
        econ += params.advance_tactics_urgency_bonus * urgency.min(1.6);
    }

    // 4. Coastal / water synergy:
    //    - `Fishing` helps ANY coastal city immediately (2 food from Water + unlocks Ports).
    //    - `Navigation` only shines once we actually have a Port or Ship!
    if advance == Advance::Fishing && ctx.coastal_cities > 0 {
        let coast_scale = (ctx.coastal_cities.min(3) as f64) * 0.55 + 0.45;
        econ += params.advance_coastal_fishing_bonus * coast_scale;
        if ctx.phase == GamePhaseIR::Early {
            tag = Some(StrategicTag::CoreEconomy);
        }
    } else if advance == Advance::Navigation && can_field_ships {
        let coast_scale = (ctx.coastal_cities.clamp(1, 3) as f64) * 0.5 + 0.5;
        econ += params.advance_coastal_fishing_bonus * coast_scale * 0.75;
        // Carthage (`PirateAllies`) & Vikings (`Longships`) get massive naval power spikes from Navigation!
        if p_cur.civilization.name == "Carthage" && ctx.nearby_pirate_ships > 0 {
            econ += 3.5;
        } else if p_cur.civilization.name == "Vikings" {
            econ += 2.5;
        }
    } else if advance == Advance::WarShips
        && has_naval_infra
        && p_cur.civilization.name == "Phoenicia"
    {
        // Phoenicia `Biremes` turns every Ship into a naval dreadnought once Ports/Ships exist!
        econ += 3.5;
    } else if advance == Advance::Husbandry && p_cur.civilization.name == "Carthage" {
        // Carthage `Warbeasts` unlocks Market-free Elephants (and combos with Hannibal)!
        econ += 3.2;
    } else if advance == Advance::Cartography && ctx.ships_count > 0 {
        // Cartography turns Ship movement into a free Idea (+Culture with Navigation) engine!
        econ += if game
            .player(ctx.player_index)
            .can_use_advance(Advance::Navigation)
        {
            4.8
        } else {
            3.0
        };
        tag = Some(StrategicTag::CoreEconomy);
    }

    // 5. Land terrain synergy:
    //    - `Farming` collects Food from Fertile tiles.
    //    - `Irrigation` collects Food from BARREN tiles — penalize when we have 0 Barren tiles
    //      adjacent to our cities and no civ special advance requires it!
    //    - `Mining` collects Ore/Wood from Mountain/Forest tiles.
    if advance == Advance::Farming && ctx.fertile_adjacent >= 2 {
        econ += (ctx.fertile_adjacent.min(5) as f64) * 0.55;
    }
    if advance == Advance::Irrigation {
        if ctx.barren_adjacent >= 1 {
            econ += 2.0 + (ctx.barren_adjacent.min(4) as f64) * 1.1;
            if ctx.phase == GamePhaseIR::Early {
                tag = Some(StrategicTag::CoreEconomy);
            }
        } else if !ctx.civ_special_unlocks.contains(&Advance::Irrigation) {
            econ -= 3.8;
        }
    }
    if advance == Advance::Mining && ctx.mountain_forest_adjacent >= 2 {
        econ += (ctx.mountain_forest_adjacent.min(5) as f64) * 0.5;
    }

    // 6. Resource cap pressure (`Storage`).
    if advance == Advance::Storage && ctx.near_resource_cap {
        econ += params.advance_storage_cap_bonus;
        tag = Some(StrategicTag::CoreEconomy);
    }

    // 7. Contextual combat/defense counters (`Siegecraft`, `SteelWeapons`, `Engineering`).
    if advance == Advance::Siegecraft && ctx.nearby_enemy_fortresses > 0 {
        econ += params.advance_combat_counter_bonus;
        tag = Some(StrategicTag::MilitaryBuild);
    }
    if advance == Advance::SteelWeapons
        && (!ctx.threatened_cities.is_empty() || !ctx.nearby_barbarian_cities.is_empty())
        && ctx.resources.ore > 0
    {
        econ += params.advance_combat_counter_bonus;
        tag = Some(StrategicTag::MilitaryBuild);
    }
    if advance == Advance::Engineering && !ctx.threatened_cities.is_empty() {
        econ += params.advance_combat_counter_bonus * 0.7;
        tag = Some(StrategicTag::Defense);
    }

    // 7b. Building-advance engine synergies (Academy + Public Education gives +1 free Idea
    //     on every Collect from that city!).
    if advance == Advance::PublicEducation && ctx.academies_count > 0 {
        econ += (ctx.academies_count.min(3) as f64) * 3.0;
        tag = Some(StrategicTag::CoreEconomy);
    }

    // 7c. Culture-card unlock: when holding a Culture-costed Action Card (especially "Advance"!)
    //     with 0 Culture tokens, any Culture-granting Advance (Writing, Myths, Arts, etc.)
    //     immediately unlocks playing that card this turn!
    if ctx.needs_culture_for_card
        && matches!(
            game.cache.get_advance(advance).bonus,
            Some(crate::advance::Bonus::CultureToken)
        )
    {
        econ += if ctx.has_advance_card { 4.5 } else { 2.5 };
        tag.get_or_insert(StrategicTag::CoreEconomy);
    }

    // 7d. Event-trigger caution: avoid triggering an Event (`incident_tokens == 1`) while
    //     an undefended own city has a Barbarian army directly adjacent!
    if ctx.next_advance_triggers_event && ctx.undefended_adjacent_barbarians {
        econ -= params.risky_event_trigger_penalty;
    }

    // 8. Wonder prerequisite synergy (stronger once our empire has 2+ cities / Age 2+).
    if ctx.wonder_prereq_advances.contains(&advance) {
        econ += params.advance_wonder_synergy_bonus;
        if ctx.cities_count >= 2 && ctx.age >= 2 {
            econ += 3.0;
        }
    }

    // 9. Early core-economy pull.
    if ctx.phase == GamePhaseIR::Early
        && params.advance_tier_bonus(advance) >= params.advance_core_econ_bonus
    {
        econ += 2.0;
        tag.get_or_insert(StrategicTag::CoreEconomy);
    }

    (econ, tag)
}

/// Civilization special advances that act as strong early-game economy,
/// collection, or water/expansion engines.
fn is_early_econ_special(special: SpecialAdvance) -> bool {
    matches!(
        special,
        SpecialAdvance::ShipConstruction
            | SpecialAdvance::FloodPlains
            | SpecialAdvance::RiceCultivation
            | SpecialAdvance::Canals
            | SpecialAdvance::Terracing
            | SpecialAdvance::CedarsAndDyes
            | SpecialAdvance::Ballcourts
            | SpecialAdvance::Pottery
            | SpecialAdvance::Aqueduct
            | SpecialAdvance::RomanRoads
            | SpecialAdvance::Alphabet
            | SpecialAdvance::Study
            | SpecialAdvance::Ziggurats
            | SpecialAdvance::Banking
            | SpecialAdvance::Prosperity
            | SpecialAdvance::AztecGold
            | SpecialAdvance::TribalTrade
            | SpecialAdvance::CityStates
    )
}

fn is_government_lead(game: &Game, advance: Advance) -> bool {
    game.cache
        .get_governments()
        .iter()
        .any(|g| g.advances.first().is_some_and(|a| a.advance == advance))
}

/// Evaluate an `ActionIR` under `GameContextIR` and `BotParams` into a single scalar score.
#[must_use]
pub fn score_action(ir: &ActionIR, ctx: &GameContextIR, params: &BotParams) -> f64 {
    let gained_val = value_resources(&ir.resources_gained, ctx, params)
        * if ir.kind == ActionKindIR::Collect {
            params.collect_value_weight
        } else {
            1.0
        };
    let spent_val =
        value_resources(&ir.resources_spent, ctx, params) * params.resource_spend_factor;
    let waste_cost = f64::from(ir.wasted_resources) * params.waste_penalty;

    let vp_mult = match ctx.phase {
        GamePhaseIR::Early => params.vp_weight * params.early_vp_multiplier,
        GamePhaseIR::Mid => params.vp_weight,
        GamePhaseIR::Late => params.vp_weight * params.late_vp_multiplier,
    };

    let mut total = 0.0;
    total += gained_val - spent_val - waste_cost;
    total += ir.vp_gain * vp_mult;
    total += ir.economic_value;
    total += ir.mood_delta;
    total += ir.military_delta;
    total += ir.exploration_value;
    total += ir.card_value;
    total += ir.control_delta;
    total
}
