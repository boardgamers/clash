use crate::common::*;
use itertools::Itertools;
use playing_actions::PlayingActionType;
use server::card::HandCard;
use server::collect::PositionCollection;
use server::content::persistent_events::{EventResponse, SelectedStructure};
use server::game::{CivSetupOption, GameOptions, PatchOption};
use server::game_setup::{GameSetupBuilder, setup_game};
use server::leader::Leader;
use server::structure::Structure;
use server::unit::Units;
use server::wonder::Wonder;
use server::{
    action::Action,
    advance,
    city::{City, MoodState::*},
    city_pieces::Building::*,
    collect, construct, cultural_influence, game_api, happiness,
    map::Terrain::*,
    playing_actions,
    playing_actions::PlayingAction::*,
    position::Position,
    recruit,
    resource_pile::ResourcePile,
};
use std::{collections::HashMap, vec};

mod common;

const JSON: JsonTest = JsonTest::new("base");

#[test]
fn new_game() {
    let mut game = setup_game(
        &GameSetupBuilder::new(2)
            .options(GameOptions {
                civilization: CivSetupOption::ChooseCivilization,
                legacy_undo: None,
                patch: PatchOption::Standard,
                ..GameOptions::default()
            })
            .build(),
    );
    let player_index = game.current_player_index;
    game = game_api::execute(
        game,
        Action::ChooseCivilization("Vikings".to_string()),
        player_index,
    );
    // should have a water tile now
    JSON.compare_game("new_game", &game);
}

#[test]
fn basic_actions() {
    let mut game = setup_game(
        &GameSetupBuilder::new(1)
            .assigned_civilizations(vec!["Rome".to_string(), "Greece".to_string()])
            .skip_random_map()
            .build(),
    );

    game.wonders_left.retain(|w| *w == Wonder::Pyramids);
    let founded_city_position = Position::new(0, 1);
    game.map.tiles = HashMap::from([(founded_city_position, Forest)]);
    let game = game_api::execute(
        game,
        advance_action(advance::Advance::Math, ResourcePile::food(2)),
        0,
    );
    let player = &game.players[0];

    assert_eq!(ResourcePile::culture_tokens(1), player.resources);
    assert_eq!(2, game.actions_left);

    let mut game = game_api::execute(
        game,
        advance_action(advance::Advance::Engineering, ResourcePile::empty()),
        0,
    );
    let player = &game.players[0];

    assert_eq!(
        vec![
            advance::Advance::Farming,
            advance::Advance::Mining,
            advance::Advance::Engineering,
            advance::Advance::Math,
        ],
        player.advances.iter().collect_vec()
    );
    assert_eq!(ResourcePile::culture_tokens(1), player.resources);
    assert_eq!(1, game.actions_left);

    game.players[0].resources += ResourcePile::new(2, 4, 4, 0, 2, 2, 3);
    let city_position = Position::new(0, 0);
    game.players[0].cities.push(City::new(0, city_position));
    game.players[0].advances.insert(advance::Advance::Rituals);
    game.players[0]
        .cities
        .push(City::new(0, Position::new(0, 3)));
    game.players[0]
        .cities
        .push(City::new(0, Position::new(0, 2)));

    let game = game_api::execute(
        game,
        Action::Playing(Construct(construct::Construct::new(
            city_position,
            Observatory,
            ResourcePile::new(1, 1, 1, 0, 0, 0, 0),
        ))),
        0,
    );
    let player = &game.players[0];

    assert_eq!(Some(0), player.get_city(city_position).pieces.observatory);
    assert_eq!(2, player.get_city(city_position).size());
    assert_eq!(ResourcePile::new(1, 3, 3, 0, 2, 2, 4), player.resources);
    assert_eq!(0, game.actions_left);

    let game = game_api::execute(game, Action::Playing(EndTurn), 0);

    assert_eq!(3, game.actions_left);
    assert_eq!(0, game.active_player());

    let mut game = game_api::execute(
        game,
        Action::Playing(IncreaseHappiness(happiness::IncreaseHappiness::new(
            vec![(city_position, 1)],
            ResourcePile::mood_tokens(2),
            PlayingActionType::IncreaseHappiness,
        ))),
        0,
    );
    let player = &game.players[0];

    assert_eq!(ResourcePile::new(1, 3, 3, 0, 2, 0, 4), player.resources);
    assert_eq!(player.get_city(city_position).mood_state, Happy);
    assert_eq!(2, game.actions_left);

    game.players[0].resources = ResourcePile::new(3, 3, 6, 0, 1, 0, 5);

    game = game_api::execute(game, Action::Playing(WonderCard(Wonder::Pyramids)), 0);
    game = game_api::execute(
        game,
        payment_response(ResourcePile::new(2, 3, 6, 0, 1, 0, 5)),
        0,
    );
    let player = &game.players[0];

    assert_eq!(12.1, player.victory_points(&game));
    assert_eq!(ResourcePile::food(1), player.resources);
    assert_eq!(vec![Wonder::Pyramids], player.wonders_built);
    assert_eq!(1, player.get_city(city_position).pieces.wonders.len());
    assert_eq!(4, player.get_city(city_position).mood_modified_size(player));
    assert_eq!(1, game.actions_left);

    let tile_position = Position::new(1, 0);
    game.map.tiles.insert(tile_position, Mountain);
    game.map.tiles.insert(city_position, Fertile);
    let collect_action = Action::Playing(Collect(collect::Collect::new(
        city_position,
        vec![PositionCollection::new(tile_position, ResourcePile::ore(1))],
        PlayingActionType::Collect,
    )));
    let game = game_api::execute(game, collect_action, 0);
    let player = &game.players[0];
    assert_eq!(
        ResourcePile::ore(1) + ResourcePile::food(1),
        player.resources
    );
    assert!(
        player
            .try_get_city(city_position)
            .expect("player should have a city this position")
            .is_activated()
    );
    assert_eq!(0, game.actions_left);
    let mut game = game_api::execute(game, Action::Playing(EndTurn), 0);
    let player = &mut game.players[0];
    player.resources += ResourcePile::food(1);
    let recruit_action = Action::Playing(Recruit(recruit::Recruit::new(
        &Units::new(1, 0, 0, 0, 0, None),
        city_position,
        ResourcePile::food(2),
    )));
    let mut game = game_api::execute(game, recruit_action, 0);
    let player = &mut game.players[0];
    assert_eq!(1, player.units.len());
    assert_eq!(1, player.next_unit_id);
    assert_eq!(ResourcePile::ore(1), player.resources);
    assert!(player.get_city(city_position).is_activated());

    let movement_action = move_action(vec![0], founded_city_position);
    let game = game_api::execute(game, movement_action, 0);
    // move stopped automatically - no more movable units left
    let player = &game.players[0];
    assert_eq!(founded_city_position, player.units[0].position);

    let found_city_action = Action::Playing(FoundCity { settler: 0 });
    let game = game_api::execute(game, found_city_action, 0);
    let player = &game.players[0];
    assert_eq!(0, player.units.len());
    assert_eq!(1, player.next_unit_id);
    assert_eq!(4, player.cities.len());
    assert_eq!(1, player.get_city(founded_city_position).size());
}

