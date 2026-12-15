//! Ship Construction lands the *final* army/settler types and their passengers.
//! Keep the separate ordinary ship-transport/disembark path legal.
mod common;

use common::{JsonTest, move_action};
use server::action::{Action, try_execute_action};
use server::content::persistent_events::EventResponse;
use server::game::{Game, GameContext, GameState};
use server::leader::Leader;
use server::map::Terrain;
use server::movement::{MovementAction, MovementRestriction};
use server::position::Position;
use server::unit::{Unit, UnitType};

const VIKINGS: JsonTest = JsonTest::child("civilizations", "vikings");

fn pos(s: &str) -> Position {
    Position::from_offset(s)
}

fn reload(game: &Game) -> Game {
    let data = serde_json::from_value(serde_json::to_value(game.cloned_data()).unwrap()).unwrap();
    Game::from_data(data, game.cache.clone(), GameContext::Play)
}

fn landing(terrain: Terrain, two_ships: bool, leader: bool) -> Game {
    let mut game = VIKINGS.load_game("ship_construction");
    // This is a new synthetic action, not an already recorded legacy conversion.
    game.ship_conversion_movement_from = Some(0);
    game.map.tiles.insert(pos("C2"), terrain);
    let p = game.player_mut(0);
    p.units.clear();
    p.units.push(Unit::new(0, pos("D2"), UnitType::Ship, 3));
    let mut infantry = Unit::new(0, pos("D2"), UnitType::Infantry, 4);
    infantry.carrier_id = Some(3);
    p.units.push(infantry);
    if two_ships {
        p.units.push(Unit::new(0, pos("D2"), UnitType::Ship, 6));
    }
    if leader {
        p.recruited_leaders.push(Leader::Ragnar);
        let mut ragnar = Unit::new(0, pos("D2"), UnitType::Leader(Leader::Ragnar), 7);
        ragnar.carrier_id = Some(if two_ships { 6 } else { 3 });
        p.units.push(ragnar);
    }
    // Keep another group available so automatic conversions do not finish the
    // whole Move action before we inspect its consumed-unit accounting.
    p.units.push(Unit::new(0, pos("D1"), UnitType::Cavalry, 8));
    p.next_unit_id = 9;
    game
}

fn movement(game: &Game) -> &server::movement::MoveState {
    let GameState::Movement(state) = &game.state else {
        panic!("expected Movement after landing, got {:?}", game.state);
    };
    state
}

fn land(mut game: Game, ships: &[u32], settlers: &[u32], resume: bool) -> Game {
    let resources = game.player(0).resources.clone();
    game = try_execute_action(game, move_action(ships.to_vec(), pos("C2")), 0).unwrap();
    assert!(
        game.current_event_handler().is_some(),
        "expected manual settler choice"
    );
    // A ship is on land while the selection is pending; terrain belongs to its
    // converted type and must not be assigned prematurely to the Ship.
    for &id in ships {
        assert_eq!(game.player(0).get_unit(id).unit_type, UnitType::Ship);
        assert!(game.player(0).get_unit(id).movement_restrictions.is_empty());
    }
    let moves_left = movement(&game).movement_actions_left;
    if resume {
        game = reload(&game);
    }
    game = try_execute_action(
        game,
        Action::Response(EventResponse::SelectUnits(settlers.to_vec())),
        0,
    )
    .unwrap();
    assert_eq!(movement(&game).movement_actions_left, moves_left);
    assert_eq!(
        game.player(0).resources,
        resources,
        "conversion charged twice"
    );
    game
}

fn assert_landed(game: &Game, ids: &[u32]) {
    for &id in ids {
        let unit = game.player(0).get_unit(id);
        assert_eq!(unit.position, pos("C2"), "unit {id} was not landed");
        assert_eq!(unit.carrier_id, None, "unit {id} remained on a carrier");
        assert!(
            movement(game).moved_units.contains(&id),
            "unit {id} can move twice in one Move action"
        );
    }
    let mut moved = movement(game).moved_units.clone();
    moved.sort_unstable();
    moved.dedup();
    assert_eq!(moved.len(), ids.len(), "a unit was counted twice or missed");
}

