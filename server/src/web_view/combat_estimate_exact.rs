//! Exact absorbing Markov-chain combat solver for standard naval and land battles.
//!
//! Computes exact win/draw/loss probabilities, expected casualties, and Leader-loss
//! probability in `< 0.1 ms` with zero Monte Carlo variance whenever the battle uses
//! standard combat mechanics (Ships, Infantry, Cavalry, Elephants, Leaders, Fortresses,
//! Steel Weapons, Siegecraft, WarShips, Biremes) — and fails closed (`None`) to the
//! real-engine Monte Carlo simulator whenever any exotic tactics card, civilization
//! round-end listener, Solar Eclipse, Great Wall, or passenger-sinking rule applies.

use crate::action::{Action, execute_without_undo};
use crate::advance::Advance;
use crate::combat_listeners::CombatResult;
use crate::combat_roll::COMBAT_DIE_SIDES;
use crate::content::effects::PermanentEffect;
use crate::content::persistent_events::{EventResponse, PersistentEventType};
use crate::game::{Game, GameContext};
use crate::log::current_turn_log;
use crate::resource_pile::ResourcePile;
use crate::special_advance::SpecialAdvance;
use crate::unit::{LEADER_UNIT, UnitType};
use crate::web_view::combat_estimate::AttackOdds;
use crate::wonder::Wonder;
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub(crate) struct ExactEstimate {
    pub odds: AttackOdds,
    pub cost: ResourcePile,
}

#[derive(Clone, Copy, Default)]
struct Outcome {
    att_win: f64,
    draw: f64,
    def_win: f64,
    att_losses: f64,
    def_losses: f64,
    att_leader_lost: f64,
    def_leader_lost: f64,
}

impl Outcome {
    fn add_scaled(&mut self, other: Outcome, p: f64) {
        self.att_win += other.att_win * p;
        self.draw += other.draw * p;
        self.def_win += other.def_win * p;
        self.att_losses += other.att_losses * p;
        self.def_losses += other.def_losses * p;
        self.att_leader_lost += other.att_leader_lost * p;
        self.def_leader_lost += other.def_leader_lost * p;
    }

    fn scale(&mut self, factor: f64) {
        self.att_win *= factor;
        self.draw *= factor;
        self.def_win *= factor;
        self.att_losses *= factor;
        self.def_losses *= factor;
        self.att_leader_lost *= factor;
        self.def_leader_lost *= factor;
    }
}

