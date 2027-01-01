use crate::advance::Advance;
use crate::city_pieces::Building;
use crate::resource::ResourceType;
use serde::{Deserialize, Serialize};

/// Tweakable heuristic weights governing the Clash heuristic bot (`moveAI`).
///
/// Every candidate action is first lowered into an intermediary representation
/// (`ActionIR`) alongside a per-decision `GameContextIR`, then evaluated by a
/// single transparent scoring function driven purely by these parameters.
///
/// Parameters are fully JSON-serializable so profiles can be tuned, stored,
/// or pitted against each other in automated benchmarks.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct BotParams {
    // -------------------------------------------------------------------------
    // Resource valuations & scarcity
    // -------------------------------------------------------------------------
    pub food_weight: f64,
    pub wood_weight: f64,
    pub ore_weight: f64,
    pub ideas_weight: f64,
    pub gold_weight: f64,
    pub mood_token_weight: f64,
    pub culture_token_weight: f64,
    pub captives_weight: f64,
    /// Multiplies resource value when current stock is low (up to `1 + scarcity_bonus`).
    pub scarcity_bonus: f64,
    /// Penalty per resource unit wasted above storage cap.
    pub waste_penalty: f64,
    /// Multiplier on resources spent (lower = more willing to invest resources into engines/VP).
    pub resource_spend_factor: f64,

    // -------------------------------------------------------------------------
    // Game phase & early-game strategy targets
    // -------------------------------------------------------------------------
    /// Ages `<= early_age_limit` use early-game expansion & engine bonuses.
    pub early_age_limit: u32,
    /// Desired city count during early ages (drives settler recruitment & founding).
    pub target_cities_early: usize,
    /// Desired city count in mid/late ages.
    pub target_cities_late: usize,
    /// Desired army units per owned city for defense/expansion.
    pub target_army_per_city: f64,
    /// Age from which direct VP actions scale up strongly.
    pub late_vp_age: u32,
    /// Multiplier on direct VP gains (`vp_gain`) in mid-game.
    pub vp_weight: f64,
    /// Multiplier applied to `vp_weight` in early ages (`age <= early_age_limit`) so the bot
    /// builds an engine instead of chasing +0.5 VP from unusable advances.
    pub early_vp_multiplier: f64,
    /// Additional multiplier applied to `vp_gain` in late ages (`age >= late_vp_age`).
    pub late_vp_multiplier: f64,

    // -------------------------------------------------------------------------
    // Cities, economy, mood & buildings
    // -------------------------------------------------------------------------
    pub found_city_base: f64,
    /// Extra bonus for founding a city while below `target_cities_early` in early ages.
    pub found_city_early_bonus: f64,
    /// Multiplier on tile quality when choosing where to found or walk a settler.
    pub city_site_quality_weight: f64,
    /// Penalty per pair of own cities directly adjacent (`distance == 1`), since they starve
    /// each other of collectible tiles (halved when owning `Taxes`).
    pub adjacent_city_overlap_penalty: f64,
    /// Penalty for researching an Advance that triggers an Event (`incident_tokens == 1`)
    /// while an undefended own city has an adjacent Barbarian army.
    pub risky_event_trigger_penalty: f64,
    /// Base multiplier on net collected resource value.
    pub collect_value_weight: f64,
    /// Penalty when a 2nd activation in the same turn drops a Happy city to Neutral.
    pub second_activation_happy_drop_penalty: f64,
    /// Heavy penalty when a 2nd activation pushes a Neutral city to Angry (cripples future actions).
    pub second_activation_angry_penalty: f64,
    /// Bonus for clean 1st-activation of a Happy city (move economy: extra yield with no mood drop).
    pub happy_city_action_bonus: f64,
    /// Value of utilizing a city's free mood-preserving 1st activation during the current turn
    /// (prevents wasting free per-turn city activations and avoids double-activating next turn).
    pub city_first_activation_value: f64,
    /// Value per mood step restored via Increase Happiness (weighted by city size).
    pub happiness_per_step: f64,
    /// Extra bonus for lifting an Angry city back to Neutral/Happy (restores full city output).
    pub happiness_angry_cure_bonus: f64,
    /// Extra value per city size for making a city Happy (enables +1 yield and safe double-activation).
    pub happiness_action_economy_bonus: f64,
    /// Base value for constructing a building.
    pub construct_base: f64,
    /// Extra value for growing a small city (helps collection capacity & Wonder eligibility).
    pub city_size_growth_bonus: f64,
    /// Individual building heuristic weights.
    pub academy_weight: f64,
    pub market_weight: f64,
    pub port_weight: f64,
    pub fortress_weight: f64,
    pub temple_weight: f64,
    pub observatory_weight: f64,
    pub obelisk_weight: f64,

    // -------------------------------------------------------------------------
    // Research & Wonders
    // -------------------------------------------------------------------------
    pub advance_base: f64,
    /// Bonus for high-leverage early economy/expansion advances (Farming, Mining, Storage, etc.).
    pub advance_core_econ_bonus: f64,
    /// Bonus for early/mid research & utility advances (Writing, Currency, Roads, etc.).
    pub advance_utility_bonus: f64,
    /// Bonus for unlocking a Government when the player has none yet.
    pub advance_government_bonus: f64,
    /// Bonus for Warfare / military advances.
    pub advance_military_bonus: f64,
    /// Bonus when an advance directly unlocks one of this civilization's special advances.
    pub advance_special_bonus: f64,
    /// Bonus for prerequisite advances leading toward a locked civilization special advance.
    pub advance_special_prereq_bonus: f64,
    /// Dynamic urgency bonus for `Tactics` (unlocks army movement) when armies/threats need it.
    pub advance_tactics_urgency_bonus: f64,
    /// Dynamic bonus for `Fishing`/`Navigation` (and `Port`) when own cities are coastal.
    pub advance_coastal_fishing_bonus: f64,
    /// Dynamic bonus for `Storage` when base resources are close to storage limits.
    pub advance_storage_cap_bonus: f64,
    /// Dynamic bonus for `Siegecraft`/`SteelWeapons` against nearby fortresses/enemies.
    pub advance_combat_counter_bonus: f64,
    /// Extra bonus for constructing a `Fortress` inside a threatened city.
    pub fortress_threat_bonus: f64,
    /// Hex distance within which a Barbarian city is treated as a spawn threat to own cities.
    pub barbarian_city_threat_distance: u32,
    /// Multiplier damping extra army recruitment in safe, already-garrisoned cities without `Tactics`.
    pub immobile_army_recruit_damping: f64,
    /// Multiplier damping Leader recruitment when `!has_tactics` and the city isn't threatened.
    pub leader_without_tactics_damping: f64,
    /// Multiplier damping Leader recruitment in Age 1 before expanding to a 2nd city.
    pub leader_early_age_damping: f64,
    /// Opportunity cost of starting a fresh Move action from Playing state.
    pub move_action_start_cost: f64,
    /// Penalty for wandering a lone Leader without escort (outside favorable attacks/defense).
    pub solo_leader_penalty: f64,
    /// Bonus for utilizing a fresh unit group during a multi-step Move action (parallel move economy).
    pub move_fresh_group_bonus: f64,
    /// Bonus when an advance completes or advances toward a Wonder prerequisite in hand.
    pub advance_wonder_synergy_bonus: f64,
    /// Base value for building a Wonder card.
    pub wonder_base: f64,

    // -------------------------------------------------------------------------
    // Units, exploration, movement & combat
    // -------------------------------------------------------------------------
    pub recruit_base: f64,
    /// Bonus per additional unit recruited in the same Recruit action (move & activation economy).
    pub recruit_batch_bonus: f64,
    pub settler_unit_value: f64,
    /// Extra value for recruiting a Settler when below target city count and none idle.
    pub settler_early_bonus: f64,
    pub infantry_unit_value: f64,
    pub cavalry_unit_value: f64,
    pub elephant_unit_value: f64,
    pub ship_unit_value: f64,
    pub leader_unit_value: f64,
    /// Base value for exploring an unexplored region.
    pub explore_base: f64,
    /// Extra exploration bonus in early ages.
    pub explore_early_bonus: f64,
    /// Value per hex of progress moving a Settler toward a strong founding site.
    pub settler_move_toward_site_weight: f64,
    /// Minimum attacker/defender strength ratio to treat an attack as favorable.
    pub attack_min_strength_ratio: f64,
    /// Minimum Gold stock (when not near storage cap) before `smart_payment` substitutes Gold.
    pub gold_spend_threshold: u8,
    /// Relative spend-cost multiplier for narrow-purpose `Ideas` vs multi-purpose resources.
    pub ideas_spend_discount: f64,
    /// Minimum Monte Carlo win probability (`quick_attack_odds`) to commit to an attack.
    pub attack_min_win_prob: f64,
    /// Bonus per extra fighting die over defender (2v1, 3v1, 3v2, etc.).
    pub attack_dice_advantage_bonus: f64,
    /// Penalty scaled by `leader_loss_prob` against a human opponent (+2 VP Leader capture swing!).
    pub attack_leader_risk_human_penalty: f64,
    /// Penalty scaled by `leader_loss_prob` against Barbarians/Pirates.
    pub attack_leader_risk_npc_penalty: f64,
    /// Bonus for initiating a favorable battle.
    pub attack_favorable_bonus: f64,
    /// Bonus when the favorable battle targets an enemy or barbarian city.
    pub attack_city_bonus: f64,
    /// Bonus when attacking Barbarians or Pirates favorably (safe gold/expansion).
    pub attack_barbarian_bonus: f64,
    /// Penalty for attacking into an unfavorable fight.
    pub attack_unfavorable_penalty: f64,
    /// Bonus for moving army units into/toward an undefended or threatened own city.
    pub defend_threatened_city_bonus: f64,
    /// Small value for advancing surplus army units closer to enemy/barbarian targets.
    pub reposition_toward_front_weight: f64,
    /// Ratio below which the bot chooses to retreat in combat when allowed.
    pub retreat_strength_ratio: f64,

    // -------------------------------------------------------------------------
    // Cards, objectives, influence, custom actions & turn pacing
    // -------------------------------------------------------------------------
    pub complete_objective_bonus: f64,
    pub action_card_base: f64,
    pub tactics_card_bonus: f64,
    pub influence_culture_base: f64,
    pub custom_action_base: f64,
    /// Bonus for accepting beneficial optional payments / positive effects.
    pub optional_positive_bonus: f64,
    /// Penalty for ending the turn while actions remain (`actions_left`).
    pub end_turn_penalty_per_action_left: f64,
    /// Penalty for stopping movement while useful moves remain.
    pub stop_movement_penalty: f64,
    /// Strong penalty against razing own cities or making self-destructive selections.
    pub self_harm_penalty: f64,
    /// Tiny deterministic tie-breaker amplitude (keeps bot deterministic yet varied across seeds).
    pub tie_break_jitter: f64,

    // -------------------------------------------------------------------------
    // Within-turn beam-search lookahead & state evaluation
    // -------------------------------------------------------------------------
    /// Number of main decision plies to look ahead (0 disables lookahead and uses pure 1-ply IR).
    pub lookahead_depth: usize,
    /// Root beam width (kind-diverse top candidates expanded at ply 0).
    pub lookahead_beam_width: usize,
    /// Branching width at deeper plies (`ply >= 1`).
    pub lookahead_inner_width: usize,
    /// Hard cap on total engine-simulated nodes per `moveAI` call (keeps WASM fast).
    pub lookahead_max_nodes: usize,
    /// Discount factor per ply (`0.0..=1.0`, slightly prefers realizing gains sooner).
    pub lookahead_discount: f64,
    /// Number of representative terrain archetypes averaged when simulating an exploration move (1..=3).
    pub explore_sample_count: usize,
    /// Value of preserving 1 remaining turn action point in `evaluate_state`.
    pub action_point_value: f64,
    /// Value of preserving 1 remaining movement step inside an active Move action.
    pub movement_step_value: f64,
    /// Weight blending immediate IR shaping with lookahead state-delta (`0.0` = pure state eval).
    pub lookahead_ir_blend: f64,
    /// When true, `adapt_for_game` dynamically tunes tactical/strategic weights per turn
    /// based on live threats, military advantage, maritime civ strength, and endgame VP race.
    #[serde(default)]
    pub adaptive: bool,
}

