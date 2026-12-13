use super::{complete_objective_card, status_phase_completable};
use crate::game::Game;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Completion {
    card: u8,
    name: String,
    contradicts: Option<String>,
    pays: bool,
}

/// All status objectives award the same two VP. Their only completion effects
/// are the five Supplies/Eureka/Wealth payments: two of a distinct resource per
/// objective. Thus maximizing the number of compatible cards maximizes final VP;
/// among ties, prefer fewer payments, then stable card/name order.
///
/// Check eligibility before paying and execute free objectives first (as the
/// manual flow does), so e.g. Supplies cannot invalidate Optimized Storage.
/// Search only the small card/choice graph, not clones of the game/history.
pub(crate) fn complete_final_objectives(game: &mut Game, player: usize) {
    let mut ids = game.player(player).objective_cards.clone();
    ids.sort_unstable();
    let cards: Vec<Vec<Completion>> = ids
        .into_iter()
        .filter_map(|card| {
            let mut choices: Vec<_> = status_phase_completable(game, game.player(player), card)
                .into_iter()
                .map(|name| {
                    let objective = game.cache.get_objective(&name);
                    Completion {
                        card,
                        name,
                        contradicts: objective.contradicting_status_phase_objective.clone(),
                        pays: objective.status_phase_update.is_some(),
                    }
                })
                .collect();
            choices.sort_by(|a, b| (a.pays, &a.name).cmp(&(b.pays, &b.name)));
            (!choices.is_empty()).then_some(choices)
        })
        .collect();
    let mut best = Vec::new();
    let mut best_payments = usize::MAX;
    search(&cards, &mut Vec::new(), 0, &mut best, &mut best_payments);
    if !best.is_empty() {
        crate::log::add_start_turn_action_if_needed(game, player);
    }
    best.sort_by(|a, b| (a.pays, &a.name, a.card).cmp(&(b.pays, &b.name, b.card)));
    for completion in best {
        complete_objective_card(game, player, completion.card, &completion.name);
    }
}

fn search(
    cards: &[Vec<Completion>],
    selected: &mut Vec<Completion>,
    payments: usize,
    best: &mut Vec<Completion>,
    best_payments: &mut usize,
) {
    if selected.len() > best.len() || (selected.len() == best.len() && payments < *best_payments) {
        best.clone_from(selected);
        *best_payments = payments;
    }
    let upper_bound = selected.len() + cards.len();
    if upper_bound < best.len() || (upper_bound == best.len() && payments >= *best_payments) {
        return;
    }
    let Some((choices, remaining)) = cards.split_first() else {
        return;
    };
    for choice in choices {
        if selected.iter().any(|other| {
            choice.name == other.name
                || choice.contradicts.as_ref() == Some(&other.name)
                || other.contradicts.as_ref() == Some(&choice.name)
        }) {
            continue;
        }
        selected.push(choice.clone());
        search(
            remaining,
            selected,
            payments + usize::from(choice.pays),
            best,
            best_payments,
        );
        selected.pop();
    }
    search(remaining, selected, payments, best, best_payments);
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod replay_tests;