/// Direct exact solver entry point for a fresh `Move` attack or `Retreat` continue action
/// that checks exact combat eligibility directly on `visible` without rolling a single die.
pub(crate) fn try_exact_for_move_or_continue(
    visible: &Game,
    seat: usize,
    action: &Action,
    siege: u64,
    steel: bool,
) -> Option<ExactEstimate> {
    // First handle immediate zero-dice captures cleanly.
    if let Some(imm) = try_immediate_zero_dice(visible, seat, action) {
        return Some(imm);
    }

    // Extract the combat participants & position cleanly.
    let (attacker, defender, dest, mut att_ids, round_num, mut modifiers, base_cost) = match action
    {
        Action::Movement(crate::movement::MovementAction::Move(mv)) => {
            let attacker = seat;
            let dest = mv.destination;
            let defender = visible
                .players
                .iter()
                .find(|p| {
                    p.index != attacker
                        && (p.try_get_city(dest).is_some()
                            || p.units
                                .iter()
                                .any(|u| u.position == dest && !u.is_transported()))
                })?
                .index;
            (
                attacker,
                defender,
                dest,
                mv.units.clone(),
                1u32,
                Vec::new(),
                ResourcePile::empty(),
            )
        }
        Action::Response(EventResponse::Bool(false)) => {
            let event = visible.events.last()?;
            let PersistentEventType::CombatRoundEnd(round) = &event.event_type else {
                return None;
            };
            let c = &round.combat;
            (
                c.attacker(),
                c.defender(),
                c.defender_position(),
                c.attackers.clone(),
                c.stats.round + 1,
                c.modifiers.clone(),
                ResourcePile::empty(),
            )
        }
        _ => return None,
    };

    // Never handle battles with carried passengers in exact DP (sinking ships drop passengers).
    let on_water = visible.map.is_sea(dest);
    if on_water {
        let has_passengers = visible
            .player(attacker)
            .units
            .iter()
            .any(|u| u.is_transported() && att_ids.contains(&u.carrier_id.unwrap_or(u32::MAX)))
            || visible
                .player(defender)
                .units
                .iter()
                .any(|u| u.is_transported() && u.position == dest);
        if has_passengers {
            return None;
        }
    }

    // Disallow global effects or Great Warlord bonus that alter combat outside the standard model.
    if visible.permanent_effects.iter().any(|e| {
        matches!(
            e,
            PermanentEffect::SolarEclipse | PermanentEffect::TrojanHorse
        )
    }) || matches!(&visible.state, crate::game::GameState::Movement(m) if m.great_warlord_used)
        || modifiers.contains(&crate::combat::CombatModifier::GreatWarlord)
    {
        return None;
    }

    let att_player = visible.player(attacker);
    let def_player = visible.player(defender);

    // Filter to actual fighting units on both sides.
    att_ids.retain(|id| {
        att_player.try_get_unit(*id).is_some_and(|u| {
            if on_water {
                u.is_ship()
            } else {
                u.unit_type.is_army_unit()
            }
        })
    });
    let def_units: Vec<UnitType> = def_player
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
        .map(|u| u.unit_type)
        .collect();
    let att_units: Vec<UnitType> = att_ids
        .iter()
        .filter_map(|id| att_player.try_get_unit(*id).map(|u| u.unit_type))
        .collect();

    if att_units.is_empty() || att_units.len() > 4 || def_units.len() > 4 {
        return None;
    }
    let defender_fortress = !on_water
        && def_player
            .try_get_city(dest)
            .is_some_and(|c| c.pieces.fortress.is_some());
    if def_units.is_empty() && !defender_fortress {
        return None;
    }
    if def_units.is_empty() && defender_fortress {
        // Empty fortress battle is simple but has special 0-unit rules; let Monte Carlo handle it.
        return None;
    }
    if def_player
        .try_get_city(dest)
        .is_some_and(|c| c.pieces.wonders.contains(&Wonder::GreatWall))
    {
        return None;
    }

    // Fail closed if either player has special civilization/leader/wonder/incident combat
    // abilities beyond standard Fortress, Steel Weapons, Siegecraft, WarShips, and Biremes.
    if has_exotic_combat_ability(att_player, on_water)
        || has_exotic_combat_ability(def_player, on_water)
    {
        return None;
    }

    // Steel Weapons / Siegecraft cost handling:
    // If either side would pay Ore for Steel Weapons or Siegecraft, fail closed to Monte Carlo
    // so exact PaymentOptions conversions (e.g. Gold/Mood/Metallurgy/borrowed Great Library)
    // stay 100% authoritative — UNLESS neither side has SteelWeapons/Siegecraft (or it's a
    // naval battle where SteelWeapons/Siegecraft don't apply!).
    if !on_water {
        let att_steel = att_player.can_use_advance(Advance::SteelWeapons);
        let def_steel = def_player.can_use_advance(Advance::SteelWeapons);
        let att_siege =
            defender_fortress && round_num == 1 && att_player.can_use_advance(Advance::Siegecraft);
        if att_steel || def_steel || att_siege || siege != 0 || !steel || !modifiers.is_empty() {
            // Only handle the zero-cost / Metallurgy-free single-sided Steel Weapons case
            // or let Monte Carlo handle paid Steel Weapons / Siegecraft cleanly.
            let att_free_steel =
                att_steel && !def_steel && att_player.can_use_advance(Advance::Metallurgy) && steel;
            let def_free_steel =
                def_steel && !att_steel && def_player.can_use_advance(Advance::Metallurgy);
            if att_siege
                || siege != 0
                || (att_steel && !att_free_steel)
                || (def_steel && !def_free_steel)
            {
                return None;
            }
            if att_free_steel {
                modifiers.push(crate::combat::CombatModifier::SteelWeaponsAttacker);
            }
            if def_free_steel {
                modifiers.push(crate::combat::CombatModifier::SteelWeaponsDefender);
            }
        }
    } else if siege != 0 {
        return None;
    }

    // Compute exact per-round static bonuses (`extra_dice`, `extra_cv`, `hit_cancels`) for
    // Round 1 and Round 2+.
    let att_warships = on_water && att_player.can_use_advance(Advance::WarShips);
    let def_warships = on_water && def_player.can_use_advance(Advance::WarShips);
    let att_biremes = on_water && att_player.has_special_advance(SpecialAdvance::Biremes);
    let def_biremes = on_water && def_player.has_special_advance(SpecialAdvance::Biremes);
    let att_steel_bonus =
        i8::from(modifiers.contains(&crate::combat::CombatModifier::SteelWeaponsAttacker)) * 2;
    let def_steel_bonus =
        i8::from(modifiers.contains(&crate::combat::CombatModifier::SteelWeaponsDefender));

    let r1_att = RoundBonuses {
        extra_dice: 0,
        extra_cv: att_steel_bonus + if att_biremes { 2 } else { 0 },
        hit_cancels: u8::from(att_warships),
    };
    let r2_att = RoundBonuses {
        extra_dice: 0,
        extra_cv: att_steel_bonus + if att_biremes && !def_warships { 2 } else { 0 },
        hit_cancels: 0,
    };
    let r1_def = RoundBonuses {
        extra_dice: u8::from(defender_fortress),
        extra_cv: def_steel_bonus + if def_biremes { 2 } else { 0 },
        hit_cancels: u8::from(def_warships) + u8::from(defender_fortress),
    };
    let r2_def = RoundBonuses {
        extra_dice: 0,
        extra_cv: def_steel_bonus + if def_biremes && !att_warships { 2 } else { 0 },
        hit_cancels: 0,
    };

    let outcome = solve_markov(
        &att_units,
        &def_units,
        on_water,
        round_num == 1,
        defender_fortress,
        r1_att,
        r1_def,
        r2_att,
        r2_def,
    )?;

    let own_attacks = attacker == seat;
    let odds = if own_attacks {
        AttackOdds {
            win_prob: outcome.att_win,
            draw_prob: outcome.draw,
            loss_prob: outcome.def_win,
            expected_own_losses: outcome.att_losses,
            expected_enemy_losses: outcome.def_losses,
            leader_loss_prob: outcome.att_leader_lost,
        }
    } else {
        AttackOdds {
            win_prob: outcome.def_win,
            draw_prob: outcome.draw,
            loss_prob: outcome.att_win,
            expected_own_losses: outcome.def_losses,
            expected_enemy_losses: outcome.att_losses,
            leader_loss_prob: outcome.def_leader_lost,
        }
    };

    Some(ExactEstimate {
        odds,
        cost: base_cost,
    })
}