/// Dynamic situation-aware strategic mode chosen per turn when `BotParams::adaptive` is enabled.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum BotMode {
    /// Peaceful early/mid expansion and economic engine building.
    Economy,
    /// Active defense when an own city faces unmitigated land or amphibious threat.
    Defense,
    /// Press a clear military superiority or comeback push when trailing late.
    Press,
    /// Maritime dominance (Carthage/Vikings/Phoenicia or strong coastal fleet).
    Naval,
    /// Final-age Victory Point, Objective, Wonder, and capture sprint.
    VpSprint,
}

impl Default for BotParams {
    fn default() -> Self {
        Self::balanced()
    }
}

impl BotParams {
    /// Well-rounded default profile: expands to 3 cities early, builds economy,
    /// researches core advances, defends cities, and presses favorable attacks.
    #[must_use]
    pub fn balanced() -> Self {
        Self {
            food_weight: 1.35,
            wood_weight: 1.25,
            ore_weight: 1.2,
            ideas_weight: 1.4,
            gold_weight: 1.75,
            mood_token_weight: 1.45,
            culture_token_weight: 1.5,
            captives_weight: 2.0,
            scarcity_bonus: 0.75,
            waste_penalty: 1.6,
            resource_spend_factor: 0.55,

            early_age_limit: 2,
            target_cities_early: 3,
            target_cities_late: 4,
            target_army_per_city: 1.8,
            late_vp_age: 4,
            vp_weight: 4.2,
            early_vp_multiplier: 0.25,
            late_vp_multiplier: 2.6,

            found_city_base: 14.0,
            found_city_early_bonus: 10.0,
            city_site_quality_weight: 2.2,
            adjacent_city_overlap_penalty: 9.5,
            risky_event_trigger_penalty: 5.5,
            collect_value_weight: 1.45,
            second_activation_happy_drop_penalty: 6.5,
            second_activation_angry_penalty: 7.5,
            happy_city_action_bonus: 0.9,
            city_first_activation_value: 4.5,
            happiness_per_step: 2.6,
            happiness_angry_cure_bonus: 6.0,
            happiness_action_economy_bonus: 1.4,
            construct_base: 9.5,
            city_size_growth_bonus: 3.2,
            academy_weight: 5.0,
            market_weight: 4.4,
            port_weight: 3.6,
            fortress_weight: 2.2,
            temple_weight: 3.8,
            observatory_weight: 4.5,
            obelisk_weight: 3.2,

            advance_base: 6.4,
            advance_core_econ_bonus: 4.5,
            advance_utility_bonus: 2.5,
            advance_government_bonus: 4.0,
            advance_military_bonus: 2.2,
            advance_special_bonus: 3.0,
            advance_special_prereq_bonus: 1.5,
            advance_tactics_urgency_bonus: 6.5,
            advance_coastal_fishing_bonus: 4.2,
            advance_storage_cap_bonus: 4.5,
            advance_combat_counter_bonus: 3.5,
            fortress_threat_bonus: 6.0,
            barbarian_city_threat_distance: 3,
            immobile_army_recruit_damping: 0.45,
            leader_without_tactics_damping: 0.22,
            leader_early_age_damping: 0.5,
            move_action_start_cost: 2.2,
            solo_leader_penalty: 4.0,
            move_fresh_group_bonus: 1.8,
            advance_wonder_synergy_bonus: 3.0,
            wonder_base: 12.0,

            recruit_base: 2.5,
            recruit_batch_bonus: 2.8,
            settler_unit_value: 6.0,
            settler_early_bonus: 9.0,
            infantry_unit_value: 3.2,
            cavalry_unit_value: 4.0,
            elephant_unit_value: 4.8,
            ship_unit_value: 2.6,
            leader_unit_value: 7.5,
            explore_base: 5.5,
            explore_early_bonus: 5.0,
            settler_move_toward_site_weight: 4.2,
            gold_spend_threshold: 6,
            ideas_spend_discount: 0.68,
            attack_min_strength_ratio: 1.25,
            attack_min_win_prob: 0.62,
            attack_dice_advantage_bonus: 3.5,
            attack_leader_risk_human_penalty: 22.0,
            attack_leader_risk_npc_penalty: 12.0,
            attack_favorable_bonus: 9.5,
            attack_city_bonus: 7.5,
            attack_barbarian_bonus: 6.5,
            attack_unfavorable_penalty: 14.0,
            defend_threatened_city_bonus: 8.5,
            reposition_toward_front_weight: 1.6,
            retreat_strength_ratio: 0.72,

            complete_objective_bonus: 18.0,
            action_card_base: 5.5,
            tactics_card_bonus: 5.0,
            influence_culture_base: 4.8,
            custom_action_base: 4.5,
            optional_positive_bonus: 3.5,
            end_turn_penalty_per_action_left: 6.5,
            stop_movement_penalty: 1.2,
            self_harm_penalty: 25.0,
            tie_break_jitter: 0.08,

            lookahead_depth: 3,
            lookahead_beam_width: 8,
            lookahead_inner_width: 3,
            lookahead_max_nodes: 72,
            lookahead_discount: 0.96,
            explore_sample_count: 3,
            action_point_value: 4.2,
            movement_step_value: 1.1,
            lookahead_ir_blend: 0.12,
            adaptive: true,
        }
    }

