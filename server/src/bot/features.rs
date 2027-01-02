//! Fixed-width, secret-safe neural-network state feature extractor (`FEATURE_DIM = 224`).
//!
//! Strictly observes ONLY public board/log/advance state plus `seat`'s own private hand
//! (Objectives, Action cards, Wonder cards). Never inspects hidden opponent hands,
//! unexplored map blocks, or deck order.

use crate::advance::Advance;
use crate::bot::ir::{analyze_game, score_city_site, unit_combat_strength};
use crate::bot::params::BotParams;
use crate::city::MoodState;
use crate::city_pieces::Building;
use crate::game::{Game, GameState};
use crate::map::Terrain;
use crate::resource::ResourceType;
use crate::unit::UnitType;
use enumset::EnumSet;

pub const FEATURE_DIM: usize = 256;
pub const TILE_DIM: usize = 30;
pub const MAX_MAP_TILES: usize = 128;

/// Fixed-capacity, secret-safe spatial representation of the Clash hex board for `COCVN v2` (`HexGNN`).
///
/// Each active tile `i in 0..n_tiles` stores `TILE_DIM = 30` normalized-ready features
/// (terrain including exhausted state, map-edge & sea-body connectivity, own/enemy cities,
/// Fortresses, Ports, armies, Leaders, Settlers, Ships, and embarked cargo) plus its up to 6
/// on-map hex neighbor indices (`adj[i][0..6]`, sentinel `255` = off-map / missing).
#[derive(Clone, Debug)]
pub struct HexMapFeatures {
    pub n_tiles: usize,
    pub tiles: [[f32; TILE_DIM]; MAX_MAP_TILES],
    pub adj: [[u8; 6]; MAX_MAP_TILES],
    pub own_city_mask: [u8; MAX_MAP_TILES],
    pub edge_water_mask: [u8; MAX_MAP_TILES],
}

/// Extract the exact secret-safe hex graph of `game` from `seat`'s perspective.
///
/// Strictly observes ONLY public board state (never reads hidden `unexplored_blocks` terrain!).
#[must_use]
pub fn extract_hex_map(game: &Game, seat: usize) -> HexMapFeatures {
    let mut out = HexMapFeatures {
        n_tiles: 0,
        tiles: [[0.0_f32; TILE_DIM]; MAX_MAP_TILES],
        adj: [[255u8; 6]; MAX_MAP_TILES],
        own_city_mask: [0u8; MAX_MAP_TILES],
        edge_water_mask: [0u8; MAX_MAP_TILES],
    };

    // Stable deterministic ordering of all map tiles (`BTreeMap` key order).
    let mut positions: Vec<crate::position::Position> =
        game.map.tiles.keys().copied().take(MAX_MAP_TILES).collect();
    positions.sort();
    let n = positions.len();
    out.n_tiles = n;
    if n == 0 {
        return out;
    }

    let mut pos_to_idx: std::collections::HashMap<crate::position::Position, u8> =
        std::collections::HashMap::with_capacity(n * 2);
    for (i, &pos) in positions.iter().enumerate() {
        pos_to_idx.insert(pos, i as u8);
    }

    // Precompute connected sea-body size & map-edge connectivity once across all Water tiles (O(N)).
    let mut sea_body_size = vec![0u16; n];
    let mut sea_touches_edge = vec![false; n];
    let mut visited_sea = vec![false; n];
    let mut bfs = std::collections::VecDeque::new();
    for i in 0..n {
        if visited_sea[i] || !game.map.is_sea(positions[i]) {
            continue;
        }
        visited_sea[i] = true;
        bfs.push_back(i);
        let mut comp: Vec<usize> = Vec::new();
        let mut touches = false;
        while let Some(u) = bfs.pop_front() {
            comp.push(u);
            for nb in positions[u].neighbors() {
                if game.map.is_outside(nb) {
                    touches = true;
                } else if let Some(&v) = pos_to_idx.get(&nb) {
                    let vu = usize::from(v);
                    if !visited_sea[vu] && game.map.is_sea(nb) {
                        visited_sea[vu] = true;
                        bfs.push_back(vu);
                    }
                }
            }
        }
        let sz = comp.len().min(u16::MAX as usize) as u16;
        for u in comp {
            sea_body_size[u] = sz;
            sea_touches_edge[u] = touches;
        }
    }

    // Fill per-tile terrain, exhausted state, edge/sea geometry, and adjacency indices.
    for i in 0..n {
        let pos = positions[i];
        let terrain = game.map.tiles.get(&pos).unwrap_or(&Terrain::Unexplored);
        let is_exhausted = matches!(terrain, Terrain::Exhausted(_));
        let base_t = terrain.movement_terrain();
        let tf = &mut out.tiles[i];
        match base_t {
            Terrain::Fertile => tf[0] = 1.0,
            Terrain::Forest => tf[1] = 1.0,
            Terrain::Mountain => tf[2] = 1.0,
            Terrain::Barren => tf[3] = 1.0,
            Terrain::Water => tf[4] = 1.0,
            _ => tf[5] = 1.0, // Unexplored (strictly secret-safe!)
        }
        if is_exhausted {
            tf[6] = 1.0;
        }
        let is_edge = pos
            .neighbors()
            .into_iter()
            .any(|nb| game.map.is_outside(nb));
        if is_edge {
            tf[7] = 1.0;
        }
        if matches!(base_t, Terrain::Water) {
            if sea_touches_edge[i] {
                tf[8] = 1.0;
            }
            tf[9] = (f32::from(sea_body_size[i]).min(12.0)) / 12.0;
            if is_edge {
                out.edge_water_mask[i] = 1;
            }
        }
        for (k, nb) in pos.neighbors().into_iter().enumerate() {
            if let Some(&v) = pos_to_idx.get(&nb) {
                out.adj[i][k] = v;
            }
        }
    }

    // Fill cities & units on each tile from `seat`'s perspective.
    for p in &game.players {
        let is_own = p.index == seat;
        let is_ally = !is_own && crate::bot::ir::are_teammates(game, seat, p.index);
        let is_barb = p.civilization.is_barbarian();
        let is_pirate = p.civilization.is_pirates();

        for city in &p.cities {
            let Some(&idx) = pos_to_idx.get(&city.position) else {
                continue;
            };
            let tf = &mut out.tiles[usize::from(idx)];
            if is_own {
                out.own_city_mask[usize::from(idx)] = 1;
                tf[10] = 1.0;
                tf[11] = (city.size() as f32).min(5.0) / 5.0;
                tf[12] = match city.mood_state {
                    MoodState::Happy => 1.0,
                    MoodState::Neutral => 0.0,
                    MoodState::Angry => -1.0,
                };
                if city.pieces.fortress.is_some() {
                    tf[13] = 1.0;
                }
                if city.pieces.port.is_some() {
                    tf[14] = 1.0;
                }
            } else if !is_ally {
                if is_barb {
                    tf[16] = 1.0;
                } else {
                    tf[15] = 1.0;
                }
                tf[17] = (city.size() as f32).min(5.0) / 5.0;
                if city.pieces.fortress.is_some() {
                    tf[18] = 1.0;
                }
            }
        }

        for u in &p.units {
            let Some(&idx) = pos_to_idx.get(&u.position) else {
                continue;
            };
            let tf = &mut out.tiles[usize::from(idx)];
            let str_v = unit_combat_strength(u.unit_type) as f32;
            if is_own {
                if u.is_transported() {
                    if u.unit_type.is_army_unit() {
                        tf[23] = (tf[23] + str_v / 5.0).min(2.0);
                    }
                    if u.is_leader() {
                        tf[20] = 1.0;
                    }
                } else {
                    match u.unit_type {
                        UnitType::Settler => tf[21] = (tf[21] + 0.5).min(2.0),
                        UnitType::Ship => tf[22] = (tf[22] + 0.25).min(1.5),
                        UnitType::Leader(_) => {
                            tf[19] = (tf[19] + str_v / 6.0).min(2.0);
                            tf[20] = 1.0;
                        }
                        _ => tf[19] = (tf[19] + str_v / 6.0).min(2.0),
                    }
                }
            } else if !is_ally {
                if is_pirate {
                    if u.is_ship() {
                        tf[29] = (tf[29] + 0.25).min(1.5);
                    }
                } else if is_barb {
                    if u.unit_type.is_army_unit() {
                        tf[26] = (tf[26] + str_v / 5.0).min(2.0);
                    }
                } else if u.is_transported() {
                    if u.unit_type.is_army_unit() {
                        tf[28] = (tf[28] + str_v / 5.0).min(2.0);
                    }
                    if u.is_leader() {
                        tf[25] = 1.0;
                    }
                } else {
                    match u.unit_type {
                        UnitType::Ship => tf[27] = (tf[27] + 0.25).min(1.5),
                        UnitType::Leader(_) => {
                            tf[24] = (tf[24] + str_v / 6.0).min(2.0);
                            tf[25] = 1.0;
                        }
                        ut if ut.is_army_unit() => tf[24] = (tf[24] + str_v / 6.0).min(2.0),
                        _ => {}
                    }
                }
            }
        }
    }

    out
}