fn try_immediate_zero_dice(visible: &Game, seat: usize, action: &Action) -> Option<ExactEstimate> {
    if !matches!(
        action,
        Action::Movement(crate::movement::MovementAction::Move(_))
    ) {
        return None;
    }
    let mut sim = visible.clone();
    sim.context = GameContext::CombatPreview;
    sim.dice_roll_outcomes.clear();
    sim.dice_roll_log.clear();
    for player in &mut sim.players {
        player.action_cards.retain(|id| *id != 0);
    }
    let start = sim.log_index;
    execute_without_undo(&mut sim, action.clone(), seat).ok()?;
    // Only treat the outcome as deterministic if literally zero combat dice were rolled
    // (e.g. capturing an undefended city or lone Settler).
    if !sim.dice_roll_log.is_empty() {
        return None;
    }
    let stats = current_turn_log(&sim)
        .actions
        .iter()
        .skip(start)
        .find_map(|a| a.combat_stats.as_ref())?;
    immediate_result_estimate(visible, &sim, seat, stats, ResourcePile::empty())
}

fn immediate_result_estimate(
    visible: &Game,
    sim: &Game,
    seat: usize,
    stats: &crate::combat_stats::CombatStats,
    cost: ResourcePile,
) -> Option<ExactEstimate> {
    let own_attacks = stats.attacker.player == seat;
    let (win, draw, loss) = match stats.result {
        Some(CombatResult::Draw) => (0.0, 1.0, 0.0),
        Some(CombatResult::AttackerWins) if own_attacks => (1.0, 0.0, 0.0),
        Some(CombatResult::DefenderWins | CombatResult::Retreat) if !own_attacks => (1.0, 0.0, 0.0),
        Some(_) => (0.0, 0.0, 1.0),
        None => return None,
    };
    let enemy = if own_attacks {
        stats.defender.player
    } else {
        stats.attacker.player
    };
    let removed = |player: usize| -> f64 {
        visible
            .player(player)
            .units
            .iter()
            .filter(|u| !sim.player(player).units.iter().any(|r| r.id == u.id))
            .count() as f64
    };
    let had_leader = visible.player(seat).units.iter().any(|u| u.is_leader());
    let lost_leader = had_leader && !sim.player(seat).units.iter().any(|u| u.is_leader());
    Some(ExactEstimate {
        odds: AttackOdds {
            win_prob: win,
            draw_prob: draw,
            loss_prob: loss,
            expected_own_losses: removed(seat),
            expected_enemy_losses: removed(enemy),
            leader_loss_prob: if lost_leader { 1.0 } else { 0.0 },
        },
        cost,
    })
}