#[test]
fn test_cultural_influence_instant() {
    JSON.test(
        "cultural_influence_instant",
        vec![TestAction::not_undoable(
            1,
            Action::Playing(InfluenceCultureAttempt(
                cultural_influence::InfluenceCultureAttempt::new(
                    SelectedStructure::new(
                        Position::from_offset("C2"),
                        Structure::Building(Fortress),
                    ),
                    PlayingActionType::InfluenceCultureAttempt,
                ),
            )),
        )],
    );
}

#[test]
fn test_cultural_influence() {
    JSON.test(
        "cultural_influence",
        vec![
            TestAction::undoable(1, influence_action()).skip_json(),
            TestAction::not_undoable(1, payment_response(ResourcePile::culture_tokens(1)))
                .skip_json(),
            TestAction::undoable(1, payment_response(ResourcePile::culture_tokens(4))),
        ],
    );
}

#[test]
fn test_found_city() {
    JSON.test(
        "found_city",
        vec![
            TestAction::undoable(0, Action::Playing(FoundCity { settler: 4 })).skip_json(),
            TestAction::undoable(
                0,
                Action::Response(EventResponse::SelectHandCards(vec![
                    HandCard::ObjectiveCard(27),
                ])),
            ),
        ],
    );
}

#[test]
fn test_increase_happiness() {
    JSON.test(
        "increase_happiness",
        vec![TestAction::undoable(
            0,
            Action::Playing(IncreaseHappiness(happiness::IncreaseHappiness::new(
                vec![
                    (Position::from_offset("C2"), 1),
                    (Position::from_offset("B3"), 2),
                ],
                ResourcePile::mood_tokens(5),
                PlayingActionType::IncreaseHappiness,
            ))),
        )],
    );
}

#[test]
fn test_recruit() {
    JSON.test(
        "recruit",
        vec![TestAction::undoable(
            0,
            Action::Playing(Recruit(
                recruit::Recruit::new(
                    &Units::new(1, 1, 0, 0, 0, None),
                    Position::from_offset("A1"),
                    ResourcePile::food(1) + ResourcePile::ore(1) + ResourcePile::gold(2),
                )
                .with_replaced_units(&[4]),
            )),
        )],
    );
}

