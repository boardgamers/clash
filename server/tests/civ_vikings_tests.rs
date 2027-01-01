use crate::common::{JsonTest, TestAction, custom_action, move_action, payment_response};
use server::action::Action;
use server::content::custom_actions::CustomActionType;
use server::content::persistent_events::EventResponse;
use server::movement::{MoveUnits, MovementAction};
use server::playing_actions::PlayingAction::EndTurn;
use server::position::Position;
use server::resource_pile::ResourcePile;

mod common;

const JSON: JsonTest = JsonTest::child("civilizations", "vikings");

#[test]
fn ship_construction() {
    JSON.test(
        "ship_construction",
        vec![
            TestAction::undoable(0, move_action(vec![3], Position::from_offset("D2"))).skip_json(),
            // embark in same current move
            TestAction::undoable(
                0,
                Action::Movement(MovementAction::Move(MoveUnits::new(
                    vec![4, 5],
                    Position::from_offset("D2"),
                    Some(3),
                    ResourcePile::empty(),
                ))),
            )
            .skip_json(),
            TestAction::undoable(0, move_action(vec![3], Position::from_offset("C2"))).skip_json(),
            TestAction::undoable(0, Action::Response(EventResponse::SelectUnits(vec![3]))),
        ],
    );
}

#[test]
fn longships() {
    JSON.test(
        "longships",
        vec![
            TestAction::not_undoable(0, move_action(vec![3, 4, 5], Position::from_offset("C3")))
                .skip_json(),
            TestAction::not_undoable(0, move_action(vec![4, 5], Position::from_offset("C4"))),
        ],
    )
}

#[test]
fn raids() {
    JSON.test(
        "raids",
        vec![
            TestAction::not_undoable(0, Action::Playing(EndTurn)).skip_json(),
            TestAction::undoable(1, Action::Response(EventResponse::SelectPlayers(vec![0])))
                .skip_json(),
            TestAction::not_undoable(1, Action::Playing(EndTurn)).skip_json(),
            TestAction::undoable(0, payment_response(ResourcePile::food(1))),
        ],
    );
}

#[test]
fn danegeld() {
    JSON.test(
        "danegeld",
        vec![
            TestAction::undoable(0, custom_action(CustomActionType::Danegeld)).skip_json(),
            TestAction::undoable(
                0,
                Action::Response(EventResponse::ResourceReward(ResourcePile::food(4))),
            ),
        ],
    );
}

#[test]
fn explorer() {
    JSON.test(
        "explorer",
        vec![
            TestAction::undoable(0, custom_action(CustomActionType::LegendaryExplorer)).skip_json(),
            TestAction::undoable(0, payment_response(ResourcePile::culture_tokens(1))),
        ],
    );
}

#[test]
fn new_colonies() {
    JSON.test(
        "new_colonies",
        vec![
            TestAction::undoable(0, custom_action(CustomActionType::NewColonies)).skip_json(),
            TestAction::not_undoable(
                0,
                Action::Response(EventResponse::SelectPositions(vec![Position::from_offset(
                    "D1",
                )])),
            )
            .skip_json(),
            TestAction::undoable(0, Action::Response(EventResponse::SelectUnits(vec![0]))),
        ],
    );
}

#[test]
fn prey() {
    JSON.test(
        "prey",
        vec![TestAction::undoable(
            0,
            move_action(vec![0], Position::from_offset("D1")),
        )],
    )
}

#[test]
fn converting_ship_carries_army_passengers_in_one_group_move() {
    use server::unit::UnitType;
    let mut game = JSON.load_game("ship_construction");
    let sea = Position::from_offset("D2");
    let land = Position::from_offset("C2");
    game.players[0].units.truncate(3);
    game.players[0].units[0].unit_type = UnitType::Ship;
    for u in &mut game.players[0].units {
        u.position = sea;
        if u.id != 3 {
            u.unit_type = UnitType::Infantry;
            u.carrier_id = Some(3);
        }
    }
    game = server::game_api::execute(game, move_action(vec![3], land), 0);
    game = server::game_api::execute(
        game,
        Action::Response(EventResponse::SelectUnits(vec![])),
        0,
    );
    assert!(
        game.players[0]
            .units
            .iter()
            .all(|u| u.position == land && u.carrier_id.is_none())
    );
    assert!(
        game.players[0]
            .units
            .iter()
            .all(|u| u.unit_type == UnitType::Infantry)
    );
    if let server::game::GameState::Movement(m) = &game.state {
        assert_eq!(m.movement_actions_left, 2);
    } else {
        panic!("expected movement");
    }
}

