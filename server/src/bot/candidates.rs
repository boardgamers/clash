use crate::action::Action;
use crate::ai_actions::AiActions;
use crate::bot::ir::{GameContextIR, value_resources};
use crate::bot::params::BotParams;
use crate::card::validate_card_selection;
use crate::construct::available_buildings;
use crate::content::persistent_events::{
    EventResponse, MultiRequest, PersistentEventRequest, PersistentEventState, PersistentEventType,
    is_selected_structures_valid,
};
use crate::game::{Game, GameState};
use crate::movement::{MoveUnits, MovementAction, possible_move_routes};
use crate::payment::PaymentOptions;
use crate::player::{CostTrigger, Player};
use crate::playing_actions::{PlayingAction, PlayingActionType};
use crate::position::Position;
use crate::recruit::{Recruit, recruit_cost};
use crate::resource::ResourceType;
use crate::resource_pile::ResourcePile;
use crate::status_phase::{ChangeGovernment, government_advances};
use crate::unit::{UnitType, Units, validate_units_selection};
use itertools::Itertools;
use std::collections::BTreeMap;

const MAX_MULTI_CANDIDATES: usize = 36;

/// Generate a bounded, high-quality list of candidate actions for `player_index`.
///
/// The generator never panics and avoids exponential blowups (e.g. large powersets).
/// Every returned candidate is expected to be legal or near-legal; `bot::mod` still
/// authoritatively validates the top candidates and keeps a guaranteed fallback.
#[must_use]
pub fn generate_candidates(
    game: &Game,
    player_index: usize,
    ctx: &GameContextIR,
    params: &BotParams,
) -> Vec<Action> {
    if matches!(game.state, GameState::Finished) {
        return Vec::new();
    }

    if let Some(event) = game.events.last() {
        let player = game.player(player_index);
        return response_candidates(event, player, game, ctx, params)
            .into_iter()
            .map(Action::Response)
            .collect();
    }

    match game.state {
        GameState::ChooseCivilization => choose_civ_candidates(game, player_index),
        GameState::Movement(_) => {
            let mut actions = movement_candidates(game, player_index, ctx, params);
            actions.push(Action::Movement(MovementAction::Stop));
            actions
        }
        GameState::Playing => {
            let mut ai = AiActions::new();
            let player = game.player(player_index);
            let mut actions: Vec<Action> = ai
                .get_available_actions(game)
                .into_iter()
                .flat_map(|(_, group)| group)
                .flat_map(|act| expand_action_payments(act, game, player, ctx, params))
                .collect();

            // Add full 1-5 unit varied-dice recruit candidates (including Xerxes 5-stacks & all
            // available leaders), skipping duplicates so beam slots aren't wasted.
            for recruit in focused_recruit_candidates(game, player_index, ctx, params) {
                if !actions.contains(&recruit) {
                    actions.push(recruit);
                }
            }

            // Add per-city and cheapest-first IncreaseHappiness candidates (fixing AiActions'
            // single greedy bundle so small/medium cities can be made Happy for 1-2 Mood!).
            for happy in focused_happiness_candidates(game, player_index, ctx, params) {
                if !actions.contains(&happy) {
                    actions.push(happy);
                }
            }

            // Add PublicWonderCard candidates (Envoy / Great Architect) if any are available.
            for wonder in public_wonder_candidates(game, player_index) {
                if !actions.contains(&wonder) {
                    actions.push(wonder);
                }
            }

            // Add top Cultural Influence targets prioritizing leading human cities & key buildings.
            for inf in focused_influence_candidates(game, player_index) {
                if !actions.contains(&inf) {
                    actions.push(inf);
                }
            }

            // Add smart movement candidates (individual Settlers, Ships, Army stacks, Embark/Disembark).
            actions.extend(movement_candidates(game, player_index, ctx, params));

            actions.push(Action::Playing(PlayingAction::EndTurn));
            actions
        }
        GameState::Finished => Vec::new(),
    }
}

/// Score how painful it is to spend `pile`, accounting for storage caps (e.g. spending
/// capped 7/7 Gold before scarce Wood/Ore/Food!) and narrow-purpose Ideas vs multi-use Food.
fn payment_spend_cost(
    pile: &ResourcePile,
    player: &Player,
    ctx: &GameContextIR,
    params: &BotParams,
) -> f64 {
    let mut total = 0.0;
    for r in ResourceType::all() {
        let amt = pile.get(&r);
        if amt == 0 {
            continue;
        }
        let have = player.resources.get(&r);
        let limit = match r {
            ResourceType::MoodTokens | ResourceType::CultureTokens | ResourceType::Captives => 99,
            _ => player.resource_limit.get(&r),
        };
        let need = ctx.resource_need.get(&r).copied().unwrap_or(1.0);
        let base_unit = params.resource_weight(r) * need;
        let purpose_mult = if r == ResourceType::Ideas {
            params.ideas_spend_discount
        } else {
            1.0
        };

        // Evaluate each unit spent marginally so spending units at/near storage cap is
        // strongly favored (e.g., spending 1-2 Gold out of 7/7 Gold before incoming battle Gold!).
        for step in 0..amt {
            let remaining_before = have.saturating_sub(step);
            let cap_mult = if remaining_before >= limit {
                if limit <= 2 { 0.78 } else { 0.38 }
            } else if remaining_before >= 2 && remaining_before.saturating_add(1) == limit {
                0.70
            } else {
                1.0
            };
            let last_unit_pen = if remaining_before == 1
                && matches!(
                    r,
                    ResourceType::Food
                        | ResourceType::Wood
                        | ResourceType::Ore
                        | ResourceType::MoodTokens
                        | ResourceType::CultureTokens
                ) {
                0.45
            } else {
                0.0
            };
            total += base_unit * purpose_mult * cap_mult + last_unit_pen;
        }
    }
    total
}

/// Choose the lowest-opportunity-cost legal payment for `options` from `available`:
/// - Prefers Ideas over Food for Advances when affordable,
/// - Spends resources sitting at/near storage cap (including 7/7 Gold during Recruit/Construct!),
/// - Preserves scarce last units of multi-purpose resources,
/// - Stays O(1) fast with a small bounded set of probes.
pub(crate) fn smart_payment(
    options: &PaymentOptions,
    available: &ResourcePile,
    player: &Player,
    ctx: &GameContextIR,
    params: &BotParams,
) -> Option<ResourcePile> {
    smart_payment_variants(options, available, player, ctx, params, 1)
        .into_iter()
        .next()
}