#[test]
fn test_recruit_leader() {
    JSON.test(
        "recruit_leader",
        vec![TestAction::undoable(
            0,
            Action::Playing(Recruit(recruit::Recruit::new(
                &Units::new(0, 0, 0, 0, 0, Some(Leader::Augustus)),
                Position::from_offset("A1"),
                ResourcePile::mood_tokens(1) + ResourcePile::culture_tokens(1),
            ))),
        )],
    );
}

#[test]
fn test_replace_leader() {
    JSON.test(
        "replace_leader",
        vec![TestAction::undoable(
            0,
            Action::Playing(Recruit(
                recruit::Recruit::new(
                    &Units::new(0, 0, 0, 0, 0, Some(Leader::Augustus)),
                    Position::from_offset("A1"),
                    ResourcePile::mood_tokens(1) + ResourcePile::culture_tokens(1),
                )
                .with_replaced_units(&[10]),
            )),
        )],
    );
}

#[test]
fn test_collect() {
    JSON.test(
        "collect",
        vec![TestAction::undoable(
            0,
            Action::Playing(Collect(collect::Collect::new(
                Position::from_offset("C2"),
                vec![
                    PositionCollection::new(Position::from_offset("B1"), ResourcePile::ore(1)),
                    PositionCollection::new(Position::from_offset("B2"), ResourcePile::wood(1)),
                ],
                PlayingActionType::Collect,
            ))),
        )],
    );
}

#[test]
fn test_construct() {
    JSON.test(
        "construct",
        vec![TestAction::not_undoable(
            0,
            Action::Playing(Construct(construct::Construct::new(
                Position::from_offset("C2"),
                Observatory,
                ResourcePile::new(1, 1, 1, 0, 0, 0, 0),
            ))),
        )],
    );
}

#[test]
fn legacy_unrestricted_option_does_not_allow_undoing_an_observatory_draw() {
    JSON.test(
        "same_player_undo",
        vec![TestAction::not_undoable(
            0,
            Action::Playing(Construct(construct::Construct::new(
                Position::from_offset("C2"),
                Observatory,
                ResourcePile::new(1, 1, 1, 0, 0, 0, 0),
            ))),
        )],
    );
}

#[test]
fn test_construct_port() {
    JSON.test(
        "construct_port",
        vec![TestAction::undoable(
            0,
            Action::Playing(Construct(
                construct::Construct::new(
                    Position::from_offset("A1"),
                    Port,
                    ResourcePile::new(1, 1, 1, 0, 0, 0, 0),
                )
                .with_port_position(Some(Position::from_offset("A2"))),
            )),
        )],
    );
}