    /// Economic / builder preset: prioritizes cities, buildings, advances & wonders.
    #[must_use]
    pub fn economic() -> Self {
        let mut p = Self::balanced();
        p.adaptive = false;
        p.construct_base = 8.0;
        p.advance_base = 8.5;
        p.advance_core_econ_bonus = 6.5;
        p.wonder_base = 16.0;
        p.academy_weight = 5.5;
        p.market_weight = 5.0;
        p.target_army_per_city = 1.2;
        p.attack_favorable_bonus = 6.0;
        p.attack_min_strength_ratio = 1.4;
        p
    }

    /// Aggressive military preset: prioritizes warfare advances, army recruitment & attacks.
    #[must_use]
    pub fn military() -> Self {
        let mut p = Self::balanced();
        p.adaptive = false;
        p.target_army_per_city = 2.8;
        p.infantry_unit_value = 4.6;
        p.cavalry_unit_value = 5.6;
        p.elephant_unit_value = 6.5;
        p.leader_unit_value = 9.5;
        p.advance_military_bonus = 5.5;
        p.advance_tactics_urgency_bonus = 9.5;
        p.attack_min_strength_ratio = 0.95;
        p.attack_favorable_bonus = 14.0;
        p.attack_city_bonus = 11.0;
        p.reposition_toward_front_weight = 3.2;
        p.fortress_weight = 3.5;
        p
    }