/// Return up to `max_variants` lowest-opportunity-cost distinct legal payments for `options`,
/// giving lookahead & the neural network genuine agency over which resources to spend
/// (e.g. `2 Ideas` vs `2 Food` on an Advance, or spending capped Gold vs conserving Gold).
pub(crate) fn smart_payment_variants(
    options: &PaymentOptions,
    available: &ResourcePile,
    player: &Player,
    ctx: &GameContextIR,
    params: &BotParams,
    max_variants: usize,
) -> Vec<ResourcePile> {
    let Some(base) = options.first_valid_payment(available) else {
        return Vec::new();
    };
    if base.is_empty()
        || max_variants == 0
        || (options.conversions.is_empty() && options.alternatives.is_empty())
    {
        return vec![base];
    }

    let accepts_from = |r: ResourceType| -> bool {
        !options.alternatives.is_empty()
            || options
                .conversions
                .iter()
                .any(|c| c.from.iter().any(|p| p.get(&r) > 0))
    };

    let mut candidates: Vec<ResourcePile> = vec![base.clone()];
    let mut push_if_valid = |pile: ResourcePile| {
        if available.has_at_least(&pile)
            && !candidates.contains(&pile)
            && options.is_valid_payment(&pile)
        {
            candidates.push(pile);
        }
    };

    // Probe 1: Prefer Ideas over Food (e.g. Research Advance using 2 Ideas instead of 2 Food!).
    if base.food > 0 && available.ideas > base.ideas && accepts_from(ResourceType::Ideas) {
        let max_swap = base.food.min(available.ideas - base.ideas);
        for k in 1..=max_swap {
            let mut swapped = base.clone();
            swapped.food -= k;
            swapped.ideas += k;
            push_if_valid(swapped);
        }
    }

    // Probe 2: Substitute spare Gold for scarce non-Gold resources so lookahead & the NN
    // can genuinely choose "pay Gold directly to keep Food/Ideas for another action / military rush"
    // vs "save Gold and pay Food/Ideas" (note: Gold wildcards are encoded as `from -> to: Gold`!).
    let accepts_gold =
        accepts_from(ResourceType::Gold) || options.conversions.iter().any(|c| c.to.gold > 0);
    let gold_spare = available.gold.saturating_sub(base.gold);
    if gold_spare > 0 && accepts_gold {
        let swap_sources = [
            ResourceType::Food,
            ResourceType::Wood,
            ResourceType::Ore,
            ResourceType::Ideas,
        ];
        // Try swapping 1..=min(3, gold_spare) total scarce resources into Gold greedily.
        let mut rolling = base.clone();
        for _ in 0..gold_spare.min(3) {
            let best_src = swap_sources
                .iter()
                .copied()
                .filter(|r| rolling.get(r) > 0)
                .max_by(|a, b| {
                    let ca = params.resource_weight(*a)
                        * ctx.resource_need.get(a).copied().unwrap_or(1.0);
                    let cb = params.resource_weight(*b)
                        * ctx.resource_need.get(b).copied().unwrap_or(1.0);
                    ca.total_cmp(&cb)
                });
            let Some(src) = best_src else {
                break;
            };
            let mut trial = rolling.clone();
            *trial.get_mut(&src) -= 1;
            trial.gold += 1;
            if available.has_at_least(&trial) && options.is_valid_payment(&trial) {
                rolling = trial.clone();
                push_if_valid(trial);
            } else {
                break;
            }
        }
    }

    // Probe 3: Swap into any other capped resource (e.g. 2/2 Food or 7/7 Wood/Ore) ONLY when
    // the payment options actually allow converting from that resource.
    for cap_r in [
        ResourceType::Food,
        ResourceType::Wood,
        ResourceType::Ore,
        ResourceType::Ideas,
    ] {
        let cap_have = player.resources.get(&cap_r);
        let cap_limit = player.resource_limit.get(&cap_r);
        if cap_have < cap_limit || available.get(&cap_r) <= base.get(&cap_r) || !accepts_from(cap_r)
        {
            continue;
        }
        for src_r in [
            ResourceType::Food,
            ResourceType::Wood,
            ResourceType::Ore,
            ResourceType::Ideas,
            ResourceType::Gold,
        ] {
            if src_r == cap_r || base.get(&src_r) == 0 {
                continue;
            }
            let mut swapped = base.clone();
            *swapped.get_mut(&src_r) -= 1;
            *swapped.get_mut(&cap_r) += 1;
            push_if_valid(swapped);
        }
    }

    // Probe 4: Try zeroing out the single highest-cost resource spent in `base` to uncover
    // flexible alternative conversions (Sanitation Mood, Rituals, Captives, Ziggurats) —
    // skip when Mercenaries binary-search recommendation is active or no non-Gold conversion exists.
    let has_exotic_conversion = !options.alternatives.is_empty()
        || options.conversions.iter().any(|c| {
            c.from
                .iter()
                .any(|p| p.mood_tokens > 0 || p.culture_tokens > 0 || p.captives > 0 || p.ideas > 0)
        });
    if has_exotic_conversion
        && options.recommendation != crate::payment::PaymentRecommendation::Mercenaries
        && let Some(costliest) = ResourceType::all()
            .into_iter()
            .filter(|r| base.get(r) > 0)
            .max_by(|a, b| {
                let ca =
                    params.resource_weight(*a) * ctx.resource_need.get(a).copied().unwrap_or(1.0);
                let cb =
                    params.resource_weight(*b) * ctx.resource_need.get(b).copied().unwrap_or(1.0);
                ca.total_cmp(&cb)
            })
    {
        let mut masked = available.clone();
        *masked.get_mut(&costliest) = 0;
        if let Some(p) = options.first_valid_payment(&masked) {
            push_if_valid(p);
        }
    }

    candidates.sort_by(|a, b| {
        payment_spend_cost(a, player, ctx, params)
            .total_cmp(&payment_spend_cost(b, player, ctx, params))
    });
    // Preserve at least one direct Gold-substitution payment when affordable so lookahead
    // and the neural network can genuinely choose Gold-funded rushes over saving Gold!
    if max_variants >= 2
        && candidates.len() > max_variants
        && !candidates[..max_variants].iter().any(|p| p.gold > 0)
        && let Some(gold_idx) = candidates.iter().position(|p| p.gold > 0)
    {
        let gv = candidates.remove(gold_idx);
        candidates.truncate(max_variants - 1);
        candidates.push(gv);
    } else {
        candidates.truncate(max_variants);
    }
    candidates
}