const PLAYABLE_CIVS: [&str; 15] = [
    "Rome",
    "Greece",
    "China",
    "Vikings",
    "Babylonia",
    "India",
    "Egypt",
    "Phoenicia",
    "Maya",
    "Persia",
    "Japan",
    "Huns",
    "Celts",
    "Aztecs",
    "Carthage",
];

/// Extract a fixed 192-float feature vector representing `game` from `seat`'s perspective.
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn extract_features(game: &Game, seat: usize) -> [f32; FEATURE_DIM] {
    let mut f = [0.0_f32; FEATURE_DIM];
    let params = BotParams::balanced();
    let ctx = analyze_game(game, seat, &params);
    let p = game.player(seat);

    let own_vp = p.victory_points(game);
    let max_rival_vp = game
        .players
        .iter()
        .filter(|o| o.is_human() && o.index != seat)
        .map(|o| o.victory_points(game))
        .fold(0.0_f32, f32::max);

    let total_tiles = game.map.tiles.len().max(1) as f32;
    let mut revealed_land = 0u32;
    let mut revealed_sea = 0u32;
    let mut edge_sea_revealed = 0u32;
    for (&pos, terrain) in &game.map.tiles {
        match terrain {
            Terrain::Unexplored | Terrain::Exhausted(_) => {}
            Terrain::Water => {
                revealed_sea += 1;
                if pos
                    .neighbors()
                    .into_iter()
                    .any(|n| game.map.get(n).is_none())
                {
                    edge_sea_revealed += 1;
                }
            }
            _ => revealed_land += 1,
        }
    }

    // =========================================================================
    // [0..16] Global context & map progress
    // =========================================================================
    f[0] = (game.age as f32) / 6.0;
    f[1] = (game.round as f32) / 3.0;
    f[2] = (game.actions_left as f32) / 3.0;
    f[3] = if matches!(game.state, GameState::Movement(_)) {
        1.0
    } else {
        0.0
    };
    let human_count = game.players.iter().filter(|o| o.is_human()).count();
    f[4] = (human_count as f32) / 6.0;
    f[5] = if ctx.human_opponents_count == 1 {
        1.0
    } else {
        0.0
    };
    f[6] = f32::from(ctx.min_incident_tokens) / 3.0;
    f[7] = f32::from(p.incident_tokens) / 3.0;
    f[8] = own_vp / 50.0;
    f[9] = ((own_vp - max_rival_vp) / 30.0).clamp(-2.0, 2.0);
    f[10] = (revealed_land as f32) / total_tiles;
    f[11] = (revealed_sea as f32) / total_tiles;
    f[12] = (game.map.unexplored_blocks.len() as f32) / 16.0;
    f[13] = (edge_sea_revealed as f32) / 24.0;
    f[14] = if game.current_player_index == seat {
        1.0
    } else {
        0.0
    };
    f[15] = (ctx.nearby_barbarian_cities.len() as f32) / 4.0;

    // =========================================================================
    // [16..48] Own empire: cities, mood, buildings, wonders, resources & caps
    // =========================================================================
    let mut size1 = 0u32;
    let mut size2 = 0u32;
    let mut size3 = 0u32;
    let mut size4p = 0u32;
    let mut happy = 0u32;
    let mut neutral = 0u32;
    let mut angry = 0u32;
    let mut eff_size_sum = 0u32;
    let mut unactivated = 0u32;
    let mut b_acad = 0u32;
    let mut b_mkt = 0u32;
    let mut b_port = 0u32;
    let mut b_fort = 0u32;
    let mut b_tmpl = 0u32;
    let mut b_obs = 0u32;
    let mut b_obk = 0u32;
    let mut wonders_built = 0u32;

    for c in &p.cities {
        match c.size() {
            0 | 1 => size1 += 1,
            2 => size2 += 1,
            3 => size3 += 1,
            _ => size4p += 1,
        }
        match c.mood_state {
            MoodState::Happy => happy += 1,
            MoodState::Neutral => neutral += 1,
            MoodState::Angry => angry += 1,
        }
        eff_size_sum += c.mood_modified_size(p) as u32;
        if c.activations == 0 {
            unactivated += 1;
        }
        for b in c.pieces.buildings(Some(seat)) {
            match b {
                Building::Academy => b_acad += 1,
                Building::Market => b_mkt += 1,
                Building::Port => b_port += 1,
                Building::Fortress => b_fort += 1,
                Building::Temple => b_tmpl += 1,
                Building::Observatory => b_obs += 1,
                Building::Obelisk => b_obk += 1,
            }
        }
        wonders_built += c.pieces.wonders.len() as u32;
    }
    let foreign_pieces: usize = game
        .players
        .iter()
        .filter(|o| o.index != seat)
        .flat_map(|o| o.cities.iter())
        .map(|c| c.pieces.buildings(Some(seat)).len())
        .sum();

    f[16] = (p.cities.len() as f32) / 7.0;
    f[17] = (size1 as f32) / 5.0;
    f[18] = (size2 as f32) / 5.0;
    f[19] = (size3 as f32) / 5.0;
    f[20] = (size4p as f32) / 5.0;
    f[21] = (happy as f32) / 6.0;
    f[22] = (neutral as f32) / 6.0;
    f[23] = (angry as f32) / 6.0;
    f[24] = (eff_size_sum as f32) / 20.0;
    f[25] = (unactivated as f32) / 6.0;
    f[26] = (b_acad as f32) / 5.0;
    f[27] = (b_mkt as f32) / 5.0;
    f[28] = (b_port as f32) / 4.0;
    f[29] = (b_fort as f32) / 5.0;
    f[30] = (b_tmpl as f32) / 5.0;
    f[31] = (b_obs as f32) / 4.0;
    f[32] = (b_obk as f32) / 4.0;
    f[33] = (wonders_built as f32) / 3.0;
    f[34] = (foreign_pieces as f32) / 6.0;

    let res_types = [
        ResourceType::Food,
        ResourceType::Wood,
        ResourceType::Ore,
        ResourceType::Ideas,
        ResourceType::Gold,
        ResourceType::MoodTokens,
        ResourceType::CultureTokens,
        ResourceType::Captives,
    ];
    for (i, r) in res_types.iter().enumerate() {
        f[35 + i] = f32::from(p.resources.get(r)) / 7.0;
    }
    // Storage fill-ratios for the 5 capped resources (teaches payment & cap-avoidance agency!).
    for (i, r) in [
        ResourceType::Food,
        ResourceType::Wood,
        ResourceType::Ore,
        ResourceType::Ideas,
        ResourceType::Gold,
    ]
    .iter()
    .enumerate()
    {
        let lim = f32::from(p.resource_limit.get(r).max(1));
        f[43 + i] = (f32::from(p.resources.get(r)) / lim).clamp(0.0, 1.5);
    }

    // =========================================================================
    // [48..72] Own military, sea mobility, exploration & threat geometry
    // =========================================================================
    let mut u_set = 0u32;
    let mut u_inf = 0u32;
    let mut u_cav = 0u32;
    let mut u_ele = 0u32;
    let mut u_ship = 0u32;
    let mut u_ldr = 0u32;
    let mut carried_units = 0u32;
    let mut ships_near_unexplored = 0u32;
    let mut ships_with_cargo_near_enemy = 0u32;
    let mut settlers_can_found = 0u32;
    let mut army_strength = 0.0_f32;
    let mut stack_counts: std::collections::BTreeMap<crate::position::Position, usize> =
        std::collections::BTreeMap::new();

    for u in &p.units {
        if u.is_transported() {
            carried_units += 1;
        }
        match u.unit_type {
            UnitType::Settler => {
                u_set += 1;
                if u.can_found_city(game) {
                    settlers_can_found += 1;
                }
            }
            UnitType::Infantry => {
                u_inf += 1;
                army_strength += unit_combat_strength(u.unit_type) as f32;
                if !u.is_transported() {
                    *stack_counts.entry(u.position).or_default() += 1;
                }
            }
            UnitType::Cavalry => {
                u_cav += 1;
                army_strength += unit_combat_strength(u.unit_type) as f32;
                if !u.is_transported() {
                    *stack_counts.entry(u.position).or_default() += 1;
                }
            }
            UnitType::Elephant => {
                u_ele += 1;
                army_strength += unit_combat_strength(u.unit_type) as f32;
                if !u.is_transported() {
                    *stack_counts.entry(u.position).or_default() += 1;
                }
            }
            UnitType::Leader(_) => {
                u_ldr += 1;
                army_strength += unit_combat_strength(u.unit_type) as f32;
                if !u.is_transported() {
                    *stack_counts.entry(u.position).or_default() += 1;
                }
            }
            UnitType::Ship => {
                u_ship += 1;
                if u.position
                    .neighbors()
                    .into_iter()
                    .any(|n| matches!(game.map.get(n), Some(Terrain::Unexplored)))
                {
                    ships_near_unexplored += 1;
                }
                let has_cargo = p.units.iter().any(|c| c.carrier_id == Some(u.id));
                if has_cargo
                    && ctx
                        .enemy_cities
                        .iter()
                        .any(|(ep, _, _)| ep.distance(u.position) <= 2)
                {
                    ships_with_cargo_near_enemy += 1;
                }
            }
        }
    }

    let stacks_2p = stack_counts.values().filter(|&&c| c >= 2).count();
    let stacks_3p = stack_counts.values().filter(|&&c| c >= 3).count();

    let min_barb_city_dist = ctx
        .enemy_cities
        .iter()
        .filter(|(_, is_npc, _)| *is_npc)
        .flat_map(|(bp, _, _)| p.cities.iter().map(move |c| c.position.distance(*bp)))
        .min()
        .unwrap_or(10);
    let min_human_city_dist = ctx
        .enemy_cities
        .iter()
        .filter(|(_, is_npc, _)| !*is_npc)
        .flat_map(|(ep, _, _)| p.cities.iter().map(move |c| c.position.distance(*ep)))
        .min()
        .unwrap_or(10);

    let best_site_q = ctx
        .city_sites
        .first()
        .map_or(0.0, |(_, q)| (*q as f32).clamp(0.0, 10.0) / 10.0);

    let total_barb_cities = ctx
        .enemy_cities
        .iter()
        .filter(|(_, is_npc, _)| *is_npc)
        .count();

    let mut exposed_armies = 0u32;
    for (&pos, &cnt) in &stack_counts {
        if p.try_get_city(pos).is_none()
            && ctx
                .enemy_stacks
                .iter()
                .any(|(ep, is_npc, s)| !*is_npc && ep.distance(pos) <= 1 && *s > cnt as f64)
        {
            exposed_armies += cnt as u32;
        }
    }

    f[48] = (u_set as f32) / 4.0;
    f[49] = (u_inf as f32) / 8.0;
    f[50] = (u_cav as f32) / 6.0;
    f[51] = (u_ele as f32) / 4.0;
    f[52] = (u_ship as f32) / 4.0;
    f[53] = u_ldr as f32;
    f[54] = (p.available_leaders.len() as f32) / 3.0;
    f[55] = (carried_units as f32) / 4.0;
    f[56] = (ctx.coastal_cities as f32) / 5.0;
    f[57] = (ships_near_unexplored as f32) / 4.0;
    f[58] = (ships_with_cargo_near_enemy as f32) / 3.0;
    f[59] = (settlers_can_found as f32) / 3.0;
    f[60] = best_site_q;
    f[61] = army_strength / 12.0;
    f[62] = (stacks_2p as f32) / 4.0;
    f[63] = (stacks_3p as f32) / 3.0;
    f[64] = (min_barb_city_dist.min(10) as f32) / 10.0;
    f[65] = (min_human_city_dist.min(10) as f32) / 10.0;
    f[66] = (ctx.threatened_cities.len() as f32) / 4.0;
    f[67] = (ctx.fortress_needed_cities.len() as f32) / 4.0;
    f[68] = (exposed_armies as f32) / 4.0;
    f[69] = (total_barb_cities as f32) / 5.0;
    f[70] = (ctx.nearby_pirate_ships as f32) / 4.0;
    f[71] = f32::from(p.wasted_resources.amount()) / 4.0;

    // =========================================================================
    // [72..88] Own private cards, live Objective progress & Wonder readiness
    // =========================================================================
    let great_people = p.action_cards.iter().filter(|&&id| id >= 100).count();
    let mut obj_met = 0u32;
    let mut obj_prog_sum = 0.0_f32;
    let mut obj_prog_max = 0.0_f32;
    for &card_id in &p.objective_cards {
        let card = game.cache.get_objective_card(card_id);
        let mut best_half = 0.0_f32;
        let mut any_met = false;
        for obj in &card.objectives {
            if obj
                .status_phase_check
                .as_ref()
                .is_some_and(|chk| chk(game, p))
            {
                any_met = true;
                best_half = 1.0;
            } else if let Some(prog_fn) = &obj.progress {
                let items = prog_fn(game, p);
                let mut sum = 0.0_f32;
                let mut cnt = 0u32;
                for it in items {
                    if it.target > 0 {
                        sum += (it.current.min(it.target) as f32) / (it.target as f32);
                        cnt += 1;
                    }
                }
                if cnt > 0 {
                    best_half = best_half.max(sum / (cnt as f32));
                }
            }
        }
        if any_met {
            obj_met += 1;
        }
        obj_prog_sum += best_half;
        obj_prog_max = obj_prog_max.max(best_half);
    }

    let can_build_wonder = p.wonder_cards.iter().any(|w| {
        let info = game.cache.get_wonder(*w);
        p.has_advance(info.required_advance) && size4p > 0
    });
    let total_res = f32::from(
        p.resources.food
            + p.resources.wood
            + p.resources.ore
            + p.resources.ideas
            + p.resources.gold,
    );

    f[72] = (p.action_cards.len() as f32) / 6.0;
    f[73] = (great_people as f32) / 3.0;
    f[74] = (p.wonder_cards.len() as f32) / 3.0;
    f[75] = (p.objective_cards.len() as f32) / 6.0;
    f[76] = (p.completed_objectives.len() as f32) / 7.0;
    f[77] = (obj_met as f32) / 4.0;
    f[78] = obj_prog_sum / 4.0;
    f[79] = obj_prog_max;
    f[80] = if ctx.has_advance_card { 1.0 } else { 0.0 };
    f[81] = if ctx.needs_culture_for_card { 1.0 } else { 0.0 };
    f[82] = if can_build_wonder { 1.0 } else { 0.0 };
    f[83] = total_res / 15.0;
    f[84] = (p.advances.len() as f32) / 30.0;
    f[85] = (p.special_advances.len() as f32) / 4.0;
    f[86] = if ctx.is_water_civ { 1.0 } else { 0.0 };
    f[87] = (ctx.econ_building_techs_count as f32) / 5.0;

    // =========================================================================
    // [88..136] Own Advances bitmask (48 advances)
    // =========================================================================
    for (i, adv) in EnumSet::<Advance>::all().iter().enumerate() {
        if i < 48 && p.has_advance(adv) {
            f[88 + i] = 1.0;
        }
    }

    // =========================================================================
    // [136..168] Strongest rival human opponent public summary (32 floats)
    // =========================================================================
    if let Some(rival) = game
        .players
        .iter()
        .filter(|o| o.is_human() && o.index != seat)
        .max_by(|a, b| {
            a.victory_points(game)
                .total_cmp(&b.victory_points(game))
                .then_with(|| a.index.cmp(&b.index))
        })
    {
        let r_bld: usize = rival
            .cities
            .iter()
            .map(|c| c.pieces.buildings(Some(rival.index)).len())
            .sum();
        let r_wonders: usize = rival.cities.iter().map(|c| c.pieces.wonders.len()).sum();
        let r_happy = rival
            .cities
            .iter()
            .filter(|c| c.mood_state == MoodState::Happy)
            .count();
        let r_angry = rival
            .cities
            .iter()
            .filter(|c| c.mood_state == MoodState::Angry)
            .count();
        let mut r_set = 0u32;
        let mut r_inf = 0u32;
        let mut r_cav = 0u32;
        let mut r_ele = 0u32;
        let mut r_ship = 0u32;
        let mut r_ldr = 0u32;
        for u in &rival.units {
            match u.unit_type {
                UnitType::Settler => r_set += 1,
                UnitType::Infantry => r_inf += 1,
                UnitType::Cavalry => r_cav += 1,
                UnitType::Elephant => r_ele += 1,
                UnitType::Ship => r_ship += 1,
                UnitType::Leader(_) => r_ldr += 1,
            }
        }
        let r_undefended_cities = rival
            .cities
            .iter()
            .filter(|c| {
                c.pieces.fortress.is_none()
                    && !rival
                        .units
                        .iter()
                        .any(|u| u.position == c.position && u.unit_type.is_army_unit())
            })
            .count();

        f[136] = rival.victory_points(game) / 50.0;
        f[137] = (rival.cities.len() as f32) / 7.0;
        f[138] = (r_bld as f32) / 14.0;
        f[139] = (r_wonders as f32) / 3.0;
        f[140] = (r_happy as f32) / 6.0;
        f[141] = (r_angry as f32) / 6.0;
        f[142] = (rival.advances.len() as f32) / 30.0;
        f[143] = (rival.special_advances.len() as f32) / 4.0;
        f[144] = (rival.completed_objectives.len() as f32) / 7.0;
        f[145] = (rival.action_cards.len() as f32) / 6.0;
        f[146] = (rival.objective_cards.len() as f32) / 6.0;
        f[147] = (r_set as f32) / 4.0;
        f[148] = (r_inf as f32) / 8.0;
        f[149] = (r_cav as f32) / 6.0;
        f[150] = (r_ele as f32) / 4.0;
        f[151] = (r_ship as f32) / 4.0;
        f[152] = r_ldr as f32;
        f[153] = (r_undefended_cities as f32) / 4.0;
        f[154] = if rival.has_advance(Advance::Tactics) {
            1.0
        } else {
            0.0
        };
        f[155] = if rival.has_advance(Advance::SteelWeapons) {
            1.0
        } else {
            0.0
        };
        f[156] = if rival.has_advance(Advance::Siegecraft) {
            1.0
        } else {
            0.0
        };
        f[157] = if rival.has_advance(Advance::Navigation) {
            1.0
        } else {
            0.0
        };
        f[158] = if rival.has_advance(Advance::Cartography) {
            1.0
        } else {
            0.0
        };
        f[159] = if rival.has_advance(Advance::WarShips) {
            1.0
        } else {
            0.0
        };
        f[160] = if rival.has_advance(Advance::Roads) {
            1.0
        } else {
            0.0
        };
        f[161] = if rival.has_advance(Advance::Writing) {
            1.0
        } else {
            0.0
        };
        f[162] = if rival.has_advance(Advance::PublicEducation) {
            1.0
        } else {
            0.0
        };
        f[163] = if rival.has_advance(Advance::FreeEducation) {
            1.0
        } else {
            0.0
        };
        f[164] = f32::from(rival.resources.gold) / 7.0;
        f[165] = f32::from(rival.resources.culture_tokens) / 7.0;
        f[166] = f32::from(rival.resources.mood_tokens) / 7.0;
        f[167] = f32::from(rival.incident_tokens) / 3.0;
    }

    // =========================================================================
    // [168..184] Own Civilization one-hot (15 playable civs + 1 other)
    // =========================================================================
    let civ_idx = PLAYABLE_CIVS
        .iter()
        .position(|&name| name == p.civilization.name.as_str())
        .unwrap_or(15);
    f[168 + civ_idx] = 1.0;

    // =========================================================================
    // [184..192] Own terrain & city-site quality around empire
    // =========================================================================
    f[184] = (ctx.fertile_adjacent as f32) / 10.0;
    f[185] = (ctx.barren_adjacent as f32) / 6.0;
    f[186] = (ctx.mountain_forest_adjacent as f32) / 10.0;
    f[187] = if ctx.near_resource_cap { 1.0 } else { 0.0 };
    f[188] = if ctx.has_government { 1.0 } else { 0.0 };
    f[189] = (ctx.barbarian_immediacy as f32).clamp(0.0, 1.0);
    f[190] = (ctx.city_sites.len() as f32) / 12.0;
    f[191] = p.cities.first().map_or(0.0, |c| {
        (score_city_site(game, p, c.position) as f32).clamp(0.0, 10.0) / 10.0
    });

    // =========================================================================
    // [192..199] Civ-specific richness: active Leader slot (3) + 4 Special Advances
    // =========================================================================
    if let Some(active_leader) = p.active_leader()
        && let Some(slot) = p
            .civilization
            .leaders
            .iter()
            .position(|l| l.leader == active_leader)
        && slot < 3
    {
        f[192 + slot] = 1.0;
    }
    for (idx, sp) in p.civilization.special_advances.iter().take(4).enumerate() {
        if p.has_special_advance(sp.advance) {
            f[195 + idx] = 1.0;
        }
    }

    // =========================================================================
    // [199..205] Wonder pipeline (in-hand, prereq-met, affordable, built vs rival, readiness)
    // =========================================================================
    let mut wonders_prereq_met = 0u32;
    let mut wonders_affordable = 0u32;
    let mut best_wonder_readiness = 0.0_f32;
    let mut own_wonders_built = 0u32;
    for city in &p.cities {
        own_wonders_built += city.pieces.wonders.len() as u32;
    }
    let best_opp_wonders: u32 = game
        .players
        .iter()
        .filter(|o| o.is_human() && o.index != seat)
        .map(|o| o.cities.iter().map(|c| c.pieces.wonders.len() as u32).sum())
        .max()
        .unwrap_or(0);
    let has_engineering = p.has_advance(Advance::Engineering);
    for &wonder in &p.wonder_cards {
        let info = game.cache.get_wonder(wonder);
        if has_engineering && p.has_advance(info.required_advance) {
            wonders_prereq_met += 1;
            let has_city = p.cities.iter().any(|c| {
                c.effective_mood() == MoodState::Happy
                    && c.pieces.amount() < crate::consts::MAX_CITY_PIECES
                    && c.size() < p.cities.len()
                    && info
                        .placement_requirement
                        .as_ref()
                        .is_none_or(|req| req(c.position, game))
            });
            if has_city {
                let need = &info.cost.default;
                let need_total = f32::from(need.amount()).max(1.0);
                let mut matched = 0u8;
                for r in ResourceType::all() {
                    matched += p.resources.get(&r).min(need.get(&r));
                }
                let deficit = need.amount().saturating_sub(matched);
                let spare_gold = p.resources.gold.saturating_sub(need.gold);
                let frac = (f32::from(matched + spare_gold.min(deficit)) / need_total).min(1.0);
                if frac > best_wonder_readiness {
                    best_wonder_readiness = frac;
                }
            }
        }
        if crate::playing_actions::PlayingActionType::WonderCard(wonder)
            .is_available(game, seat)
            .is_ok()
        {
            wonders_affordable += 1;
        }
    }
    f[199] = (p.wonder_cards.len() as f32) / 3.0;
    f[200] = (wonders_prereq_met as f32) / 3.0;
    f[201] = (wonders_affordable as f32) / 2.0;
    f[202] = (own_wonders_built as f32) / 3.0;
    f[203] = (best_opp_wonders as f32) / 3.0;
    f[204] = best_wonder_readiness;

    // =========================================================================
    // [205..214] Per-type building counts (7) + Cultural Influence foreign pieces (2)
    // =========================================================================
    let (mut n_acad, mut n_obs, mut n_mkt, mut n_tmp, mut n_prt, mut n_frt, mut n_obl) =
        (0u32, 0u32, 0u32, 0u32, 0u32, 0u32, 0u32);
    let mut opp_pieces_in_own = 0u32;
    for city in &p.cities {
        for b in city.pieces.buildings(Some(seat)) {
            match b {
                Building::Academy => n_acad += 1,
                Building::Observatory => n_obs += 1,
                Building::Market => n_mkt += 1,
                Building::Temple => n_tmp += 1,
                Building::Port => n_prt += 1,
                Building::Fortress => n_frt += 1,
                Building::Obelisk => n_obl += 1,
            }
        }
        opp_pieces_in_own +=
            (city.pieces.buildings(None).len() - city.pieces.buildings(Some(seat)).len()) as u32;
    }
    let own_pieces_in_foreign: u32 = game
        .players
        .iter()
        .filter(|o| o.index != seat)
        .flat_map(|o| o.cities.iter())
        .map(|c| c.pieces.buildings(Some(seat)).len() as u32)
        .sum();
    f[205] = (n_acad as f32) / 5.0;
    f[206] = (n_obs as f32) / 5.0;
    f[207] = (n_mkt as f32) / 5.0;
    f[208] = (n_tmp as f32) / 5.0;
    f[209] = (n_prt as f32) / 4.0;
    f[210] = (n_frt as f32) / 5.0;
    f[211] = (n_obl as f32) / 4.0;
    f[212] = (own_pieces_in_foreign as f32) / 6.0;
    f[213] = (opp_pieces_in_own as f32) / 6.0;

    // =========================================================================
    // [214..220] Multiplayer (3p/4p+) relative standings & leader gap
    // =========================================================================
    let mut rival_vps: Vec<f32> = game
        .players
        .iter()
        .filter(|o| o.is_human() && o.index != seat)
        .map(|o| o.victory_points(game))
        .collect();
    rival_vps.sort_by(|a, b| b.total_cmp(a));
    let mean_rival_vp = if rival_vps.is_empty() {
        0.0
    } else {
        rival_vps.iter().sum::<f32>() / (rival_vps.len() as f32)
    };
    let second_rival_vp = rival_vps.get(1).copied().unwrap_or(max_rival_vp);
    let max_rival_cities = game
        .players
        .iter()
        .filter(|o| o.is_human() && o.index != seat)
        .map(|o| o.cities.len())
        .max()
        .unwrap_or(0);
    let max_rival_bld = game
        .players
        .iter()
        .filter(|o| o.is_human() && o.index != seat)
        .map(|o| {
            o.cities
                .iter()
                .map(|c| c.pieces.buildings(None).len())
                .sum::<usize>()
        })
        .max()
        .unwrap_or(0);
    f[214] = if human_count == 3 { 1.0 } else { 0.0 };
    f[215] = if human_count >= 4 { 1.0 } else { 0.0 };
    f[216] = ((own_vp - mean_rival_vp) / 30.0).clamp(-2.0, 2.0);
    f[217] = ((own_vp - second_rival_vp) / 30.0).clamp(-2.0, 2.0);
    f[218] = ((p.cities.len() as f32 - max_rival_cities as f32) / 5.0).clamp(-2.0, 2.0);
    f[219] = ((n_acad + n_obs + n_mkt + n_tmp + n_prt + n_frt + n_obl) as f32
        - max_rival_bld as f32)
        .clamp(-14.0, 14.0)
        / 14.0;

    // =========================================================================
    // [220..224] Army stack cohesion & combat dice-effect diversity
    // =========================================================================
    let mut stacks_2plus_types = 0u32;
    let mut stacks_3_types = 0u32;
    let mut largest_army_stack = 0u32;
    let mut by_tile: std::collections::BTreeMap<
        crate::position::Position,
        (u32, bool, bool, bool),
    > = std::collections::BTreeMap::new();
    for u in &p.units {
        if u.is_army_unit() {
            let entry = by_tile
                .entry(u.position)
                .or_insert((0, false, false, false));
            entry.0 += 1;
            match u.unit_type {
                UnitType::Infantry => entry.1 = true,
                UnitType::Cavalry => entry.2 = true,
                UnitType::Elephant => entry.3 = true,
                _ => {}
            }
        }
    }
    for (sz, hi, hc, he) in by_tile.into_values() {
        if sz > largest_army_stack {
            largest_army_stack = sz;
        }
        let kinds = u32::from(hi) + u32::from(hc) + u32::from(he);
        if kinds >= 2 {
            stacks_2plus_types += 1;
        }
        if kinds >= 3 {
            stacks_3_types += 1;
        }
    }
    f[220] = (stacks_2plus_types as f32) / 4.0;
    f[221] = (stacks_3_types as f32) / 3.0;
    f[222] = (largest_army_stack as f32) / 5.0;
    f[223] = if p.active_leader() == Some(crate::leader::Leader::Xerxes) {
        1.0
    } else {
        0.0
    };

    // =========================================================================
    // [224..256] Amphibious coastal threats, free-action engines, forward vs rear
    //            army pressure, held-objective guidance, maritime superpowers & mode
    // =========================================================================
    let sea_threat_sum: f32 = ctx.coastal_sea_threats.values().map(|&v| v as f32).sum();
    let mut undef_coastal_under_threat = 0u32;
    let mut max_threat_coastal_size = 0usize;
    for c in &p.cities {
        if ctx
            .coastal_sea_threats
            .get(&c.position)
            .copied()
            .unwrap_or(0.0)
            > 0.2
        {
            max_threat_coastal_size = max_threat_coastal_size.max(c.size());
            let has_def = c.pieces.fortress.is_some()
                || p.units
                    .iter()
                    .any(|u| u.position == c.position && u.unit_type.is_army_unit());
            if !has_def {
                undef_coastal_under_threat += 1;
            }
        }
    }
    f[224] = (sea_threat_sum / 6.0).clamp(0.0, 2.0);
    f[225] = (max_threat_coastal_size as f32) / 5.0;
    f[226] = (undef_coastal_under_threat as f32) / 3.0;
    f[227] = if matches!(
        p.civilization.name.as_str(),
        "Carthage" | "Vikings" | "Phoenicia"
    ) {
        1.0
    } else {
        0.0
    };

    // [228..236] Permanent free-action engines & rival free-action engines
    f[228] = if p.can_use_advance(Advance::AbsolutePower) {
        1.0
    } else {
        0.0
    };
    f[229] = if p.can_use_advance(Advance::FreeEconomy) {
        1.0
    } else {
        0.0
    };
    f[230] = if p.can_use_advance(Advance::Arts) {
        1.0
    } else {
        0.0
    };
    f[231] = if p.can_use_advance(Advance::Theaters) {
        1.0
    } else {
        0.0
    };
    f[232] = if p.can_use_advance(Advance::Sports) {
        1.0
    } else {
        0.0
    };
    f[233] = if p.can_use_advance(Advance::Voting) || p.can_use_advance(Advance::Totalitarianism) {
        1.0
    } else {
        0.0
    };
    let rival_has_arts = game
        .players
        .iter()
        .any(|o| o.is_human() && o.index != seat && o.can_use_advance(Advance::Arts));
    let rival_has_free_engine = game.players.iter().any(|o| {
        o.is_human()
            && o.index != seat
            && (o.can_use_advance(Advance::AbsolutePower)
                || o.can_use_advance(Advance::FreeEconomy))
    });
    f[234] = if rival_has_arts { 1.0 } else { 0.0 };
    f[235] = if rival_has_free_engine { 1.0 } else { 0.0 };

    // [236..242] Forward vs rear army strength, military ratio & allied pirates
    let mut own_army_str = 0.0_f32;
    let mut front_army_str = 0.0_f32;
    let mut rear_army_str = 0.0_f32;
    for u in &p.units {
        if !u.is_transported() && u.unit_type.is_army_unit() {
            let s = crate::bot::ir::unit_combat_strength(u.unit_type) as f32;
            own_army_str += s;
            let min_enemy_d = ctx
                .enemy_cities
                .iter()
                .filter(|(_, is_npc, _)| !*is_npc)
                .map(|(ep, _, _)| u.position.distance(*ep))
                .min()
                .unwrap_or(6);
            if min_enemy_d <= 2 {
                front_army_str += s;
            } else if min_enemy_d >= 4 {
                rear_army_str += s;
            }
        }
    }
    let max_rival_army_str: f32 = game
        .players
        .iter()
        .filter(|o| o.is_human() && o.index != seat)
        .map(|o| {
            o.units
                .iter()
                .filter(|u| u.unit_type.is_army_unit())
                .map(|u| crate::bot::ir::unit_combat_strength(u.unit_type) as f32)
                .sum::<f32>()
        })
        .fold(0.0_f32, f32::max);
    let allied_pirates: usize =
        if p.has_special_advance(crate::special_advance::SpecialAdvance::PirateAllies) {
            game.players
                .iter()
                .filter(|o| o.civilization.is_pirates())
                .flat_map(|o| o.units.iter())
                .filter(|pu| p.units.iter().any(|u| u.position == pu.position))
                .count()
        } else {
            0
        };
    f[236] = (own_army_str / 12.0).clamp(0.0, 2.0);
    f[237] = (max_rival_army_str / 12.0).clamp(0.0, 2.0);
    f[238] = ((own_army_str - max_rival_army_str) / 10.0).clamp(-2.0, 2.0);
    f[239] = (front_army_str / 10.0).clamp(0.0, 2.0);
    f[240] = (rear_army_str / 10.0).clamp(0.0, 2.0);
    f[241] = (allied_pirates as f32) / 4.0;

    // [242..248] Held-objective alignment & Happiness objective readiness
    let own_happy = p
        .cities
        .iter()
        .filter(|c| c.mood_state == MoodState::Happy)
        .count();
    let max_rival_obj = game
        .players
        .iter()
        .filter(|o| o.is_human() && o.index != seat)
        .map(|o| o.completed_objectives.len())
        .max()
        .unwrap_or(0);
    f[242] = (ctx.objective_government_count.min(2) as f32) / 2.0;
    f[243] = if ctx.objective_wants_happy_cities {
        1.0
    } else {
        0.0
    };
    f[244] = (ctx.objective_advance_groups.len().min(4) as f32) / 4.0;
    f[245] = (p.objective_cards.len() as f32) / 8.0;
    f[246] = ((p.completed_objectives.len() as f32 - max_rival_obj as f32) / 6.0).clamp(-2.0, 2.0);
    f[247] = if own_happy >= 2 { 1.0 } else { 0.0 };

    // [248..256] Maritime & tactical civ superpowers + live BotMode indicators
    use crate::special_advance::SpecialAdvance as SA;
    f[248] = if p.has_special_advance(SA::PirateAllies) {
        1.0
    } else {
        0.0
    };
    f[249] = if p.has_special_advance(SA::Warbeasts) {
        1.0
    } else {
        0.0
    };
    f[250] = if p.has_special_advance(SA::ShipConstruction) {
        1.0
    } else {
        0.0
    };
    f[251] = if p.has_special_advance(SA::Longships) {
        1.0
    } else {
        0.0
    };
    f[252] = if p.has_special_advance(SA::Biremes) {
        1.0
    } else {
        0.0
    };
    let mode = crate::bot::params::BotParams::detect_mode(game, seat);
    f[253] = if mode == crate::bot::params::BotMode::Defense {
        1.0
    } else {
        0.0
    };
    f[254] = if mode == crate::bot::params::BotMode::Press {
        1.0
    } else {
        0.0
    };
    f[255] = if matches!(
        mode,
        crate::bot::params::BotMode::Naval | crate::bot::params::BotMode::VpSprint
    ) {
        1.0
    } else {
        0.0
    };

    f
}