    /// Expansionist preset: rushes extra settlers, exploration & early city founding.
    #[must_use]
    pub fn expansionist() -> Self {
        let mut p = Self::balanced();
        p.adaptive = false;
        p.target_cities_early = 3;
        p.target_cities_late = 5;
        p.found_city_base = 18.0;
        p.found_city_early_bonus = 16.0;
        p.settler_unit_value = 8.0;
        p.settler_early_bonus = 13.0;
        p.explore_base = 8.0;
        p.explore_early_bonus = 7.5;
        p.settler_move_toward_site_weight = 6.0;
        p
    }

    /// Maritime / naval dominance preset: leverages Ports, Ships, Navigation, WarShips,
    /// coastal raids, and Carthage / Vikings / Phoenicia naval superpowers.
    #[must_use]
    pub fn naval() -> Self {
        let mut p = Self::balanced();
        p.adaptive = false;
        p.port_weight = 5.2;
        p.ship_unit_value = 4.4;
        p.advance_coastal_fishing_bonus = 6.2;
        p.attack_favorable_bonus = 11.5;
        p.attack_city_bonus = 9.0;
        p.reposition_toward_front_weight = 2.4;
        p.explore_base = 6.5;
        p
    }

    /// Wider/deeper lookahead budget for offline self-play distillation (`gen_nn_dataset`).
    #[must_use]
    pub fn with_strong_search(mut self) -> Self {
        self.lookahead_depth = 3;
        self.lookahead_beam_width = 12;
        self.lookahead_inner_width = 4;
        self.lookahead_max_nodes = 120;
        self
    }