/// Upgrade `AiActions`'s default `first_valid_payment` on paid playing actions to our
/// cap-aware, need-aware `smart_payment_variants`, emitting up to 2 distinct payment
/// variants for flexible actions (Advance, Construct, Recruit) so lookahead & the NN
/// have real agency over which resources to spend!
fn expand_action_payments(
    action: Action,
    game: &Game,
    player: &Player,
    ctx: &GameContextIR,
    params: &BotParams,
) -> Vec<Action> {
    match action {
        Action::Playing(PlayingAction::Advance(adv)) => {
            let cost_info = player.advance_cost(adv.advance, game, CostTrigger::NoModifiers);
            let mut variants =
                smart_payment_variants(&cost_info.cost, &player.resources, player, ctx, params, 3);
            // Always preserve at least one Gold-spending variant when affordable (if not already
            // in the top 2) so the NN can choose direct Gold-funded rushes!
            if variants.len() > 2 && variants[0].gold == 0 && variants[1].gold == 0 {
                if let Some(gold_pos) = variants.iter().position(|v| v.gold > 0) {
                    let gv = variants.remove(gold_pos);
                    variants.truncate(2);
                    variants.push(gv);
                } else {
                    variants.truncate(2);
                }
            }
            if variants.is_empty() {
                return vec![Action::Playing(PlayingAction::Advance(adv))];
            }
            variants
                .into_iter()
                .map(|pay| {
                    let mut next = adv.clone();
                    next.payment = pay;
                    Action::Playing(PlayingAction::Advance(next))
                })
                .collect()
        }
        Action::Playing(PlayingAction::Construct(c)) => {
            if let Some((_, cost_info)) =
                available_buildings(game, player.index, c.city_position, &[])
                    .into_iter()
                    .find(|(b, _)| *b == c.city_piece)
            {
                let variants = smart_payment_variants(
                    &cost_info.cost,
                    &player.resources,
                    player,
                    ctx,
                    params,
                    2,
                );
                if !variants.is_empty() {
                    return variants
                        .into_iter()
                        .map(|pay| {
                            let mut next = c.clone();
                            next.payment = pay;
                            Action::Playing(PlayingAction::Construct(next))
                        })
                        .collect();
                }
            }
            vec![Action::Playing(PlayingAction::Construct(c))]
        }
        Action::Playing(PlayingAction::Recruit(r)) => {
            if let Ok(cost_info) = recruit_cost(
                game,
                player,
                &r.units,
                r.city_position,
                &[],
                CostTrigger::NoModifiers,
            ) {
                let variants = smart_payment_variants(
                    &cost_info.cost,
                    &player.resources,
                    player,
                    ctx,
                    params,
                    2,
                );
                let mut valid = Vec::new();
                for pay in variants {
                    let mut candidate = r.clone();
                    candidate.payment = pay;
                    if crate::content::civilizations::carthage::validate_recruit(
                        game, player, &candidate,
                    )
                    .is_ok()
                    {
                        valid.push(Action::Playing(PlayingAction::Recruit(candidate)));
                    }
                }
                if !valid.is_empty() {
                    return valid;
                }
            }
            vec![Action::Playing(PlayingAction::Recruit(r))]
        }
        other => vec![other],
    }
}

fn choose_civ_candidates(game: &Game, player_index: usize) -> Vec<Action> {
    if let Some(draft) = &game.civilization_draft {
        if let Some(offer) = draft.offers.get(player_index) {
            return offer
                .iter()
                .cloned()
                .map(Action::ChooseCivilization)
                .collect();
        }
    }
    crate::game_setup::civilization_choices(game, player_index)
        .into_iter()
        .map(|c| Action::ChooseCivilization(c.name.clone()))
        .collect()
}

