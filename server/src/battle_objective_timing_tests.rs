//! Record and reconstruct both battle-response orders from the same synthetic
//! pre-battle position. Full from-init replay separately checks marker plumbing.
use crate::{
    action::{Action, try_execute_action},
    cache::Cache,
    card::HandCard,
    city::City,
    content::persistent_events::{EventResponse, PersistentEventRequest},
    game::{Game, GameContext},
    game_api::log_length,
    game_data::GameData,
    game_setup::{GameSetupBuilder, setup_game},
    movement::{MoveUnits, MovementAction},
    playing_actions::PlayingAction,
    position::Position,
    replay::replay,
    resource_pile::ResourcePile,
    unit::{Unit, UnitType},
};

fn save(game: &Game) -> serde_json::Value {
    serde_json::to_value(game.cloned_data()).unwrap()
}

fn load(data: serde_json::Value) -> Game {
    let data: GameData = serde_json::from_value(data).unwrap();
    let cache = Cache::new(&data.options);
    Game::from_data(data, cache, GameContext::Play)
}

fn before_battle() -> Game {
    let mut data: serde_json::Value = serde_json::from_str(include_str!(
        "../tests/test_games/tactics_cards/heavy_resistance.json"
    ))
    .unwrap();
    for player in data["players"].as_array_mut().unwrap() {
        player["objective_cards"] = serde_json::json!([]);
        player["action_cards"] = serde_json::json!([]);
        player["advances"] = serde_json::json!(["Farming", "Mining", "Tactics"]);
    }
    data["players"][1]["objective_cards"] = serde_json::json!([27]);
    let mut game = load(data);
    for (player, position, count) in [(0, "C2", 4), (1, "C1", 2)] {
        game.players[player].units = (0..count)
            .map(|id| {
                Unit::new(
                    player,
                    Position::from_offset(position),
                    UnitType::Infantry,
                    id,
                )
            })
            .collect();
        game.players[player].next_unit_id = count;
    }
    for position in ["B1", "B3"] {
        game.players[1]
            .cities
            .push(City::new(1, Position::from_offset(position)));
    }
    game.dice_roll_outcomes = vec![11; 6];
    game
}

fn battle_move() -> Action {
    Action::Movement(MovementAction::Move(MoveUnits::new(
        vec![0, 1, 2, 3],
        Position::from_offset("C1"),
        None,
        ResourcePile::empty(),
    )))
}

fn claim() -> Action {
    Action::Response(EventResponse::SelectHandCards(vec![
        HandCard::ObjectiveCard(27),
    ]))
}

fn settler() -> Action {
    Action::Response(EventResponse::SelectPositions(vec![Position::from_offset(
        "B1",
    )]))
}

#[test]
fn recorded_old_and_new_battle_orders_reconstruct_without_reinterpreting_responses() {
    for legacy in [false, true] {
        let mut initial = before_battle();
        initial.battle_objectives_from = Some(if legacy { usize::MAX } else { 1 });
        initial.historical_actions = legacy;
        let initial_save = save(&initial);
        let actions = if legacy {
            vec![(0, battle_move()), (1, settler()), (1, claim())]
        } else {
            vec![(0, battle_move()), (1, claim()), (1, settler())]
        };
        let mut recorded = initial;
        let mut states = vec![];
        for (index, (player, action)) in actions.iter().enumerate() {
            recorded = try_execute_action(recorded, action.clone(), *player).unwrap();
            if index == 0 {
                assert_eq!(recorded.events.len(), if legacy { 1 } else { 2 });
                assert_eq!(
                    matches!(
                        &recorded.current_event_handler().unwrap().request,
                        PersistentEventRequest::SelectPositions(_)
                    ),
                    legacy,
                );
            }
            states.push(save(&recorded));
            // Every pending response must survive an ordinary save/load.
            recorded = load(states.last().unwrap().clone());
            recorded.historical_actions = legacy;
        }
        assert!(recorded.events.is_empty());
        assert_eq!(recorded.players[1].completed_objectives.len(), 1);
        assert_eq!(
            recorded.players[1]
                .units
                .iter()
                .filter(|u| u.unit_type == UnitType::Settler)
                .count(),
            1
        );

        let mut historical = load(initial_save);
        historical.historical_actions = true;
        for ((player, action), expected) in actions.iter().zip(states) {
            historical = try_execute_action(historical, action.clone(), *player).unwrap();
            assert_eq!(save(&historical), expected, "legacy={legacy}");
        }
    }
}

#[test]
fn battle_boundary_survives_full_partial_replay_and_missing_legacy_marker() {
    let game = setup_game(
        &GameSetupBuilder::new(2)
            .seed("battle-objective-boundary".into())
            .build(),
    );
    assert_eq!(game.battle_objectives_from, Some(0));
    let player = game.active_player();
    let game = try_execute_action(game, Action::Playing(PlayingAction::EndTurn), player).unwrap();
    let first_turn = log_length(&game);
    let player = game.active_player();
    let game = try_execute_action(game, Action::Playing(PlayingAction::EndTurn), player).unwrap();
    let saved = save(&game);
    assert_eq!(load(saved.clone()).battle_objectives_from, Some(0));
    for cursor in [None, Some(first_turn), Some(log_length(&game))] {
        let restored = replay(serde_json::from_value(saved.clone()).unwrap(), cursor).unwrap();
        assert_eq!(restored.battle_objectives_from, Some(0));
    }
    let mut old = saved;
    old.as_object_mut()
        .unwrap()
        .remove("battle_objectives_from");
    for cursor in [None, Some(first_turn), Some(log_length(&game))] {
        let restored = replay(serde_json::from_value(old.clone()).unwrap(), cursor).unwrap();
        assert_eq!(
            restored.battle_objectives_from,
            Some(cursor.unwrap_or(log_length(&game)) + 1)
        );
    }
}