#[test]
fn two_ships_split_settler_infantry_and_unload_infantry_leader_in_forest() {
    for resume in [false, true] {
        let game = land(landing(Terrain::Forest, true, true), &[3, 6], &[6], resume);
        assert_landed(&game, &[3, 4, 6, 7]);
        assert_eq!(game.player(0).get_unit(3).unit_type, UnitType::Infantry);
        assert_eq!(game.player(0).get_unit(6).unit_type, UnitType::Settler);
        for id in [3, 4, 7] {
            assert!(
                game.player(0)
                    .get_unit(id)
                    .movement_restrictions
                    .contains(&MovementRestriction::Forest),
                "landed army {id} must retain Forest"
            );
        }
        assert!(
            !game
                .player(0)
                .get_unit(6)
                .movement_restrictions
                .contains(&MovementRestriction::Forest),
            "a Settler is not an army"
        );
        for id in [3, 4, 6, 7] {
            assert!(
                try_execute_action(game.clone(), move_action(vec![id], pos("D1")), 0).is_err(),
                "landed unit {id} moved a second time in the same Movement action"
            );
        }
        let stopped = try_execute_action(game, Action::Movement(MovementAction::Stop), 0).unwrap();
        assert!(
            try_execute_action(stopped.clone(), move_action(vec![3], pos("C1")), 0).is_err(),
            "Forest infantry cannot attack this turn"
        );
        assert!(
            try_execute_action(stopped.clone(), move_action(vec![4], pos("C1")), 0).is_err(),
            "Forest passenger cannot attack this turn"
        );
        assert!(
            try_execute_action(stopped, move_action(vec![3], pos("D1")), 0).is_ok(),
            "Forest infantry can move peacefully in a NEW Move action"
        );
    }
}

#[test]
fn forced_all_infantry_zero_settler_selection_still_resolves_terrain_and_cargo() {
    for terrain in [
        Terrain::Forest,
        Terrain::Exhausted(Box::new(Terrain::Forest)),
    ] {
        let mut game = landing(terrain, false, false);
        game.player_mut(0).held_units.settlers = 4; // range 0..=0: no prompt/callback needed
        let before = game.player(0).resources.clone();
        let game = try_execute_action(game, move_action(vec![3], pos("C2")), 0).unwrap();
        assert!(game.current_event_handler().is_none());
        assert_landed(&game, &[3, 4]);
        assert_eq!(game.player(0).get_unit(3).unit_type, UnitType::Infantry);
        for id in [3, 4] {
            assert!(
                game.player(0)
                    .get_unit(id)
                    .movement_restrictions
                    .contains(&MovementRestriction::Forest)
            );
        }
        assert_eq!(game.player(0).resources, before);
        let stopped = try_execute_action(game, Action::Movement(MovementAction::Stop), 0).unwrap();
        assert!(try_execute_action(stopped.clone(), move_action(vec![4], pos("C1")), 0).is_err());
        assert!(try_execute_action(stopped, move_action(vec![4], pos("D1")), 0).is_ok());
    }
}

#[test]
fn forced_all_settlers_do_not_inherit_army_forest_and_unloaded_armies_do() {
    let mut game = landing(Terrain::Forest, false, true);
    // Fifteen held infantry plus the passenger exhaust the 16 infantry pieces.
    game.player_mut(0).held_units.infantry = 15;
    let game = try_execute_action(game, move_action(vec![3], pos("C2")), 0).unwrap();
    assert!(game.current_event_handler().is_none());
    assert_landed(&game, &[3, 4, 7]);
    assert_eq!(game.player(0).get_unit(3).unit_type, UnitType::Settler);
    assert!(
        !game
            .player(0)
            .get_unit(3)
            .movement_restrictions
            .contains(&MovementRestriction::Forest)
    );
    for id in [4, 7] {
        assert!(
            game.player(0)
                .get_unit(id)
                .movement_restrictions
                .contains(&MovementRestriction::Forest)
        );
    }
}