fn focused_recruit_candidates(
    game: &Game,
    player_index: usize,
    ctx: &GameContextIR,
    params: &BotParams,
) -> Vec<Action> {
    if PlayingActionType::Recruit
        .is_available(game, player_index)
        .is_err()
    {
        return Vec::new();
    }
    let player = game.player(player_index);
    let mut out = Vec::new();

    let avail = player.available_units();
    let total_res = usize::from(player.resources.amount());

    for city in &player.cities {
        if !city.can_activate() {
            continue;
        }
        let cap = city.mood_modified_size(player);
        if cap == 0 {
            continue;
        }

        // Probe which unit types are legally recruitable at this city right now.
        let can_single = |ut: UnitType| -> bool {
            let mut u = Units::empty();
            u += &ut;
            recruit_cost(
                game,
                player,
                &u,
                city.position,
                &[],
                CostTrigger::NoModifiers,
            )
            .is_ok()
        };
        let can_settler = avail.settlers > 0 && can_single(UnitType::Settler);
        let can_inf = avail.infantry > 0 && can_single(UnitType::Infantry);
        let can_cav = avail.cavalry > 0 && can_single(UnitType::Cavalry);
        let can_ele = avail.elephants > 0 && can_single(UnitType::Elephant);
        let can_ship = city.pieces.port.is_some() && avail.ships > 0 && can_single(UnitType::Ship);
        let recruitable_leaders: Vec<crate::leader::Leader> = player
            .available_leaders
            .iter()
            .copied()
            .filter(|l| can_single(UnitType::Leader(*l)))
            .collect();

        let cur_army = player
            .get_units(city.position)
            .iter()
            .filter(|u| u.is_army_unit())
            .count();
        let has_xerxes = recruitable_leaders.contains(&crate::leader::Leader::Xerxes);
        let base_stack_limit =
            crate::content::civilizations::persia::stack_limit(player, city.position);
        let max_stack = base_stack_limit.max(if has_xerxes { 5 } else { 4 });
        let army_room = max_stack.saturating_sub(cur_army).min(cap);

        let max_inf = if can_inf {
            usize::from(avail.infantry).min(army_room)
        } else {
            0
        };
        let max_cav = if can_cav {
            usize::from(avail.cavalry).min(army_room)
        } else {
            0
        };
        let max_ele = if can_ele {
            usize::from(avail.elephants).min(army_room)
        } else {
            0
        };
        let max_ships = if can_ship {
            usize::from(avail.ships).min(cap).min(3)
        } else {
            0
        };

        let mut combos: Vec<Units> = Vec::new();

        // 1. All legal army combinations up to `army_room` (1..=5 units, including 4-unit
        //    stacks, 5-unit Xerxes stacks, and varied Infantry/Cavalry/Elephant dice mixes!).
        let mut army_mixes: Vec<Units> = Vec::new();
        for inf in 0..=max_inf {
            for cav in 0..=max_cav.min(army_room - inf) {
                for ele in 0..=max_ele.min(army_room - inf - cav) {
                    let count = inf + cav + ele;
                    if count == 0 {
                        continue;
                    }
                    // Generous lower bound (accounts for discounts like Military Academy / Persia).
                    let min_res = (inf + 2 * cav + 2 * ele).saturating_sub(2);
                    if min_res > total_res {
                        continue;
                    }
                    let u = Units {
                        settlers: 0,
                        infantry: inf as u8,
                        cavalry: cav as u8,
                        elephants: ele as u8,
                        ships: 0,
                        leader: None,
                    };
                    army_mixes.push(u.clone());
                    combos.push(u);
                }
            }
        }

        // 2. Settler alone + Settler paired with compact army escorts (up to `cap`).
        if can_settler {
            combos.push(Units {
                settlers: 1,
                ..Units::empty()
            });
            for mix in &army_mixes {
                let n = mix.amount() as usize;
                if n + 1 <= cap && n <= 3 {
                    let mut u = mix.clone();
                    u.settlers = 1;
                    combos.push(u);
                }
            }
        }

        // 3. Ships alone (1..=3) + Ship paired with land army mixes (embark/raid batches).
        for s in 1..=max_ships {
            combos.push(Units {
                ships: s as u8,
                ..Units::empty()
            });
            if s <= 2 {
                for mix in &army_mixes {
                    let n = mix.amount() as usize;
                    if n + s <= cap && n <= 2 * s {
                        let mut u = mix.clone();
                        u.ships = s as u8;
                        combos.push(u);
                    }
                }
            }
        }

        // 4. Every available Leader alone + paired with any army mix up to `cap` & stack limit
        //    (including Xerxes + 4 army units = 5-unit stack and varied Inf/Cav/Ele mixes!).
        for leader in recruitable_leaders {
            combos.push(Units {
                leader: Some(leader),
                ..Units::empty()
            });
            let leader_limit = if leader == crate::leader::Leader::Xerxes {
                base_stack_limit.max(5)
            } else {
                base_stack_limit
            };
            let leader_army_room = leader_limit.saturating_sub(cur_army).min(cap);
            for mix in &army_mixes {
                if (mix.amount() as usize) + 1 <= leader_army_room {
                    let mut u = mix.clone();
                    u.leader = Some(leader);
                    combos.push(u);
                }
            }
        }

        for units in combos {
            let Ok(cost_info) = recruit_cost(
                game,
                player,
                &units,
                city.position,
                &[],
                CostTrigger::NoModifiers,
            ) else {
                continue;
            };
            let Some(pay) = smart_payment(&cost_info.cost, &player.resources, player, ctx, params)
            else {
                continue;
            };
            let recruit = Recruit::new(&units, city.position, pay);
            if crate::content::civilizations::carthage::validate_recruit(game, player, &recruit)
                .is_ok()
            {
                out.push(Action::Playing(PlayingAction::Recruit(recruit)));
            }
        }
    }
    out
}

/// Generate focused `IncreaseHappiness` candidates:
/// - Individual affordable cities (Neutral -> Happy, Angry -> Happy, and Angry -> Neutral),
/// - Cheapest-first multi-city bundle (maximizing # of Happy cities per Mood token!).
fn focused_happiness_candidates(
    game: &Game,
    player_index: usize,
    ctx: &GameContextIR,
    params: &BotParams,
) -> Vec<Action> {
    use crate::city::MoodState;
    use crate::events::check_event_origin;
    use crate::happiness::{
        IncreaseHappiness, available_happiness_actions, happiness_city_restriction, happiness_cost,
    };

    let action_types = available_happiness_actions(game, player_index);
    if action_types.is_empty() {
        return Vec::new();
    }
    let player = game.player(player_index);
    let mut out = Vec::new();

    for action_type in action_types {
        let restricted = happiness_city_restriction(player, &action_type);
        let eligible: Vec<_> = player
            .cities
            .iter()
            .filter(|c| {
                c.mood_state != MoodState::Happy && restricted.is_none_or(|r| r == c.position)
            })
            .collect();
        if eligible.is_empty() {
            continue;
        }

        // 1. Individual city happiness upgrades (both full-to-Happy and 1-step Angry->Neutral).
        for city in &eligible {
            let max_steps: u8 = if city.mood_state == MoodState::Angry {
                2
            } else {
                1
            };
            for steps in 1..=max_steps {
                let total_steps = steps * city.size() as u8;
                let info = happiness_cost(
                    player_index,
                    total_steps,
                    CostTrigger::NoModifiers,
                    &action_type,
                    game,
                    &check_event_origin(),
                );
                if let Some(pay) = smart_payment(&info.cost, &player.resources, player, ctx, params)
                {
                    out.push(Action::Playing(PlayingAction::IncreaseHappiness(
                        IncreaseHappiness::new(
                            vec![(city.position, steps)],
                            pay,
                            action_type.clone(),
                        ),
                    )));
                }
            }
        }

        // 1b. Hammurabi's Lawgiver: make Hammurabi's city Happy for 1 Culture token regardless of size!
        if let Some(law_pos) = crate::happiness::lawgiver_city(player)
            && eligible.iter().any(|c| c.position == law_pos)
            && let Some(city) = player.try_get_city(law_pos)
        {
            let steps: u8 = if city.mood_state == MoodState::Angry {
                2
            } else {
                1
            };
            if let Ok(info) = crate::happiness::happiness_cost_for_cities(
                game,
                player_index,
                &[(law_pos, steps)],
                true,
                CostTrigger::NoModifiers,
                &action_type,
                &check_event_origin(),
            ) && let Some(pay) =
                smart_payment(&info.cost, &player.resources, player, ctx, params)
            {
                let mut inc =
                    IncreaseHappiness::new(vec![(law_pos, steps)], pay, action_type.clone());
                inc.lawgiver = true;
                out.push(Action::Playing(PlayingAction::IncreaseHappiness(inc)));
            }
        }

        // 2. Cheapest-first multi-city bundle (makes the most cities Happy per Mood token!).
        let mut by_cost = eligible.clone();
        by_cost.sort_by_key(|c| {
            let steps = if c.mood_state == MoodState::Angry {
                2usize
            } else {
                1usize
            };
            (steps * c.size(), c.position)
        });
        let mut bundle: Vec<(Position, u8)> = Vec::new();
        let mut step_sum = 0u8;
        let mut best_pay: Option<ResourcePile> = None;
        for city in by_cost {
            let steps: u8 = if city.mood_state == MoodState::Angry {
                2
            } else {
                1
            };
            let next_sum = step_sum.saturating_add(steps * city.size() as u8);
            let info = happiness_cost(
                player_index,
                next_sum,
                CostTrigger::NoModifiers,
                &action_type,
                game,
                &check_event_origin(),
            );
            if let Some(pay) = smart_payment(&info.cost, &player.resources, player, ctx, params) {
                bundle.push((city.position, steps));
                step_sum = next_sum;
                best_pay = Some(pay);
            }
        }
        if bundle.len() >= 2
            && let Some(pay) = best_pay
        {
            out.push(Action::Playing(PlayingAction::IncreaseHappiness(
                IncreaseHappiness::new(bundle, pay, action_type.clone()),
            )));
        }
    }
    out
}

