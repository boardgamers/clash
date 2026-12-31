use crate::common::{JsonTest, TestAction, move_action};
use server::action::Action;
use server::card::HandCard;
use server::content::persistent_events::EventResponse;
use server::game::Game;
use server::movement::MoveUnits;
use server::movement::MovementAction::Move;
use server::movement::possible_move_routes;
use server::position::Position;
use server::resource_pile::ResourcePile;
use server::unit::set_unit_position;

mod common;

const JSON: JsonTest = JsonTest::new("movement");

#[test]
fn test_movement() {
    JSON.test(
        "movement",
        vec![TestAction::undoable(
            0,
            move_action(vec![4], Position::from_offset("B3")),
        )],
    );
}

#[test]
fn test_explore_choose() {
    JSON.test(
        "explore_choose",
        vec![TestAction::not_undoable(
            1,
            move_action(vec![0], Position::from_offset("C7")),
        )],
    );
}

#[test]
fn test_explore_auto_no_walk_on_water() {
    JSON.test(
        "explore_auto_no_walk_on_water",
        vec![TestAction::not_undoable(
            0,
            move_action(vec![0], Position::from_offset("B2")),
        )],
    );
}

#[test]
fn test_explore_auto_adjacent_water() {
    JSON.test(
        "explore_auto_adjacent_water",
        vec![TestAction::not_undoable(
            0,
            move_action(vec![0], Position::from_offset("C7")),
        )],
    );
}

#[test]
fn test_explore_auto_water_outside() {
    JSON.test(
        "explore_auto_water_outside",
        vec![TestAction::not_undoable(
            1,
            move_action(vec![1], Position::from_offset("F5")),
        )],
    );
}

#[test]
fn test_explore_resolution() {
    JSON.test(
        "explore_resolution",
        vec![
            TestAction::not_undoable(1, move_action(vec![0], Position::from_offset("D6"))),
            TestAction::undoable(1, Action::Response(EventResponse::ExploreResolution(3))),
        ],
    );
}

#[test]
fn test_ship_transport() {
    JSON.test(
        "ship_transport",
        vec![TestAction::undoable(
            0,
            move_action(vec![7], Position::from_offset("D2")),
        )],
    );
}

#[test]
fn test_ship_transport_same_sea() {
    JSON.test(
        "ship_transport_same_sea",
        vec![TestAction::undoable(
            0,
            move_action(vec![7], Position::from_offset("C3")),
        )],
    );
}

#[test]
fn test_ship_embark() {
    JSON.test(
        "ship_embark",
        vec![TestAction::undoable(
            0,
            Action::Movement(Move(MoveUnits::new(
                vec![3, 4],
                Position::from_offset("C3"),
                Some(8),
                ResourcePile::empty(),
            ))),
        )],
    );
}

#[test]
fn test_ship_embark_continue() {
    JSON.test(
        "ship_embark_continue",
        vec![TestAction::undoable(
            0,
            Action::Movement(Move(MoveUnits::new(
                vec![5, 6],
                Position::from_offset("C3"),
                Some(9),
                ResourcePile::empty(),
            ))),
        )],
    );
}

#[test]
fn test_ship_disembark() {
    JSON.test(
        "ship_disembark",
        vec![TestAction::undoable(
            0,
            move_action(vec![1, 2], Position::from_offset("B3")),
        )],
    );
}

#[test]
fn test_ship_disembark_capture_empty_city() {
    JSON.test(
        "ship_disembark_capture_empty_city",
        vec![
            TestAction::undoable(0, move_action(vec![1, 2], Position::from_offset("B2")))
                .skip_json(),
            TestAction::undoable(
                0,
                Action::Response(EventResponse::SelectHandCards(vec![
                    HandCard::ObjectiveCard(10),
                ])),
            ),
        ],
    );
}

#[test]
fn test_ship_explore() {
    JSON.test(
        "ship_explore",
        vec![
            TestAction::not_undoable(1, move_action(vec![1], Position::from_offset("C5"))),
            TestAction::undoable(
                1,
                Action::Response(EventResponse::SelectPositions(vec![Position::from_offset(
                    "B5",
                )])),
            )
            .skip_json()
            .with_post_assert(|game| {
                assert_eq!(
                    game.player(1).get_unit(1).position,
                    Position::from_offset("B5")
                );
                assert!(game.current_event_handler().is_none());
            }),
        ],
    );
}

#[test]
fn test_ship_explore_teleport() {
    JSON.test(
        "ship_explore_teleport",
        vec![TestAction::not_undoable(
            1,
            move_action(vec![1], Position::from_offset("C4")),
        )],
    );
}

#[test]
fn test_ship_explore_move_not_possible() {
    JSON.test(
        "ship_explore_move_not_possible",
        vec![TestAction::undoable(
            1,
            Action::Response(EventResponse::ExploreResolution(3)),
        )],
    );
}

#[test]
fn test_ship_navigate() {
    JSON.test(
        "ship_navigate",
        vec![TestAction::undoable(
            1,
            move_action(vec![1], Position::from_offset("A7")),
        )],
    );
}

#[test]
fn test_ship_navigate_coordinates() {
    let mut game = JSON.load_game("ship_navigation_unit_test");

    let pairs = [
        ("B3", "B5", true),
        ("B5", "A7", true),
        ("A7", "F7", true),
        ("F7", "G3", false),
        ("G7", "A7", false),
        ("G7", "G3", true),
        ("G3", "B3", true),
    ];

    for (from, to, back) in pairs {
        let from = Position::from_offset(from);
        let to = Position::from_offset(to);
        assert_navigate(&mut game, from, to);
        if back {
            assert_navigate(&mut game, to, from);
        }
    }
}

fn assert_navigate(game: &mut Game, from: Position, to: Position) {
    set_unit_position(1, 1, from, game);
    let result = possible_move_routes(game.player(1), game, &[1], from, None)
        .is_ok_and(|d| d.iter().any(|route| route.destination == to));
    assert!(result, "expected to be able to move from {from} to {to}");
}

#[test]
fn test_ship_navigate_explore_move() {
    JSON.test(
        "ship_navigate_explore_move",
        vec![TestAction::not_undoable(
            1,
            move_action(vec![1], Position::from_offset("F2")),
        )],
    );
}

#[test]
fn test_ship_navigate_explore_not_move() {
    JSON.test(
        "ship_navigate_explore_not_move",
        vec![TestAction::not_undoable(
            1,
            move_action(vec![1], Position::from_offset("F2")),
        )],
    );
}

