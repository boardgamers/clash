use crate::advance::Advance;
use crate::bot::ir::{
    GameContextIR, GamePhaseIR, analyze_game, score_city_site, unit_combat_strength,
    value_resources,
};
use crate::bot::nn::ClashValueNet;
use crate::bot::params::BotParams;
use crate::city::MoodState;
use crate::city_pieces::Building;
use crate::game::{Game, GameState};
use crate::map::Terrain;
use std::cell::Cell;

thread_local! {
    /// Scoped active neural value network for this thread (`(*const ClashValueNet, blend)`).
    /// Always restored on exit via RAII guard in `with_active_value_net`.
    static ACTIVE_NN: Cell<Option<(*const ClashValueNet, f64)>> = const { Cell::new(None) };
}

#[must_use]
pub(crate) fn active_value_net_blend() -> f64 {
    ACTIVE_NN.with(|cell| cell.get().map_or(0.0, |(_, b)| b))
}

pub(crate) fn with_active_value_net<R>(
    net: Option<&ClashValueNet>,
    blend: f64,
    f: impl FnOnce() -> R,
) -> R {
    struct Guard(Option<(*const ClashValueNet, f64)>);
    impl Drop for Guard {
        fn drop(&mut self) {
            ACTIVE_NN.with(|cell| cell.set(self.0));
        }
    }
    let next = net.map(|n| (std::ptr::from_ref(n), blend.clamp(0.0, 1.0)));
    let prev = ACTIVE_NN.with(|cell| cell.replace(next));
    let _guard = Guard(prev);
    f()
}

/// Evaluate the strategic value of `game` from `player_index`'s perspective.
///
/// Used as the terminal/node evaluation function `V(s)` for within-turn
/// beam-search lookahead (`search.rs`). When a `ClashValueNet` is active on this
/// thread, blends `(1 - blend) * heuristic + blend * nn.score_state(game, player_index)`.
#[must_use]
pub fn evaluate_state(game: &Game, player_index: usize, params: &BotParams) -> f64 {
    let ctx = analyze_game(game, player_index, params);
    let heur = evaluate_state_with_context(game, player_index, &ctx, params);
    ACTIVE_NN.with(|cell| match cell.get() {
        Some((ptr, blend)) if blend > 0.0 => {
            // SAFETY: `with_active_value_net` holds `&ClashValueNet` alive for the exact
            // dynamic extent of this thread-local binding and restores on drop.
            let nn_val = unsafe { &*ptr }.score_state(game, player_index);
            if blend >= 1.0 {
                nn_val
            } else {
                (1.0 - blend) * heur + blend * nn_val
            }
        }
        _ => heur,
    })
}

