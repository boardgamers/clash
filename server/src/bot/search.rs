use crate::action::{self, Action};
use crate::bot::eval::evaluate_state;
use crate::bot::ir::{ActionKindIR, GameContextIR, analyze_game, extract_ir, score_action};
use crate::bot::params::BotParams;
use crate::bot::{EvaluatedAction, candidates};
use crate::content::persistent_events::PersistentEventType;
use crate::game::{Game, GameContext, GameState};
use crate::map::{Block, Terrain};
use crate::movement::MovementAction;
use crate::playing_actions::PlayingAction;

/// Neutral deterministic RNG seed used inside lookahead rollouts so the bot
/// can NEVER peek at upcoming live dice rolls or hidden card draws.
const SIM_RNG_SEED: u128 = 0x5EED_B075_0000_0001;

/// Representative public region archetypes used to compute expected value `E[V]`
/// for exploration moves without ever inspecting hidden `unexplored_blocks` terrain.
fn explore_archetypes() -> [(f64, [Terrain; 4]); 3] {
    [
        // Fertile / food-rich region
        (
            0.35,
            [
                Terrain::Fertile,
                Terrain::Forest,
                Terrain::Fertile,
                Terrain::Mountain,
            ],
        ),
        // Balanced Wood/Ore + Coast region
        (
            0.40,
            [
                Terrain::Forest,
                Terrain::Mountain,
                Terrain::Fertile,
                Terrain::Water,
            ],
        ),
        // Sparse / Water-Barren region
        (
            0.25,
            [
                Terrain::Barren,
                Terrain::Water,
                Terrain::Forest,
                Terrain::Barren,
            ],
        ),
    ]
}

struct SearchBudget {
    nodes_remaining: usize,
}

impl SearchBudget {
    fn new(max_nodes: usize) -> Self {
        Self {
            nodes_remaining: max_nodes,
        }
    }

    fn take(&mut self) -> bool {
        if self.nodes_remaining == 0 {
            return false;
        }
        self.nodes_remaining -= 1;
        true
    }
}

/// Score root candidates using bounded within-turn beam search over `evaluate_state`.
///
/// Returns the candidates sorted best-first with updated lookahead scores.
/// Falls back cleanly to the 1-ply IR ranking when `lookahead_depth == 0`,
/// inside event responses, or during civilization setup.
#[must_use]
pub fn rank_with_lookahead(
    game: &Game,
    player_index: usize,
    base_ranked: Vec<EvaluatedAction>,
    params: &BotParams,
) -> Vec<EvaluatedAction> {
    if params.lookahead_depth == 0
        || params.lookahead_beam_width == 0
        || !game.events.is_empty()
        || !matches!(game.state, GameState::Playing | GameState::Movement(_))
        || base_ranked.len() <= 1
    {
        return base_ranked;
    }

    let base_val = evaluate_state(game, player_index, params);
    // Strip replay history once at the search root so inner `game.clone()` probes never copy it.
    let mut search_root = game.clone();
    search_root.board_history = crate::board_history::BoardHistory::default();

    // When a neural value network is active, run a fast 1-step NN screening pass across ALL
    // affordable Advances (plus Gold/Idea payment variants & top plays of every action kind)
    // so heuristic `ir.rs` never prunes away strategic NN choices like Philosophy/Math/Science
    // or direct Gold-bought military advances before the NN even sees them!
    let nn_blend = crate::bot::eval::active_value_net_blend();
    let root_beam = if nn_blend >= 0.35 && matches!(game.state, GameState::Playing) {
        nn_select_root_beam(
            &search_root,
            player_index,
            &base_ranked,
            params.lookahead_beam_width,
            params,
            base_val,
        )
    } else {
        select_diverse_beam(
            game,
            player_index,
            &base_ranked,
            params.lookahead_beam_width,
        )
    };

    // Give every root candidate its own fair node budget so an early root branch
    // (e.g. an exploration move with 3 archetypes) can never starve later branches
    // like `Recruit(Settler)` or `Advance(Sanitation)` out of deeper lookahead!
    let per_branch_nodes = (params.lookahead_max_nodes / root_beam.len().max(1)).max(9);
    // Scale down heuristic IR shaping smoothly as NN blend rises so high-blend NNs have true agency.
    let ir_blend = params.lookahead_ir_blend * (1.0 - nn_blend * 0.85);

    let mut scored: Vec<EvaluatedAction> = Vec::with_capacity(root_beam.len());
    for cand in root_beam {
        let mut branch_budget = SearchBudget::new(per_branch_nodes);
        if let Some(ev) = evaluate_action_branch(
            &search_root,
            player_index,
            &cand,
            params.lookahead_depth,
            3,
            params,
            &mut branch_budget,
            base_val,
        ) {
            let blended = ev + cand.score * ir_blend;
            scored.push(EvaluatedAction {
                action: cand.action,
                ir: cand.ir,
                score: blended,
            });
        }
    }

    if scored.is_empty() {
        return base_ranked;
    }

    scored.sort_by(|a, b| b.score.total_cmp(&a.score));

    // Fast 1-ply opponent counter-move threat probe on the top 4 root candidates when this
    // action finishes (or is about to finish) our turn and a human rival is within strike range!
    if search_root.actions_left <= 1 && opponent_can_strike(&search_root, player_index) {
        for cand in scored.iter_mut().take(4) {
            let penalty = opponent_counter_threat(&search_root, player_index, &cand.action, params);
            cand.score += penalty;
        }
        scored.sort_by(|a, b| b.score.total_cmp(&a.score));
    }

    scored
}