// Rulebook pp.14,25: exhaustion suppresses collection/founding, not terrain movement.
#[test]
fn exhausted_terrain_retains_turn_movement_restrictions() {
    use server::action::{execute_action, try_execute_action};
    use server::game::GameState;
    use server::map::Terrain;
    use server::movement::MovementAction;
    use server::unit::UnitType;

    for terrain in [Terrain::Forest, Terrain::Mountain, Terrain::Fertile] {
        for exhausted in [false, true] {
            for unit_type in [UnitType::Infantry, UnitType::Settler] {
                let mut game = JSON.load_game("movement");
                game.state = GameState::Playing;
                game.actions_left = 3;
                game.player_mut(0)
                    .advances
                    .insert(server::advance::Advance::Tactics);
                let start = Position::new(0, 0);
                let entered = Position::new(1, 0);
                let peaceful = Position::new(2, 0);
                let enemy = Position::new(1, 1);
                game.map.tiles.clear();
                for pos in [start, entered, peaceful, enemy] {
                    game.map.tiles.insert(pos, Terrain::Barren);
                }
                game.map.tiles.insert(
                    entered,
                    if exhausted {
                        Terrain::Exhausted(Box::new(terrain.clone()))
                    } else {
                        terrain.clone()
                    },
                );
                for p in &mut game.players {
                    p.cities.clear();
                    p.units.clear();
                }
                game.player_mut(0).units.push(server::unit::Unit::new(
                    0,
                    start,
                    unit_type.clone(),
                    0,
                ));
                let id = game.player(0).units[0].id;
                game.player_mut(0).units.push(server::unit::Unit::new(
                    0,
                    entered,
                    UnitType::Infantry,
                    1,
                ));
                let fresh = game.player(0).units[1].id;
                game.player_mut(1).units.push(server::unit::Unit::new(
                    1,
                    enemy,
                    UnitType::Infantry,
                    0,
                ));
                // Starting on the terrain is not entering it.
                assert!(
                    possible_move_routes(game.player(0), &game, &[fresh], entered, None)
                        .unwrap()
                        .iter()
                        .any(|r| r.destination == peaceful)
                );
                game = execute_action(game, move_action(vec![id], entered), 0);
                // Same Move action forbids moving the same units, independently of terrain.
                assert!(
                    try_execute_action(game.clone(), move_action(vec![id], peaceful), 0).is_err()
                );
                game = execute_action(game, Action::Movement(MovementAction::Stop), 0);
                let routes = |ids: &[u32]| {
                    possible_move_routes(game.player(0), &game, ids, entered, None)
                        .unwrap_or_default()
                };
                assert_eq!(
                    routes(&[id]).iter().any(|r| r.destination == peaceful),
                    terrain != Terrain::Mountain,
                    "{terrain:?}, exhausted={exhausted}, {unit_type:?}"
                );
                if unit_type == UnitType::Infantry {
                    assert_eq!(
                        routes(&[id]).iter().any(|r| r.destination == enemy),
                        terrain == Terrain::Fertile
                    );
                }
                assert!(routes(&[fresh]).iter().any(|r| r.destination == peaceful));
                assert_eq!(
                    routes(&[id, fresh])
                        .iter()
                        .any(|r| r.destination == peaceful),
                    terrain != Terrain::Mountain
                );
                if terrain == Terrain::Mountain {
                    assert!(
                        try_execute_action(game.clone(), move_action(vec![id], peaceful), 0)
                            .is_err()
                    );
                } else {
                    assert!(
                        try_execute_action(game.clone(), move_action(vec![id], peaceful), 0)
                            .is_ok()
                    );
                }
                if unit_type == UnitType::Infantry && terrain != Terrain::Fertile {
                    assert!(
                        try_execute_action(game.clone(), move_action(vec![id], enemy), 0).is_err()
                    );
                }
                server::player::end_turn(&mut game, 0);
                assert!(game.player(0).get_unit(id).movement_restrictions.is_empty());
                assert!(
                    possible_move_routes(game.player(0), &game, &[id], entered, None)
                        .unwrap()
                        .iter()
                        .any(|r| r.destination == peaceful)
                );
            }
        }
    }
}

#[test]
fn exhaustion_still_blocks_collection_and_founding() {
    use server::action::try_execute_action;
    use server::collect::possible_resource_collections;
    use server::events::check_event_origin;
    use server::game::GameState;
    use server::map::Terrain;
    use server::player::CostTrigger;
    use server::playing_actions::PlayingAction;

    for terrain in [Terrain::Forest, Terrain::Mountain, Terrain::Fertile] {
        let mut game = JSON.load_game("movement");
        game.state = GameState::Playing;
        let city = Position::from_offset("A1");
        let site = Position::from_offset("B2");
        for pos in [city, site] {
            game.map
                .tiles
                .insert(pos, Terrain::Exhausted(Box::new(terrain.clone())));
        }
        let options = possible_resource_collections(
            &game,
            city,
            0,
            &check_event_origin(),
            CostTrigger::NoModifiers,
        );
        assert!(!options.choices.contains_key(&city));
        assert!(!options.choices.contains_key(&site));
        assert!(
            try_execute_action(
                game,
                Action::Playing(PlayingAction::FoundCity { settler: 4 }),
                0
            )
            .is_err()
        );
    }
}

#[test]
fn fleet_boarding_assignments_are_atomic_and_share_a_movement_group() {
    use server::{
        action::try_execute_action,
        advance::Advance,
        game::GameState,
        map::Terrain,
        unit::{Unit, UnitType},
    };
    for pirates in [false, true] {
        for split in [false, true] {
            for count in [2, 4] {
                let mut game = JSON.load_game("movement");
                game.state = GameState::Playing;
                game.actions_left = 3;
                let start = Position::from_offset("C8");
                let sea = Position::from_offset("D8");
                game.map.tiles.clear();
                game.map.tiles.insert(start, Terrain::Barren);
                game.map.tiles.insert(sea, Terrain::Water);
                game.map
                    .tiles
                    .insert(Position::from_offset("E8"), Terrain::Water);
                for p in &mut game.players {
                    p.units.clear();
                    p.cities.clear();
                }
                game.player_mut(0).advances.insert(Advance::Tactics);
                for id in 0..count {
                    game.player_mut(0).units.push(Unit::new(
                        0,
                        start,
                        if id < 2 {
                            UnitType::Infantry
                        } else {
                            UnitType::Elephant
                        },
                        id,
                    ));
                }
                game.player_mut(0).next_unit_id = 22;
                if pirates {
                    game.player_mut(0).civilization = game.cache.get_civilization("Carthage");
                    game.player_mut(0).advances.insert(Advance::Navigation);
                    game.players.push(server::player::Player::new(
                        game.cache.get_civilization("Pirates"),
                        2,
                    ));
                    game.player_mut(0)
                        .special_advances
                        .insert(serde_json::from_value(serde_json::json!("PirateAllies")).unwrap());
                    let owner = game
                        .players
                        .iter()
                        .position(|p| p.civilization.name == "Pirates")
                        .unwrap();
                    for id in [2, 3] {
                        game.player_mut(owner).units.push(Unit::new(
                            owner,
                            sea,
                            UnitType::Ship,
                            id,
                        ));
                    }
                } else {
                    for id in [10, 11] {
                        game.player_mut(0)
                            .units
                            .push(Unit::new(0, sea, UnitType::Ship, id));
                    }
                }
                let mut m = MoveUnits::new((0..count).collect(), sea, None, ResourcePile::empty());
                let first = if split { vec![0] } else { vec![0, 1] };
                let second: Vec<_> = (0..count).filter(|id| !first.contains(id)).collect();
                m.boarding.push(MoveUnits::new(
                    first.clone(),
                    sea,
                    Some(10),
                    ResourcePile::empty(),
                ));
                if !second.is_empty() {
                    m.boarding.push(MoveUnits::new(
                        second.clone(),
                        sea,
                        Some(11),
                        ResourcePile::empty(),
                    ));
                }
                if pirates {
                    for group in &mut m.boarding {
                        group.embark_pirate = group.embark_carrier_id.take().map(|id| id - 8);
                    }
                }
                let before = serde_json::to_value(game.clone().data()).unwrap();
                let result = try_execute_action(game.clone(), Action::Movement(Move(m.clone())), 0);
                if count == 4 && split {
                    assert!(result.is_err());
                    assert_eq!(serde_json::to_value(game.clone().data()).unwrap(), before);
                    continue;
                }
                game = result.unwrap();
                assert_eq!(game.actions_left, 2);
                for id in first {
                    assert_eq!(
                        game.player(0).get_unit(id).carrier_id,
                        Some(if pirates { 22 } else { 10 })
                    );
                }
                for id in second {
                    assert_eq!(
                        game.player(0).get_unit(id).carrier_id,
                        Some(if pirates { 23 } else { 11 })
                    );
                }
                if let GameState::Movement(state) = &game.state {
                    assert_eq!(state.movement_actions_left, 2);
                } else {
                    panic!("expected movement");
                }
                // A repeated assignment cannot transfer passengers at sea or charge again.
                let before = serde_json::to_value(game.clone().data()).unwrap();
                assert!(try_execute_action(game.clone(), Action::Movement(Move(m)), 0).is_err());
                assert_eq!(serde_json::to_value(game.clone().data()).unwrap(), before);
            }
        }
    }
}