/// Emit legal `WonderCard` actions for any publicly available Wonder (`PermanentEffect::PublicWonderCard`).
fn public_wonder_candidates(game: &Game, player_index: usize) -> Vec<Action> {
    let mut out = Vec::new();
    for effect in &game.permanent_effects {
        if let crate::content::effects::PermanentEffect::PublicWonderCard(wonder) = effect
            && PlayingActionType::WonderCard(*wonder)
                .is_available(game, player_index)
                .is_ok()
        {
            out.push(Action::Playing(PlayingAction::WonderCard(*wonder)));
        }
    }
    out
}

/// Emit up to 4 top Cultural Influence candidates prioritizing leading human opponents
/// and high-impact buildings (Academy, Market, Observatory, Temple) with strong roll odds.
fn focused_influence_candidates(game: &Game, player_index: usize) -> Vec<Action> {
    use crate::city_pieces::Building;
    use crate::cultural_influence::{
        InfluenceCultureAttempt, available_influence_actions, available_influence_culture,
    };
    use crate::structure::Structure;

    let mut out = Vec::new();
    for action_type in available_influence_actions(game, player_index) {
        let mut ranked: Vec<_> = available_influence_culture(game, player_index, &action_type)
            .into_iter()
            .filter_map(|(s, info)| {
                let info = info.ok()?;
                let city = game.try_get_any_city(s.position)?;
                let owner = game.player(city.player_index);
                let human_bonus: i32 = if owner.is_human() && city.player_index != player_index {
                    40
                } else if city.player_index == player_index {
                    10
                } else {
                    0
                };
                let vp_bonus: i32 = (owner.victory_points(game) * 0.5) as i32;
                let bld_bonus: i32 = match s.structure {
                    Structure::Building(Building::Academy | Building::Market) => 12,
                    Structure::Building(Building::Observatory | Building::Temple) => 10,
                    Structure::Building(Building::Port) => 8,
                    Structure::Building(Building::Fortress) => 6,
                    _ => 4,
                };
                // `info.roll_boost` is a POSITIVE roll bonus (+1/+2 from Leaders/India/Arts),
                // `range_boost_cost` is the Culture token fee for distance, and `prevent_boost`
                // means an already-influenced city cannot spend Culture tokens to boost the roll!
                let roll_bonus: i32 = i32::from(info.roll_boost) * 18;
                let range_pen: i32 = i32::from(info.range_boost_cost.default.amount()) * 14;
                let prevent_pen: i32 = if info.prevent_boost { 24 } else { 0 };
                Some((
                    human_bonus + vp_bonus + bld_bonus + roll_bonus - range_pen - prevent_pen,
                    s,
                    info.starting_city_position,
                ))
            })
            .collect();
        ranked.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        for (_, structure, origin_pos) in ranked.into_iter().take(4) {
            let mut attempt = InfluenceCultureAttempt::new(structure, action_type.clone());
            attempt.starting_position = Some(origin_pos);
            out.push(Action::Playing(PlayingAction::InfluenceCultureAttempt(
                attempt,
            )));
        }
        // Persia `Zoroastrianism`: also emit legal enemy non-leader army unit conversions!
        let p = game.player(player_index);
        if p.has_special_advance(crate::special_advance::SpecialAdvance::Zoroastrianism) {
            let mut unit_added = 0usize;
            for enemy in &game.players {
                if enemy.index == player_index {
                    continue;
                }
                for u in &enemy.units {
                    if !u.is_army_unit() || u.unit_type.is_leader() {
                        continue;
                    }
                    let mut attempt = InfluenceCultureAttempt::new(
                        crate::content::persistent_events::SelectedStructure::new(
                            u.position,
                            Structure::CityCenter,
                        ),
                        action_type.clone(),
                    );
                    attempt.target_unit = Some(crate::cultural_influence::InfluenceUnit {
                        player: enemy.index,
                        unit: u.id,
                    });
                    if crate::cultural_influence::unit_influence_cost(
                        game,
                        player_index,
                        &attempt,
                        true,
                    )
                    .is_ok()
                    {
                        out.push(Action::Playing(PlayingAction::InfluenceCultureAttempt(
                            attempt,
                        )));
                        unit_added += 1;
                        if unit_added >= 2 {
                            break;
                        }
                    }
                }
                if unit_added >= 2 {
                    break;
                }
            }
        }
    }
    out
}