/// Fast 1-step NN screening across all distinct affordable Advances (plus key payment variants
/// and top candidates of every other `ActionKindIR`, capped at 36 probes) so the NN itself
/// selects which strategic branches enter the deeper multi-ply lookahead beam.
fn nn_select_root_beam(
    search_root: &Game,
    player_index: usize,
    ranked: &[EvaluatedAction],
    width: usize,
    params: &BotParams,
    base_val: f64,
) -> Vec<EvaluatedAction> {
    if ranked.len() <= width {
        return ranked.to_vec();
    }

    // Build an un-biased screening pool: ALL distinct Advances (up to 22, including Gold variants),
    // any legal WonderCard, plus top split-stack/Roads Move, Recruit, Construct & economy plays!
    let mut pool_indices: Vec<usize> = Vec::with_capacity(44);
    let mut seen_advances: Vec<(crate::advance::Advance, bool)> = Vec::new();
    let mut kind_counts: std::collections::HashMap<ActionKindIR, usize> =
        std::collections::HashMap::new();

    // Always include any legal WonderCard first so Wonders are never starved out of the beam!
    for (idx, item) in ranked.iter().enumerate() {
        if item.ir.kind == ActionKindIR::WonderCard {
            pool_indices.push(idx);
            *kind_counts.entry(ActionKindIR::WonderCard).or_insert(0) += 1;
        }
    }

    for (idx, item) in ranked.iter().enumerate() {
        if pool_indices.len() >= 44 {
            break;
        }
        if pool_indices.contains(&idx) {
            continue;
        }
        if let Action::Playing(PlayingAction::Advance(adv)) = &item.action {
            let key = (adv.advance, adv.payment.gold > 0);
            if !seen_advances.contains(&key) && seen_advances.len() < 22 {
                seen_advances.push(key);
                pool_indices.push(idx);
            }
            continue;
        }
        if matches!(
            item.ir.kind,
            ActionKindIR::EndTurn | ActionKindIR::StopMovement
        ) {
            continue;
        }
        let cap = match item.ir.kind {
            ActionKindIR::Move => 6,
            ActionKindIR::Recruit | ActionKindIR::Construct => 4,
            ActionKindIR::Collect | ActionKindIR::ActionCard | ActionKindIR::Happiness => 3,
            _ => 2,
        };
        let c = kind_counts.entry(item.ir.kind).or_insert(0);
        if *c < cap {
            *c += 1;
            pool_indices.push(idx);
        }
    }

    // Score each pooled candidate with a single fast 1-step `evaluate_state` probe!
    let mut screened: Vec<(usize, f64)> = Vec::with_capacity(pool_indices.len());
    for idx in pool_indices {
        let item = &ranked[idx];
        // Skip full combat/explore/influence multi-outcome rolls during cheap 1-step screen:
        // keep their heuristic anchor + let full lookahead evaluate them properly if selected!
        if is_explore_move(search_root, &item.action)
            || matches!(
                item.action,
                Action::Playing(PlayingAction::InfluenceCultureAttempt(_))
            )
        {
            screened.push((idx, base_val + item.score * 0.45));
            continue;
        }
        let mut probe = sanitized_probe(search_root);
        if action::execute_without_undo(&mut probe, item.action.clone(), player_index).is_err() {
            continue;
        }
        if !probe.events.is_empty() && !is_combat_event(&probe) && !is_incident_event(&probe) {
            resolve_self_responses(&mut probe, player_index, params);
        }
        let v = if is_combat_event(&probe) {
            base_val + item.score * 0.55
        } else {
            evaluate_state(&probe, player_index, params)
        };
        screened.push((idx, v));
    }

    if screened.is_empty() {
        return select_diverse_beam(search_root, player_index, ranked, width);
    }

    screened.sort_by(|a, b| b.1.total_cmp(&a.1));

    // Build final lookahead beam: top 1 per distinct ActionKindIR from NN-screened order,
    // guaranteed top 3 NN-ranked Advances (so Philosophy/Math/Tactics/Gold-Advance all get
    // multi-ply evaluation!), plus remaining highest NN-screened candidates up to `width`!
    let mut picked: Vec<usize> = Vec::with_capacity(width);
    let mut seen_kinds: Vec<ActionKindIR> = Vec::new();
    let mut adv_picked = 0usize;

    for &(idx, _) in &screened {
        if picked.len() >= width {
            break;
        }
        let kind = ranked[idx].ir.kind;
        if kind == ActionKindIR::Advance {
            if adv_picked < 3 && !picked.contains(&idx) {
                adv_picked += 1;
                if !seen_kinds.contains(&kind) {
                    seen_kinds.push(kind);
                }
                picked.push(idx);
            }
        } else if !seen_kinds.contains(&kind) {
            seen_kinds.push(kind);
            picked.push(idx);
        }
    }
    for &(idx, _) in &screened {
        if picked.len() >= width {
            break;
        }
        if !picked.contains(&idx) {
            picked.push(idx);
        }
    }

    picked.into_iter().map(|i| ranked[i].clone()).collect()
}