#[test]
fn legacy_move_payload_omits_optional_fleet_assignment() {
    let legacy = serde_json::json!({"units":[1],"destination":"D8","embark_carrier_id":10});
    let action: MoveUnits = serde_json::from_value(legacy.clone()).unwrap();
    assert!(action.boarding.is_empty());
    assert_eq!(serde_json::to_value(action).unwrap(), legacy);
}

fn setup_disembark_game(
    dest_terrain: server::map::Terrain,
    carried: &[server::unit::UnitType],
    friendly_on_dest: &[server::unit::UnitType],
    enemy_on_dest: &[server::unit::UnitType],
) -> (Game, Position, Position, Vec<u32>) {
    use server::{
        advance::Advance,
        game::GameState,
        map::Terrain,
        unit::{Unit, UnitType},
    };

    let mut game = JSON.load_game("movement");
    game.state = GameState::Playing;
    game.actions_left = 3;
    let sea = Position::from_offset("D8");
    let land = Position::from_offset("C8");
    game.map.tiles.clear();
    game.map.tiles.insert(sea, Terrain::Water);
    game.map.tiles.insert(land, dest_terrain);
    for p in &mut game.players {
        p.units.clear();
        p.cities.clear();
    }
    game.player_mut(0).advances.insert(Advance::Tactics);

    let ships_needed = carried.len().div_ceil(2).max(1) as u32;
    for s in 0..ships_needed {
        game.player_mut(0)
            .units
            .push(Unit::new(0, sea, UnitType::Ship, 100 + s));
    }

    let mut carried_ids = Vec::with_capacity(carried.len());
    for (idx, &unit_type) in carried.iter().enumerate() {
        let id = idx as u32;
        let mut unit = Unit::new(0, sea, unit_type, id);
        unit.carrier_id = Some(100 + (idx / 2) as u32);
        game.player_mut(0).units.push(unit);
        carried_ids.push(id);
    }

    for (idx, &unit_type) in friendly_on_dest.iter().enumerate() {
        let id = 200 + idx as u32;
        game.player_mut(0)
            .units
            .push(Unit::new(0, land, unit_type, id));
    }

    for (idx, &unit_type) in enemy_on_dest.iter().enumerate() {
        let id = 300 + idx as u32;
        game.player_mut(1)
            .units
            .push(Unit::new(1, land, unit_type, id));
    }

    game.player_mut(0).next_unit_id = 400;
    game.player_mut(1).next_unit_id = 400;
    (game, sea, land, carried_ids)
}

#[test]
fn disembark_enforces_stack_limit_on_empty_and_enemy_land() {
    use server::{action::try_execute_action, leader::Leader, map::Terrain, unit::UnitType};

    let five_army_plus_settler = [
        UnitType::Infantry,
        UnitType::Infantry,
        UnitType::Infantry,
        UnitType::Infantry,
        UnitType::Leader(Leader::Alexander),
        UnitType::Settler,
    ];

    for enemy in [&[][..], &[UnitType::Infantry][..]] {
        let (game, sea, land, ids) =
            setup_disembark_game(Terrain::Barren, &five_army_plus_settler, &[], enemy);
        let routes = possible_move_routes(game.player(0), &game, &ids, sea, None).unwrap();
        assert!(
            !routes.iter().any(|r| r.destination == land),
            "5 army units + settler must not be able to disembark onto {enemy:?}"
        );
        assert!(
            try_execute_action(game, move_action(ids, land), 0).is_err(),
            "disembarking 5 army units + settler must be rejected"
        );
    }

    // 4 Infantry + 1 Settler succeeds
    let (game, sea, land, ids) = setup_disembark_game(
        Terrain::Barren,
        &[
            UnitType::Infantry,
            UnitType::Infantry,
            UnitType::Infantry,
            UnitType::Infantry,
            UnitType::Settler,
        ],
        &[],
        &[],
    );
    let routes = possible_move_routes(game.player(0), &game, &ids, sea, None).unwrap();
    assert!(routes.iter().any(|r| r.destination == land));
    let after = try_execute_action(game, move_action(ids.clone(), land), 0).unwrap();
    for id in ids {
        assert_eq!(after.player(0).get_unit(id).position, land);
        assert_eq!(after.player(0).get_unit(id).carrier_id, None);
    }

    // 3 Infantry + non-Xerxes Leader + 1 Settler succeeds
    let (game, sea, land, ids) = setup_disembark_game(
        Terrain::Barren,
        &[
            UnitType::Infantry,
            UnitType::Infantry,
            UnitType::Infantry,
            UnitType::Leader(Leader::Alexander),
            UnitType::Settler,
        ],
        &[],
        &[],
    );
    let routes = possible_move_routes(game.player(0), &game, &ids, sea, None).unwrap();
    assert!(routes.iter().any(|r| r.destination == land));
    let after = try_execute_action(game, move_action(ids.clone(), land), 0).unwrap();
    for id in ids {
        assert_eq!(after.player(0).get_unit(id).position, land);
        assert_eq!(after.player(0).get_unit(id).carrier_id, None);
    }
}

#[test]
fn disembark_enforces_stack_limit_with_existing_friendly_units_and_allows_settlers() {
    use server::{action::try_execute_action, map::Terrain, unit::UnitType};

    // 2 Infantry disembarking onto 3 existing army units (5 > 4) is rejected
    let (game, sea, land, ids) = setup_disembark_game(
        Terrain::Barren,
        &[UnitType::Infantry, UnitType::Infantry],
        &[UnitType::Infantry, UnitType::Infantry, UnitType::Infantry],
        &[],
    );
    let routes = possible_move_routes(game.player(0), &game, &ids, sea, None).unwrap();
    assert!(!routes.iter().any(|r| r.destination == land));
    assert!(try_execute_action(game, move_action(ids, land), 0).is_err());

    // 1 Infantry disembarking onto 3 existing army units (4 <= 4) succeeds
    let (game, sea, land, ids) = setup_disembark_game(
        Terrain::Barren,
        &[UnitType::Infantry],
        &[UnitType::Infantry, UnitType::Infantry, UnitType::Infantry],
        &[],
    );
    let routes = possible_move_routes(game.player(0), &game, &ids, sea, None).unwrap();
    assert!(routes.iter().any(|r| r.destination == land));
    let after = try_execute_action(game, move_action(ids.clone(), land), 0).unwrap();
    assert_eq!(after.player(0).get_unit(ids[0]).position, land);

    // 1 Settler disembarking onto 4 or legacy 5 existing army units succeeds
    for existing_count in [4, 5] {
        let existing = vec![UnitType::Infantry; existing_count];
        let (game, sea, land, ids) =
            setup_disembark_game(Terrain::Barren, &[UnitType::Settler], &existing, &[]);
        let routes = possible_move_routes(game.player(0), &game, &ids, sea, None).unwrap();
        assert!(
            routes.iter().any(|r| r.destination == land),
            "settler should disembark onto {existing_count} existing army units"
        );
        let after = try_execute_action(game, move_action(ids.clone(), land), 0).unwrap();
        assert_eq!(after.player(0).get_unit(ids[0]).position, land);
    }
}

