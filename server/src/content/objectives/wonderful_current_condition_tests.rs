use super::wonder_objective_tests::{build, game};
use crate::action::{Action, try_execute_action};
use crate::cache::Cache;
use crate::card::HandCard;
use crate::content::persistent_events::{EventResponse, PersistentEventType};
use crate::game::{Game, GameContext, GameState};
use crate::game_data::GameData;
use crate::objective_card::{gain_objective_card, present_current_condition_objectives};
use crate::playing_actions::PlayingAction;
use crate::resource_pile::ResourcePile;
use crate::wonder::Wonder;

fn offered(g: &Game) -> bool {
    g.events.iter().any(|e| {
        matches!(&e.event_type,
        PersistentEventType::SelectObjectives(info)
        if info.shown_objective.as_deref() == Some("Magnificent Culture"))
    })
}

fn reload(g: &Game, context: GameContext) -> Game {
    let data: GameData =
        serde_json::from_str(&serde_json::to_string(&g.cloned_data()).unwrap()).unwrap();
    let cache = Cache::new(&data.options);
    Game::from_data(data, cache, context)
}

fn eligible() -> Game {
    let mut g = game();
    g.player_mut(0).objective_cards.clear();
    build(&mut g, 0);
    gain_objective_card(&mut g, 0, 32);
    g
}

fn respond(g: Game, claim: bool) -> Game {
    try_execute_action(
        g,
        Action::Response(EventResponse::SelectHandCards(if claim {
            vec![HandCard::ObjectiveCard(32)]
        } else {
            vec![]
        })),
        0,
    )
    .unwrap()
}

#[test]
fn great_statue_draws_wonderful_and_offers_optional_completion() {
    let data: GameData = serde_json::from_str(include_str!(
        "../../../tests/test_games/wonders/great_statue.json"
    ))
    .unwrap();
    let cache = Cache::new(&data.options);
    let mut g = Game::from_data(data, cache, GameContext::Play);
    assert!(!g.player(0).objective_cards.contains(&32));
    g.objective_cards_left = vec![32];
    g = try_execute_action(
        g,
        Action::Playing(PlayingAction::WonderCard(Wonder::GreatStatue)),
        0,
    )
    .unwrap();
    g = try_execute_action(
        g,
        Action::Response(EventResponse::Payment(vec![ResourcePile::new(
            3, 4, 5, 0, 0, 0, 5,
        )])),
        0,
    )
    .unwrap();
    assert!(g.player(0).objective_cards.contains(&32));
    assert!(offered(&g));
    assert!(g.player(0).completed_objectives.is_empty());
    let actions = g.actions_left;
    let claimed = respond(reload(&g, GameContext::Play), true);
    assert_eq!(claimed.actions_left, actions);
    assert!(!claimed.player(0).objective_cards.contains(&32));
    assert_eq!(claimed.player(0).completed_objectives.len(), 1);
    assert_eq!(
        claimed.player(0).completed_objectives[0].name,
        "Magnificent Culture"
    );
    assert!(!offered(&reload(&claimed, GameContext::Play)));
}

#[test]
fn skip_is_stable_across_actions_reload_and_next_turn() {
    let mut offered_game = eligible();
    present_current_condition_objectives(&mut offered_game);
    assert!(offered(&offered_game));
    let skipped = respond(offered_game, false);
    assert!(skipped.player(0).objective_cards.contains(&32));
    assert!(skipped.player(0).completed_objectives.is_empty());
    let mut skipped = reload(&skipped, GameContext::Play);
    crate::action::after_action(&mut skipped, 0);
    assert!(!offered(&skipped));
    crate::player::end_turn(&mut skipped, 0);
    skipped.start_turn();
    assert!(offered(&skipped));
}

#[test]
fn ongoing_condition_waits_for_owner_turn_and_other_events() {
    let mut g = eligible();
    g.current_player_index = 1;
    present_current_condition_objectives(&mut g);
    assert!(!offered(&g));
    g.current_player_index = 0;
    // Existing event takes precedence, even though its completion could draw a card.
    g.events.push(
        crate::content::persistent_events::PersistentEventState::new(
            0,
            PersistentEventType::TurnStart,
            None,
        ),
    );
    present_current_condition_objectives(&mut g);
    assert!(!offered(&g));
    g.events.clear();
    present_current_condition_objectives(&mut g);
    assert!(offered(&g));
}

#[test]
fn no_wonder_other_builder_and_nonplaying_states_do_not_offer() {
    let mut none = game();
    gain_objective_card(&mut none, 0, 32);
    present_current_condition_objectives(&mut none);
    assert!(!offered(&none));
    let mut other = eligible();
    build(&mut other, 1);
    present_current_condition_objectives(&mut other);
    assert!(!offered(&other));
    for state in [GameState::ChooseCivilization, GameState::Finished] {
        let mut g = eligible();
        g.state = state;
        present_current_condition_objectives(&mut g);
        assert!(!offered(&g));
    }
    let mut status = eligible();
    crate::log::current_turn_log_mut(&mut status).turn_type = crate::log::TurnType::StatusPhase(
        crate::status_phase::StatusPhaseStateType::CompleteObjectives,
    );
    present_current_condition_objectives(&mut status);
    assert!(!offered(&status));
}

#[test]
fn stripped_and_filtered_states_do_not_inject_or_leak_private_offers() {
    let mut filtered = eligible();
    filtered.player_mut(0).objective_cards = vec![0];
    present_current_condition_objectives(&mut filtered);
    assert!(!offered(&filtered));
    for seat in [None, Some(0), Some(1)] {
        let mut stripped = crate::game_api::strip_secret(eligible(), seat);
        present_current_condition_objectives(&mut stripped);
        assert!(!offered(&stripped));
    }
    let mut prompted = eligible();
    present_current_condition_objectives(&mut prompted);
    assert!(offered(&prompted));
    for seat in [None, Some(1)] {
        let stripped = crate::game_api::strip_secret(prompted.clone(), seat);
        assert!(
            !stripped
                .player(0)
                .event_info
                .keys()
                .any(|k| k.starts_with("Instant objective offered:"))
        );
    }
}

#[test]
fn current_condition_offer_survives_claim_undo_redo_and_skip() {
    let mut loaded = eligible();
    present_current_condition_objectives(&mut loaded);
    assert!(offered(&loaded));
    let claimed = respond(loaded, true);
    let undone = try_execute_action(claimed, Action::Undo, 0).unwrap();
    assert!(offered(&undone));
    let redone = try_execute_action(undone, Action::Redo, 0).unwrap();
    assert_eq!(redone.player(0).completed_objectives.len(), 1);
    let undone = try_execute_action(redone, Action::Undo, 0).unwrap();
    let skipped = respond(undone, false);
    assert!(skipped.player(0).objective_cards.contains(&32));
    assert!(!offered(&reload(&skipped, GameContext::Play)));
}