/// Fast pre-check: can any rival human player plausibly strike one of our cities or exposed
/// armies on their upcoming turn (distance <= 3 land/sea or Navigation + Ships + coastal city)?
fn opponent_can_strike(game: &Game, player_index: usize) -> bool {
    let own = game.player(player_index);
    if own.cities.is_empty() {
        return false;
    }
    let has_coastal_city = own.cities.iter().any(|c| {
        c.position
            .neighbors()
            .into_iter()
            .any(|n| game.map.is_sea(n))
    });
    for other in &game.players {
        if other.index == player_index
            || !other.is_human()
            || crate::bot::ir::are_teammates(game, player_index, other.index)
        {
            continue;
        }
        let has_tactics = other.has_advance(crate::advance::Advance::Tactics);
        let has_nav = other.has_advance(crate::advance::Advance::Navigation);
        for u in &other.units {
            if u.is_ship() && has_coastal_city {
                if has_nav {
                    return true;
                }
                if own
                    .cities
                    .iter()
                    .any(|c| c.position.distance(u.position) <= 3)
                {
                    return true;
                }
            }
            if has_tactics && u.unit_type.is_army_unit() {
                if own
                    .cities
                    .iter()
                    .any(|c| c.position.distance(u.position) <= 3)
                    || own.units.iter().any(|ou| {
                        ou.unit_type.is_army_unit() && ou.position.distance(u.position) <= 2
                    })
                {
                    return true;
                }
            }
        }
    }
    false
}

/// Fast 1-ply opponent counter-move threat probe: simulate `action` (plus `EndTurn` so it is the
/// next human rival's turn), then evaluate that rival's sharpest hostile reply against our cities
/// or exposed armies! Returns a non-positive penalty `<= 0.0`.
fn opponent_counter_threat(
    search_root: &Game,
    player_index: usize,
    action: &Action,
    params: &BotParams,
) -> f64 {
    let mut after_ours = sanitized_probe(search_root);
    if matches!(action, Action::Playing(PlayingAction::EndTurn)) {
        if action::execute_without_undo(&mut after_ours, action.clone(), player_index).is_err() {
            return 0.0;
        }
    } else {
        if action::execute_without_undo(&mut after_ours, action.clone(), player_index).is_err() {
            return 0.0;
        }
        if !after_ours.events.is_empty()
            && !is_combat_event(&after_ours)
            && !is_incident_event(&after_ours)
        {
            resolve_self_responses(&mut after_ours, player_index, params);
        }
        if !after_ours.events.is_empty() || matches!(after_ours.state, GameState::Finished) {
            return 0.0;
        }
        if matches!(after_ours.state, GameState::Movement(_))
            && action::execute_without_undo(
                &mut after_ours,
                Action::Movement(MovementAction::Stop),
                player_index,
            )
            .is_err()
        {
            return 0.0;
        }
        if after_ours.current_player_index == player_index
            && matches!(after_ours.state, GameState::Playing)
            && after_ours.actions_left == 0
            && action::execute_without_undo(
                &mut after_ours,
                Action::Playing(PlayingAction::EndTurn),
                player_index,
            )
            .is_err()
        {
            return 0.0;
        }
    }

    if !after_ours.events.is_empty()
        || !matches!(after_ours.state, GameState::Playing)
        || after_ours.current_player_index == player_index
    {
        return 0.0;
    }
    let opp = after_ours.current_player_index;
    if !after_ours.player(opp).is_human()
        || crate::bot::ir::are_teammates(&after_ours, player_index, opp)
    {
        return 0.0;
    }

    let own = after_ours.player(player_index);
    let own_targets: Vec<crate::position::Position> = own
        .cities
        .iter()
        .map(|c| c.position)
        .chain(
            own.units
                .iter()
                .filter(|u| u.unit_type.is_army_unit() && !u.is_transported())
                .map(|u| u.position),
        )
        .collect();
    if own_targets.is_empty() {
        return 0.0;
    }

    let baseline = evaluate_state(&after_ours, player_index, params);
    let opp_ctx = analyze_game(&after_ours, opp, params);
    let opp_moves = candidates::movement_candidates(&after_ours, opp, &opp_ctx, params);

    // Filter to direct hostile moves targeting our cities/armies (capped at 6 highest-threat moves).
    let mut hostile: Vec<Action> = opp_moves
        .into_iter()
        .filter(|a| {
            matches!(
                a,
                Action::Movement(MovementAction::Move(mv)) if own_targets.contains(&mv.destination)
            )
        })
        .take(6)
        .collect();

    // Also probe 1-step amphibious raid: if opponent has embarked army units on a Ship that can
    // sail directly next to an undefended coastal city of ours, estimate the instant city-loss!
    let mut worst_drop: f64 = 0.0;
    let opp_player = after_ours.player(opp);
    let opp_has_embarked = opp_player
        .units
        .iter()
        .any(|u| u.is_transported() && u.unit_type.is_army_unit());
    let opp_nav = opp_player.has_advance(crate::advance::Advance::Navigation);
    if opp_has_embarked {
        for city in &after_ours.player(player_index).cities {
            let undefended = city.pieces.fortress.is_none()
                && !after_ours
                    .player(player_index)
                    .units
                    .iter()
                    .any(|u| u.position == city.position && u.unit_type.is_army_unit());
            if !undefended {
                continue;
            }
            let reachable = city.position.neighbors().into_iter().any(|sea| {
                after_ours.map.is_sea(sea)
                    && (opp_nav
                        || opp_player
                            .units
                            .iter()
                            .any(|s| s.is_ship() && s.position.distance(sea) <= 2))
            });
            if reachable {
                // Losing an undefended coastal city to an embarked raid next turn is catastrophic!
                worst_drop = worst_drop.min(-18.0 - (city.size() as f64) * 5.0);
            }
        }
    }

    for mv in hostile.drain(..) {
        let mut probe = sanitized_probe(&after_ours);
        if action::execute_without_undo(&mut probe, mv.clone(), opp).is_err() {
            continue;
        }
        if is_combat_event(&probe) {
            // Evaluate expected combat outcome using exact Monte Carlo odds (no single-roll noise!).
            if let Action::Movement(MovementAction::Move(ref m)) = mv
                && let Some(odds) =
                    crate::web_view::combat_estimate::quick_attack_odds(&after_ours, opp, &mv, 8)
            {
                let own_city = after_ours.player(player_index).try_get_city(m.destination);
                let own_leader_here =
                    after_ours.player(player_index).units.iter().any(|u| {
                        u.position == m.destination && !u.is_transported() && u.is_leader()
                    });
                // Opponent only initiates the attack if it's favorable for THEM (`win_prob >= 0.45`).
                if odds.win_prob >= 0.45 {
                    let city_loss = own_city.map_or(0.0, |c| 14.0 + (c.size() as f64) * 4.5);
                    let expected_pain = odds.win_prob * city_loss
                        + odds.expected_enemy_losses * 3.8
                        + if own_leader_here {
                            odds.win_prob * 14.0
                        } else {
                            0.0
                        };
                    worst_drop = worst_drop.min(-expected_pain);
                }
            }
        } else {
            // Uncontested capture (empty city or undefended Settler)!
            if !probe.events.is_empty() && !is_incident_event(&probe) {
                resolve_self_responses(&mut probe, opp, params);
            }
            let after_val = evaluate_state(&probe, player_index, params);
            worst_drop = worst_drop.min(after_val - baseline);
        }
    }

    worst_drop * 0.55
}