#[test]
fn disembark_respects_xerxes_stack_limit() {
    use server::{action::try_execute_action, leader::Leader, map::Terrain, unit::UnitType};

    // Xerxes + 4 Infantry (5) succeeds
    let (game, sea, land, ids) = setup_disembark_game(
        Terrain::Barren,
        &[
            UnitType::Leader(Leader::Xerxes),
            UnitType::Infantry,
            UnitType::Infantry,
            UnitType::Infantry,
            UnitType::Infantry,
        ],
        &[],
        &[],
    );
    let routes = possible_move_routes(game.player(0), &game, &ids, sea, None).unwrap();
    assert!(routes.iter().any(|r| r.destination == land));
    let after = try_execute_action(game, move_action(ids.clone(), land), 0).unwrap();
    for id in ids {
        assert_eq!(after.player(0).get_unit(id).position, land);
    }

    // Xerxes + 5 Infantry (6) is rejected
    let (game, sea, land, ids) = setup_disembark_game(
        Terrain::Barren,
        &[
            UnitType::Leader(Leader::Xerxes),
            UnitType::Infantry,
            UnitType::Infantry,
            UnitType::Infantry,
            UnitType::Infantry,
            UnitType::Infantry,
        ],
        &[],
        &[],
    );
    let routes = possible_move_routes(game.player(0), &game, &ids, sea, None).unwrap();
    assert!(!routes.iter().any(|r| r.destination == land));
    assert!(try_execute_action(game, move_action(ids, land), 0).is_err());
}

#[test]
fn disembark_enforces_stack_limit_on_unexplored_tile() {
    use server::{action::try_execute_action, map::Terrain, unit::UnitType};

    let (game, sea, land, ids) = setup_disembark_game(
        Terrain::Unexplored,
        &[
            UnitType::Infantry,
            UnitType::Infantry,
            UnitType::Infantry,
            UnitType::Infantry,
            UnitType::Infantry,
        ],
        &[],
        &[],
    );
    let routes = possible_move_routes(game.player(0), &game, &ids, sea, None).unwrap();
    assert!(!routes.iter().any(|r| r.destination == land));
    assert!(try_execute_action(game, move_action(ids, land), 0).is_err());
}

#[test]
fn disembark_allows_legacy_overstack_during_replay() {
    use server::{
        action::try_execute_action, game::GameContext, leader::Leader, map::Terrain, unit::UnitType,
    };

    let (mut game, sea, land, ids) = setup_disembark_game(
        Terrain::Barren,
        &[
            UnitType::Infantry,
            UnitType::Infantry,
            UnitType::Infantry,
            UnitType::Infantry,
            UnitType::Leader(Leader::Alexander),
            UnitType::Settler,
        ],
        &[],
        &[],
    );
    game.context = GameContext::Replay;

    let routes = possible_move_routes(game.player(0), &game, &ids, sea, None).unwrap();
    assert!(routes.iter().any(|r| r.destination == land));
    let after = try_execute_action(game, move_action(ids.clone(), land), 0).unwrap();
    for id in ids {
        assert_eq!(after.player(0).get_unit(id).position, land);
        assert_eq!(after.player(0).get_unit(id).carrier_id, None);
    }
}

fn setup_ship_to_ship_game(with_carthage_pirate: bool) -> (Game, Position, Position, Position) {
    use server::{
        advance::Advance,
        game::GameState,
        map::Terrain,
        player::Player,
        unit::{Unit, UnitType},
    };

    let mut game = JSON.load_game("movement");
    game.state = GameState::Playing;
    game.actions_left = 3;
    let s1 = Position::from_offset("D8");
    let s2 = Position::from_offset("E8");
    let land = Position::from_offset("C8");
    assert!(s1.is_neighbor(s2));
    assert!(s1.is_neighbor(land));
    game.map.tiles.clear();
    game.map.tiles.insert(s1, Terrain::Water);
    game.map.tiles.insert(s2, Terrain::Water);
    game.map.tiles.insert(land, Terrain::Barren);
    for p in &mut game.players {
        p.units.clear();
        p.cities.clear();
    }
    game.player_mut(0).advances.insert(Advance::Tactics);

    // Ship A at S1 carrying Infantry (0) and Settler (1); Ship B at S2
    game.player_mut(0)
        .units
        .push(Unit::new(0, s1, UnitType::Ship, 100));
    game.player_mut(0)
        .units
        .push(Unit::new(0, s2, UnitType::Ship, 101));
    let mut inf = Unit::new(0, s1, UnitType::Infantry, 0);
    inf.carrier_id = Some(100);
    let mut settler = Unit::new(0, s1, UnitType::Settler, 1);
    settler.carrier_id = Some(100);
    game.player_mut(0).units.push(inf);
    game.player_mut(0).units.push(settler);
    game.player_mut(0).next_unit_id = 200;

    if with_carthage_pirate {
        game.player_mut(0).civilization = game.cache.get_civilization("Carthage");
        game.player_mut(0).advances.insert(Advance::Navigation);
        game.player_mut(0)
            .special_advances
            .insert(serde_json::from_value(serde_json::json!("PirateAllies")).unwrap());
        let pirate_index = if let Some(idx) = game
            .players
            .iter()
            .position(|p| p.civilization.is_pirates())
        {
            idx
        } else {
            let idx = game.players.len();
            game.players
                .push(Player::new(game.cache.get_civilization("Pirates"), idx));
            idx
        };
        game.player_mut(pirate_index)
            .units
            .push(Unit::new(pirate_index, s2, UnitType::Ship, 5));
    }

    (game, s1, s2, land)
}