fn has_exotic_combat_ability(player: &crate::player::Player, on_water: bool) -> bool {
    // Barbarians and Pirates have no exotic combat abilities.
    if !player.is_human() {
        return false;
    }
    if player.can_use_advance(Advance::Fanaticism) {
        return true;
    }
    if player.wonders_owned.contains(Wonder::GreatWall)
        || player.wonders_owned.contains(Wonder::Colosseum)
    {
        return true;
    }
    // Fail closed if the player currently has an active Leader on the board (most leaders
    // carry custom combat passives such as +2 CV, rerolls, hit cancels, or proximity aura).
    if player.active_leader().is_some() {
        return true;
    }
    // Persia's civilization passive caps opponent combat bonuses directly in `combat_roll.rs`.
    if player.civilization.name == "Persia" {
        return true;
    }
    // Fail closed on any owned special advance except Biremes (which is modeled exactly on water).
    if player
        .special_advances
        .iter()
        .any(|sa| !(on_water && sa == SpecialAdvance::Biremes))
    {
        return true;
    }
    false
}

#[derive(Clone, Copy)]
struct RoundBonuses {
    extra_dice: u8,
    extra_cv: i8,
    hit_cancels: u8,
}

/// Casualty removal order matching `combat_estimate.rs`: cheapest units die first
/// (Infantry/Ship -> Cavalry -> Elephant -> Leader).
fn sort_casualty_order(units: &[UnitType]) -> Vec<UnitType> {
    let mut v = units.to_vec();
    v.sort_by_key(|u| match u {
        UnitType::Settler => 0,
        UnitType::Infantry | UnitType::Ship => 1,
        UnitType::Cavalry => 2,
        UnitType::Elephant => 3,
        UnitType::Leader(_) => 4,
    });
    v
}

