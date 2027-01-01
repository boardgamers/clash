pub mod candidates;
pub mod eval;
pub mod features;
pub mod ir;
pub mod nn;
pub mod params;
pub mod search;

pub use eval::evaluate_state;
pub use features::{FEATURE_DIM, extract_features};
pub use ir::{ActionIR, ActionKindIR, GameContextIR, GamePhaseIR, StrategicTag};
pub use nn::ClashValueNet;
pub use params::BotParams;

use crate::action::{self, Action};
use crate::game::{Game, GameState};
use crate::movement::MovementAction;
use crate::playing_actions::PlayingAction;

/// A candidate action paired with its intermediary representation and final score.
#[derive(Clone, Debug)]
pub struct EvaluatedAction {
    pub action: Action,
    pub ir: ActionIR,
    pub score: f64,
}

/// Evaluate and rank all generated candidate actions for `player_index` using `params`.
#[must_use]
pub fn evaluate_candidates(
    game: &Game,
    player_index: usize,
    params: &BotParams,
) -> Vec<EvaluatedAction> {
    let ctx = ir::analyze_game(game, player_index, params);
    let actions = candidates::generate_candidates(game, player_index, &ctx, params);
    let log_len = crate::game_api::log_length(game);

    let mut evaluated: Vec<EvaluatedAction> = actions
        .into_iter()
        .enumerate()
        .map(|(idx, action)| {
            let action_ir = ir::extract_ir(game, player_index, &action, &ctx, params);
            let jitter = deterministic_jitter(&game.seed, log_len, player_index, idx)
                * params.tie_break_jitter;
            let score = ir::score_action(&action_ir, &ctx, params) + jitter;
            EvaluatedAction {
                action,
                ir: action_ir,
                score,
            }
        })
        .collect();

    evaluated.sort_by(|a, b| b.score.total_cmp(&a.score));
    evaluated
}

/// Choose a guaranteed-legal action for `player_index` using `params`.
///
/// Tries top-ranked heuristic candidates via dry-run execution so edge-case
/// rule restrictions can never cause an illegal move, falling back to a safe
/// deterministic progress action (`withdrawal::response`, `Movement::Stop`,
/// `ChooseCivilization`, or `EndTurn`).
///
/// # Errors
/// Returns an error if the game is already finished, `player_index` is not allowed
/// to act right now, or no legal action exists.
/// Choose a guaranteed-legal action using an optional neural value network (`ClashValueNet`)
/// blended into within-turn lookahead (`nn_blend` in `0.0..=1.0`, where `1.0` = pure NN eval).
///
/// # Errors
/// Returns an error if the game is already finished, `player_index` is not allowed
/// to act right now, or no legal action exists.
pub fn choose_action_with_nn(
    game: &Game,
    player_index: usize,
    params: &BotParams,
    net: Option<&ClashValueNet>,
    nn_blend: f64,
) -> Result<Action, String> {
    eval::with_active_value_net(net, nn_blend, || choose_action(game, player_index, params))
}

/// Self-play variant of `choose_action_with_nn` with optional Boltzmann softmax temperature
/// exploration (`temperature > 0.0`) over the top legal root candidates in `GameState::Playing`,
/// letting self-play explore diverse long-term strategic lines (e.g. Philosophy+Science vs
/// Gold-funded military rushes) while live games keep `temperature == 0.0` (100% deterministic).
pub fn choose_action_with_nn_temp(
    game: &Game,
    player_index: usize,
    params: &BotParams,
    net: Option<&ClashValueNet>,
    nn_blend: f64,
    temperature: f64,
) -> Result<Action, String> {
    if temperature <= 1e-4 || !game.events.is_empty() || !matches!(game.state, GameState::Playing) {
        return choose_action_with_nn(game, player_index, params, net, nn_blend);
    }
    eval::with_active_value_net(net, nn_blend, || {
        if matches!(game.state, GameState::Finished) {
            return Err("Game is already finished".to_string());
        }
        if !game.active_players().contains(&player_index) {
            return Err(format!("Player {player_index} is not an active player"));
        }
        let adapted = params.adapt_for_game(game, player_index);
        let base_ranked = evaluate_candidates(game, player_index, &adapted);
        let ranked = search::rank_with_lookahead(game, player_index, base_ranked, &adapted);
        let legal: Vec<EvaluatedAction> = ranked
            .into_iter()
            .take(8)
            .filter(|c| is_action_legal_and_progresses(game, &c.action, player_index))
            .take(5)
            .collect();
        if legal.is_empty() {
            return fallback_action(game, player_index);
        }
        if legal.len() == 1 {
            return Ok(legal[0].action.clone());
        }
        // Boltzmann sampling over top legal candidates within a reasonable score band
        // (never sample obvious blunders > 10 pts worse than best!).
        let best_score = legal[0].score;
        let mut weights: Vec<f64> = Vec::with_capacity(legal.len());
        let mut sum = 0.0;
        for c in &legal {
            let delta = c.score - best_score;
            let w = if delta < -10.0 {
                0.0
            } else {
                (delta / temperature).exp()
            };
            weights.push(w);
            sum += w;
        }
        if sum <= 0.0 {
            return Ok(legal[0].action.clone());
        }
        let log_len = crate::game_api::log_length(game);
        let u = (deterministic_jitter(&game.seed, log_len, player_index, 997) + 1.0) * 0.5;
        let mut target = u * sum;
        for (c, w) in legal.iter().zip(weights.iter()) {
            target -= *w;
            if target <= 0.0 {
                return Ok(c.action.clone());
            }
        }
        Ok(legal[0].action.clone())
    })
}