/// Select up to `width` candidates preserving diversity across `ActionKindIR`
/// (so `Sanitation`, `Recruit(Settler)`, `Move`, `Collect`, `Construct`,
/// `Happiness`, `CustomAction`, etc. all enter the lookahead beam!).
fn select_diverse_beam(
    game: &Game,
    player_index: usize,
    ranked: &[EvaluatedAction],
    width: usize,
) -> Vec<EvaluatedAction> {
    if ranked.len() <= width {
        return ranked.to_vec();
    }

    let mut picked: Vec<usize> = Vec::with_capacity(width);
    let mut seen_kinds: Vec<ActionKindIR> = Vec::new();

    // Pass 1: pick the highest-scoring non-pass candidate from each distinct ActionKindIR.
    for (idx, item) in ranked.iter().enumerate() {
        if picked.len() >= width {
            break;
        }
        if matches!(
            item.ir.kind,
            ActionKindIR::EndTurn | ActionKindIR::StopMovement
        ) {
            continue;
        }
        if !seen_kinds.contains(&item.ir.kind) {
            seen_kinds.push(item.ir.kind);
            picked.push(idx);
        }
    }

    // Pass 2: ensure key multi-step engine openers enter the beam:
    // - `Advance::Sanitation` (1-mood Settlers)
    // - `Recruit(Settler)` (batch-moving Settlers)
    // - Top Culture-granting Advance (e.g. `Writing`) when holding a Culture-costed Action Card
    //   like "Advance" with 0 Culture tokens!
    let player = game.player(player_index);
    let wants_culture_advance = player.resources.culture_tokens == 0
        && player.action_cards.iter().any(|id| {
            matches!(
                &game.cache.get_action_card(*id).civil_card.action_type.cost,
                crate::action_cost::ActionResourceCost::Resources(p) if p.culture_tokens > 0
            )
        });
    let mut added_culture_advance = false;
    if picked.len() < width {
        for (idx, item) in ranked.iter().enumerate() {
            if picked.len() >= width {
                break;
            }
            if picked.contains(&idx) {
                continue;
            }
            let is_culture_adv = wants_culture_advance
                && !added_culture_advance
                && matches!(
                    &item.action,
                    Action::Playing(PlayingAction::Advance(a))
                        if matches!(
                            game.cache.get_advance(a.advance).bonus,
                            Some(crate::advance::Bonus::CultureToken)
                        )
                );
            let is_multi_recruit = matches!(
                &item.action,
                Action::Playing(PlayingAction::Recruit(r))
                    if r.units.amount() >= 2 && r.units.settlers == 0
            );
            let is_strategic_opener = is_culture_adv
                || is_multi_recruit
                || matches!(
                    &item.action,
                    Action::Playing(PlayingAction::Advance(a))
                        if a.advance == crate::advance::Advance::Sanitation
                )
                || matches!(
                    &item.action,
                    Action::Playing(PlayingAction::Recruit(r)) if r.units.settlers > 0
                );
            if is_strategic_opener {
                if is_culture_adv {
                    added_culture_advance = true;
                }
                picked.push(idx);
            }
        }
    }

    // Pass 2b: ALWAYS include `StopMovement` inside an active Move (so lookahead can stop
    // cleanly and follow up with FoundCity / Collect on the next ply!), and include `EndTurn`
    // as a baseline if room remains.
    for (idx, item) in ranked.iter().enumerate() {
        if item.ir.kind == ActionKindIR::StopMovement && !picked.contains(&idx) {
            if picked.len() >= width && !picked.is_empty() {
                picked.pop();
            }
            picked.push(idx);
            break;
        }
    }
    if picked.len() < width {
        for (idx, item) in ranked.iter().enumerate() {
            if picked.len() >= width {
                break;
            }
            if !picked.contains(&idx) && item.ir.kind == ActionKindIR::EndTurn {
                picked.push(idx);
            }
        }
    }

    // Pass 3: fill remaining slots with top overall IR-ranked candidates.
    for idx in 0..ranked.len() {
        if picked.len() >= width {
            break;
        }
        if !picked.contains(&idx) {
            picked.push(idx);
        }
    }

    picked.into_iter().map(|i| ranked[i].clone()).collect()
}