#[test]
fn test_round_label_across_game_phases() {
    // ChooseCivilization setup -> "Setup" until every player has chosen.
    let mut choose = game_api::init(
        2,
        "round-choose-civ".to_string(),
        GameOptions {
            civilization: CivSetupOption::ChooseCivilization,
            ..GameOptions::default()
        },
    );
    assert_eq!(game_api::round(&choose), "Setup");
    let first = choose.active_player();
    choose = game_api::execute(
        choose,
        Action::ChooseCivilization("Rome".to_string()),
        first,
    );
    assert_eq!(game_api::round(&choose), "Setup");
    let second = choose.active_player();
    choose = game_api::execute(
        choose,
        Action::ChooseCivilization("Greece".to_string()),
        second,
    );
    assert_eq!(game_api::round(&choose), "1.1");

    // Draft setup -> "Setup" until draft completes, or stays "Setup" if everyone drops.
    let mut draft = game_api::init(
        2,
        "round-draft".to_string(),
        GameOptions {
            civilization: CivSetupOption::DraftThree,
            ..GameOptions::default()
        },
    );
    assert_eq!(game_api::round(&draft), "Setup");
    let dropped_draft = game_api::drop_player(draft.clone(), 0);
    assert!(game_api::ended(&dropped_draft));
    assert_eq!(game_api::round(&dropped_draft), "Setup");

    let p0_pick = draft.civilization_draft.as_ref().unwrap().offers[0][0].clone();
    let p1_pick = draft.civilization_draft.as_ref().unwrap().offers[1][0].clone();
    draft = game_api::execute(draft, Action::ChooseCivilization(p0_pick), 0);
    assert_eq!(game_api::round(&draft), "Setup");
    draft = game_api::execute(draft, Action::ChooseCivilization(p1_pick), 1);
    assert_eq!(game_api::round(&draft), "1.1");

    // Regular action rounds 1.1 -> 1.2 -> 1.3 -> Status Phase 1.S -> 2.1.
    let mut game = setup_game(
        &GameSetupBuilder::new(2)
            .seed("round-progression".to_string())
            .assigned_civilizations(vec!["Rome".to_string(), "Greece".to_string()])
            .build(),
    );
    for p in &mut game.players {
        p.objective_cards.clear();
    }
    game.starting_player_index = 0;
    game.current_player_index = 0;
    assert_eq!(game_api::round(&game), "1.1");

    for expected_after in ["1.1", "1.2", "1.2", "1.3", "1.3", "1.S"] {
        let actor = game.active_player();
        game = game_api::execute(game, Action::Playing(EndTurn), actor);
        assert_eq!(game_api::round(&game), expected_after);
    }
    assert!(server::status_phase::get_status_phase(&game).is_some());

    // Cancellation during Age 1 Status Phase -> final round "1.3" (not "1.4").
    let cancelled_status = game_api::drop_player(game.clone(), 0);
    assert!(game_api::cancelled(&cancelled_status));
    assert!(game_api::ended(&cancelled_status));
    assert_eq!(game_api::round(&cancelled_status), "1.3");

    // Complete Status Phase of Age 1 -> transitions into Age 2 Round 1 ("2.1").
    for _ in 0..2 {
        let actor = game.active_player();
        game = game_api::execute(
            game,
            Action::Response(EventResponse::SelectAdvance(advance::Advance::Storage)),
            actor,
        );
        assert_eq!(game_api::round(&game), "1.S");
    }
    // Decline raze size-1 city for each player if prompted, then choose first player.
    while server::status_phase::get_status_phase(&game).is_some() {
        assert_eq!(game_api::round(&game), "1.S");
        let actor = game.active_player();
        let response = match server::status_phase::get_status_phase(&game).unwrap() {
            server::status_phase::StatusPhaseState::RazeSize1City => {
                EventResponse::SelectPositions(vec![])
            }
            server::status_phase::StatusPhaseState::DetermineFirstPlayer(_) => {
                EventResponse::SelectPlayer(0)
            }
            other => panic!("unexpected status phase step: {other:?}"),
        };
        game = game_api::execute(game, Action::Response(response), actor);
    }
    assert_eq!(game_api::round(&game), "2.1");

    // Withdrawal win in Age 2 Round 1 -> "2.1".
    let dropped_age2 = game_api::drop_player(game.clone(), 1);
    assert!(game_api::ended(&dropped_age2));
    assert!(!game_api::cancelled(&dropped_age2));
    assert_eq!(game_api::round(&dropped_age2), "2.1");

    // Normal final age completion (Age 6 Round 3 -> Status Phase -> Finished) -> "6.3".
    game.age = 6;
    game.round = 3;
    game.starting_player_index = 0;
    game.current_player_index = 1;
    assert_eq!(game_api::round(&game), "6.3");
    game = game_api::execute(game, Action::Playing(EndTurn), 1);
    assert!(game_api::ended(&game));
    assert_eq!(game.round, 4);
    assert_eq!(game_api::round(&game), "6.3");

    // Variable ending (RollToEnd ending at start of Age 6 Round 2) -> "6.2".
    let mut roll_to_end = setup_game(
        &GameSetupBuilder::new(2)
            .seed("round-roll-to-end".to_string())
            .assigned_civilizations(vec!["Rome".to_string(), "Greece".to_string()])
            .options(GameOptions {
                length: server::game::GameLength::RollToEnd,
                ..GameOptions::default()
            })
            .build(),
    );
    for p in &mut roll_to_end.players {
        p.objective_cards.clear();
    }
    roll_to_end.age = 6;
    roll_to_end.round = 1;
    roll_to_end.starting_player_index = 0;
    roll_to_end.current_player_index = 1;
    roll_to_end.dice_roll_outcomes = vec![10]; // die face 6 -> meets threshold 6 for 6.2
    roll_to_end = game_api::execute(roll_to_end, Action::Playing(EndTurn), 1);
    assert!(game_api::ended(&roll_to_end));
    assert_eq!(game_api::round(&roll_to_end), "6.2");

    // Variable ending (WonderfulEnding ending after Age 6 Round 2) -> "6.2".
    let mut wonderful = setup_game(
        &GameSetupBuilder::new(2)
            .seed("round-wonderful".to_string())
            .assigned_civilizations(vec!["Rome".to_string(), "Greece".to_string()])
            .options(GameOptions {
                length: server::game::GameLength::WonderfulEnding,
                ..GameOptions::default()
            })
            .build(),
    );
    for p in &mut wonderful.players {
        p.objective_cards.clear();
    }
    wonderful.age = 6;
    wonderful.round = 2;
    wonderful.starting_player_index = 0;
    wonderful.current_player_index = 1;
    wonderful.variable_end = Some(server::game::VariableEnd::WonderfulEnding);
    wonderful = game_api::execute(wonderful, Action::Playing(EndTurn), 1);
    assert!(game_api::ended(&wonderful));
    assert_eq!(game_api::round(&wonderful), "6.2");
}