    /// Detect the best live strategic mode for `player_index` in `game`.
    #[must_use]
    pub fn detect_mode(game: &crate::game::Game, player_index: usize) -> BotMode {
        let Some(p) = game.players.get(player_index) else {
            return BotMode::Economy;
        };
        if !p.is_human() || p.cities.is_empty() {
            return BotMode::Economy;
        }
        let own_vp = f64::from(p.victory_points(game));
        let max_rival_vp = game
            .players
            .iter()
            .filter(|o| o.is_human() && o.index != player_index)
            .map(|o| f64::from(o.victory_points(game)))
            .fold(0.0_f64, f64::max);

        // Compute rough own vs rival land military strength and immediate city danger.
        let own_army: f64 = p
            .units
            .iter()
            .filter(|u| u.unit_type.is_army_unit())
            .map(|u| crate::bot::ir::unit_combat_strength(u.unit_type))
            .sum();
        let max_rival_army: f64 = game
            .players
            .iter()
            .filter(|o| o.is_human() && o.index != player_index)
            .map(|o| {
                o.units
                    .iter()
                    .filter(|u| u.unit_type.is_army_unit())
                    .map(|u| crate::bot::ir::unit_combat_strength(u.unit_type))
                    .sum::<f64>()
            })
            .fold(0.0_f64, f64::max);

        // 1. Crisis Defense: any own city has an enemy army within 2 hexes that outmatches
        //    the city's current defenders!
        let under_attack = p.cities.iter().any(|c| {
            let mut def: f64 = p
                .units
                .iter()
                .filter(|u| u.position == c.position && u.unit_type.is_army_unit())
                .map(|u| crate::bot::ir::unit_combat_strength(u.unit_type))
                .sum();
            if c.pieces.fortress.is_some() {
                def += 1.4;
            }
            let near_enemy: f64 = game
                .players
                .iter()
                .filter(|o| o.index != player_index)
                .flat_map(|o| o.units.iter())
                .filter(|u| {
                    !u.is_transported()
                        && u.unit_type.is_army_unit()
                        && u.position.distance(c.position) <= 2
                })
                .map(|u| crate::bot::ir::unit_combat_strength(u.unit_type))
                .sum();
            near_enemy > def + 0.3
        });
        if under_attack {
            return BotMode::Defense;
        }

        // 2. Final-age VP sprint (Age 5 R3 or Age 6): maximize VP, objectives, wonders, captures.
        if game.age >= 6 || (game.age == 5 && game.round >= 3) {
            if max_rival_vp - own_vp >= 5.0 && p.has_advance(Advance::Tactics) && own_army >= 3.0 {
                return BotMode::Press;
            }
            return BotMode::VpSprint;
        }

        // 3. Press-the-Advantage: mobile army clearly stronger than rivals in Mid/Late!
        if game.age >= 3
            && p.has_advance(Advance::Tactics)
            && own_army >= 4.0
            && (own_army >= max_rival_army * 1.25 + 1.0 || max_rival_vp - own_vp >= 6.0)
        {
            return BotMode::Press;
        }

        // 4. Maritime dominance: Carthage / Vikings / Phoenicia (or strong coastal empire).
        let is_maritime_power = matches!(
            p.civilization.name.as_str(),
            "Carthage" | "Vikings" | "Phoenicia"
        );
        let coastal_cities = p
            .cities
            .iter()
            .filter(|c| {
                c.position
                    .neighbors()
                    .into_iter()
                    .any(|n| game.map.is_sea(n))
            })
            .count();
        let has_ships_or_ports = p.units.iter().any(|u| u.is_ship())
            || p.cities.iter().any(|c| c.pieces.port.is_some())
            || p.has_special_advance(crate::special_advance::SpecialAdvance::ShipConstruction);
        if (is_maritime_power && coastal_cities >= 1 && game.age >= 2)
            || (coastal_cities >= 2 && has_ships_or_ports && game.age >= 3)
        {
            return BotMode::Naval;
        }

        BotMode::Economy
    }