fn is_explore_move(game: &Game, action: &Action) -> bool {
    matches!(
        action,
        Action::Movement(MovementAction::Move(mv))
            if matches!(game.map.get(mv.destination), Some(Terrain::Unexplored))
    )
}

fn is_combat_event(game: &Game) -> bool {
    game.events.last().is_some_and(|e| {
        matches!(
            e.event_type,
            PersistentEventType::CombatStart(_)
                | PersistentEventType::CombatRoundStart(_)
                | PersistentEventType::CombatRoundEnd(_)
        )
    })
}

fn is_incident_event(game: &Game) -> bool {
    game.events
        .last()
        .is_some_and(|e| matches!(e.event_type, PersistentEventType::Incident(_)))
}

#[allow(clippy::too_many_arguments)]
fn evaluate_action_branch(
    game: &Game,
    player_index: usize,
    cand: &EvaluatedAction,
    action_plies_left: usize,
    sub_steps_left: usize,
    params: &BotParams,
    budget: &mut SearchBudget,
    parent_val: f64,
) -> Option<f64> {
    // Fair multi-outcome exploration sampling: average expected value across
    // representative public terrain archetypes without peeking at hidden blocks!
    if is_explore_move(game, &cand.action) && !game.map.unexplored_blocks.is_empty() {
        let sample_count = params.explore_sample_count.clamp(1, 3);
        let archetypes = explore_archetypes();
        let mut weighted_sum = 0.0;
        let mut total_weight = 0.0;

        for (weight, terrain) in archetypes.into_iter().take(sample_count) {
            if !budget.take() {
                break;
            }
            let mut probe = sanitized_probe(game);
            for hidden in &mut probe.map.unexplored_blocks {
                hidden.block = Block::new(terrain.clone());
            }
            if let Some(val) = simulate_and_recurse(
                game,
                probe,
                player_index,
                cand,
                action_plies_left,
                sub_steps_left,
                params,
                budget,
                parent_val,
            ) {
                weighted_sum += weight * val;
                total_weight += weight;
            }
        }
        return (total_weight > 0.0).then_some(weighted_sum / total_weight);
    }

    // `EndTurn` is the terminal boundary of our turn: score it as our current end-of-turn
    // state minus any wasted remaining `actions_left` (without letting `end_turn()` reset
    // `city.activations` and create a false penalty compared to free actions at `actions_left == 0`).
    if matches!(cand.action, Action::Playing(PlayingAction::EndTurn)) {
        let unused_action_loss = f64::from(game.actions_left) * params.action_point_value;
        return Some(parent_val - unused_action_loss);
    }

    // Cultural Influence rolls 1d6: NEVER evaluate it via a single biased `SIM_RNG_SEED` roll
    // (which made every raw 33% attempt look like a 100% guaranteed free +1 VP steal!).
    // Compute exact analytical expected value `E[V]` over all 6 die faces instead.
    if let Action::Playing(PlayingAction::InfluenceCultureAttempt(attempt)) = &cand.action {
        return Some(evaluate_influence_branch(
            game,
            player_index,
            attempt,
            params,
            parent_val,
        ));
    }

    if !budget.take() {
        return Some(parent_val + cand.score * 0.5);
    }
    let probe = sanitized_probe(game);
    simulate_and_recurse(
        game,
        probe,
        player_index,
        cand,
        action_plies_left,
        sub_steps_left,
        params,
        budget,
        parent_val,
    )
}

