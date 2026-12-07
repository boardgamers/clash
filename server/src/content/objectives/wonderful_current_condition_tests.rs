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
fn live_upgrade_offers_in_the_still_open_turn_without_rewriting_history() {
    let old = eligible();
    assert!(old.wonderful_instant_from.is_none());
    let mut loaded = reload(&old, GameContext::Play);
    assert!(offered(&loaded));
    assert_eq!(
        loaded.wonderful_instant_from,
        Some(crate::game_api::log_length(&old) + 1)
    );
    assert!(loaded.log == old.log);
    assert_eq!(loaded.actions_left, old.actions_left);
    assert_eq!(loaded.player(0).resources, old.player(0).resources);
    assert_eq!(
        loaded.player(0).objective_cards,
        old.player(0).objective_cards
    );
    assert_eq!(
        loaded.player(0).completed_objectives,
        old.player(0).completed_objectives
    );
    present_current_condition_objectives(&mut loaded);
    assert_eq!(loaded.events.len(), 1);
    assert_eq!(reload(&loaded, GameContext::Play).events.len(), 1);
}

#[test]
fn skip_is_stable_across_actions_reload_and_next_turn() {
    let offered_game = reload(&eligible(), GameContext::Play);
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
fn a_legacy_pending_prompt_can_be_declined_without_immediate_reopening() {
    let mut pending = reload(&eligible(), GameContext::Play);
    pending.player_mut(0).event_info.clear();
    pending.wonderful_instant_from = None;
    let skipped = respond(reload(&pending, GameContext::Play), false);
    assert!(!offered(&reload(&skipped, GameContext::Play)));
}

#[test]
fn ongoing_condition_waits_for_owner_turn_and_other_events() {
    let mut g = eligible();
    g.current_player_index = 1;
    assert!(!offered(&reload(&g, GameContext::Play)));
    g.current_player_index = 0;
    // Existing event takes precedence, even though its completion could draw a card.
    g.events.push(
        crate::content::persistent_events::PersistentEventState::new(
            0,
            PersistentEventType::TurnStart,
            None,
        ),
    );
    assert!(!offered(&reload(&g, GameContext::Play)));
    g.events.clear();
    present_current_condition_objectives(&mut g);
    assert!(offered(&g));
}

#[test]
fn no_wonder_other_builder_and_nonplaying_states_do_not_offer() {
    let mut none = game();
    gain_objective_card(&mut none, 0, 32);
    assert!(!offered(&reload(&none, GameContext::Play)));
    let mut other = eligible();
    build(&mut other, 1);
    assert!(!offered(&reload(&other, GameContext::Play)));
    for state in [GameState::ChooseCivilization, GameState::Finished] {
        let mut g = eligible();
        g.state = state;
        assert!(!offered(&reload(&g, GameContext::Play)));
    }
    let mut status = eligible();
    crate::log::current_turn_log_mut(&mut status).turn_type = crate::log::TurnType::StatusPhase(
        crate::status_phase::StatusPhaseStateType::CompleteObjectives,
    );
    assert!(!offered(&reload(&status, GameContext::Play)));
}

#[test]
fn historical_and_stripped_loads_do_not_inject_private_offers() {
    let old = eligible();
    let mut legacy_filtered = eligible();
    legacy_filtered.player_mut(0).objective_cards = vec![0];
    assert!(!offered(&reload(&legacy_filtered, GameContext::Play)));
    let historical = reload(&old, GameContext::Replay);
    assert!(!offered(&historical));
    assert!(!offered(&historical.clone()));
    for seat in [None, Some(0), Some(1)] {
        let stripped = crate::game_api::strip_secret(historical.clone(), seat);
        assert!(!offered(&reload(&stripped, GameContext::Play)));
    }
    let prompted = reload(&old, GameContext::Play);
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
fn empty_turn_migration_records_a_start_turn_before_the_optional_response() {
    let mut old = eligible();
    crate::log::add_turn_log(&mut old, crate::log::TurnType::Player(0));
    assert_eq!(old.log_index, 0);
    let old_len = crate::game_api::log_length(&old);
    let loaded = reload(&old, GameContext::Play);
    assert!(offered(&loaded));
    assert_eq!(loaded.wonderful_instant_from, Some(old_len + 1));
    assert_eq!(crate::game_api::log_length(&loaded), old_len + 1);
    assert_eq!(
        crate::log::current_turn_log(&loaded).actions[0].action,
        Action::StartTurn
    );
    // Historical reconstruction reaches the old empty turn before the recorded
    // synthetic StartTurn. The pre-action migration must reproduce that cursor,
    // even if replay stops here and no claim/skip Response follows yet.
    let mut reconstructed = reload(&old, GameContext::Replay);
    reconstructed.wonderful_instant_from = loaded.wonderful_instant_from;
    assert!(!offered(&reconstructed));
    reconstructed.historical_actions = false;
    present_current_condition_objectives(&mut reconstructed);
    reconstructed.historical_actions = true;
    assert_eq!(crate::game_api::log_length(&reconstructed), old_len + 1);
    assert!(offered(&reconstructed));
    assert!(reconstructed.log == loaded.log);
}

#[test]
fn new_condition_boundary_survives_claim_undo_redo_and_branch() {
    let loaded = reload(&eligible(), GameContext::Play);
    let boundary = loaded.wonderful_instant_from;
    let claimed = respond(loaded, true);
    let undone = try_execute_action(claimed, Action::Undo, 0).unwrap();
    assert_eq!(undone.wonderful_instant_from, boundary);
    assert!(offered(&undone));
    let redone = try_execute_action(undone, Action::Redo, 0).unwrap();
    assert_eq!(redone.player(0).completed_objectives.len(), 1);
    let undone = try_execute_action(redone, Action::Undo, 0).unwrap();
    let skipped = respond(undone, false);
    assert_eq!(skipped.wonderful_instant_from, boundary);
    assert!(skipped.player(0).objective_cards.contains(&32));
    assert!(!offered(&reload(&skipped, GameContext::Play)));
}
