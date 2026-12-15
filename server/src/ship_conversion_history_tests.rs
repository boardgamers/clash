//! Keep recorded Viking landings reproducible while fixing new conversions.
use crate::{
    action::{Action, try_execute_action},
    cache::Cache,
    content::persistent_events::EventResponse,
    game::{Game, GameContext, GameState},
    game_api::log_length,
    game_data::GameData,
    game_setup::{GameSetupBuilder, setup_game},
    movement::{MoveUnits, MovementAction, MovementRestriction},
    playing_actions::PlayingAction,
    position::Position,
    replay::replay,
    resource_pile::ResourcePile,
    unit::UnitType,
};

fn save(game: &Game) -> serde_json::Value {
    serde_json::to_value(game.cloned_data()).unwrap()
}

fn load(data: serde_json::Value) -> Game {
    let data: GameData = serde_json::from_value(data).unwrap();
    let cache = Cache::new(&data.options);
    Game::from_data(data, cache, GameContext::Play)
}

// A real Vikings Ship Construction fixture, with two ships and one transported
// infantry on D2. C2 is Forest; the second ship has no passengers.
fn before_landing() -> Game {
    let mut data: serde_json::Value = serde_json::from_str(include_str!(
        "../tests/test_games/civilizations/vikings/ship_construction.json"
    ))
    .unwrap();
    data["players"][0]["units"] = serde_json::json!([
        {"id": 3, "position": "D2", "unit_type": "Ship"},
        {"id": 4, "position": "D2", "unit_type": "Infantry", "carrier_id": 3},
        {"id": 6, "position": "D2", "unit_type": "Ship"}
    ]);
    load(data)
}

fn land() -> Action {
    Action::Movement(MovementAction::Move(MoveUnits::new(
        vec![3, 6],
        Position::from_offset("C2"),
        None,
        ResourcePile::empty(),
    )))
}

fn convert_to_infantry() -> Action {
    Action::Response(EventResponse::SelectUnits(vec![]))
}

fn cargo_move() -> Action {
    Action::Movement(MovementAction::Move(MoveUnits::new(
        vec![4],
        Position::from_offset("D1"),
        None,
        ResourcePile::empty(),
    )))
}

fn assert_landing(game: &Game, legacy: bool) {
    let p = game.player(0);
    for id in [3, 4, 6] {
        let unit = p.get_unit(id);
        assert_eq!(unit.position, Position::from_offset("C2"));
        assert_eq!(unit.unit_type, UnitType::Infantry);
        assert_eq!(unit.carrier_id, None);
        assert_eq!(
            unit.movement_restrictions
                .contains(&MovementRestriction::Forest),
            !legacy,
            "unit {id}, legacy={legacy}"
        );
    }
    let GameState::Movement(m) = &game.state else {
        panic!("expected a movement state");
    };
    assert_eq!(m.movement_actions_left, 2);
    assert_eq!(m.moved_units.contains(&4), !legacy);
    assert!(m.moved_units.contains(&3));
    assert!(m.moved_units.contains(&6));
}

#[test]
fn recorded_old_cargo_followup_and_new_landing_reconstruct_across_save_load() {
    for legacy in [true, false] {
        let mut initial = before_landing();
        initial.ship_conversion_movement_from = Some(if legacy { usize::MAX } else { 0 });
        initial.historical_actions = legacy;
        let initial_save = save(&initial);
        let actions = if legacy {
            vec![land(), convert_to_infantry(), cargo_move()]
        } else {
            vec![land(), convert_to_infantry()]
        };
        let mut recorded = initial;
        let mut states = vec![];
        for (index, action) in actions.iter().enumerate() {
            recorded = try_execute_action(recorded, action.clone(), 0).unwrap();
            if index == 0 {
                assert_eq!(recorded.events.len(), 1);
                assert_eq!(recorded.player(0).get_unit(4).carrier_id, Some(3));
            } else if index == 1 {
                assert!(recorded.events.is_empty());
                assert_landing(&recorded, legacy);
                if !legacy {
                    assert!(try_execute_action(recorded.clone(), cargo_move(), 0).is_err());
                }
            } else {
                assert_eq!(
                    recorded.player(0).get_unit(4).position,
                    Position::from_offset("D1")
                );
            }
            states.push(save(&recorded));
            recorded = load(states.last().unwrap().clone());
            recorded.historical_actions = legacy;
        }
        let mut historical = load(initial_save);
        historical.historical_actions = true;
        for (action, expected) in actions.iter().zip(states) {
            historical = try_execute_action(historical, action.clone(), 0).unwrap();
            assert_eq!(save(&historical), expected, "legacy={legacy}");
        }
    }
}