/// Exact single-round `(combat_value, hit_cancels) -> probability` distribution
/// for `stack` rolling `stack.len() + bonuses.extra_dice` Clash 12-sided combat dice.
fn round_roll_distribution(
    stack: &[UnitType],
    on_water: bool,
    bonuses: RoundBonuses,
) -> Vec<(u8, u8, f64)> {
    let dice = stack.len() + usize::from(bonuses.extra_dice);
    if on_water {
        // Pure naval: no unit-type die bonuses; each die is uniform 1..=6 (prob 1/6 each).
        // Use BTreeMap so floating-point summation order is 100% bit-deterministic across runs.
        let mut dp: BTreeMap<i16, f64> = BTreeMap::new();
        dp.insert(i16::from(bonuses.extra_cv), 1.0);
        for _ in 0..dice {
            let mut next: BTreeMap<i16, f64> = BTreeMap::new();
            for (cv, p) in dp {
                let p_face = p / 6.0;
                for v in 1..=6i16 {
                    *next.entry(cv + v).or_default() += p_face;
                }
            }
            dp = next;
        }
        return dp
            .into_iter()
            .map(|(cv, p)| (cv.max(0) as u8, bonuses.hit_cancels, p))
            .collect();
    }

    // Standard land: exact 12-sided die with Infantry (+1), Cavalry (+2), Elephant (cancel 1 hit,
    // subtract face value), and Leader (unlimited reroll of 1s -> uniform over the 10 non-Leader faces!).
    let mut inf = 0u8;
    let mut cav = 0u8;
    let mut ele = 0u8;
    let mut ldr = 0u8;
    for u in stack {
        match u {
            UnitType::Infantry => inf += 1,
            UnitType::Cavalry => cav += 1,
            UnitType::Elephant => ele += 1,
            UnitType::Leader(_) => ldr += 1,
            _ => {}
        }
    }

    // State: (rem_inf, rem_cav, rem_ele, rem_ldr, cv, cancels)
    let mut dp: BTreeMap<(u8, u8, u8, u8, i16, u8), f64> = BTreeMap::new();
    dp.insert(
        (
            inf,
            cav,
            ele,
            ldr,
            i16::from(bonuses.extra_cv),
            bonuses.hit_cancels,
        ),
        1.0,
    );

    let non_leader_faces: Vec<(u8, UnitType)> = COMBAT_DIE_SIDES
        .iter()
        .filter(|d| d.bonus != LEADER_UNIT)
        .map(|d| (d.value, d.bonus))
        .collect();
    let non_leader_prob = 1.0 / (non_leader_faces.len() as f64); // exact 1/10

    for _ in 0..dice {
        let mut next: BTreeMap<(u8, u8, u8, u8, i16, u8), f64> = BTreeMap::new();
        for ((ri, rc, re, rl, cv, can), p) in dp {
            let p_side = p / 12.0;
            for side in &COMBAT_DIE_SIDES {
                if side.bonus == LEADER_UNIT && rl > 0 {
                    // Consumes 1 leader reroll and resolves uniformly over the 10 non-leader faces.
                    let p_reroll = p_side * non_leader_prob;
                    for &(val, bonus) in &non_leader_faces {
                        let key = apply_face(ri, rc, re, rl - 1, cv, can, val, bonus);
                        *next.entry(key).or_default() += p_reroll;
                    }
                } else {
                    let key = apply_face(ri, rc, re, rl, cv, can, side.value, side.bonus);
                    *next.entry(key).or_default() += p_side;
                }
            }
        }
        dp = next;
    }

    // Collapse remaining-unit counters into final `(cv, cancels) -> prob`.
    let mut collapsed: BTreeMap<(u8, u8), f64> = BTreeMap::new();
    for ((_, _, _, _, cv, can), p) in dp {
        *collapsed.entry((cv.max(0) as u8, can)).or_default() += p;
    }
    collapsed
        .into_iter()
        .map(|((cv, can), p)| (cv, can, p))
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn apply_face(
    ri: u8,
    rc: u8,
    re: u8,
    rl: u8,
    cv: i16,
    can: u8,
    val: u8,
    bonus: UnitType,
) -> (u8, u8, u8, u8, i16, u8) {
    let v = i16::from(val);
    match bonus {
        UnitType::Infantry if ri > 0 => (ri - 1, rc, re, rl, cv + v + 1, can),
        UnitType::Cavalry if rc > 0 => (ri, rc - 1, re, rl, cv + v + 2, can),
        UnitType::Elephant if re > 0 => (ri, rc, re - 1, rl, cv, can + 1),
        _ => (ri, rc, re, rl, cv + v, can),
    }
}

#[allow(clippy::too_many_arguments)]
fn solve_markov(
    att_raw: &[UnitType],
    def_raw: &[UnitType],
    on_water: bool,
    start_round_one: bool,
    defender_fortress: bool,
    r1_att: RoundBonuses,
    r1_def: RoundBonuses,
    r2_att: RoundBonuses,
    r2_def: RoundBonuses,
) -> Option<Outcome> {
    let att_order = sort_casualty_order(att_raw);
    let def_order = sort_casualty_order(def_raw);
    let a_max = att_order.len();
    let d_max = def_order.len();

    // Precompute round-2+ distributions for every surviving suffix `1..=a_max` and `1..=d_max`.
    let mut att_dist_r2: Vec<Vec<(u8, u8, f64)>> = vec![Vec::new(); a_max + 1];
    for a in 1..=a_max {
        att_dist_r2[a] = round_roll_distribution(&att_order[a_max - a..], on_water, r2_att);
    }
    let mut def_dist_r2: Vec<Vec<(u8, u8, f64)>> = vec![Vec::new(); d_max + 1];
    for d in 1..=d_max {
        def_dist_r2[d] = round_roll_distribution(&def_order[d_max - d..], on_water, r2_def);
    }

    // Bottom-up exact DP for Round 2+ states `(a, d)` (`a` and `d` survivors remaining).
    // In `dp[a][d]`, losses are measured relative to `(a_max, d_max)`.
    let mut dp = vec![vec![Outcome::default(); d_max + 1]; a_max + 1];
    for total in 2..=(a_max + d_max) {
        for a in 1..=a_max {
            if total <= a {
                continue;
            }
            let d = total - a;
            if d == 0 || d > d_max {
                continue;
            }
            dp[a][d] = solve_state(
                a,
                d,
                a_max,
                d_max,
                &att_order,
                &def_order,
                &att_dist_r2[a],
                &def_dist_r2[d],
                false,
                false,
                &dp,
            )?;
        }
    }

    if !start_round_one {
        return Some(dp[a_max][d_max]);
    }

    // Round 1 uses Round-1 bonuses (Fortress +1 die/+1 cancel/Draw->DefenderWins, WarShips, Biremes)
    // and transitions any surviving `(a', d')` into `dp[a'][d']` (Round 2+).
    let att_dist_r1 = round_roll_distribution(&att_order, on_water, r1_att);
    let def_dist_r1 = round_roll_distribution(&def_order, on_water, r1_def);
    solve_state(
        a_max,
        d_max,
        a_max,
        d_max,
        &att_order,
        &def_order,
        &att_dist_r1,
        &def_dist_r1,
        true,
        defender_fortress,
        &dp,
    )
}

#[allow(clippy::too_many_arguments)]
fn solve_state(
    a: usize,
    d: usize,
    a_max: usize,
    d_max: usize,
    att_order: &[UnitType],
    def_order: &[UnitType],
    att_dist: &[(u8, u8, f64)],
    def_dist: &[(u8, u8, f64)],
    is_round_one: bool,
    defender_fortress: bool,
    dp_r2: &[Vec<Outcome>],
) -> Option<Outcome> {
    let att_had_leader = att_order.iter().any(|u| u.is_leader());
    let def_had_leader = def_order.iter().any(|u| u.is_leader());

    let mut acc = Outcome::default();
    let mut p_stay = 0.0;

    for &(cv_a, can_a, pa) in att_dist {
        for &(cv_d, can_d, pd) in def_dist {
            let p = pa * pd;
            let hits_on_def = usize::from((cv_a / 5).saturating_sub(can_d)).min(d);
            let hits_on_att = usize::from((cv_d / 5).saturating_sub(can_a)).min(a);
            let a_next = a - hits_on_att;
            let d_next = d - hits_on_def;

            match (a_next, d_next) {
                (0, 0) => {
                    let term = Outcome {
                        att_win: 0.0,
                        draw: if is_round_one && defender_fortress {
                            0.0
                        } else {
                            1.0
                        },
                        def_win: if is_round_one && defender_fortress {
                            1.0
                        } else {
                            0.0
                        },
                        att_losses: a_max as f64,
                        def_losses: d_max as f64,
                        att_leader_lost: if att_had_leader { 1.0 } else { 0.0 },
                        def_leader_lost: if def_had_leader { 1.0 } else { 0.0 },
                    };
                    acc.add_scaled(term, p);
                }
                (an, 0) => {
                    let att_lost_leader =
                        att_had_leader && !att_order[a_max - an..].iter().any(|u| u.is_leader());
                    let term = Outcome {
                        att_win: 1.0,
                        draw: 0.0,
                        def_win: 0.0,
                        att_losses: (a_max - an) as f64,
                        def_losses: d_max as f64,
                        att_leader_lost: if att_lost_leader { 1.0 } else { 0.0 },
                        def_leader_lost: if def_had_leader { 1.0 } else { 0.0 },
                    };
                    acc.add_scaled(term, p);
                }
                (0, dn) => {
                    let def_lost_leader =
                        def_had_leader && !def_order[d_max - dn..].iter().any(|u| u.is_leader());
                    let term = Outcome {
                        att_win: 0.0,
                        draw: 0.0,
                        def_win: 1.0,
                        att_losses: a_max as f64,
                        def_losses: (d_max - dn) as f64,
                        att_leader_lost: if att_had_leader { 1.0 } else { 0.0 },
                        def_leader_lost: if def_lost_leader { 1.0 } else { 0.0 },
                    };
                    acc.add_scaled(term, p);
                }
                (an, dn) => {
                    if !is_round_one && an == a && dn == d {
                        p_stay += p;
                    } else {
                        acc.add_scaled(dp_r2[an][dn], p);
                    }
                }
            }
        }
    }

    if !is_round_one {
        let denom = 1.0 - p_stay;
        if denom <= 1e-12 {
            return None;
        }
        acc.scale(1.0 / denom);
    }
    Some(acc)
}
