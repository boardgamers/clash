use crate::action::Action;
use crate::ai_actions::{self, AiActions};
use crate::bot::ir::{GameContextIR, value_resources};
use crate::bot::params::BotParams;
use crate::card::validate_card_selection;
use crate::content::persistent_events::{
    EventResponse, MultiRequest, PersistentEventRequest, PersistentEventState, PersistentEventType,
    is_selected_structures_valid,
};
use crate::game::{Game, GameState};
use crate::movement::{MoveUnits, MovementAction, possible_move_routes};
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
            let mut ai = AiActions::new();
            let mut actions = movement_candidates(&mut ai, game, player_index);
            actions.push(Action::Movement(MovementAction::Stop));
            actions
        }
        GameState::Playing => {
            let mut ai = AiActions::new();
            let mut actions: Vec<Action> = ai
                .get_available_actions(game)
                .into_iter()
                .flat_map(|(_, group)| group)
                .collect();

            // Add single-unit & leader recruit candidates (AiActions only generates max-stack recruits),
            // skipping duplicates already produced by AiActions so beam slots aren't wasted.
            for recruit in focused_recruit_candidates(&mut ai, game, player_index) {
                if !actions.contains(&recruit) {
                    actions.push(recruit);
                }
            }

            // Add smart movement candidates (individual Settlers, Ships, and Army stacks).
            actions.extend(movement_candidates(&mut ai, game, player_index));

            actions.push(Action::Playing(PlayingAction::EndTurn));
            actions
        }
        GameState::Finished => Vec::new(),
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

fn focused_recruit_candidates(ai: &mut AiActions, game: &Game, player_index: usize) -> Vec<Action> {
    if PlayingActionType::Recruit
        .is_available(game, player_index)
        .is_err()
    {
        return Vec::new();
    }
    let player = game.player(player_index);
    let mut out = Vec::new();

    for city in &player.cities {
        if !city.can_activate() {
            continue;
        }
        let mut combos: Vec<Units> = Vec::new();
        for unit_type in [
            UnitType::Settler,
            UnitType::Infantry,
            UnitType::Cavalry,
            UnitType::Elephant,
            UnitType::Ship,
        ] {
            let mut single = Units::empty();
            single += &unit_type;
            combos.push(single);
        }
        // Multi-unit batch recruits (2 Infantry, Infantry+Cavalry, Settler+Infantry, Leader+Infantry)
        // so cities with capacity >= 2 can efficiently recruit multiple units in one action!
        let cap = city.mood_modified_size(player);
        if cap >= 2 {
            let mut two_inf = Units::empty();
            two_inf += &UnitType::Infantry;
            two_inf += &UnitType::Infantry;
            combos.push(two_inf);

            let mut inf_cav = Units::empty();
            inf_cav += &UnitType::Infantry;
            inf_cav += &UnitType::Cavalry;
            combos.push(inf_cav);

            let mut set_inf = Units::empty();
            set_inf += &UnitType::Settler;
            set_inf += &UnitType::Infantry;
            combos.push(set_inf);

            if city.pieces.port.is_some() {
                let mut two_ships = Units::empty();
                two_ships += &UnitType::Ship;
                two_ships += &UnitType::Ship;
                combos.push(two_ships);
            }
        }
        // 3-unit batch recruits for size-3+ / Happy size-2+ cities (matches human ~3 units/Recruit!).
        if cap >= 3 {
            let mut three_inf = Units::empty();
            three_inf += &UnitType::Infantry;
            three_inf += &UnitType::Infantry;
            three_inf += &UnitType::Infantry;
            combos.push(three_inf);

            let mut two_inf_cav = Units::empty();
            two_inf_cav += &UnitType::Infantry;
            two_inf_cav += &UnitType::Infantry;
            two_inf_cav += &UnitType::Cavalry;
            combos.push(two_inf_cav);

            let mut inf_two_cav = Units::empty();
            inf_two_cav += &UnitType::Infantry;
            inf_two_cav += &UnitType::Cavalry;
            inf_two_cav += &UnitType::Cavalry;
            combos.push(inf_two_cav);

            let mut set_two_inf = Units::empty();
            set_two_inf += &UnitType::Settler;
            set_two_inf += &UnitType::Infantry;
            set_two_inf += &UnitType::Infantry;
            combos.push(set_two_inf);
        }
        if let Some(leader) = player.available_leaders.first() {
            let mut single_leader = Units::empty();
            single_leader += &UnitType::Leader(*leader);
            combos.push(single_leader);
            if cap >= 2 {
                let mut leader_guard = Units::empty();
                leader_guard += &UnitType::Leader(*leader);
                leader_guard += &UnitType::Infantry;
                combos.push(leader_guard);
            }
            if cap >= 3 {
                let mut leader_army = Units::empty();
                leader_army += &UnitType::Leader(*leader);
                leader_army += &UnitType::Infantry;
                leader_army += &UnitType::Infantry;
                combos.push(leader_army);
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
            let Some(pay) = ai_actions::try_payment(ai, &cost_info.cost, player) else {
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

/// Generate smart movement actions:
/// - Individual Settlers (so they can move to city sites without dragging garrison troops)
/// - Individual Ships (for sea exploration)
/// - Full army stacks per tile (for cohesive attacks & city defense)
/// - Single infantry scout from multi-unit stacks when an adjacent tile is unexplored
fn movement_candidates(ai: &mut AiActions, game: &Game, player_index: usize) -> Vec<Action> {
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
                groups.push((pos, vec![scout], true));
            }
            groups.push((pos, army, true));
        }
        // Individual ship and full fleet.
        if !ships.is_empty() {
            if ships.len() > 1 {
                groups.push((pos, vec![ships[0]], false));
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
        for carrier in carriers {
            let Ok(routes) = possible_move_routes(player, game, &unit_ids, pos, carrier) else {
                continue;
            };
            for route in routes {
                if let Some(pay) = ai_actions::try_payment(ai, &route.cost, player) {
                    actions.push(Action::Movement(MovementAction::Move(MoveUnits::new(
                        unit_ids.clone(),
                        route.destination,
                        carrier,
                        pay,
                    ))));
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
                if let Some(pile) = req.cost.first_valid_payment(&avail) {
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
                    } else if let Some(pile) = req.cost.first_valid_payment(&avail2) {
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