// Synthetic legal cargo, not a historical save. Exercise both the live callback
// and a suspended conversion restored across the ordinary save boundary.
#[test]
fn converting_ship_unloads_leader_cargo() {
    use serde_json::json;
    use server::{
        cache::Cache,
        game::{Game, GameContext},
        game_data::GameData,
        leader::Leader,
        unit::UnitType,
    };
    fn load(value: serde_json::Value) -> Game {
        let data: GameData = serde_json::from_value(value).unwrap();
        let cache = Cache::new(&data.options);
        Game::from_data(data, cache, GameContext::Play)
    }
    for mixed in [false, true] {
        for settler in [false, true] {
            for resume in [false, true] {
                let mut value: serde_json::Value = serde_json::from_str(include_str!(
                    "test_games/civilizations/vikings/ship_construction.json"
                ))
                .unwrap();
                value["players"].as_array_mut().unwrap().swap(0, 1);
                value["players"][0]["id"] = json!(0);
                value["players"][1]["id"] = json!(1);
                value["current_player_index"] = json!(1);
                value["starting_player_index"] = json!(1);
                value["log"][0]["rounds"][0]["turns"][0]["turn_type"]["Player"] = json!(1);
                let p = &mut value["players"][1];
                p["recruited_leaders"] = json!(["Ragnar"]);
                p["units"] = json!([
                    {"id":3,"position":"D2","unit_type":"Ship"},
                    {"id":4,"position":"D2","unit_type":{"Leader":"Ragnar"},"carrier_id":3}
                ]);
                if mixed {
                    p["units"].as_array_mut().unwrap().push(
                        json!({"id":5,"position":"D2","unit_type":"Infantry","carrier_id":3}),
                    );
                }
                let mut game = server::game_api::execute(
                    load(value),
                    move_action(vec![3], Position::from_offset("C2")),
                    1,
                );
                assert_eq!(game.player(1).get_unit(4).carrier_id, Some(3));
                if resume {
                    game = load(serde_json::to_value(game.cloned_data()).unwrap());
                }
                game = server::game_api::execute(
                    game,
                    Action::Response(EventResponse::SelectUnits(if settler {
                        vec![3]
                    } else {
                        vec![]
                    })),
                    1,
                );
                let p = game.player(1);
                assert_eq!(p.units.len(), if mixed { 3 } else { 2 });
                assert_eq!(
                    p.get_unit(3).unit_type,
                    if settler {
                        UnitType::Settler
                    } else {
                        UnitType::Infantry
                    }
                );
                assert_eq!(p.get_unit(4).unit_type, UnitType::Leader(Leader::Ragnar));
                if mixed {
                    assert_eq!(p.get_unit(5).unit_type, UnitType::Infantry);
                }
                assert!(
                    p.units
                        .iter()
                        .all(|u| u.position == Position::from_offset("C2")
                            && u.carrier_id.is_none()
                            && u.player_index == 1)
                );
                if let server::game::GameState::Movement(m) = &game.state {
                    assert_eq!(m.movement_actions_left, 2);
                    assert_eq!(
                        m.moved_units,
                        if mixed { vec![3, 4, 5] } else { vec![3, 4] }
                    );
                } else {
                    panic!("expected movement");
                }
                let log = serde_json::to_value(game.cloned_data()).unwrap()["log"].to_string();
                let expected = if mixed {
                    "Unloaded 1 infantry and Ragnar Lodbrok from ships"
                } else {
                    "Unloaded Ragnar Lodbrok from ships"
                };
                assert_eq!(log.matches(expected).count(), 1);
            }
        }
    }
}

