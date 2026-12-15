//! Preserve recorded Roads battles while applying one-space retreats to new attacks.
use crate::{
    action::{Action, try_execute_action},
    cache::Cache,
    content::persistent_events::EventResponse,
    game::{Game, GameContext},
    game_api::log_length,
    game_data::GameData,
    game_setup::{GameSetupBuilder, setup_game},
    movement::{MoveUnits, MovementAction},
    playing_actions::PlayingAction,
    position::Position,
    replay::replay,
    resource_pile::ResourcePile,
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
    let mut data: serde_json::Value =
        serde_json::from_str(include_str!("../tests/test_games/combat/retreat.json")).unwrap();
    data["players"][0]["cities"]
        .as_array_mut()
        .unwrap()
        .truncate(1);
    data["players"][0]["advances"] = serde_json::json!(["Farming", "Mining", "Tactics", "Roads"]);
    for (player, position) in [(0, "A1"), (1, "C1")] {
        data["players"][player]["units"] = serde_json::json!([
            {"id": 0, "position": position, "unit_type": "Infantry"}
        ]);
        data["players"][player]["next_unit_id"] = serde_json::json!(1);
    }
    data["map"]["tiles"] =
        serde_json::json!([["A1", "Fertile"], ["B1", "Mountain"], ["C1", "Barren"]]);
    data["dice_roll_outcomes"] = serde_json::json!([0, 0]);
    data["asynchronous_combat_from"] = serde_json::json!(0);
    data["finalized_combat_from"] = serde_json::json!(0);
    load(data)
}

fn attack() -> Action {
    Action::Movement(MovementAction::Move(MoveUnits::new(
        vec![0],
        Position::from_offset("C1"),
        None,
        ResourcePile::food(1) + ResourcePile::ore(1),
    )))
}

#[test]
fn recorded_roads_attacks_reconstruct_old_and_new_retreat_destinations() {
    for legacy in [true, false] {
        let mut initial = before_battle();
        initial.roads_retreat_from = Some(if legacy { usize::MAX } else { 0 });
        initial.historical_actions = legacy;
        let initial_save = save(&initial);
        let actions = [attack(), Action::Response(EventResponse::Bool(true))];
        let mut recorded = initial;
        let mut states = vec![];
        for (index, action) in actions.iter().enumerate() {
            recorded = try_execute_action(recorded, action.clone(), 0).unwrap();
            let expected = if index == 0 || legacy { "A1" } else { "B1" };
            assert_eq!(
                recorded.player(0).get_unit(0).position,
                Position::from_offset(expected)
            );
            states.push(save(&recorded));
            recorded = load(states.last().unwrap().clone());
            recorded.historical_actions = legacy;
        }
        assert!(recorded.events.is_empty());
        let mut historical = load(initial_save);
        historical.historical_actions = true;
        for (action, expected) in actions.iter().zip(states) {
            historical = try_execute_action(historical, action.clone(), 0).unwrap();
            assert_eq!(save(&historical), expected, "legacy={legacy}");
        }
    }
}

#[test]
fn old_pending_roads_battle_stays_at_origin_but_new_live_attack_uses_intermediate() {
    let mut old = before_battle();
    old.roads_retreat_from = Some(usize::MAX);
    old.historical_actions = true;
    let pending = try_execute_action(old, attack(), 0).unwrap();
    let loaded = load(save(&pending));
    let ended = try_execute_action(loaded, Action::Response(EventResponse::Bool(true)), 0).unwrap();
    assert_eq!(
        ended.player(0).get_unit(0).position,
        Position::from_offset("A1")
    );

    let mut live = before_battle();
    live.roads_retreat_from = None;
    let pending = try_execute_action(live, attack(), 0).unwrap();
    assert!(pending.roads_retreat_from.is_some());
    let ended = try_execute_action(
        load(save(&pending)),
        Action::Response(EventResponse::Bool(true)),
        0,
    )
    .unwrap();
    assert_eq!(
        ended.player(0).get_unit(0).position,
        Position::from_offset("B1")
    );
}

#[test]
fn roads_retreat_boundary_survives_full_partial_replay_and_missing_legacy_marker() {
    let game = setup_game(
        &GameSetupBuilder::new(2)
            .seed("roads-retreat-boundary".into())
            .build(),
    );
    assert_eq!(game.roads_retreat_from, Some(0));
    let player = game.active_player();
    let game = try_execute_action(game, Action::Playing(PlayingAction::EndTurn), player).unwrap();
    let first_turn = log_length(&game);
    let player = game.active_player();
    let game = try_execute_action(game, Action::Playing(PlayingAction::EndTurn), player).unwrap();
    let saved = save(&game);
    assert_eq!(load(saved.clone()).roads_retreat_from, Some(0));
    for cursor in [None, Some(first_turn), Some(log_length(&game))] {
        let restored = replay(serde_json::from_value(saved.clone()).unwrap(), cursor).unwrap();
        assert_eq!(restored.roads_retreat_from, Some(0));
    }
    let mut old = saved;
    old.as_object_mut().unwrap().remove("roads_retreat_from");
    for cursor in [None, Some(first_turn), Some(log_length(&game))] {
        let restored = replay(serde_json::from_value(old.clone()).unwrap(), cursor).unwrap();
        assert_eq!(
            restored.roads_retreat_from,
            Some(cursor.unwrap_or(log_length(&game)) + 1)
        );
    }
}