#[must_use]
pub fn evaluate_state_with_context(
    game: &Game,
    player_index: usize,
    ctx: &GameContextIR,
    params: &BotParams,
) -> f64 {
    let player = game.player(player_index);
    let mut score = 0.0;

    // 1. Direct Victory Points: low priority in early ages (build engine first!),
    //    ramping up strongly in mid/late ages.
    let vp_mult = match ctx.phase {
        GamePhaseIR::Early => params.vp_weight * params.early_vp_multiplier,
        GamePhaseIR::Mid => params.vp_weight,
        GamePhaseIR::Late => params.vp_weight * params.late_vp_multiplier,
    };
    score += f64::from(player.victory_points(game)) * vp_mult;

    // 1b. Influenced foreign city pieces owned by us (Cultural Influence yields +1 VP and
    //     steals opponent building yield & city capacity — big swing, especially in 1v1!).
    let foreign_pieces_owned: usize = game
        .players
        .iter()
        .filter(|other| other.index != player_index)
        .flat_map(|other| other.cities.iter())
        .map(|city| city.pieces.buildings(Some(player_index)).len())
        .sum();
    if foreign_pieces_owned > 0 {
        let piece_val = if ctx.human_opponents_count == 1 {
            5.8
        } else {
            4.4
        };
        score += (foreign_pieces_owned as f64) * piece_val;
    }

    // 2. Cities, buildings, Wonders, and real Clash mood-modified output (`mood_modified_size`).
    //    Keep the expansion ladder strictly monotonic:
    //    Settler in capital (~10) < Settler on good site (~19) < Founded City (~34+)!
    let has_taxes = player.has_advance(Advance::Taxes);
    let has_public_ed = player.has_advance(Advance::PublicEducation);
    let has_market_tech =
        player.has_advance(Advance::Currency) || player.has_advance(Advance::TradeRoutes);
    let has_temple_tech =
        player.has_advance(Advance::Priesthood) || player.has_advance(Advance::StateReligion);
    let mut ports_scored = 0usize;
    let mut safe_fortresses_scored = 0usize;

    for (idx, city) in player.cities.iter().enumerate() {
        let early_city_bonus = if idx < ctx.target_cities {
            params.found_city_early_bonus * 0.95
        } else {
            0.0
        };
        // Surrounding resource quality: exclude tiles occupied by OTHER cities (adjacent cities
        // starve each other of collectible tiles!).
        let city_terrain_q: f64 = std::iter::once(city.position)
            .chain(city.position.neighbors())
            .filter(|&p| p == city.position || game.try_get_any_city(p).is_none())
            .map(|p| match game.map.get(p) {
                Some(Terrain::Fertile) => 1.0,
                Some(Terrain::Forest | Terrain::Mountain) => 0.85,
                Some(Terrain::Water) => 0.35,
                _ => 0.0,
            })
            .sum();
        score += params.found_city_base
            + early_city_bonus
            + city_terrain_q * (params.city_site_quality_weight * 0.5);

        // Penalize adjacent own cities (`distance == 1`) that crowd each other's collection
        // rings (halved if running a Taxes multi-city engine).
        for other in player.cities.iter().skip(idx + 1) {
            if city.position.distance(other.position) <= 1 {
                let overlap_pen = if has_taxes {
                    params.adjacent_city_overlap_penalty * 0.45
                } else {
                    params.adjacent_city_overlap_penalty
                };
                score -= overlap_pen;
            }
        }

        // Effective future Collect/Recruit capacity: Happy = size+1, Neutral = size, Angry = 1!
        let eff_size = city.mood_modified_size(player) as f64;
        let raw_size = (city.size() as f64).min(5.0);
        score += eff_size * (params.happiness_per_step * 0.95);

        // Reward concentrated city growth up to size 4 (high collection efficiency + Wonder slots!).
        let growth_steps = (city.size().saturating_sub(1)).min(3) as f64;
        score += growth_steps * (params.city_size_growth_bonus * 0.65);

        // Explicit mood-economy value: Happy enables safe double-activation & +1 yield;
        // Angry cripples multi-size cities down to 1 until cured.
        match city.mood_state {
            MoodState::Happy => {
                // Happy cities generate +1 free Collect/Recruit yield every single turn AND avoid
                // spending city.size() Mood tokens later — preserve Happiness unless facing an
                // emergency (invasion defense, final-age push, etc.)!
                score += 4.2 + params.happiness_action_economy_bonus * raw_size * 1.6;
            }
            MoodState::Neutral => {
                // Every building in a Neutral city raises the Mood cost of making it Happy
                // later (+1 Mood token per building!): prefer building in Happy cities or
                // making a size-1 city Happy BEFORE growing it.
                let extra_buildings = city.size().saturating_sub(1) as f64;
                score -= extra_buildings * 1.85;
            }
            MoodState::Angry => {
                score -= params.second_activation_angry_penalty * (0.85 + 0.45 * raw_size);
            }
        }

        // Capture each city's free mood-preserving 1st activation during our turn!
        if city.activations >= 1 {
            let early_boost = if ctx.phase == GamePhaseIR::Early {
                1.25
            } else {
                0.85
            };
            score += params.city_first_activation_value * early_boost * (0.7 + 0.2 * raw_size);
        }

        // Buildings & Wonders in this city (with diminishing returns on duplicate Ports and
        // real engine synergies for Academy+PublicEducation, Market+Trade/Currency, Temple+Religion).
        for b in city.pieces.buildings(Some(player_index)) {
            if b == Building::Port {
                ports_scored += 1;
                let wb = city
                    .port_position
                    .map(|pp| crate::bot::ir::water_body_info(game, player_index, pp));
                let edge_bonus = match &wb {
                    Some(w) if w.touches_edge => 2.4,
                    Some(w) if w.tiles >= 4 => 1.0,
                    Some(w)
                        if w.is_tiny_puddle()
                            && w.enemy_coastal_cities == 0
                            && w.enemy_ships == 0 =>
                    {
                        -2.2
                    }
                    _ => 0.0,
                };
                if ports_scored == 1 {
                    score += params.construct_base * 0.55 + params.building_weight(b) + edge_bonus;
                    if ctx.coastal_cities > 0 && wb.as_ref().is_none_or(|w| !w.is_tiny_puddle()) {
                        score += params.advance_coastal_fishing_bonus * 0.35;
                    }
                    if ctx.is_water_civ && wb.as_ref().is_none_or(|w| !w.is_tiny_puddle()) {
                        score += 1.8;
                    }
                    if ctx.nearby_pirate_ships > 0
                        && wb
                            .as_ref()
                            .is_none_or(|w| w.enemy_ships > 0 || w.touches_edge)
                    {
                        score += 2.8;
                    }
                } else if ports_scored == 2 && ctx.is_water_civ && ctx.coastal_cities >= 2 {
                    score += params.construct_base * 0.4
                        + params.building_weight(b) * 0.75
                        + edge_bonus * 0.7;
                } else {
                    score += params.construct_base * 0.2
                        + params.building_weight(b) * 0.4
                        + edge_bonus * 0.5;
                }
            } else if b == Building::Fortress {
                if ctx.fortress_needed_cities.contains(&city.position) {
                    score += params.construct_base * 0.55
                        + params.building_weight(b)
                        + params.fortress_threat_bonus;
                } else {
                    safe_fortresses_scored += 1;
                    if safe_fortresses_scored == 1 {
                        // 1st safe Fortress still increases city Collect/Recruit capacity (+1),
                        // while staying well behind Academy/Observatory/Market/Temple/Port.
                        score += params.construct_base * 0.25 + params.building_weight(b) * 0.55;
                    } else {
                        // 2nd+ safe Fortress: steep diminishing returns to prevent Fortress spam!
                        score += params.building_weight(b) * 0.2;
                    }
                }
            } else {
                score += params.construct_base * 0.55 + params.building_weight(b);
                if b == Building::Academy && has_public_ed {
                    score += 3.5;
                }
                if b == Building::Market && has_market_tech {
                    score += 2.4;
                }
                if b == Building::Temple && has_temple_tech {
                    score += 2.0;
                }
            }
        }
        for wonder in &city.pieces.wonders {
            // Built Wonders are worth 5-6 VP + game-defining passive powers (Pyramids, Great
            // Gardens, Great Library, Colosseum, Great Mausoleum, Great Statue). Ensure building
            // a Wonder clearly beats holding 6-7 unspent resources!
            let engine_bonus = if ctx.phase != GamePhaseIR::Late
                && matches!(
                    wonder,
                    crate::wonder::Wonder::Pyramids
                        | crate::wonder::Wonder::GreatGardens
                        | crate::wonder::Wonder::GreatLibrary
                        | crate::wonder::Wonder::Colosseum
                        | crate::wonder::Wonder::GreatMausoleum
                ) {
                8.5
            } else {
                3.5
            };
            // Wonders cost ~15-17 resources (~20 eval pts) + lose `best_wonder_prep` (~18 pts),
            // so a built Wonder must clearly outweigh holding its resources (+ its 5-6 VP!).
            score += params.wonder_base * 5.0 + engine_bonus;
        }
    }

    // Wonder-planning incentive: every Wonder requires `Engineering` + its `required_advance`
    // + a non-full `Happy` city + ~12 Food/Wood/Ore + 5 CultureTokens.
    // Once both advances are owned, strongly reward keeping an eligible Happy city AND
    // accumulating the Wonder's needed resources (especially Culture & Ore/Wood/Food) so the
    // bot actually saves across turns and builds Wonders!
    let has_engineering = player.has_advance(Advance::Engineering);
    let mut best_wonder_prep = 0.0_f64;
    for &wonder in &player.wonder_cards {
        let info = game.cache.get_wonder(wonder);
        if !has_engineering || !player.has_advance(info.required_advance) {
            continue;
        }
        let eligible_city = |c: &crate::city::City| -> bool {
            c.pieces.amount() < crate::consts::MAX_CITY_PIECES
                && c.size() < player.cities.len()
                && info
                    .placement_requirement
                    .as_ref()
                    .is_none_or(|req| req(c.position, game))
        };
        let has_happy_city = player
            .cities
            .iter()
            .any(|c| c.effective_mood() == MoodState::Happy && eligible_city(c));
        let has_any_eligible = player.cities.iter().any(eligible_city);
        if !has_any_eligible {
            continue;
        }
        let need = &info.cost.default;
        let need_total = f64::from(need.amount()).max(1.0);
        let mut matched = 0u8;
        for r in crate::resource::ResourceType::all() {
            matched += player.resources.get(&r).min(need.get(&r));
        }
        // Gold substitutes for missing non-token Wonder resources.
        let non_tok_deficit = (need.food.saturating_sub(player.resources.food))
            + (need.wood.saturating_sub(player.resources.wood))
            + (need.ore.saturating_sub(player.resources.ore));
        let spare_gold = player.resources.gold.saturating_sub(need.gold);
        let effective = f64::from(matched + spare_gold.min(non_tok_deficit));
        let frac = (effective / need_total).clamp(0.0, 1.0);
        // Smooth convex saving gradient (capped at +18 so actually BUILDING the Wonder
        // is ALWAYS a massive +30..+50 net gain over holding the resources!).
        let happy_unlock = if has_happy_city { 5.0 } else { 0.0 };
        let res_scale = if has_happy_city { 13.0 } else { 7.0 };
        let prep = happy_unlock + frac * frac * res_scale;
        if prep > best_wonder_prep {
            best_wonder_prep = prep;
        }
    }
    score += best_wonder_prep;

    // Break the `Collect 2 -> Research 2` loop: reward keeping REAL economic city infrastructure
    // (Academy, Market, Temple, Observatory, Port — plus genuinely needed Fortresses) in pace
    // with researched advances. Unthreatened Fortresses never count as economic infrastructure!
    let owned_useful_buildings: usize = player
        .cities
        .iter()
        .map(|c| {
            c.pieces
                .buildings(Some(player_index))
                .into_iter()
                .filter(|b| {
                    *b != Building::Fortress || ctx.fortress_needed_cities.contains(&c.position)
                })
                .count()
        })
        .sum();
    let desired_buildings = if ctx.has_econ_building_tech {
        (player.advances.len().saturating_sub(2) / 2).min(ctx.cities_count * 3)
    } else {
        0
    };
    let balanced_buildings = owned_useful_buildings.min(desired_buildings);
    score += (balanced_buildings as f64) * 5.8;
    // Saving-momentum bonus only once we have an economic building tech unlocked (otherwise
    // prioritize researching Writing / Bartering / Myths instead of saving to spam Fortresses!).
    let build_res = player.resources.wood + player.resources.ore + player.resources.gold;
    if ctx.has_econ_building_tech && owned_useful_buildings < desired_buildings && build_res >= 2 {
        score += f64::from(build_res.min(4)) * 1.1;
    }

    // 3. Owned Advances & Civilization Special Advances.
    //    Apply smooth marginal diminishing returns when advances run far ahead of buildings
    //    (avoiding a retroactive cliff while letting Buildings catch up!).
    let has_naval_infra = ctx.ships_count > 0 || ctx.ports_count > 0;
    let infra_cap = 4 + owned_useful_buildings * 2;
    for (adv_idx, adv) in player.advances.iter().enumerate() {
        let unusable_irrigation = adv == Advance::Irrigation
            && ctx.barren_adjacent == 0
            && !ctx.civ_special_unlocks.contains(&Advance::Irrigation);
        if (matches!(adv, Advance::WarShips | Advance::Cartography) && !has_naval_infra)
            || unusable_irrigation
        {
            // Unusable naval tech before Port/Ship or Irrigation with 0 Barren tiles: minimal value.
            score += params.advance_base * 0.2;
        } else {
            let marginal_scale = if adv_idx >= infra_cap { 0.55 } else { 1.0 };
            score += (params.advance_base * 0.72 + params.advance_tier_bonus(adv) * 0.8)
                * marginal_scale;
        }
    }
    // Owned civilization special advances add real engine value only when usable
    // (don't inflate Biremes/Longships when we have zero Ports and zero Ships!).
    for special in player.special_advances {
        let unusable = matches!(
            special,
            crate::special_advance::SpecialAdvance::Biremes
                | crate::special_advance::SpecialAdvance::Longships
        ) && !has_naval_infra;
        if !unusable {
            score += params.advance_special_bonus * 0.75;
        }
    }

    if player.has_advance(Advance::Writing) {
        score += 3.5;
    }
    // Reward unlocking diverse economic building trees (up to 3 distinct building types
    // so cities can actually grow to size 3-4 instead of stalling on one building type!).
    score += (ctx.econ_building_techs_count.min(3) as f64) * 1.6;
    if ctx.has_government {
        score += params.advance_government_bonus * 0.85;
    }
    // Permanent free-action engines (`Absolute Power`, `Free Economy`, `Arts`) compound across
    // every remaining turn of the game (worth a full extra action per turn!).
    let remaining_ages = f64::from(6u32.saturating_sub(ctx.age));
    let has_token_engine = player.can_use_advance(Advance::AbsolutePower)
        || player.can_use_advance(Advance::FreeEconomy);
    if player.can_use_advance(Advance::AbsolutePower) {
        score += 4.5 + remaining_ages * 1.1;
    }
    if player.can_use_advance(Advance::FreeEconomy) {
        score += 4.0 + remaining_ages * 1.0;
    }
    if player.can_use_advance(Advance::Theaters) {
        score += if has_token_engine {
            3.2 + remaining_ages * 0.75
        } else {
            1.4 + remaining_ages * 0.3
        };
    }
    if player.can_use_advance(Advance::Arts) {
        let rival_in_range = ctx.enemy_cities.iter().any(|(ep, is_npc, _)| {
            !*is_npc && player.cities.iter().any(|c| c.position.distance(*ep) <= 4)
        });
        score += 2.8
            + remaining_ages * 0.85
            + if rival_in_range { 1.5 } else { 0.0 }
            + if has_token_engine { 1.5 } else { 0.0 };
    }
    // `Tactics` unlocks movement for ALL army units & Leaders!
    if ctx.has_tactics {
        let mobility_value =
            0.5 + (ctx.army_count.min(4) as f64) * 0.25 + if ctx.age >= 2 { 0.4 } else { 0.0 };
        score += params.advance_tactics_urgency_bonus * mobility_value.min(1.5);
    }
    // `Sanitation` as an expansion engine (1-mood Settlers + Pestilence/Epidemics protection)
    // is especially valuable while still expanding to target cities.
    if player.has_advance(Advance::Sanitation) && ctx.cities_count < ctx.target_cities {
        score += 3.5;
    }
    // Coastal `Fishing` (2-food Water) & `Navigation` (Ports/Ships, or Vikings ShipConstruction).
    if ctx.coastal_cities > 0 {
        let scale = (ctx.coastal_cities.min(3) as f64) * 0.5 + 0.5;
        if player.has_advance(Advance::Fishing) {
            score += params.advance_coastal_fishing_bonus * scale;
        }
        if (has_naval_infra || ctx.has_ship_construction) && player.has_advance(Advance::Navigation)
        {
            score += params.advance_coastal_fishing_bonus * scale * 0.6;
        }
    }
    // `Storage` value when resource limits grow.
    if player.has_advance(Advance::Storage) {
        score += params.advance_storage_cap_bonus * 0.75;
    }

    // 4. Units & board positioning (Settlers on founding sites, garrisoned armies, ships).
    let mut army_counted = 0usize;
    let mut settlers_counted = 0usize;
    let mut settler_slots_left = ctx.target_cities.saturating_sub(ctx.cities_count);
    for unit in &player.units {
        match unit.unit_type {
            crate::unit::UnitType::Settler => {
                let useful = settler_slots_left > 0;
                if useful {
                    settler_slots_left -= 1;
                }
                settlers_counted += 1;
                let base_settler = if useful {
                    let raw = params.settler_unit_value + params.settler_early_bonus * 0.45;
                    // Discount a 2nd concurrent un-founded Settler so the bot founds or moves
                    // existing units instead of piling up idle Settlers!
                    if settlers_counted >= 2 {
                        raw * 0.45
                    } else {
                        raw
                    }
                } else {
                    // Surplus Settler beyond target_cities: avoid wasting mood/food/activations.
                    0.2
                };
                score += base_settler;

                // Exposed unguarded Settler check: a lone Settler outside a city next to an
                // enemy or Barbarian army is in immediate danger of being killed for free!
                let on_own_city = player.try_get_city(unit.position).is_some();
                let escorted = player.units.iter().any(|other| {
                    other.id != unit.id
                        && other.position == unit.position
                        && other.unit_type.is_army_unit()
                });
                if !on_own_city && !escorted {
                    // Human enemy armies can attack immediately on their next turn (1.0x);
                    // Barbarians ONLY move when an Event triggers (scaled by `barbarian_immediacy`
                    // from `min_incident_tokens`, so we don't panic-move 1 lone Settler when 3
                    // event tokens still remain!).
                    let adj_danger: f64 = ctx
                        .enemy_stacks
                        .iter()
                        .filter(|(pos, _, _)| pos.distance(unit.position) <= 1)
                        .map(|(_, is_npc, _)| {
                            if *is_npc {
                                ctx.barbarian_immediacy
                            } else {
                                1.0
                            }
                        })
                        .fold(0.0, f64::max);
                    let near_danger: f64 = ctx
                        .enemy_stacks
                        .iter()
                        .filter(|(pos, _, _)| pos.distance(unit.position) == 2)
                        .map(|(_, is_npc, _)| {
                            if *is_npc {
                                ctx.barbarian_immediacy
                            } else {
                                1.0
                            }
                        })
                        .fold(0.0, f64::max);
                    if adj_danger > 0.0 {
                        score -= 8.5 * adj_danger;
                    } else if near_danger > 0.0 {
                        score -= 2.0 * near_danger;
                    }
                }

                // Positional payoff when a Settler is standing on a valid founding site
                // (strictly below an actual Founded City so FoundCity is always a big upgrade!).
                if useful {
                    if unit.can_found_city(game) {
                        let site_q = score_city_site(game, player, unit.position).clamp(0.0, 8.0);
                        score += params.settler_move_toward_site_weight * 1.15
                            + site_q * (params.city_site_quality_weight * 0.32);
                    } else if let Some((best_pos, _)) = ctx.city_sites.first() {
                        let dist = unit.position.distance(*best_pos);
                        let progress = (4u32.saturating_sub(dist.min(4))) as f64;
                        score += progress * (params.settler_move_toward_site_weight * 0.45);
                    }
                }
            }
            crate::unit::UnitType::Ship => {
                let wb = crate::bot::ir::water_body_info(game, player_index, unit.position);
                if wb.touches_edge {
                    // Ships on map-edge oceans can navigate around the entire map and raid any coast!
                    score += params.ship_unit_value * 1.25;
                    if player.can_use_advance(Advance::Navigation)
                        || player.can_use_advance(Advance::Cartography)
                    {
                        score += 0.9;
                    }
                } else if wb.tiles >= 4 || wb.touches_unexplored {
                    score += params.ship_unit_value;
                } else if wb.is_tiny_puddle() {
                    // Ships trapped in a 1-2 hex landlocked inland lake have severely limited reach!
                    let useful_cap = if wb.enemy_ships > 0 {
                        (wb.enemy_ships + 1).min(2)
                    } else if wb.enemy_coastal_cities > 0 {
                        1
                    } else {
                        0
                    };
                    if useful_cap == 0 {
                        score += params.ship_unit_value * 0.2 - 1.5;
                    } else if wb.own_ships > useful_cap {
                        // Penalize crowding 3+ ships into a 2-hex puddle!
                        score += params.ship_unit_value * 0.35 - 2.5;
                    } else {
                        score += params.ship_unit_value * 0.6;
                    }
                } else {
                    score += params.ship_unit_value * 0.85;
                }
                if ctx.nearby_pirate_ships > 0
                    && (wb.enemy_ships > 0
                        || (wb.touches_edge && player.can_use_advance(Advance::Navigation)))
                {
                    score += 2.5;
                }
                if ctx.is_water_civ && !wb.is_tiny_puddle() {
                    score += 0.8;
                }
                // Ships adjacent to unexplored tiles are well-positioned for exploration.
                if unit
                    .position
                    .neighbors()
                    .into_iter()
                    .any(|n| matches!(game.map.get(n), Some(Terrain::Unexplored)))
                {
                    score += 1.2;
                }
                // Ships actively carrying Settlers/Armies toward overseas sites or coasts.
                let has_carried = player.units.iter().any(|c| c.carrier_id == Some(unit.id));
                if has_carried {
                    let near_landing_site = unit
                        .position
                        .neighbors()
                        .into_iter()
                        .any(|n| game.map.is_land(n) && score_city_site(game, player, n) > 0.0);
                    if near_landing_site {
                        score += 2.2;
                    } else {
                        score += 0.9;
                    }
                }
            }
            crate::unit::UnitType::Leader(_) => {
                let on_city = player.try_get_city(unit.position).is_some();
                let escorted = player.units.iter().any(|other| {
                    other.id != unit.id
                        && other.position == unit.position
                        && other.unit_type.is_army_unit()
                });
                let mut lval = params.leader_unit_value;
                if !ctx.has_tactics && !ctx.threatened_cities.contains(&unit.position) {
                    lval *= params.leader_without_tactics_damping;
                } else if ctx.age <= 1
                    && ctx.cities_count < 2
                    && !ctx.threatened_cities.contains(&unit.position)
                {
                    lval *= params.leader_early_age_damping;
                }
                score += lval;
                if !on_city && !escorted {
                    score -= params.solo_leader_penalty;
                }
                score += forward_army_pressure(unit.position, player, ctx);
                army_counted += 1;
            }
            ut => {
                army_counted += 1;
                let within_target = (army_counted as f64) <= ctx.target_army + 1.0;
                let scale = if within_target { 1.0 } else { 0.4 };
                let uval = match ut {
                    crate::unit::UnitType::Infantry => params.infantry_unit_value,
                    crate::unit::UnitType::Cavalry => params.cavalry_unit_value,
                    crate::unit::UnitType::Elephant => params.elephant_unit_value,
                    _ => unit_combat_strength(ut) * 2.5,
                };
                // Without Tactics, immobile army units beyond 2 in a safe city are worth less.
                let mobility = if ctx.has_tactics || ctx.threatened_cities.contains(&unit.position)
                {
                    1.0
                } else {
                    0.7
                };
                score += uval * scale * mobility;
                score += forward_army_pressure(unit.position, player, ctx);
            }
        }
    }

    // 4b. Exposed-army ambush penalty: never walk an army (especially with a Leader!)
    //     onto an open tile right in front of a strictly stronger human enemy stack that
    //     can wipe it next turn (or abandon a Fortress city into a trap)!
    {
        let mut army_stacks: std::collections::BTreeMap<
            crate::position::Position,
            (usize, f64, bool),
        > = std::collections::BTreeMap::new();
        for u in &player.units {
            if !u.is_transported() && u.unit_type.is_army_unit() {
                let entry = army_stacks.entry(u.position).or_insert((0, 0.0, false));
                entry.0 += 1;
                entry.1 += unit_combat_strength(u.unit_type);
                if u.is_leader() {
                    entry.2 = true;
                }
            }
        }
        for (pos, (count, own_str, has_leader)) in army_stacks {
            let own_city = player.try_get_city(pos);
            let effective_own = own_str
                + if own_city.is_some_and(|c| c.pieces.fortress.is_some()) {
                    1.5
                } else {
                    0.0
                };
            let max_adj_human = ctx
                .enemy_stacks
                .iter()
                .filter(|(ep, is_npc, _)| !*is_npc && ep.distance(pos) <= 1)
                .map(|(_, _, s)| *s)
                .fold(0.0_f64, f64::max);
            if max_adj_human > effective_own * 1.15 && own_city.is_none() {
                score -= (count as f64) * 5.0;
                if has_leader {
                    // Losing a Leader to a human enemy hands them +2 VP!
                    score -= 12.0;
                }
            } else if own_city.is_none() {
                // In open field at distance 2 from a much stronger human stack (e.g. Cavalry/Roads):
                // mild caution so leaders/armies don't stroll into obvious ambush range.
                let max_d2_human = ctx
                    .enemy_stacks
                    .iter()
                    .filter(|(ep, is_npc, _)| !*is_npc && ep.distance(pos) == 2)
                    .map(|(_, _, s)| *s)
                    .fold(0.0_f64, f64::max);
                if max_d2_human > effective_own * 1.4 {
                    score -= (count as f64) * 2.0 + if has_leader { 4.5 } else { 0.0 };
                }
            }
        }
    }

    // 5. Continuous city-defense deficit penalty: every unit of unmitigated nearby threat
    //    hurts state value — with urgent escalation when a HUMAN army is invading our border!
    for city in &player.cities {
        let mut defenders: f64 = player
            .units
            .iter()
            .filter(|u| u.position == city.position && u.unit_type.is_army_unit())
            .map(|u| unit_combat_strength(u.unit_type))
            .sum();
        if city.pieces.fortress.is_some() {
            defenders += 1.4;
        }
        let mut human_threat = ctx
            .coastal_sea_threats
            .get(&city.position)
            .copied()
            .unwrap_or(0.0);
        let mut npc_threat = 0.0;
        for (pos, is_npc, s) in &ctx.enemy_stacks {
            let d = pos.distance(city.position);
            if d > 2 {
                continue;
            }
            if *is_npc {
                let dist_factor = if d <= 1 { 1.35 } else { 0.75 };
                npc_threat += *s * dist_factor * ctx.barbarian_immediacy.max(0.25);
            } else {
                let dist_factor = if d <= 1 { 1.55 } else { 0.95 };
                human_threat += *s * dist_factor;
            }
        }
        if ctx
            .nearby_barbarian_cities
            .iter()
            .any(|pos| pos.distance(city.position) <= params.barbarian_city_threat_distance)
        {
            npc_threat += 1.2 * ctx.barbarian_immediacy.max(0.25);
        }
        let city_importance = 0.8 + (city.size().min(5) as f64) * 0.3;
        let human_deficit = (human_threat - defenders).max(0.0);
        if human_deficit > 0.0 {
            score -= human_deficit * (params.defend_threatened_city_bonus * 1.25) * city_importance;
            // Extra guard against leaving a sizeable coastal/border city completely undefended
            // (0 armies, no Fortress) when an enemy land or amphibious raid can walk right in!
            if defenders < 0.1 && city.size() >= 3 {
                score -= (city.size() as f64) * 2.2;
            }
        }
        let remaining_def = (defenders - human_threat).max(0.0);
        let npc_deficit = (npc_threat - remaining_def).max(0.0);
        if npc_deficit > 0.0 {
            score -= npc_deficit * (params.defend_threatened_city_bonus * 0.55);
        }
    }

    // 6. Resources on hand (valued strongly enough that Collecting is rewarding, while
    //    converting resources into cities/buildings/advances/settlers remains net positive)
    //    minus wasted resources.
    let res_eval_factor = (params.resource_spend_factor + 0.3).min(0.9);
    score += value_resources(&player.resources, ctx, params) * res_eval_factor;
    score -= f64::from(player.wasted_resources.amount()) * params.waste_penalty;

    // 7. Revealed map & founding-site optionality with diminishing returns:
    //    the first exploration adds meaningful info, but chaining 3 explores in a single
    //    Move action shouldn't outvalue activating your capital or founding near home!
    let revealed_land = game
        .map
        .tiles
        .values()
        .filter(|t| !matches!(t, Terrain::Unexplored))
        .count();
    let explore_scale = if ctx.phase == GamePhaseIR::Early {
        1.6
    } else {
        0.6
    };
    score += (revealed_land as f64).sqrt() * explore_scale;

    // Value of top revealed founding sites when still looking to expand (capped to avoid
    // over-exploring once 1-2 solid nearby founding sites are already revealed).
    let sites_wanted = ctx.target_cities.saturating_sub(ctx.cities_count).min(2);
    if sites_wanted > 0 {
        let top_sites: f64 = ctx
            .city_sites
            .iter()
            .take(sites_wanted)
            .map(|(_, q)| q.min(7.0))
            .sum();
        score += top_sites * (params.city_site_quality_weight * 0.18);
    }

    // 8. Hand cards & pending objective opportunities.
    //    Action cards are dual-use (civil effect + combat tactics), worth more than a single
    //    idle Gold/Culture token — so Bartering only discards a card when the extra Gold/Culture
    //    unlocks an immediate play this turn or when trimming a surplus hand (4+ cards).
    let mut action_card_values: Vec<f64> = player
        .action_cards
        .iter()
        .map(|&id| action_card_hand_value(game, id, &ctx))
        .collect();
    action_card_values.sort_by(|a, b| b.total_cmp(a));
    for (idx, val) in action_card_values.into_iter().enumerate() {
        let hand_scale = if idx < 5 {
            1.0
        } else if idx < 7 {
            0.55
        } else {
            0.25
        };
        score += val * hand_scale;
    }
    score += (player.wonder_cards.len().min(3) as f64) * 3.6;
    score += (player.objective_cards.len().min(4) as f64) * 3.8;
    score +=
        (player.objective_opportunities.len() as f64) * (params.complete_objective_bonus * 0.6);

    // 8b. Private Objective-card progress awareness: evaluate ONLY this player's own held
    //     Objective cards using the engine's authoritative `status_phase_check` & `progress`
    //     callbacks (never peeking at opponent hands!). Quadratic progress pulls the bot
    //     toward completing its own 2-VP Objectives — especially in Round 3 before Status Phase!
    let status_urgency = if game.round >= 3 { 1.35 } else { 1.0 };
    for &card_id in &player.objective_cards {
        let card = game.cache.get_objective_card(card_id);
        let mut best_half = 0.0_f64;
        for obj in &card.objectives {
            if obj
                .status_phase_check
                .as_ref()
                .is_some_and(|chk| chk(game, player))
            {
                best_half = best_half.max(5.5 * status_urgency);
            } else if let Some(prog_fn) = &obj.progress {
                let items = prog_fn(game, player);
                if !items.is_empty() {
                    let ratio_sum: f64 = items
                        .iter()
                        .filter(|it| it.target > 0)
                        .map(|it| (it.current.min(it.target) as f64) / (it.target as f64))
                        .sum();
                    let denom = items.iter().filter(|it| it.target > 0).count();
                    if denom > 0 {
                        let avg = ratio_sum / (denom as f64);
                        best_half = best_half.max(3.8 * avg * avg * status_urgency);
                    }
                }
            }
        }
        score += best_half;
    }
    // Holding Culture-powered Action Cards while actions remain gives a small nudge toward
    // having 1 Culture token, without outweighing the cost of discarding a card via Bartering.
    if game.current_player_index == player_index
        && game.actions_left > 0
        && player.resources.culture_tokens > 0
        && !player.action_cards.is_empty()
    {
        let has_culture_card = player.action_cards.iter().any(|id| {
            matches!(
                &game.cache.get_action_card(*id).civil_card.action_type.cost,
                crate::action_cost::ActionResourceCost::Resources(p) if p.culture_tokens > 0
            )
        });
        if has_culture_card {
            score += 0.6;
        }
    }

    // 9. Remaining turn action points (rewards free actions like Aqueduct / FreeEconomy /
    //    Founder AND parallel multi-unit Move actions without penalizing cleanly stopping
    //    a Move once units have reached good destinations!).
    if game.current_player_index == player_index && !matches!(game.state, GameState::Finished) {
        score += f64::from(game.actions_left) * params.action_point_value;
    }

    score
}