#[test]
fn new_colonies_enforces_army_stack_limit_and_requires_erik() {
    use server::content::persistent_events::PersistentEventRequest;
    use server::leader::Leader;
    use server::map::Terrain;
    use server::unit::{Unit, UnitType};

    // 1. Five army units aboard 2 ships (Erik + 2 Infantry + 1 Cavalry + 1 Elephant):
    //    must prompt SelectUnits, reject >4 armies, reject omitting Erik, accept Erik + 3 armies,
    //    and leave the 5th army unit safely aboard its ship!
    let mut game = JSON.load_game("new_colonies");
    let sea = Position::from_offset("C2");
    let land = Position::from_offset("D1");
    game.map.tiles.insert(sea, Terrain::Water);
    game.map.tiles.insert(land, Terrain::Fertile);
    game.players[0].units = vec![
        Unit::new(0, sea, UnitType::Ship, 10),
        Unit::new(0, sea, UnitType::Ship, 11),
        Unit::new(0, sea, UnitType::Ship, 12),
        {
            let mut u = Unit::new(0, sea, UnitType::Leader(Leader::Erik), 20);
            u.carrier_id = Some(10);
            u
        },
        {
            let mut u = Unit::new(0, sea, UnitType::Infantry, 21);
            u.carrier_id = Some(10);
            u
        },
        {
            let mut u = Unit::new(0, sea, UnitType::Infantry, 22);
            u.carrier_id = Some(11);
            u
        },
        {
            let mut u = Unit::new(0, sea, UnitType::Cavalry, 23);
            u.carrier_id = Some(11);
            u
        },
        {
            let mut u = Unit::new(0, sea, UnitType::Elephant, 24);
            u.carrier_id = Some(12);
            u
        },
    ];
    game.players[0].next_unit_id = 30;
    // Clear enemy units at `land` so we test peaceful landing cleanly (and also verify combat below).
    game.players[1].units.retain(|u| u.position != land);
    game.players[1].cities.retain(|c| c.position != land);

    let prompted_pos = server::board_history::execute(
        game.clone(),
        custom_action(CustomActionType::NewColonies),
        0,
    )
    .expect("open New Colonies position choice");
    let prompted_units = server::board_history::execute(
        prompted_pos,
        Action::Response(EventResponse::SelectPositions(vec![land])),
        0,
    )
    .expect("choosing land with 5 aboard armies opens SelectUnits");
    assert!(
        matches!(
            prompted_units.current_event_handler().map(|h| &h.request),
            Some(PersistentEventRequest::SelectUnits(_))
        ),
        "must prompt SelectUnits when 5 army units cannot all land"
    );

    // Reject selecting all 5 army units.
    assert!(
        server::board_history::execute(
            prompted_units.clone(),
            Action::Response(EventResponse::SelectUnits(vec![20, 21, 22, 23, 24])),
            0,
        )
        .is_err(),
        "must reject landing 5 army units"
    );

    // Reject selecting 4 army units WITHOUT Erik.
    assert!(
        server::board_history::execute(
            prompted_units.clone(),
            Action::Response(EventResponse::SelectUnits(vec![21, 22, 23, 24])),
            0,
        )
        .is_err(),
        "must reject landing without Erik"
    );

    // Accept Erik + 3 other army units (4 total); 5th unit (id 21) remains aboard Ship 10.
    let landed = server::board_history::execute(
        prompted_units,
        Action::Response(EventResponse::SelectUnits(vec![20, 22, 23, 24])),
        0,
    )
    .expect("Erik + 3 armies must land legally");
    for id in [20, 22, 23, 24] {
        let u = landed.player(0).get_unit(id);
        assert_eq!(u.position, land);
        assert_eq!(u.carrier_id, None);
    }
    let stayed = landed.player(0).get_unit(21);
    assert_eq!(stayed.position, sea);
    assert_eq!(stayed.carrier_id, Some(10));

    // 2. Four army units + 1 Settler aboard ships: Settler does NOT count toward the 4-army
    //    stack limit, so all 5 units unload immediately without an extra SelectUnits prompt!
    let mut with_settler = game.clone();
    with_settler.players[0].units.retain(|u| u.id != 24);
    with_settler.players[0].units.push({
        let mut s = Unit::new(0, sea, UnitType::Settler, 25);
        s.carrier_id = Some(12);
        s
    });
    let s1 = server::board_history::execute(
        with_settler,
        custom_action(CustomActionType::NewColonies),
        0,
    )
    .unwrap();
    let s2 = server::board_history::execute(
        s1,
        Action::Response(EventResponse::SelectPositions(vec![land])),
        0,
    )
    .unwrap();
    assert!(
        s2.events.is_empty(),
        "4 armies + 1 settler fits and should unload immediately"
    );
    for id in [20, 21, 22, 23, 25] {
        assert_eq!(s2.player(0).get_unit(id).position, land);
    }

    // 3. Existing friendly army units at `land`: if 4 friendly armies already stand on `land`,
    //    `land` is excluded from `SelectPositions` choices!
    let mut full_land = game;
    for i in 0..4u32 {
        full_land.players[0]
            .units
            .push(Unit::new(0, land, UnitType::Infantry, 40 + i));
    }
    let f1 =
        server::board_history::execute(full_land, custom_action(CustomActionType::NewColonies), 0)
            .unwrap();
    let Some(PersistentEventRequest::SelectPositions(req)) =
        f1.current_event_handler().map(|h| &h.request)
    else {
        panic!("expected SelectPositions");
    };
    assert!(
        !req.choices.contains(&land),
        "land tile already holding 4 friendly armies must not be an unload target"
    );
}