#[test]
fn ship_to_ship_embarkation_is_blocked_in_play_for_owned_and_pirate_ships() {
    use server::{
        action::try_execute_action,
        movement::{
            MoveDestination, MoveUnits, MovementAction::Move, possible_move_destinations,
            possible_move_routes,
        },
        web_view,
    };

    // Owned ship on adjacent sea + Carthage allied pirate ship on adjacent sea
    let (game, s1, s2, land) = setup_ship_to_ship_game(true);

    // 1. Owned Ship B at S2 is neither offered nor accepted in Play
    let err = possible_move_routes(game.player(0), &game, &[0], s1, Some(101)).unwrap_err();
    assert!(
        err.contains("cannot embark onto another ship"),
        "unexpected error: {err}"
    );
    let dests = possible_move_destinations(&game, 0, &[0], s1);
    assert!(
        !dests
            .list
            .iter()
            .any(|d| matches!(d, MoveDestination::Carrier(101)))
    );
    assert!(
        dests
            .list
            .iter()
            .any(|d| matches!(d, MoveDestination::Tile(pos, _) if *pos == land))
    );

    let view_query = web_view::query(
        &game,
        0,
        serde_json::json!({"kind": "movement", "units": [0]}),
    )
    .unwrap();
    let offered = view_query["destinations"].as_array().unwrap();
    assert!(
        !offered.iter().any(|d| d["position"] == s2.to_string()),
        "webQuery must not offer adjacent sea ship or pirate ship for transported unit: {offered:?}"
    );
    assert!(
        offered.iter().any(|d| d["position"] == land.to_string()),
        "webQuery must still offer adjacent land disembarkation"
    );

    let embark_owned = Action::Movement(Move(MoveUnits::new(
        vec![0],
        s2,
        Some(101),
        ResourcePile::empty(),
    )));
    assert!(try_execute_action(game.clone(), embark_owned, 0).is_err());

    // 2. Carthage allied pirate ship at S2 is rejected and never claimed
    let mut pirate_move = MoveUnits::new(vec![0], s2, None, ResourcePile::empty());
    pirate_move.embark_pirate = Some(5);
    assert!(try_execute_action(game.clone(), Action::Movement(Move(pirate_move)), 0).is_err());
    let pirate_idx = game
        .players
        .iter()
        .position(|p| p.civilization.is_pirates())
        .unwrap();
    assert_eq!(game.player(pirate_idx).units.len(), 1);

    // 3. Disembarking from Ship A to adjacent Land still works normally
    let after = try_execute_action(game, move_action(vec![0, 1], land), 0).unwrap();
    for id in [0, 1] {
        let u = after.player(0).get_unit(id);
        assert_eq!(u.position, land);
        assert_eq!(u.carrier_id, None);
    }
}

#[test]
fn ship_to_ship_embarkation_allowed_during_replay() {
    use server::{
        action::try_execute_action,
        game::GameContext,
        movement::{MoveUnits, MovementAction::Move, possible_move_routes},
    };

    let (mut game, s1, s2, _land) = setup_ship_to_ship_game(false);
    game.context = GameContext::Replay;

    let routes = possible_move_routes(game.player(0), &game, &[0], s1, Some(101)).unwrap();
    assert!(routes.iter().any(|r| r.destination == s2));

    let embark = Action::Movement(Move(MoveUnits::new(
        vec![0],
        s2,
        Some(101),
        ResourcePile::empty(),
    )));
    let after = try_execute_action(game, embark, 0).unwrap();
    let u = after.player(0).get_unit(0);
    assert_eq!(u.position, s2);
    assert_eq!(u.carrier_id, Some(101));
}

fn setup_e7_relay_game() -> (Game, Position, Position, Position) {
    use server::{
        advance::Advance,
        game::GameState,
        leader::Leader,
        map::Terrain,
        movement::MoveState,
        unit::{Unit, UnitType},
    };

    let mut game = JSON.load_game("movement");
    let e7 = Position::from_offset("E7");
    let f7 = Position::from_offset("F7");
    let f8 = Position::from_offset("F8");
    let g8 = Position::from_offset("G8");
    let shore = Position::from_offset("H8");
    assert!(e7.is_neighbor(f7));
    assert!(f7.is_neighbor(g8) || f8.is_neighbor(g8));
    assert!(g8.is_neighbor(shore));

    game.map.tiles.clear();
    for sea in [e7, f7, f8, g8] {
        game.map.tiles.insert(sea, Terrain::Water);
    }
    game.map.tiles.insert(shore, Terrain::Fertile);
    for p in &mut game.players {
        p.units.clear();
        p.cities.clear();
    }

    let civ = game.cache.get_civilization("Phoenicia");
    let p0 = game.player_mut(0);
    p0.civilization = civ;
    p0.advances.insert(Advance::Tactics);
    p0.advances.insert(Advance::Navigation);
    p0.units = vec![
        Unit::new(0, e7, UnitType::Ship, 1),
        Unit::new(0, e7, UnitType::Ship, 2),
        Unit::new(0, e7, UnitType::Ship, 10),
        Unit::new(0, e7, UnitType::Ship, 14),
    ];
    let mut u3 = Unit::new(0, e7, UnitType::Infantry, 3);
    u3.carrier_id = Some(10);
    let mut u5 = Unit::new(0, e7, UnitType::Infantry, 5);
    u5.carrier_id = Some(10);
    let mut u12 = Unit::new(0, e7, UnitType::Infantry, 12);
    u12.carrier_id = Some(14);
    let mut u13 = Unit::new(0, e7, UnitType::Leader(Leader::Pygmalion), 13);
    u13.carrier_id = Some(14);
    let mut u7 = Unit::new(0, e7, UnitType::Settler, 7);
    u7.carrier_id = Some(2);
    p0.units.extend([u3, u5, u12, u13, u7]);
    p0.next_unit_id = 30;

    let mut move_state = MoveState::new();
    move_state.movement_actions_left = 2;
    move_state.moved_units = vec![10, 14];
    game.state = GameState::Movement(move_state);
    game.actions_left = 2;
    (game, e7, g8, shore)
}