/// Per-unit share of forward-positioning pressure for mobile armies (including Leaders!).
/// Rewards marching strong stacks (especially Elephants / Cavalry / Leaders) out of safe
/// rear cities toward Barbarian cities or the human enemy frontier!
fn forward_army_pressure(
    pos: crate::position::Position,
    player: &crate::player::Player,
    ctx: &GameContextIR,
) -> f64 {
    if !ctx.has_tactics {
        return 0.0;
    }
    let mut stack_size = 0usize;
    let mut stack_str = 0.0;
    for o in &player.units {
        if !o.is_transported() && o.position == pos && o.unit_type.is_army_unit() {
            stack_size += 1;
            stack_str += unit_combat_strength(o.unit_type);
        }
    }
    if stack_size < 2 {
        return 0.0;
    }

    let mut best_bonus: f64 = 0.0;

    // 1. March toward nearby Barbarian cities (free city + Gold!).
    if let Some(min_dist) = ctx
        .enemy_cities
        .iter()
        .filter(|(_, is_npc, _)| *is_npc)
        .map(|(b, _, _)| pos.distance(*b))
        .min()
        && min_dist <= 5
    {
        let proximity = (5u32.saturating_sub(min_dist)) as f64;
        let unit_share = 1.9 / (stack_size.max(2) as f64) * (stack_size.min(3) as f64);
        best_bonus = best_bonus.max(proximity * unit_share);
    }

    // 2. Offensive frontier pressure toward rival human cities using ACTUAL stack combat
    //    strength (`stack_str`, so Elephants/Cavalry/Leaders count for their true power!)
    //    — never masked by a distant Barbarian city!
    if stack_size >= 3 || stack_str >= 3.2 || (stack_size >= 2 && ctx.human_opponents_count == 1) {
        let target = ctx
            .enemy_cities
            .iter()
            .filter(|(_, is_npc, def_s)| {
                !*is_npc
                    && (ctx.human_opponents_count == 1
                        || (*def_s <= 1.2 && stack_size >= 2)
                        || stack_str >= *def_s + 1.5)
            })
            .map(|(ep, _, def_s)| (pos.distance(*ep), *def_s))
            .min_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));
        if let Some((d, def_s)) = target
            && d <= 6
        {
            let proximity = (6u32.saturating_sub(d)) as f64;
            let clear_edge = stack_str >= def_s + 1.0 || def_s == 0.0;
            let strong_front_stack = stack_str >= 4.0 && stack_str >= def_s * 0.75;
            if clear_edge {
                let weight = if ctx.human_opponents_count == 1 {
                    1.4
                } else {
                    0.65
                };
                best_bonus = best_bonus.max(proximity * weight);
            } else if strong_front_stack {
                // Strong elite stacks (e.g., Xerxes + Elephants + Cavalry) shouldn't sit AFK
                // in a safe rear capital — push them up to the border to pressure the opponent!
                let capped_prox = proximity.min(4.0);
                let weight = if ctx.human_opponents_count == 1 {
                    1.05
                } else {
                    0.45
                };
                best_bonus = best_bonus.max(capped_prox * weight);
            }
        }
    }

    best_bonus
}

/// Intrinsic hand value of holding an Action Card (dual civil + tactics utility).
fn action_card_hand_value(game: &Game, card_id: u8, ctx: &GameContextIR) -> f64 {
    if card_id >= 100 {
        return 4.8; // Great People are high-impact cards.
    }
    match game.cache.get_action_card(card_id).civil_card.name.as_str() {
        "Militia" | "Mercenaries"
            if !ctx.has_tactics
                && ctx.threatened_cities.is_empty()
                && ctx.nearby_barbarian_cities.is_empty() =>
        {
            // Reactive defense cards are extra valuable kept in hand until Barbarians or
            // enemies actually appear (or until Tactics lets us build a mobile army!).
            5.2
        }
        "Mass Production" | "Production Focus" => 5.2,
        "Quick Advance" | "City Development" | "Synergies" | "Great Ideas" | "Ideas"
        | "New Ideas" | "Explorer" => 4.9,
        "Militia" | "Mercenaries" | "Inspiration" => 4.2,
        _ => 3.6,
    }
}