/// Generate smart movement actions:
/// - Individual Settlers (so they can move to city sites without dragging garrison troops)
/// - Individual Ships (for sea exploration)
/// - Full army stacks per tile (for cohesive attacks & city defense)
/// - Single infantry scout from multi-unit stacks when an adjacent tile is unexplored
pub(crate) fn movement_candidates(
    game: &Game,
    player_index: usize,
    ctx: &GameContextIR,
    params: &BotParams,
) -> Vec<Action> {
    // Inside `GameState::Movement`, the Move action point was already paid (so `actions_left`
    // may legitimately be 0!). Only check `PlayingActionType::MoveUnits.is_available` when
    // starting a brand-new Move action from `GameState::Playing`.
    match &game.state {
        GameState::Movement(ms) => {
            if ms.movement_actions_left == 0 {
                return Vec::new();
            }
        }
        GameState::Playing => {
            if PlayingActionType::MoveUnits
                .is_available(game, player_index)
                .is_err()
            {
                return Vec::new();
            }
        }
        _ => return Vec::new(),
    }
    let player = game.player(player_index);

    // Group non-transported units by tile position (BTreeMap keeps order 100% deterministic).
    let mut by_pos: BTreeMap<Position, Vec<u32>> = BTreeMap::new();
    let mut carried_by_pos: BTreeMap<Position, Vec<u32>> = BTreeMap::new();
    for u in &player.units {
        if u.is_transported() {
            carried_by_pos.entry(u.position).or_default().push(u.id);
        } else {
            by_pos.entry(u.position).or_default().push(u.id);
        }
    }

    let mut groups: Vec<(Position, Vec<u32>, bool)> = Vec::new();
    for (pos, ids) in by_pos {
        let mut settlers = Vec::new();
        let mut ships = Vec::new();
        let mut army = Vec::new();
        for id in ids {
            let u = player.get_unit(id);
            if u.is_settler() {
                settlers.push(id);
            } else if u.is_ship() {
                ships.push(id);
            } else {
                army.push(id);
            }
        }
        // Individual settlers (at most 1 per tile to avoid duplicate identical moves).
        if let Some(&s) = settlers.first() {
            groups.push((pos, vec![s], true));
            // Also allow guarded settler (1 settler + 1 army unit) if available.
            if let Some(&guard) = army.first() {
                groups.push((pos, vec![s, guard], true));
            }
        }
        // Full army stack, plus a single non-leader scout (preferring Infantry) if stack has 2+ units.
        if !army.is_empty() {
            if army.len() > 1
                && let Some(&scout) = army
                    .iter()
                    .filter(|&&id| !player.get_unit(id).is_leader())
                    .min_by_key(|&&id| match player.get_unit(id).unit_type {
                        UnitType::Infantry => 0,
                        UnitType::Cavalry => 1,
                        UnitType::Elephant => 2,
                        _ => 3,
                    })
            {
                // Single unit (captures undefended city / scouts while leaving rest of stack ready
                // to keep moving and capture another target in the SAME Move action!).
                groups.push((pos, vec![scout], true));
                // Leave-1-garrison / split-stack strike group when stack has 3+ units.
                if army.len() >= 3 {
                    let rest: Vec<u32> = army.iter().copied().filter(|&id| id != scout).collect();
                    groups.push((pos, rest, true));
                }
            }
            groups.push((pos, army, true));
        }
        // Individual ship(s) (including an empty/unmoved relay ship when another ship on the
        // same hex already holds passengers!) and full fleet.
        if !ships.is_empty() {
            if ships.len() > 1 {
                groups.push((pos, vec![ships[0]], false));
                if let Some(&relay_ship) = ships
                    .iter()
                    .skip(1)
                    .find(|&&sid| !player.units.iter().any(|u| u.carrier_id == Some(sid)))
                {
                    groups.push((pos, vec![relay_ship], false));
                }
            }
            groups.push((pos, ships, false));
        }
    }

    // Disembark candidates for units currently carried aboard Ships!
    for (pos, ids) in carried_by_pos {
        let mut settlers = Vec::new();
        let mut army = Vec::new();
        for id in ids {
            if player.get_unit(id).is_settler() {
                settlers.push(id);
            } else {
                army.push(id);
            }
        }
        if let Some(&s) = settlers.first() {
            groups.push((pos, vec![s], false));
            if let Some(&guard) = army.first() {
                groups.push((pos, vec![s, guard], false));
            }
        }
        if !army.is_empty() {
            groups.push((pos, army, false));
        }
    }

    // Collect friendly ships with spare cargo capacity so coastal land groups can Embark.
    let ship_cap = crate::unit::ship_capacity(player);
    let mut actions = Vec::new();
    for (pos, unit_ids, can_embark) in groups {
        let mut carriers: Vec<Option<u32>> = vec![None];
        if can_embark && game.map.is_land(pos) {
            let mut seen_sea_hex: Vec<Position> = Vec::new();
            for ship in player.units.iter().filter(|u| u.is_ship()) {
                if !pos.is_neighbor(ship.position) || seen_sea_hex.contains(&ship.position) {
                    continue;
                }
                let aboard = player
                    .units
                    .iter()
                    .filter(|u| u.carrier_id == Some(ship.id))
                    .count();
                if aboard + unit_ids.len() <= usize::from(ship_cap) {
                    seen_sea_hex.push(ship.position);
                    carriers.push(Some(ship.id));
                }
            }
        }
        // Ship-to-ship relay (`transport_units: Some(...)`): when an unmoved Ship shares a sea
        // hex with passengers carried by another Ship (e.g., an already-moved Ship!), generate
        // relay moves so units can hop from Ship A -> Ship B -> enemy coast in ONE Move action!
        let mut relay_cargo: Option<Vec<u32>> = None;
        if !can_embark && unit_ids.iter().all(|id| player.get_unit(*id).is_ship()) {
            let pool: Vec<u32> = player
                .units
                .iter()
                .filter(|u| u.is_transported() && u.position == pos)
                .map(|u| u.id)
                .collect();
            let own_cargo_count = pool
                .iter()
                .filter(|&&cid| {
                    player
                        .get_unit(cid)
                        .carrier_id
                        .is_some_and(|carrier| unit_ids.contains(&carrier))
                })
                .count();
            if pool.len() > own_cargo_count {
                let cap_depart = unit_ids.len() * usize::from(ship_cap);
                let staying_ships = player
                    .units
                    .iter()
                    .filter(|u| u.is_ship() && u.position == pos && !unit_ids.contains(&u.id))
                    .count();
                let cap_stay = staying_ships * usize::from(ship_cap);
                let take_count = pool.len().min(cap_depart);
                if pool.len().saturating_sub(take_count) <= cap_stay {
                    relay_cargo = Some(pool.into_iter().take(take_count).collect());
                }
            }
        }

        // Prevent infinite free-move ping-pong cycles (e.g. Roads / Longships oscillating A <-> B)
        // by forbidding any unit from revisiting a destination already visited in this Move streak.
        let mut recent_dests: Vec<Position> = Vec::new();
        let mut streak_moves = 0usize;
        if matches!(game.state, GameState::Movement(_))
            && let Some(turn) = game
                .log
                .last()
                .and_then(|a| a.rounds.last())
                .and_then(|r| r.turns.last())
        {
            for entry in turn.actions.iter().rev() {
                if entry.player != player_index {
                    break;
                }
                match &entry.action {
                    Action::Movement(MovementAction::Move(prev)) => {
                        streak_moves += 1;
                        if prev.units.iter().any(|id| unit_ids.contains(id)) {
                            recent_dests.push(prev.destination);
                            if let Some(from) = entry.items.iter().find_map(|item| {
                                if let crate::log::ActionLogEntry::Move(m) = &item.entry {
                                    Some(m.start)
                                } else {
                                    None
                                }
                            }) {
                                recent_dests.push(from);
                            }
                        }
                    }
                    _ => break,
                }
            }
        }
        if streak_moves >= 12 {
            continue;
        }

        for carrier in carriers {
            let Ok(routes) = possible_move_routes(player, game, &unit_ids, pos, carrier) else {
                continue;
            };
            for route in routes {
                if carrier.is_none()
                    && route.destination != pos
                    && recent_dests.contains(&route.destination)
                {
                    continue;
                }
                if let Some(pay) =
                    smart_payment(&route.cost, &player.resources, player, ctx, params)
                {
                    actions.push(Action::Movement(MovementAction::Move(MoveUnits::new(
                        unit_ids.clone(),
                        route.destination,
                        carrier,
                        pay.clone(),
                    ))));
                    if carrier.is_none()
                        && let Some(ref cargo) = relay_cargo
                    {
                        let mut relay_mv =
                            MoveUnits::new(unit_ids.clone(), route.destination, None, pay);
                        relay_mv.transport_units = Some(cargo.clone());
                        actions.push(Action::Movement(MovementAction::Move(relay_mv)));
                    }
                }
            }
        }
    }
    actions
}