    /// Return a dynamically tuned copy of `self` for the current board situation
    /// (no-op when `self.adaptive == false`, preserving exact fixed league presets & tests).
    #[must_use]
    pub fn adapt_for_game(&self, game: &crate::game::Game, player_index: usize) -> Self {
        if !self.adaptive {
            return self.clone();
        }
        let mut p = self.clone();
        match Self::detect_mode(game, player_index) {
            BotMode::Economy => {}
            BotMode::Defense => {
                p.defend_threatened_city_bonus *= 1.3;
                p.fortress_threat_bonus *= 1.25;
                p.target_army_per_city = (p.target_army_per_city * 1.2).min(2.6);
            }
            BotMode::Press => {
                p.attack_favorable_bonus *= 1.3;
                p.attack_city_bonus *= 1.3;
                p.reposition_toward_front_weight *= 1.65;
                p.attack_min_strength_ratio = (p.attack_min_strength_ratio * 0.92).max(1.05);
                p.attack_min_win_prob = (p.attack_min_win_prob - 0.05).max(0.54);
            }
            BotMode::Naval => {
                p.port_weight *= 1.28;
                p.ship_unit_value *= 1.35;
                p.advance_coastal_fishing_bonus *= 1.25;
                p.attack_city_bonus *= 1.12;
                p.reposition_toward_front_weight *= 1.2;
            }
            BotMode::VpSprint => {
                p.late_vp_multiplier *= 1.2;
                p.complete_objective_bonus *= 1.2;
                p.wonder_base *= 1.2;
                p.attack_city_bonus *= 1.25;
            }
        }
        p
    }