/// Exact analytical expected value `E[V]` for `InfluenceCultureAttempt` over all 6 equally-likely
/// d6 outcomes, accounting for `roll_boost` (Leaders/India/etc.), `range_boost_cost`,
/// `prevent_boost` (already-influenced cities), and optional Culture-token boosting.
fn evaluate_influence_branch(
    game: &Game,
    player_index: usize,
    attempt: &crate::cultural_influence::InfluenceCultureAttempt,
    params: &BotParams,
    parent_val: f64,
) -> f64 {
    let player = game.player(player_index);
    let ctx = analyze_game(game, player_index, params);

    let info_res = if attempt.target_unit.is_some() {
        crate::cultural_influence::unit_influence_cost(game, player_index, attempt, true)
    } else if let Some(city) = game.try_get_any_city(attempt.selected_structure.position) {
        crate::cultural_influence::influence_culture_boost_cost_from(
            game,
            player_index,
            &attempt.selected_structure,
            &attempt.action_type,
            true,
            false,
            city.player_index,
            attempt.starting_position,
        )
    } else {
        return parent_val - 5.0;
    };
    let Ok(info) = info_res else {
        return parent_val - 5.0;
    };

    let range_fee = info.range_boost_cost.default.amount();
    let is_free_action = matches!(
        attempt.action_type,
        crate::playing_actions::PlayingActionType::Special(_)
    );
    let extra_fee = if is_free_action { 1u8 } else { 0u8 };
    let upfront_culture = range_fee.saturating_add(extra_fee);
    let spare_culture = player
        .resources
        .culture_tokens
        .saturating_sub(upfront_culture);
    let max_boost = if info.prevent_boost {
        0u8
    } else {
        spare_culture.min(3)
    };

    let mut wins = 0.0_f64;
    let mut exp_boost_cost = 0.0_f64;
    for die in 1u8..=6u8 {
        let rolled = die.saturating_add(info.roll_boost);
        if rolled >= 5 {
            wins += 1.0;
        } else {
            let need = 5 - rolled;
            if need <= max_boost {
                wins += 1.0;
                exp_boost_cost += f64::from(need);
            }
        }
    }
    let p_win = wins / 6.0;
    exp_boost_cost /= 6.0;

    let vp_mult = match ctx.phase {
        crate::bot::ir::GamePhaseIR::Early => params.vp_weight * params.early_vp_multiplier,
        crate::bot::ir::GamePhaseIR::Mid => params.vp_weight,
        crate::bot::ir::GamePhaseIR::Late => params.vp_weight * params.late_vp_multiplier,
    };
    let targets_human = game
        .try_get_any_city(attempt.selected_structure.position)
        .is_some_and(|c| game.player(c.player_index).is_human())
        || attempt
            .target_unit
            .as_ref()
            .is_some_and(|u| game.player(u.player).is_human());
    let win_value = if attempt.target_unit.is_some() {
        11.0 + if targets_human { 4.0 } else { 0.0 }
    } else {
        let swing = if targets_human && ctx.human_opponents_count == 1 {
            7.0
        } else if targets_human {
            5.0
        } else {
            2.0
        };
        vp_mult + swing
    };

    let culture_unit_cost = params.resource_weight(crate::resource::ResourceType::CultureTokens)
        * ctx
            .resource_need
            .get(&crate::resource::ResourceType::CultureTokens)
            .copied()
            .unwrap_or(1.0);
    let total_token_cost = (f64::from(upfront_culture) + exp_boost_cost) * culture_unit_cost;
    // Spending a full normal action point has a real opportunity cost vs Collect/Construct/Advance,
    // so raw unboostable 33% rolls should be strictly negative EV while boosted/Leader/India/Arts
    // attempts remain strongly positive EV!
    let action_cost = if is_free_action {
        0.0
    } else {
        params.action_point_value * 1.25
    };

    parent_val + p_win * win_value - total_token_cost - action_cost
}

fn sanitized_probe(game: &Game) -> Game {
    let mut probe = game.clone();
    probe.context = GameContext::AI;
    probe.rng.seed = SIM_RNG_SEED;
    probe
}