// With all four Settler pieces already in use, the allowed selection is 0..=0.
// This request is silently skipped by the generic multi-choice handler. The
// Viking landing still needs to finish the conversion in the corrected format;
// retained old records must keep their original (unconverted) result.
#[test]
fn forced_zero_settlers_autoconverts_only_under_new_rules() {
    for legacy in [true, false] {
        let mut game = before_landing();
        let mut data = save(&game);
        for id in 10..14 {
            data["players"][0]["units"]
                .as_array_mut()
                .unwrap()
                .push(serde_json::json!({
                    "id": id, "position": "E2", "unit_type": "Settler"
                }));
        }
        data["players"][0]["next_unit_id"] = serde_json::json!(14);
        game = load(data);
        assert_eq!(game.player(0).available_units().settlers, 0);
        game.ship_conversion_movement_from = Some(if legacy { usize::MAX } else { 0 });
        game.historical_actions = legacy;
        let initial_save = save(&game);
        let recorded = try_execute_action(game, land(), 0).unwrap();
        assert!(recorded.events.is_empty());
        if legacy {
            assert_eq!(recorded.player(0).get_unit(3).unit_type, UnitType::Ship);
            assert_eq!(recorded.player(0).get_unit(6).unit_type, UnitType::Ship);
            assert_eq!(recorded.player(0).get_unit(4).carrier_id, Some(3));
        } else {
            assert_landing(&recorded, false);
        }
        let expected = save(&recorded);
        assert_eq!(save(&load(expected.clone())), expected);
        let mut historical = load(initial_save);
        historical.historical_actions = true;
        let reconstructed = try_execute_action(historical, land(), 0).unwrap();
        assert_eq!(save(&reconstructed), expected, "legacy={legacy}");
    }
}

#[test]
fn pending_old_landing_response_uses_new_rules_when_played_live() {
    let mut old = before_landing();
    old.ship_conversion_movement_from = Some(usize::MAX);
    old.historical_actions = true;
    let pending = try_execute_action(old, land(), 0).unwrap();
    let saved = save(&pending);

    let mut historical = load(saved.clone());
    historical.historical_actions = true;
    let historical = try_execute_action(historical, convert_to_infantry(), 0).unwrap();
    assert_landing(&historical, true);

    // Actual pre-upgrade saves have no new marker, rather than the synthetic
    // far-future marker used above to produce their legacy pending state.
    let mut saved = saved;
    saved
        .as_object_mut()
        .unwrap()
        .remove("ship_conversion_movement_from");
    let live = try_execute_action(load(saved), convert_to_infantry(), 0).unwrap();
    assert_landing(&live, false);
    assert_eq!(live.ship_conversion_movement_from, Some(log_length(&live)));
    assert!(try_execute_action(live.clone(), cargo_move(), 0).is_err());
    let undone = try_execute_action(live, Action::Undo, 0).unwrap();
    let redone = try_execute_action(undone, Action::Redo, 0).unwrap();
    assert_landing(&redone, false);
}

#[test]
fn conversion_boundary_survives_full_partial_replay_and_missing_legacy_marker() {
    let game = setup_game(
        &GameSetupBuilder::new(2)
            .seed("ship-conversion-movement-boundary".into())
            .build(),
    );
    assert_eq!(game.ship_conversion_movement_from, Some(0));
    let player = game.active_player();
    let game = try_execute_action(game, Action::Playing(PlayingAction::EndTurn), player).unwrap();
    let first_turn = log_length(&game);
    let player = game.active_player();
    let game = try_execute_action(game, Action::Playing(PlayingAction::EndTurn), player).unwrap();
    let saved = save(&game);
    assert_eq!(load(saved.clone()).ship_conversion_movement_from, Some(0));
    for cursor in [None, Some(first_turn), Some(log_length(&game))] {
        let restored = replay(serde_json::from_value(saved.clone()).unwrap(), cursor).unwrap();
        assert_eq!(restored.ship_conversion_movement_from, Some(0));
    }
    let mut old = saved;
    old.as_object_mut()
        .unwrap()
        .remove("ship_conversion_movement_from");
    for cursor in [None, Some(first_turn), Some(log_length(&game))] {
        let restored = replay(serde_json::from_value(old.clone()).unwrap(), cursor).unwrap();
        assert_eq!(
            restored.ship_conversion_movement_from,
            Some(cursor.unwrap_or(log_length(&game)) + 1)
        );
    }
}

#[test]
fn conversion_boundary_survives_undo_redo_and_clamps_on_new_branch() {
    let mut old = before_landing();
    old.ship_conversion_movement_from = Some(usize::MAX);
    old.historical_actions = true;
    let pending = try_execute_action(old, land(), 0).unwrap();
    let converted = try_execute_action(pending, convert_to_infantry(), 0).unwrap();
    assert_landing(&converted, true);
    let undone = try_execute_action(load(save(&converted)), Action::Undo, 0).unwrap();
    assert_eq!(undone.ship_conversion_movement_from, Some(usize::MAX));
    let redone = try_execute_action(undone.clone(), Action::Redo, 0).unwrap();
    assert_landing(&redone, true);
    assert_eq!(redone.ship_conversion_movement_from, Some(usize::MAX));

    // Replacing an undone historical answer with a live answer must not leave
    // the replacement after the old switch point.
    let branched = try_execute_action(undone, convert_to_infantry(), 0).unwrap();
    assert_landing(&branched, false);
    assert_ne!(branched.ship_conversion_movement_from, Some(usize::MAX));
}