    #[must_use]
    pub fn resource_weight(&self, resource: ResourceType) -> f64 {
        match resource {
            ResourceType::Food => self.food_weight,
            ResourceType::Wood => self.wood_weight,
            ResourceType::Ore => self.ore_weight,
            ResourceType::Ideas => self.ideas_weight,
            ResourceType::Gold => self.gold_weight,
            ResourceType::MoodTokens => self.mood_token_weight,
            ResourceType::CultureTokens => self.culture_token_weight,
            ResourceType::Captives => self.captives_weight,
        }
    }

    #[must_use]
    pub fn building_weight(&self, building: Building) -> f64 {
        match building {
            Building::Academy => self.academy_weight,
            Building::Market => self.market_weight,
            Building::Port => self.port_weight,
            Building::Fortress => self.fortress_weight,
            Building::Temple => self.temple_weight,
            Building::Observatory => self.observatory_weight,
            Building::Obelisk => self.obelisk_weight,
        }
    }

    #[must_use]
    pub fn advance_tier_bonus(&self, advance: Advance) -> f64 {
        match advance {
            // Core early economy & expansion engines
            Advance::Farming
            | Advance::Storage
            | Advance::Mining
            | Advance::Writing
            | Advance::PublicEducation
            | Advance::Bartering
            | Advance::Currency
            | Advance::TradeRoutes
            | Advance::Fishing
            | Advance::Navigation => self.advance_core_econ_bonus,

            // Strong utility / growth / culture advances
            Advance::Roads
            | Advance::Engineering
            | Advance::Sanitation
            | Advance::Arts
            | Advance::Sports
            | Advance::Philosophy
            | Advance::Math
            | Advance::Astronomy
            | Advance::Cartography
            | Advance::FreeEconomy
            | Advance::FreeEducation
            | Advance::Taxes => self.advance_utility_bonus,

            // Military & combat power
            Advance::Tactics
            | Advance::SteelWeapons
            | Advance::Siegecraft
            | Advance::Metallurgy
            | Advance::WarShips
            | Advance::Fanaticism
            | Advance::Draft
            | Advance::Nationalism => self.advance_military_bonus,

            // Governments (scored additionally when player lacks a government)
            Advance::Voting
            | Advance::SeparationOfPower
            | Advance::CivilLiberties
            | Advance::Totalitarianism
            | Advance::AbsolutePower
            | Advance::ForcedLabor
            | Advance::Dogma
            | Advance::Devotion
            | Advance::Conversion => self.advance_government_bonus * 0.5,

            _ => 0.0,
        }
    }
}