#[test]
fn sea_transport_pool_e7_to_g8_relay_and_subsequent_disembark() {
    use server::{action::try_execute_action, game::GameState, web_view};

    let (game, e7, g8, shore) = setup_e7_relay_game();

    let query = web_view::query(
        &game,
        0,
        serde_json::json!({
            "kind": "movement",
            "units": [1, 2],
            "transport_units": [3, 5, 12, 13],
        }),
    )
    .unwrap();
    let offer = query["destinations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["position"] == g8.to_string())
        .expect("G8 must be offered for relay sail");
    assert_eq!(
        offer["action"]["Movement"]["Move"]["transport_units"],
        serde_json::json!([3, 5, 12, 13])
    );

    let mut m = MoveUnits::new(vec![1, 2], g8, None, ResourcePile::empty());
    m.transport_units = Some(vec![3, 5, 12, 13]);
    let after = try_execute_action(game, Action::Movement(Move(m)), 0).unwrap();

    for id in [1, 2, 3, 5, 12, 13] {
        assert_eq!(after.player(0).get_unit(id).position, g8);
    }
    for id in [3, 5, 12, 13] {
        let carrier = after.player(0).get_unit(id).carrier_id.unwrap();
        assert!(carrier == 1 || carrier == 2);
    }
    let settler = after.player(0).get_unit(7);
    assert_eq!(settler.position, e7);
    assert!(settler.carrier_id == Some(10) || settler.carrier_id == Some(14));

    let GameState::Movement(ref ms) = after.state else {
        panic!("expected Movement state with 1 group move left");
    };
    assert_eq!(ms.movement_actions_left, 1);
    assert_eq!(ms.moved_units, vec![10, 14, 1, 2]);
    for id in [3, 5, 12, 13] {
        assert!(!ms.moved_units.contains(&id));
    }

    // 3rd move: relayed army units are unmoved and can disembark ashore at H8.
    let landed = try_execute_action(after, move_action(vec![3, 5, 12, 13], shore), 0).unwrap();
    for id in [3, 5, 12, 13] {
        let u = landed.player(0).get_unit(id);
        assert_eq!(u.position, shore);
        assert_eq!(u.carrier_id, None);
    }
}

#[test]
fn sea_transport_pool_sail_empty_leaves_cargo_on_staying_ship() {
    use server::{
        action::try_execute_action,
        advance::Advance,
        game::GameState,
        map::Terrain,
        unit::{Unit, UnitType},
    };

    let mut game = JSON.load_game("movement");
    game.state = GameState::Playing;
    game.actions_left = 3;
    let s1 = Position::from_offset("D8");
    let s2 = Position::from_offset("E8");
    game.map.tiles.clear();
    game.map.tiles.insert(s1, Terrain::Water);
    game.map.tiles.insert(s2, Terrain::Water);
    for p in &mut game.players {
        p.units.clear();
        p.cities.clear();
    }
    let p0 = game.player_mut(0);
    p0.advances.insert(Advance::Tactics);
    p0.units.push(Unit::new(0, s1, UnitType::Ship, 1));
    p0.units.push(Unit::new(0, s1, UnitType::Ship, 2));
    let mut inf = Unit::new(0, s1, UnitType::Infantry, 3);
    inf.carrier_id = Some(1);
    p0.units.push(inf);

    let mut m = MoveUnits::new(vec![1], s2, None, ResourcePile::empty());
    m.transport_units = Some(vec![]);
    let after = try_execute_action(game, Action::Movement(Move(m)), 0).unwrap();
    assert_eq!(after.player(0).get_unit(1).position, s2);
    assert_eq!(after.player(0).get_unit(2).position, s1);
    let inf_after = after.player(0).get_unit(3);
    assert_eq!(inf_after.position, s1);
    assert_eq!(inf_after.carrier_id, Some(2));
}

#[test]
fn sea_transport_pool_rejections_are_atomic_with_zero_state_mutation() {
    use server::{
        action::execute_without_undo,
        map::Terrain,
        unit::{Unit, UnitType},
    };

    let (mut base, e7, g8, shore) = setup_e7_relay_game();
    // Add an untransported land unit on shore and a unit on another sea tile for validation tests.
    let f7 = Position::from_offset("F7");
    base.player_mut(0)
        .units
        .push(Unit::new(0, shore, UnitType::Infantry, 20));
    base.player_mut(0)
        .units
        .push(Unit::new(0, f7, UnitType::Ship, 21));
    let mut remote_inf = Unit::new(0, f7, UnitType::Infantry, 22);
    remote_inf.carrier_id = Some(21);
    base.player_mut(0).units.push(remote_inf);
    base.map.tiles.insert(shore, Terrain::Fertile);

    let carrier_snapshot = |g: &Game| -> Vec<(u32, Option<u32>, Position)> {
        let mut v: Vec<_> = g
            .player(0)
            .units
            .iter()
            .map(|u| (u.id, u.carrier_id, u.position))
            .collect();
        v.sort_by_key(|(id, _, _)| *id);
        v
    };
    let expected_carriers = carrier_snapshot(&base);

    let cases: Vec<(&str, MoveUnits)> = vec![
        ("exceeds departing capacity (3 on 1 cap-2 ship)", {
            let mut m = MoveUnits::new(vec![1], g8, None, ResourcePile::empty());
            m.transport_units = Some(vec![3, 5, 12]);
            m
        }),
        (
            "strands units behind (leaves 5 behind with only 2 staying cap-2 ships)",
            {
                let mut m = MoveUnits::new(vec![1, 2], g8, None, ResourcePile::empty());
                m.transport_units = Some(vec![]);
                m
            },
        ),
        ("non-transported unit in transport_units", {
            let mut m = MoveUnits::new(vec![1, 2], g8, None, ResourcePile::empty());
            m.transport_units = Some(vec![20]);
            m
        }),
        ("unit on wrong sea tile", {
            let mut m = MoveUnits::new(vec![1, 2], g8, None, ResourcePile::empty());
            m.transport_units = Some(vec![22]);
            m
        }),
        ("duplicate unit ID in transport_units", {
            let mut m = MoveUnits::new(vec![1, 2], g8, None, ResourcePile::empty());
            m.transport_units = Some(vec![3, 3]);
            m
        }),
        ("embark_carrier_id combined with transport_units", {
            let mut m = MoveUnits::new(vec![1, 2], g8, Some(10), ResourcePile::empty());
            m.transport_units = Some(vec![3, 5]);
            m
        }),
        ("embark_pirate combined with transport_units", {
            let mut m = MoveUnits::new(vec![1, 2], g8, None, ResourcePile::empty());
            m.embark_pirate = Some(10);
            m.transport_units = Some(vec![3, 5]);
            m
        }),
        ("attack_pirates combined with transport_units", {
            let mut m = MoveUnits::new(vec![1, 2], g8, None, ResourcePile::empty());
            m.attack_pirates = true;
            m.transport_units = Some(vec![3, 5]);
            m
        }),
        ("city combined with transport_units", {
            let mut m = MoveUnits::new(vec![1, 2], g8, None, ResourcePile::empty());
            m.city = Some(e7);
            m.transport_units = Some(vec![3, 5]);
            m
        }),
        ("boarding combined with transport_units", {
            let mut m = MoveUnits::new(vec![1, 2], g8, None, ResourcePile::empty());
            m.boarding = vec![MoveUnits::new(
                vec![20],
                f7,
                Some(21),
                ResourcePile::empty(),
            )];
            m.transport_units = Some(vec![3, 5]);
            m
        }),
        (
            "moved ship fails destination validation without mutating carriers",
            {
                let mut m = MoveUnits::new(vec![10, 14], g8, None, ResourcePile::empty());
                m.transport_units = Some(vec![7]);
                m
            },
        ),
    ];

    for (label, m) in cases {
        let mut g = base.clone();
        let res = execute_without_undo(&mut g, Action::Movement(Move(m.clone())), 0);
        assert!(res.is_err(), "expected rejection for case: {label}");
        assert_eq!(
            carrier_snapshot(&g),
            expected_carriers,
            "carrier_ids mutated on rejected case: {label}"
        );
        let res2 = server::action::try_execute_action(base.clone(), Action::Movement(Move(m)), 0);
        assert!(
            res2.is_err(),
            "expected try_execute_action rejection: {label}"
        );
    }
}

#[test]
fn sea_transport_pool_carthage_allied_pirates_escort_and_retention() {
    use server::{
        action::try_execute_action,
        advance::Advance,
        game::GameState,
        map::Terrain,
        player::Player,
        unit::{Unit, UnitType},
    };

    let mut game = JSON.load_game("movement");
    game.state = GameState::Playing;
    game.actions_left = 3;
    let s1 = Position::from_offset("D8");
    let s2 = Position::from_offset("E8");
    game.map.tiles.clear();
    game.map.tiles.insert(s1, Terrain::Water);
    game.map.tiles.insert(s2, Terrain::Water);
    for p in &mut game.players {
        p.units.clear();
        p.cities.clear();
    }
    if !game.players.iter().any(|p| p.civilization.is_pirates()) {
        let idx = game.players.len();
        game.players
            .push(Player::new(game.cache.get_civilization("Pirates"), idx));
    }

    let civ = game.cache.get_civilization("Carthage");
    let p0 = game.player_mut(0);
    p0.civilization = civ;
    p0.advances.insert(Advance::Tactics);
    p0.advances.insert(Advance::Navigation);
    p0.special_advances
        .insert(serde_json::from_value(serde_json::json!("PirateAllies")).unwrap());
    let mut pirate_a = Unit::new(0, s1, UnitType::Ship, 1);
    pirate_a.pirate = true;
    let mut pirate_b = Unit::new(0, s1, UnitType::Ship, 2);
    pirate_b.pirate = true;
    let colored_ship = Unit::new(0, s1, UnitType::Ship, 3);
    let mut inf_a = Unit::new(0, s1, UnitType::Infantry, 4);
    inf_a.carrier_id = Some(3);
    let mut inf_b = Unit::new(0, s1, UnitType::Infantry, 5);
    inf_b.carrier_id = Some(3);
    p0.units = vec![pirate_a, pirate_b, colored_ship, inf_a, inf_b];

    // 1. Empty allied Pirate Ship #1 sails alone by taking colored Infantry #4 from the sea space.
    let mut m1 = MoveUnits::new(vec![1], s2, None, ResourcePile::empty());
    m1.transport_units = Some(vec![4]);
    let after1 = try_execute_action(game.clone(), Action::Movement(Move(m1)), 0).unwrap();
    assert_eq!(after1.player(0).get_unit(1).position, s2);
    assert!(after1.player(0).get_unit(1).pirate);
    assert_eq!(after1.player(0).get_unit(4).position, s2);
    assert_eq!(after1.player(0).get_unit(4).carrier_id, Some(1));

    // 2. Colored Ship #3 sails empty leaving Pirate Ship #1 & #2 behind with Infantry #4 & #5:
    // staying pirate ships stay allied because colored Infantry remains in S1.
    let mut m2 = MoveUnits::new(vec![3], s2, None, ResourcePile::empty());
    m2.transport_units = Some(vec![]);
    let after2 = try_execute_action(game, Action::Movement(Move(m2)), 0).unwrap();
    assert_eq!(after2.player(0).get_unit(3).position, s2);
    assert!(after2.player(0).try_get_unit(1).is_some());
    assert!(after2.player(0).try_get_unit(2).is_some());
    for id in [4, 5] {
        let u = after2.player(0).get_unit(id);
        assert_eq!(u.position, s1);
        assert!(u.carrier_id == Some(1) || u.carrier_id == Some(2));
    }
}

#[test]
fn sea_transport_pool_viking_longships_capacity_three() {
    use server::{
        action::try_execute_action,
        advance::Advance,
        game::GameState,
        map::Terrain,
        unit::{Unit, UnitType},
    };

    let mut game = JSON.load_game("movement");
    game.state = GameState::Playing;
    game.actions_left = 3;
    let s1 = Position::from_offset("D8");
    let s2 = Position::from_offset("E8");
    game.map.tiles.clear();
    game.map.tiles.insert(s1, Terrain::Water);
    game.map.tiles.insert(s2, Terrain::Water);
    for p in &mut game.players {
        p.units.clear();
        p.cities.clear();
    }
    let civ = game.cache.get_civilization("Vikings");
    let p0 = game.player_mut(0);
    p0.civilization = civ;
    p0.advances.insert(Advance::Tactics);
    p0.advances.insert(Advance::WarShips);
    p0.special_advances
        .insert(serde_json::from_value(serde_json::json!("Longships")).unwrap());
    p0.units = vec![
        Unit::new(0, s1, UnitType::Ship, 1),
        Unit::new(0, s1, UnitType::Ship, 2),
    ];
    for id in 10..16 {
        let mut u = Unit::new(0, s1, UnitType::Infantry, id);
        u.carrier_id = Some(if id < 13 { 1 } else { 2 });
        p0.units.push(u);
    }

    // 3 units on 1 Longship succeeds, leaving 3 on the staying Longship.
    let mut ok_move = MoveUnits::new(vec![1], s2, None, ResourcePile::empty());
    ok_move.transport_units = Some(vec![10, 13, 14]);
    let after = try_execute_action(game.clone(), Action::Movement(Move(ok_move)), 0).unwrap();
    for id in [10, 13, 14] {
        assert_eq!(after.player(0).get_unit(id).position, s2);
        assert_eq!(after.player(0).get_unit(id).carrier_id, Some(1));
    }
    for id in [11, 12, 15] {
        assert_eq!(after.player(0).get_unit(id).position, s1);
        assert_eq!(after.player(0).get_unit(id).carrier_id, Some(2));
    }

    // 4 units on 1 Longship is rejected.
    let mut too_many = MoveUnits::new(vec![1], s2, None, ResourcePile::empty());
    too_many.transport_units = Some(vec![10, 11, 13, 14]);
    assert!(try_execute_action(game.clone(), Action::Movement(Move(too_many)), 0).is_err());

    // Leaving 4 units behind for 1 staying Longship is rejected.
    let mut strand = MoveUnits::new(vec![1], s2, None, ResourcePile::empty());
    strand.transport_units = Some(vec![10, 11]);
    assert!(try_execute_action(game, Action::Movement(Move(strand)), 0).is_err());
}

#[test]
fn sea_transport_pool_undo_redo_and_legacy_none_compatibility() {
    use server::{action::try_execute_action, unit::UnitType};

    let snapshot = |g: &Game| -> Vec<(u32, UnitType, Position, Option<u32>)> {
        let mut v: Vec<_> = g
            .player(0)
            .units
            .iter()
            .map(|u| (u.id, u.unit_type, u.position, u.carrier_id))
            .collect();
        v.sort_by_key(|(id, _, _, _)| *id);
        v
    };

    let (game, e7, g8, _shore) = setup_e7_relay_game();
    let original_units = snapshot(&game);

    // 1. Legacy transport_units: None moves only Ship #2's own Settler #7.
    let legacy = MoveUnits::new(vec![1, 2], g8, None, ResourcePile::empty());
    assert_eq!(legacy.transport_units, None);
    let after_legacy = try_execute_action(game.clone(), Action::Movement(Move(legacy)), 0).unwrap();
    assert_eq!(after_legacy.player(0).get_unit(7).position, g8);
    for id in [3, 5, 12, 13] {
        assert_eq!(after_legacy.player(0).get_unit(id).position, e7);
    }

    // 2. transport_units: Some(...) undoes and redoes cleanly back to exact carrier_ids.
    let mut m = MoveUnits::new(vec![1, 2], g8, None, ResourcePile::empty());
    m.transport_units = Some(vec![3, 5, 12, 13]);
    let after = try_execute_action(game, Action::Movement(Move(m)), 0).unwrap();
    let moved_units = snapshot(&after);

    let undone = try_execute_action(after, Action::Undo, 0).unwrap();
    assert_eq!(snapshot(&undone), original_units);

    let redone = try_execute_action(undone, Action::Redo, 0).unwrap();
    assert_eq!(snapshot(&redone), moved_units);
}

#[test]
fn navigation_deep_sea_bypasses_edge_enemies_and_stops_at_sole_entrances_or_fog() {
    use server::{
        action::try_execute_action,
        advance::Advance,
        map::Terrain,
        movement::{MoveUnits, MovementAction::Move, possible_move_routes},
        unit::{Unit, UnitType},
    };

    let mut base = JSON.load_game("ship_navigation_unit_test");
    for p in &mut base.players {
        p.units.clear();
        p.cities.clear();
    }
    // East sea group (3 edge tiles): F5 - F6 - G7
    // West sea group (3 edge tiles): A7 - B6 - B5
    // North sea group (separate, beyond both): D1
    for (pos, terrain) in &mut base.map.tiles {
        *terrain = if ["F5", "F6", "G7", "A7", "B6", "B5", "D1"]
            .into_iter()
            .map(Position::from_offset)
            .any(|w| w == *pos)
        {
            Terrain::Water
        } else {
            Terrain::Fertile
        };
    }
    base.player_mut(1).advances.insert(Advance::Navigation);
    base.player_mut(1)
        .units
        .push(Unit::new(1, Position::from_offset("F6"), UnitType::Ship, 1));

    let dests = |g: &Game, from: &str| -> Vec<Position> {
        possible_move_routes(g.player(1), g, &[1], Position::from_offset(from), None)
            .unwrap()
            .into_iter()
            .map(|r| r.destination)
            .collect()
    };

    // 1. Enemy on G7 (next to our ship at F6 in middle of F5-F6-G7) AND enemy on A7 (first tile of A7-B6-A5):
    //    Ship exits directly from F6 into deep sea, bypasses G7 and A7, and lands on B6 or A5 without fighting.
    //    Still cannot jump past A7-B6-A5 to reach D1 in one Navigation passage? Wait: D1 is reached going CCW via F5!
    //    Put a north-east sea zone at F2 so D1 is behind F2 on the CCW side too.
    base.map
        .tiles
        .insert(Position::from_offset("F2"), Terrain::Water);
    let mut g1 = base.clone();
    g1.player_mut(0).units.push(Unit::new(
        0,
        Position::from_offset("G7"),
        UnitType::Ship,
        20,
    ));
    g1.player_mut(0).units.push(Unit::new(
        0,
        Position::from_offset("A7"),
        UnitType::Ship,
        21,
    ));
    let d1 = dests(&g1, "F6");
    assert!(
        d1.contains(&Position::from_offset("G7")),
        "can still attack G7"
    );
    assert!(
        d1.contains(&Position::from_offset("A7")),
        "can still attack A7"
    );
    assert!(
        d1.contains(&Position::from_offset("B6")),
        "can land directly on 2nd sea tile B6"
    );
    assert!(
        d1.contains(&Position::from_offset("B5")),
        "can land directly on 3rd sea tile B5"
    );
    assert!(
        d1.contains(&Position::from_offset("F2")),
        "can navigate CCW to F2"
    );
    assert!(
        !d1.contains(&Position::from_offset("D1")),
        "cannot skip past F2 or A7-B6-A5 to reach a further sea group D1"
    );

    // Executing the move from F6 directly to B6 succeeds peacefully without combat.
    let moved = try_execute_action(
        g1.clone(),
        Action::Movement(Move(MoveUnits::new(
            vec![1],
            Position::from_offset("B6"),
            None,
            ResourcePile::empty(),
        ))),
        1,
    )
    .unwrap();
    assert_eq!(
        moved.player(1).get_unit(1).position,
        Position::from_offset("B6")
    );
    assert_eq!(moved.player(0).units.len(), 2, "no naval battle triggered");

    // 2. Enemy on middle tile F6 blocks direct F5 -> G7 without Navigation,
    //    but WITH Navigation a ship at edge F5 can bypass F6 via deep sea to reach G7 (and next zone).
    let mut g2 = base.clone();
    g2.player_mut(1).get_unit_mut(1).position = Position::from_offset("F5");
    g2.player_mut(0).units.push(Unit::new(
        0,
        Position::from_offset("F6"),
        UnitType::Ship,
        20,
    ));
    assert!(
        dests(&g2, "F5").contains(&Position::from_offset("G7")),
        "with Navigation, edge F5 bypasses enemy F6 to reach edge G7"
    );
    assert!(
        dests(&g2, "F5").contains(&Position::from_offset("A7")),
        "with Navigation, edge F5 bypasses enemy F6 to reach next sea zone A7"
    );
    g2.player_mut(1).advances.remove(Advance::Navigation);
    assert!(
        !dests(&g2, "F5").contains(&Position::from_offset("G7")),
        "without Navigation, enemy on F6 blocks G7"
    );

    // 3. Sole exit blocked: ship starts on interior sea E6 whose only edge neighbor is F6 (enemy).
    let mut g3 = base.clone();
    for pos in ["F5", "G7"] {
        g3.map
            .tiles
            .insert(Position::from_offset(pos), Terrain::Fertile);
    }
    g3.map
        .tiles
        .insert(Position::from_offset("E6"), Terrain::Water);
    g3.player_mut(1).get_unit_mut(1).position = Position::from_offset("E6");
    g3.player_mut(0).units.push(Unit::new(
        0,
        Position::from_offset("F6"),
        UnitType::Ship,
        20,
    ));
    let d3 = dests(&g3, "E6");
    assert!(
        d3.contains(&Position::from_offset("F6")),
        "can attack blocking enemy on sole exit"
    );
    assert!(
        !d3.contains(&Position::from_offset("A7")),
        "cannot exit to deep sea when sole edge exit is blocked"
    );

    // 4. Sole entrance blocked: destination sea group has sole edge entrance A7 (enemy) and interior B6?
    //    Use C7 (interior, adjacent to B7) + B7 (sole edge entrance) so B7 is the only edge tile.
    let mut g4 = base.clone();
    for pos in ["A7", "B6", "B5"] {
        g4.map
            .tiles
            .insert(Position::from_offset(pos), Terrain::Fertile);
    }
    g4.map
        .tiles
        .insert(Position::from_offset("B7"), Terrain::Water);
    g4.map
        .tiles
        .insert(Position::from_offset("C7"), Terrain::Water);
    g4.player_mut(0).units.push(Unit::new(
        0,
        Position::from_offset("B7"),
        UnitType::Ship,
        20,
    ));
    let d4 = dests(&g4, "F6");
    assert!(
        d4.contains(&Position::from_offset("B7")),
        "can attack sole entrance B7"
    );
    assert!(
        !d4.contains(&Position::from_offset("C7")),
        "cannot bypass sole edge entrance B7 to reach interior water C7"
    );

    // 5. Unexplored edge tile on the way still stops Navigation.
    let mut g5 = base.clone();
    g5.map
        .tiles
        .insert(Position::from_offset("F7"), Terrain::Unexplored);
    let d5 = dests(&g5, "F6");
    assert!(d5.contains(&Position::from_offset("F7")));
    assert!(!d5.contains(&Position::from_offset("A7")));
    assert!(!d5.contains(&Position::from_offset("B6")));
}

#[test]
fn fleet_cannot_ping_pong_same_sea_edge_infinitely() {
    use server::game_setup::{GameSetupBuilder, setup_game};
    use server::map::Terrain;
    use server::unit::{Unit, UnitType};

    let mut game = setup_game(&GameSetupBuilder::new(2).seed("fleet-cycle".into()).build());
    let p = game.active_player();
    let sea_a = Position::from_offset("C2");
    let sea_b = Position::from_offset("C3");
    game.map.tiles.insert(sea_a, Terrain::Water);
    game.map.tiles.insert(sea_b, Terrain::Water);
    let ship_id = game.player(p).next_unit_id;
    game.player_mut(p).next_unit_id += 1;
    game.player_mut(p)
        .units
        .push(Unit::new(p, sea_a, UnitType::Ship, ship_id));

    // Step 1: A -> B starts `CurrentMove::Fleet`.
    let g1 = server::board_history::execute(game, move_action(vec![ship_id], sea_b), p)
        .expect("initial A -> B sail");
    // Step 2: B -> A is a distinct directed edge (allowed once, e.g. backtracking after reveal).
    let g2 = server::board_history::execute(g1, move_action(vec![ship_id], sea_a), p)
        .expect("single B -> A backtrack");
    // Step 3: repeating A -> B in the same continuous Fleet move is rejected so the log
    // can never grow without bound!
    match server::board_history::execute(g2, move_action(vec![ship_id], sea_b), p) {
        Err(err) => assert!(
            err.contains("already sailed"),
            "expected cycle rejection error, got: {err}"
        ),
        Ok(_) => panic!("repeating A -> B in the same continuous Fleet move must be rejected"),
    }
}