#[test]
fn mountain_and_exhausted_mountain_stop_every_landed_unit_even_with_longships() {
    for terrain in [
        Terrain::Mountain,
        Terrain::Exhausted(Box::new(Terrain::Mountain)),
    ] {
        let mut game = landing(terrain, true, true);
        game.player_mut(0)
            .special_advances
            .insert(serde_json::from_value(serde_json::json!("Longships")).unwrap());
        let game = land(game, &[3, 6], &[6], true);
        assert_landed(&game, &[3, 4, 6, 7]);
        for id in [3, 4, 6, 7] {
            assert!(
                game.player(0)
                    .get_unit(id)
                    .movement_restrictions
                    .contains(&MovementRestriction::Mountain),
                "mountain must stop final land unit {id}, not treat it as a Longship"
            );
        }
        let stopped = try_execute_action(game, Action::Movement(MovementAction::Stop), 0).unwrap();
        for id in [3, 4, 6, 7] {
            assert!(
                try_execute_action(stopped.clone(), move_action(vec![id], pos("D1")), 0).is_err(),
                "mountain unit {id} escaped in a new Move action"
            );
        }
    }
}

#[test]
fn manual_conversion_undo_redo_restores_passengers_restrictions_and_move_budget() {
    let mut game = landing(Terrain::Mountain, false, true);
    game = try_execute_action(game, move_action(vec![3], pos("C2")), 0).unwrap();
    let pending = reload(&game);
    game = try_execute_action(
        game,
        Action::Response(EventResponse::SelectUnits(vec![])),
        0,
    )
    .unwrap();
    let resolved = serde_json::to_value(game.cloned_data()).unwrap();
    assert_landed(&game, &[3, 4, 7]);
    let undone = try_execute_action(game, Action::Undo, 0).unwrap();
    assert_eq!(undone.player(0).get_unit(3).unit_type, UnitType::Ship);
    assert_eq!(undone.player(0).get_unit(4).carrier_id, Some(3));
    assert_eq!(undone.player(0).get_unit(7).carrier_id, Some(3));
    assert_eq!(
        movement(&undone).movement_actions_left,
        movement(&pending).movement_actions_left
    );
    let redone = try_execute_action(undone, Action::Redo, 0).unwrap();
    assert_landed(&redone, &[3, 4, 7]);
    for id in [3, 4, 7] {
        assert!(
            redone
                .player(0)
                .get_unit(id)
                .movement_restrictions
                .contains(&MovementRestriction::Mountain)
        );
    }
    assert_eq!(
        serde_json::to_value(redone.cloned_data()).unwrap()["players"],
        resolved["players"]
    );
    assert_eq!(
        movement(&redone).movement_actions_left,
        movement(&pending).movement_actions_left
    );
}

#[test]
fn ordinary_sea_transport_still_allows_explicit_disembark_after_ship_move() {
    let mut game = landing(Terrain::Forest, false, false);
    game = try_execute_action(game, move_action(vec![3], pos("C3")), 0).unwrap();
    assert_eq!(game.player(0).get_unit(4).position, pos("C3"));
    assert_eq!(game.player(0).get_unit(4).carrier_id, Some(3));
    assert!(!movement(&game).moved_units.contains(&4));
    game = try_execute_action(game, move_action(vec![4], pos("C2")), 0).unwrap();
    assert_eq!(game.player(0).get_unit(3).position, pos("C3"));
    assert_eq!(game.player(0).get_unit(4).carrier_id, None);
    assert!(
        game.player(0)
            .get_unit(4)
            .movement_restrictions
            .contains(&MovementRestriction::Forest)
    );
}