#[allow(clippy::too_many_arguments)]
fn simulate_and_recurse(
    pre_move: &Game,
    mut probe: Game,
    player_index: usize,
    cand: &EvaluatedAction,
    action_plies_left: usize,
    sub_steps_left: usize,
    params: &BotParams,
    budget: &mut SearchBudget,
    parent_val: f64,
) -> Option<f64> {
    let before_len = crate::game_api::log_length(&probe);
    let before_events = probe.events.len();
    let before_state = probe.state.clone();
    let before_actions = probe.actions_left;
    let before_player = probe.current_player_index;

    if action::execute_without_undo(&mut probe, cand.action.clone(), player_index).is_err() {
        return None;
    }

    let progressed = crate::game_api::log_length(&probe) != before_len
        || probe.events.len() != before_events
        || probe.state != before_state
        || probe.actions_left != before_actions
        || probe.current_player_index != before_player;
    if !progressed {
        return None;
    }

    // If this move started a battle, run a fast 12-sample real-engine combat estimate
    // (`quick_attack_odds`) so the bot accounts for true win%, dice advantage, expected
    // casualties, and Leader-capture risk (+2 VP to human opponents!).
    if is_combat_event(&probe) {
        return Some(evaluate_combat_branch(
            pre_move,
            player_index,
            cand,
            params,
            parent_val,
        ));
    }

    // If researching triggered a hidden Event card, do NOT peek at or resolve the hidden
    // Event deck inside lookahead! Score the post-advance board (applying caution if an
    // undefended city sits adjacent to Barbarians).
    if is_incident_event(&probe) {
        let post_val = evaluate_state(&probe, player_index, params);
        let pre_ctx = analyze_game(&probe, player_index, params);
        let risk = if pre_ctx.undefended_adjacent_barbarians {
            params.risky_event_trigger_penalty
        } else {
            0.0
        };
        return Some(post_val - risk);
    }

    // Resolve any immediate non-combat self-owned responses (e.g. ExploreResolution,
    // Aqueduct/Taxes/Sports rewards, optional payments) so we evaluate the real outcome.
    resolve_self_responses(&mut probe, player_index, params);

    // If combat opened during a nested response, return combat EV.
    if is_combat_event(&probe) {
        return Some(evaluate_combat_branch(
            pre_move,
            player_index,
            cand,
            params,
            parent_val,
        ));
    }

    let state_val = evaluate_state(&probe, player_index, params);

    // Distinguish main-action plies from within-Move steps and free actions!
    // Starting a new Move / Playing action consumes 1 `action_plies_left`.
    // Continuing inside `GameState::Movement` (moving a 2nd/3rd Settler in the same Move action!)
    // or playing a FREE action (`actions_left` unchanged) consumes only 1 `sub_steps_left`,
    // so a full `Sanitation -> Recruit(Settler) -> Move(S1 + S2)` or `Research +Culture ->
    // Advance card -> Sanitation -> Recruit -> Move(S1 + S2)` fits cleanly inside depth 3!
    let was_in_movement = matches!(before_state, GameState::Movement(_));
    let spent_action_point = probe.actions_left < before_actions;
    let (next_action_plies, next_sub_steps) = if was_in_movement || !spent_action_point {
        (action_plies_left, sub_steps_left.saturating_sub(1))
    } else {
        (action_plies_left.saturating_sub(1), sub_steps_left)
    };

    let still_our_turn = !matches!(probe.state, GameState::Finished)
        && probe.events.is_empty()
        && probe.current_player_index == player_index
        && !matches!(cand.action, Action::Playing(PlayingAction::EndTurn));

    let can_continue = if matches!(probe.state, GameState::Movement(_)) {
        next_sub_steps > 0
    } else {
        next_action_plies > 0
    };

    if !can_continue || !still_our_turn || budget.nodes_remaining == 0 {
        return Some(state_val);
    }

    // Expand inner ply with bounded width (preserving unmoved-unit diversity inside Movement
    // so multi-Settler batch moves are always explored!).
    let ctx = analyze_game(&probe, player_index, params);
    let inner_cands = rank_inner_candidates(&probe, player_index, &ctx, params);
    let inner_beam = select_inner_beam(
        &probe,
        player_index,
        &inner_cands,
        params.lookahead_inner_width,
    );
    if inner_beam.is_empty() {
        return Some(state_val);
    }

    let mut best_future = state_val;
    for next_cand in inner_beam {
        if budget.nodes_remaining == 0 {
            break;
        }
        if let Some(child_val) = evaluate_action_branch(
            &probe,
            player_index,
            &next_cand,
            next_action_plies,
            next_sub_steps,
            params,
            budget,
            state_val,
        ) {
            let discounted = state_val + (child_val - state_val) * params.lookahead_discount;
            if discounted > best_future {
                best_future = discounted;
            }
        }
    }

    Some(best_future)
}

