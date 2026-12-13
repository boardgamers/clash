use crate::action::{Action, try_execute_action};
use crate::cache::Cache;
use crate::card::HandCard;
use crate::content::persistent_events::{EventResponse, PersistentEventType};
use crate::game::{Game, GameContext, GameState};
use crate::game_data::GameData;
use crate::game_setup::{GameSetupBuilder, setup_game};
use crate::playing_actions::PlayingAction;
use crate::replay::{ReplayGameData, replay};

fn final_turn_fixture() -> Game {
    let data: GameData = serde_json::from_str(include_str!(
        "../../../tests/test_games/objective_cards/status_phase/colony.json"
    ))
    .unwrap();
    let cache = Cache::new(&data.options);
    Game::from_data(data, cache, GameContext::Play)
}

fn saved(game: &Game) -> serde_json::Value {
    serde_json::to_value(game.cloned_data()).unwrap()
}

fn restored(value: serde_json::Value) -> Game {
    let data: GameData = serde_json::from_value(value).unwrap();
    let cache = Cache::new(&data.options);
    Game::from_data(data, cache, GameContext::Play)
}

fn end_turn(game: Game) -> Game {
    let player = game.active_player();
    try_execute_action(game, Action::Playing(PlayingAction::EndTurn), player).unwrap()
}

#[test]
fn final_turn_automatically_completes_objectives_without_a_manual_prompt() {
    let mut game = final_turn_fixture();
    game.final_objectives_from = Some(0);
    let game = end_turn(restored(saved(&game)));
    assert_eq!(game.final_objectives_from, Some(0));
    assert_eq!(game.state, GameState::Finished);
    assert!(
        !game
            .events
            .iter()
            .any(|e| matches!(e.event_type, PersistentEventType::SelectObjectives(_)))
    );
    assert!(game.player(1).objective_cards.is_empty());
    assert_eq!(game.player(1).completed_objectives.len(), 2);
    assert_eq!(
        restored(saved(&game)).player(1).completed_objectives.len(),
        2
    );
}

#[test]
fn recorded_final_boundary_matches_live_completion_without_responses() {
    let mut before = final_turn_fixture();
    before.final_objectives_from = Some(0);
    let live = end_turn(restored(saved(&before)));
    let mut historical = restored(saved(&before));
    historical.historical_actions = true;
    let reconstructed = end_turn(historical);

    assert_eq!(live.state, GameState::Finished);
    assert_eq!(reconstructed.state, GameState::Finished);
    assert_eq!(reconstructed.final_objectives_from, Some(0));
    assert!(
        !reconstructed
            .events
            .iter()
            .any(|e| matches!(e.event_type, PersistentEventType::SelectObjectives(_)))
    );
    for player in 0..live.players.len() {
        assert_eq!(
            reconstructed.player(player).completed_objectives,
            live.player(player).completed_objectives
        );
        assert_eq!(
            reconstructed.player(player).resources,
            live.player(player).resources
        );
        assert_eq!(
            reconstructed.player(player).objective_cards,
            live.player(player).objective_cards
        );
    }
    assert!(reconstructed.log == live.log);
}

#[test]
fn historical_final_turn_preserves_manual_objective_prompts() {
    let mut legacy = final_turn_fixture();
    assert!(legacy.final_objectives_from.is_none());
    let raw = saved(&legacy);
    assert!(raw.get("final_objectives_from").is_none());
    legacy = restored(raw);
    // Simulate an all-legacy replay: no historical prompt crosses the boundary.
    legacy.final_objectives_from = Some(usize::MAX);
    legacy.historical_actions = true;
    let mut game = end_turn(legacy);
    assert!(
        game.events
            .iter()
            .any(|e| matches!(e.event_type, PersistentEventType::SelectObjectives(_)))
    );
    assert!(game.player(1).completed_objectives.is_empty());
    assert!(game.player(1).objective_cards.contains(&17));
    let player = game.active_player();
    game = try_execute_action(
        game,
        Action::Response(EventResponse::SelectHandCards(vec![
            HandCard::ObjectiveCard(17),
        ])),
        player,
    )
    .unwrap();
    assert!(
        game.player(1)
            .completed_objectives
            .iter()
            .any(|o| o.card == 17)
    );
}

#[test]
fn recorded_marker_round_trips_through_save_and_full_and_partial_replay() {
    let game = setup_game(
        &GameSetupBuilder::new(2)
            .seed("final-objectives-replay-marker".into())
            .build(),
    );
    assert_eq!(game.final_objectives_from, Some(0));
    let game = end_turn(game);
    let save = saved(&game);
    assert_eq!(save["final_objectives_from"], 0);
    assert_eq!(restored(save.clone()).final_objectives_from, Some(0));

    let history: ReplayGameData = serde_json::from_value(save.clone()).unwrap();
    let full = replay(history, None).unwrap();
    assert_eq!(full.final_objectives_from, Some(0));
    let at = crate::game_api::log_length(&game);
    let partial = replay(serde_json::from_value(save.clone()).unwrap(), Some(at)).unwrap();
    assert_eq!(partial.final_objectives_from, Some(0));
    assert_eq!(saved(&full)["final_objectives_from"], 0);

    let mut legacy = save;
    legacy
        .as_object_mut()
        .unwrap()
        .remove("final_objectives_from");
    let previous = replay(serde_json::from_value(legacy).unwrap(), None).unwrap();
    assert_eq!(previous.final_objectives_from, Some(at + 1));
    assert_eq!(
        restored(saved(&previous)).final_objectives_from,
        Some(at + 1)
    );
}