#[allow(clippy::too_many_lines)]
fn response_candidates(
    event: &PersistentEventState,
    player: &Player,
    game: &Game,
    ctx: &GameContextIR,
    params: &BotParams,
) -> Vec<EventResponse> {
    let Some(handler) = event.player.handler.as_ref() else {
        return Vec::new();
    };
    match &handler.request {
        PersistentEventRequest::Payment(reqs) => {
            let mut candidates = Vec::new();
            // Candidate 1: pay every affordable request.
            let mut avail = player.resources.clone();
            let mut pay_all = Vec::with_capacity(reqs.len());
            let mut valid_all = true;
            for req in reqs {
                if let Some(pile) = smart_payment(&req.cost, &avail, player, ctx, params) {
                    avail -= pile.clone();
                    pay_all.push(pile);
                } else if req.optional {
                    pay_all.push(ResourcePile::empty());
                } else {
                    valid_all = false;
                    break;
                }
            }
            if valid_all {
                candidates.push(EventResponse::Payment(pay_all));
            }

            // Candidate 2: decline all optional payments (pay only mandatory).
            if reqs.iter().any(|r| r.optional) {
                let mut avail2 = player.resources.clone();
                let mut pay_min = Vec::with_capacity(reqs.len());
                let mut valid_min = true;
                for req in reqs {
                    if req.optional {
                        pay_min.push(ResourcePile::empty());
                    } else if let Some(pile) =
                        smart_payment(&req.cost, &avail2, player, ctx, params)
                    {
                        avail2 -= pile.clone();
                        pay_min.push(pile);
                    } else {
                        valid_min = false;
                        break;
                    }
                }
                if valid_min {
                    let resp = EventResponse::Payment(pay_min);
                    if !candidates.contains(&resp) {
                        candidates.push(resp);
                    }
                }
            }
            candidates
        }
        PersistentEventRequest::ResourceReward(r) => reward_candidates(r, player, ctx, params)
            .into_iter()
            .map(EventResponse::ResourceReward)
            .collect(),
        PersistentEventRequest::SelectAdvance(a) => a
            .choices
            .iter()
            .map(|c| EventResponse::SelectAdvance(*c))
            .collect(),
        PersistentEventRequest::SelectPlayer(p) => p
            .choices
            .iter()
            .map(|c| EventResponse::SelectPlayer(*c))
            .collect(),
        PersistentEventRequest::SelectPlayers(p) => bounded_multi(p, |_| true)
            .into_iter()
            .map(EventResponse::SelectPlayers)
            .collect(),
        PersistentEventRequest::SelectPositions(p) => bounded_multi(p, |_| true)
            .into_iter()
            .map(EventResponse::SelectPositions)
            .collect(),
        PersistentEventRequest::SelectCaptives(r) => {
            let mut out = Vec::new();
            let max_take = (*r.needed.end() as usize).min(r.choices.len());
            let min_take = (*r.needed.start() as usize).min(r.choices.len());
            out.push(EventResponse::SelectCaptives(
                r.choices.iter().take(max_take).cloned().collect(),
            ));
            if min_take != max_take {
                out.push(EventResponse::SelectCaptives(
                    r.choices.iter().take(min_take).cloned().collect(),
                ));
            }
            out
        }
        PersistentEventRequest::SelectUnitType(t) => t
            .choices
            .iter()
            .map(|c| EventResponse::SelectUnitType(*c))
            .collect(),
        PersistentEventRequest::SelectUnits(r) => bounded_multi(&r.request, |u| {
            validate_units_selection(u, game, player).is_ok()
        })
        .into_iter()
        .map(EventResponse::SelectUnits)
        .collect(),
        PersistentEventRequest::SelectStructures(r) => bounded_multi(r, |s| {
            let mut sorted = s.to_vec();
            sorted.sort();
            is_selected_structures_valid(game, &sorted)
        })
        .into_iter()
        .map(|mut s| {
            s.sort();
            EventResponse::SelectStructures(s)
        })
        .collect(),
        PersistentEventRequest::SelectHandCards(r) => {
            bounded_multi(r, |v| validate_card_selection(v, game).is_ok())
                .into_iter()
                .map(EventResponse::SelectHandCards)
                .collect()
        }
        PersistentEventRequest::BoolRequest(_) => {
            vec![EventResponse::Bool(false), EventResponse::Bool(true)]
        }
        PersistentEventRequest::ChangeGovernment => change_government_candidates(player, game),
        PersistentEventRequest::ExploreResolution => {
            if let PersistentEventType::ExploreResolution(explore) = &event.event_type {
                let base = explore.block.position.rotation;
                vec![
                    EventResponse::ExploreResolution(base),
                    EventResponse::ExploreResolution((base + 3) % 6),
                ]
            } else {
                vec![
                    EventResponse::ExploreResolution(0),
                    EventResponse::ExploreResolution(3),
                ]
            }
        }
    }
}