/// Score a battle-initiating move using real engine combat odds (`quick_attack_odds`),
/// accounting for win%, dice advantage, expected unit casualties, and Leader-capture risk!
fn evaluate_combat_branch(
    pre_move: &Game,
    player_index: usize,
    cand: &EvaluatedAction,
    params: &BotParams,
    parent_val: f64,
) -> f64 {
    let dest = match &cand.action {
        Action::Movement(MovementAction::Move(mv)) => Some(mv.destination),
        _ => None,
    };
    let (is_npc, enemy_city) = dest
        .and_then(|pos| crate::bot::ir::defender_strength_at(pre_move, player_index, pos))
        .map_or((false, false), |(enemy_idx, is_npc, _)| {
            let has_city =
                dest.is_some_and(|p| pre_move.player(enemy_idx).try_get_city(p).is_some());
            (is_npc, has_city)
        });

    let Some(odds) = crate::web_view::combat_estimate::quick_attack_odds(
        pre_move,
        player_index,
        &cand.action,
        12,
    ) else {
        return parent_val + cand.ir.military_delta + cand.ir.vp_gain * params.vp_weight;
    };

    // Expected strategic value of winning the battle vs expected casualty & Leader-loss costs.
    let mut win_reward = params.attack_favorable_bonus;
    if enemy_city {
        // Capturing a city (Barbarian or opponent!) is a massive swing: free city without
        // Settler + Move + Found, plus opponent loss in 1v1!
        win_reward += params.attack_city_bonus + params.found_city_base * 0.95;
        if !is_npc {
            let human_rivals = pre_move
                .players
                .iter()
                .filter(|o| o.is_human() && o.index != player_index)
                .count();
            if human_rivals == 1 {
                win_reward += 5.5;
            }
        }
    }
    if is_npc {
        win_reward += params.attack_barbarian_bonus;
    }

    let leader_risk_weight = if is_npc {
        params.attack_leader_risk_npc_penalty
    } else {
        params.attack_leader_risk_human_penalty
    };

    let mut ev = odds.win_prob * win_reward + odds.expected_enemy_losses * 2.8
        - odds.loss_prob * params.attack_unfavorable_penalty
        - odds.draw_prob * 3.5
        - odds.expected_own_losses * (params.infantry_unit_value * 1.15)
        - odds.leader_loss_prob * leader_risk_weight;

    // Penalize risky coin-flip attacks below `attack_min_win_prob` so the bot waits
    // to bring dice advantage (e.g. 2v1 or 3v1) instead of gambling 1v1!
    if odds.win_prob < params.attack_min_win_prob {
        ev -= (params.attack_min_win_prob - odds.win_prob) * 24.0;
    }

    parent_val + ev
}

fn select_inner_beam(
    game: &Game,
    player_index: usize,
    ranked: &[EvaluatedAction],
    width: usize,
) -> Vec<EvaluatedAction> {
    if let GameState::Movement(ms) = &game.state {
        if ranked.len() <= width {
            return ranked.to_vec();
        }
        let mut picked: Vec<usize> = Vec::with_capacity(width);
        // 1. Prioritize at least one move from an UNMOVED unit group (enables batch-moving 2+ Settlers!).
        for (idx, item) in ranked.iter().enumerate() {
            if picked.len() >= width {
                break;
            }
            if let Action::Movement(MovementAction::Move(mv)) = &item.action {
                if mv.units.iter().all(|id| !ms.moved_units.contains(id)) {
                    picked.push(idx);
                    break;
                }
            }
        }
        // 2. Always include StopMovement so lookahead can stop cleanly and continue with Playing actions.
        for (idx, item) in ranked.iter().enumerate() {
            if picked.len() >= width {
                break;
            }
            if item.ir.kind == ActionKindIR::StopMovement && !picked.contains(&idx) {
                picked.push(idx);
                break;
            }
        }
        // 3. Fill remaining slots with top IR-ranked moves.
        for idx in 0..ranked.len() {
            if picked.len() >= width {
                break;
            }
            if !picked.contains(&idx) {
                picked.push(idx);
            }
        }
        return picked.into_iter().map(|i| ranked[i].clone()).collect();
    }
    select_diverse_beam(game, player_index, ranked, width)
}

fn rank_inner_candidates(
    game: &Game,
    player_index: usize,
    ctx: &GameContextIR,
    params: &BotParams,
) -> Vec<EvaluatedAction> {
    let actions = candidates::generate_candidates(game, player_index, ctx, params);
    let mut evaluated: Vec<EvaluatedAction> = actions
        .into_iter()
        .map(|action| {
            let ir = extract_ir(game, player_index, &action, ctx, params);
            let score = score_action(&ir, ctx, params);
            EvaluatedAction { action, ir, score }
        })
        .collect();
    evaluated.sort_by(|a, b| b.score.total_cmp(&a.score));
    evaluated
}

fn resolve_self_responses(game: &mut Game, player_index: usize, params: &BotParams) {
    for _ in 0..6 {
        if matches!(game.state, GameState::Finished)
            || game.events.is_empty()
            || is_combat_event(game)
            || is_incident_event(game)
            || game.active_player() != player_index
        {
            break;
        }
        let ctx = analyze_game(game, player_index, params);
        let ranked = rank_inner_candidates(game, player_index, &ctx, params);
        let mut applied = false;
        for cand in ranked.into_iter().take(4) {
            if action::execute_without_undo(game, cand.action, player_index).is_ok() {
                applied = true;
                break;
            }
        }
        if !applied {
            if let Ok(resp) = crate::withdrawal::response(game) {
                let _ = action::execute_without_undo(game, Action::Response(resp), player_index);
            } else {
                break;
            }
        }
    }
}