pub fn choose_action(
    game: &Game,
    player_index: usize,
    params: &BotParams,
) -> Result<Action, String> {
    if matches!(game.state, GameState::Finished) {
        return Err("Game is already finished".to_string());
    }
    if !game.active_players().contains(&player_index) {
        return Err(format!("Player {player_index} is not an active player"));
    }

    let adapted = params.adapt_for_game(game, player_index);
    let base_ranked = evaluate_candidates(game, player_index, &adapted);
    let ranked = search::rank_with_lookahead(game, player_index, base_ranked, &adapted);
    // Validate top candidates against the authoritative rule engine so we never
    // emit an illegal move (and avoid infinite loops on non-advancing custom actions).
    for cand in ranked.into_iter().take(12) {
        if is_action_legal_and_progresses(game, &cand.action, player_index) {
            return Ok(cand.action);
        }
    }

    fallback_action(game, player_index)
}

/// Execute one authoritative AI move for `player_index` (including `board_history`
/// recording and `settle`). Used directly by the BGS `moveAI(data, player)` export.
///
/// # Errors
/// Returns an error if `player_index` is not active or the move cannot be executed.
pub fn execute_ai_move(
    game: Game,
    player_index: usize,
    params: &BotParams,
) -> Result<Game, String> {
    if matches!(game.state, GameState::Finished) {
        return Ok(game);
    }
    let action = choose_action(&game, player_index, params)?;
    crate::board_history::execute(game, action, player_index)
}

/// Default blend weight (`0.70`) for the `mid` ("Standard") neural value profile (`cocvn_gen8+`).
pub const MID_NN_BLEND: f64 = 0.70;

/// Execute one authoritative AI move for a named BGS bot profile (`"casual"` or `"mid"`).
///
/// - `"casual"` → pure heuristic lookahead bot (zero NN blend).
/// - `"mid"` / `"default"` / `None` → neural value bot (`ClashValueNet`, `blend = 0.50`) when
///   compiled with `--features bot-nn`, falling back cleanly to the heuristic otherwise.
///
/// # Errors
/// Returns an error if `player_index` is not active or the move cannot be executed.
pub fn execute_ai_move_for_profile(
    game: Game,
    player_index: usize,
    profile: Option<&str>,
) -> Result<Game, String> {
    if matches!(game.state, GameState::Finished) {
        return Ok(game);
    }
    let params = BotParams::balanced();
    let normalized = profile.map(|s| s.trim().to_ascii_lowercase());
    let action = match normalized.as_deref() {
        Some("casual" | "novice" | "heuristic") => choose_action(&game, player_index, &params)?,
        _ => {
            if let Some(net) = nn::default_value_net() {
                choose_action_with_nn(&game, player_index, &params, Some(net), MID_NN_BLEND)?
            } else {
                choose_action(&game, player_index, &params)?
            }
        }
    };
    crate::board_history::execute(game, action, player_index)
}

fn is_action_legal_and_progresses(game: &Game, action: &Action, player_index: usize) -> bool {
    let mut probe = game.clone();
    probe.context = crate::game::GameContext::AI;
    let before_len = crate::game_api::log_length(&probe);
    let before_events = probe.events.len();
    let before_state = probe.state.clone();
    let before_actions = probe.actions_left;
    let before_player = probe.current_player_index;
    if action::execute_without_undo(&mut probe, action.clone(), player_index).is_err() {
        return false;
    }
    // Ensure the action made real state/log progress.
    crate::game_api::log_length(&probe) != before_len
        || probe.events.len() != before_events
        || probe.state != before_state
        || probe.actions_left != before_actions
        || probe.current_player_index != before_player
}

/// Guaranteed-legal deterministic fallback when no ranked candidate succeeded.
pub(crate) fn fallback_action(game: &Game, player_index: usize) -> Result<Action, String> {
    if !game.events.is_empty() {
        return crate::withdrawal::response(game).map(Action::Response);
    }
    match game.state {
        GameState::ChooseCivilization => {
            if let Some(draft) = &game.civilization_draft {
                if let Some(name) = draft.offers.get(player_index).and_then(|o| o.first()) {
                    return Ok(Action::ChooseCivilization(name.clone()));
                }
            }
            crate::game_setup::civilization_choices(game, player_index)
                .first()
                .map(|c| Action::ChooseCivilization(c.name.clone()))
                .ok_or_else(|| "No civilization available".to_string())
        }
        GameState::Movement(_) => Ok(Action::Movement(MovementAction::Stop)),
        GameState::Playing => Ok(Action::Playing(PlayingAction::EndTurn)),
        GameState::Finished => Err("Game is finished".to_string()),
    }
}

/// Pure deterministic `[0.0, 1.0)` jitter via FNV-1a hash (identical on native and wasm32).
fn deterministic_jitter(seed: &str, log_len: usize, player: usize, idx: usize) -> f64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in seed.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    for n in [log_len as u64, player as u64, idx as u64] {
        for b in n.to_le_bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    }
    ((h >> 11) as f64) / ((1u64 << 53) as f64)
}