/// Generate smart resource reward piles that respect `reward.payment_options`
/// while avoiding storage overflow and favoring scarce resources.
fn reward_candidates(
    req: &crate::content::persistent_events::ResourceRewardRequest,
    player: &Player,
    ctx: &GameContextIR,
    params: &BotParams,
) -> Vec<ResourcePile> {
    let opts = &req.reward.payment_options;
    let mut out = vec![opts.default.clone()];
    let total = opts.default.amount();
    if total == 0 || opts.conversions.is_empty() {
        return out;
    }

    // Try pure single-resource piles for each resource type allowed by conversions,
    // plus a greedy scarcity-maximizing mix.
    let mut ranked_types = ResourceType::all();
    ranked_types.sort_by(|a, b| {
        let va = params.resource_weight(*a) * ctx.resource_need.get(a).copied().unwrap_or(1.0);
        let vb = params.resource_weight(*b) * ctx.resource_need.get(b).copied().unwrap_or(1.0);
        vb.total_cmp(&va)
    });

    for r in &ranked_types {
        let mut pile = ResourcePile::empty();
        *pile.get_mut(r) = total;
        if opts.is_valid_payment(&pile) && !out.contains(&pile) {
            out.push(pile);
        }
    }

    // Greedy fill prioritizing scarce resources with remaining storage headroom.
    let mut greedy = ResourcePile::empty();
    let mut remaining = total;
    for r in &ranked_types {
        if remaining == 0 {
            break;
        }
        let headroom = match r {
            ResourceType::MoodTokens | ResourceType::CultureTokens | ResourceType::Captives => {
                remaining
            }
            _ => player
                .resource_limit
                .get(r)
                .saturating_sub(player.resources.get(r)),
        };
        if headroom == 0 {
            continue;
        }
        let mut test = greedy.clone();
        let take = remaining.min(headroom);
        *test.get_mut(r) += take;
        // Check whether adding `take` of `r` can still be completed validly by testing when full.
        if take == remaining {
            if opts.is_valid_payment(&test) {
                greedy = test;
                remaining = 0;
            }
        } else {
            // Try filling remainder with default-like single resource to see if `r` is accepted.
            let mut probe = ResourcePile::empty();
            *probe.get_mut(r) = total;
            if opts.is_valid_payment(&probe) {
                greedy = test;
                remaining -= take;
            }
        }
    }
    if remaining == 0 && opts.is_valid_payment(&greedy) && !out.contains(&greedy) {
        out.push(greedy);
    }

    // Keep top candidates by value to stay fast.
    out.sort_by(|a, b| value_resources(b, ctx, params).total_cmp(&value_resources(a, ctx, params)));
    out.truncate(8);
    out
}

fn change_government_candidates(p: &Player, game: &Game) -> Vec<EventResponse> {
    let needed_extra = government_advances(p, game).len().saturating_sub(1);
    game.cache
        .get_governments()
        .iter()
        .filter(|g| {
            p.can_advance_ignore_contradicting(g.advances[0].advance, game)
                && g.advances.len() > needed_extra
        })
        .map(|g| {
            let advances = g
                .advances
                .iter()
                .skip(1)
                .take(needed_extra)
                .map(|a| a.advance)
                .collect();
            EventResponse::ChangeGovernmentType(ChangeGovernment::new(g.name.clone(), advances))
        })
        .collect()
}

/// Bounded multi-select candidate generator.
///
/// For small choice sets (`<= 7` items), enumerates valid combinations up to
/// `MAX_MULTI_CANDIDATES`. For larger choice sets, generates empty/min/max,
/// singletons, prefix/suffix slices, and bounded combinations without `2^N` blowup.
fn bounded_multi<T: Clone + PartialEq>(
    r: &MultiRequest<T>,
    validator: impl Fn(&[T]) -> bool,
) -> Vec<Vec<T>> {
    let min_k = *r.needed.start() as usize;
    let max_k = (*r.needed.end() as usize).min(r.choices.len());
    let mut results: Vec<Vec<T>> = Vec::new();
    let mut push_if_valid = |cand: Vec<T>| -> bool {
        if results.len() < MAX_MULTI_CANDIDATES
            && r.needed.contains(&(cand.len() as u8))
            && validator(&cand)
            && !results.contains(&cand)
        {
            results.push(cand);
        }
        results.len() >= MAX_MULTI_CANDIDATES
    };

    if r.choices.len() <= 7 {
        for k in min_k..=max_k {
            for combo in r.choices.iter().cloned().combinations(k) {
                if push_if_valid(combo) {
                    return results;
                }
            }
        }
        return results;
    }

    // Large choice set: include min-size (e.g. empty), max-size, singletons, and bounded k-subsets.
    if min_k == 0 {
        push_if_valid(Vec::new());
    }
    if max_k == r.choices.len() {
        push_if_valid(r.choices.clone());
    }
    for k in [min_k, max_k, 1, 2] {
        if k < min_k || k > max_k {
            continue;
        }
        for combo in r.choices.iter().cloned().combinations(k).take(16) {
            push_if_valid(combo);
        }
        // Also try reverse order (helps pick weakest/strongest depending on order).
        for combo in r.choices.iter().rev().cloned().combinations(k).take(8) {
            push_if_valid(combo);
        }
    }
    results
}
