use std::collections::HashSet;

use serde_json::{Value, json};
use server::{
    action::{Action, try_execute_action},
    cache::Cache,
    game::{CivSetupOption, Game, GameContext, GameOptions, GameState, TeamMode},
    game_api,
    game_data::GameData,
    game_setup::{GameSetupBuilder, setup_game},
    map::SixPlayerLayout,
    playing_actions::PlayingAction,
    web_view,
};

fn setup(count: usize, option: CivSetupOption, teams: TeamMode) -> Game {
    setup_game(
        &GameSetupBuilder::new(count)
            .seed("draft-sizes-fixed-seed".into())
            .options(GameOptions {
                civilization: option,
                teams,
                ..GameOptions::default()
            })
            .build(),
    )
}

fn save(game: &Game) -> Value {
    serde_json::to_value(game.cloned_data()).unwrap()
}

fn load(value: Value) -> Game {
    let data: GameData = serde_json::from_value(value).unwrap();
    let cache = Cache::new(&data.options);
    Game::from_data(data, cache, GameContext::Play)
}

fn replay(value: Value, to: Option<usize>) -> Game {
    server::replay::replay(serde_json::from_value(value).unwrap(), to).unwrap()
}

fn assert_same_setup(actual: &Game, expected: &Game, count: usize) {
    assert_eq!(actual.state, expected.state);
    assert!(actual.options.civilization == expected.options.civilization);
    assert_eq!(actual.current_player_index, expected.current_player_index);
    assert_eq!(actual.rng.seed, expected.rng.seed);
    assert!(actual.map.cloned_data() == expected.map.cloned_data());
    for i in 0..count {
        assert_eq!(
            actual.player(i).civilization.name,
            expected.player(i).civilization.name
        );
        assert_eq!(
            actual.player(i).cities[0].position,
            expected.player(i).cities[0].position
        );
    }
}

#[test]
fn options_are_serialized_compatibly_and_expose_offer_sizes() {
    for (option, name, size) in [
        (CivSetupOption::Random, "Random", None),
        (
            CivSetupOption::ChooseCivilization,
            "ChooseCivilization",
            None,
        ),
        (CivSetupOption::DraftTwo, "DraftTwo", Some(2)),
        (CivSetupOption::DraftThree, "DraftThree", Some(3)),
        (CivSetupOption::DraftFour, "DraftFour", Some(4)),
    ] {
        assert_eq!(option.draft_size(), size);
        assert_eq!(serde_json::to_value(&option).unwrap(), name);
        assert!(serde_json::from_value::<CivSetupOption>(json!(name)).unwrap() == option);
    }
    assert!(GameOptions::default().civilization.is_default());
}

#[test]
fn every_capacity_valid_draft_is_private_disjoint_and_replayable() {
    for (count, options) in [
        (
            2,
            vec![
                CivSetupOption::DraftTwo,
                CivSetupOption::DraftThree,
                CivSetupOption::DraftFour,
            ],
        ),
        (
            3,
            vec![
                CivSetupOption::DraftTwo,
                CivSetupOption::DraftThree,
                CivSetupOption::DraftFour,
            ],
        ),
        (
            4,
            vec![CivSetupOption::DraftTwo, CivSetupOption::DraftThree],
        ),
        (6, vec![CivSetupOption::DraftTwo]),
    ] {
        for option in options {
            // Exercise both six-seat team seating orders and their symmetric map marker.
            let modes = if count == 6 {
                vec![TeamMode::None, TeamMode::Opposite, TeamMode::Adjacent]
            } else {
                vec![TeamMode::None]
            };
            for teams in modes {
                let mut game = setup(count, option.clone(), teams);
                assert!(game.options.civilization == option);
                assert_eq!(game.state, GameState::ChooseCivilization);
                assert_eq!(
                    game.six_player_layout,
                    if count == 6 {
                        SixPlayerLayout::SymmetricV1
                    } else {
                        SixPlayerLayout::Legacy
                    }
                );
                assert!(game.map.tiles.is_empty());
                let offers = game.civilization_draft.as_ref().unwrap().offers.clone();
                assert_eq!(offers.len(), count);
                assert!(
                    offers
                        .iter()
                        .all(|o| o.len() == option.draft_size().unwrap())
                );
                assert_eq!(
                    offers.iter().flatten().collect::<HashSet<_>>().len(),
                    count * option.draft_size().unwrap()
                );
                assert_eq!(
                    offers,
                    setup(count, option.clone(), teams)
                        .civilization_draft
                        .unwrap()
                        .offers
                );
                for seat in 0..count {
                    let visible = web_view::view(&game, Some(seat));
                    let choices: HashSet<_> = visible["civilizations"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|c| c["name"].as_str().unwrap())
                        .collect();
                    assert_eq!(choices, offers[seat].iter().map(String::as_str).collect());
                    assert_eq!(visible["civilizationDraft"]["chosen"], Value::Null);
                    assert_eq!(
                        visible["civilizationDraft"]["offerCount"],
                        option.draft_size().unwrap()
                    );
                }
                assert_eq!(
                    web_view::view(&game, None)["civilizationDraft"]["chosen"],
                    Value::Null
                );
                assert_eq!(
                    web_view::view(&game, None)["civilizationDraft"]["offerCount"],
                    option.draft_size().unwrap()
                );
                let invalid = Action::ChooseCivilization(offers[1][0].clone());
                let err = try_execute_action(game.clone(), invalid, 0).err().unwrap();
                assert!(err.contains("offered civilizations"), "{err}");
                let err =
                    try_execute_action(game.clone(), Action::Playing(PlayingAction::EndTurn), 0)
                        .err()
                        .unwrap();
                assert!(err.contains("offered civilizations"), "{err}");
                for seat in 0..count {
                    let chosen = offers[seat][seat % offers[seat].len()].clone();
                    game =
                        try_execute_action(game, Action::ChooseCivilization(chosen.clone()), seat)
                            .unwrap();
                    if seat + 1 < count {
                        let draft = game.civilization_draft.as_ref().unwrap();
                        assert!(draft.ready[seat]);
                        assert_eq!(draft.choices[seat].as_deref(), Some(chosen.as_str()));
                        assert!(game.map.tiles.is_empty());
                        assert_eq!(
                            web_view::view(&game, Some((seat + 1) % count))["civilizationDraft"]["chosen"],
                            Value::Null
                        );
                        assert_eq!(
                            web_view::view(&game, Some(seat))["civilizationDraft"]["chosen"],
                            chosen
                        );
                        game = load(save(&game));
                        assert_eq!(game.civilization_draft.as_ref().unwrap().offers, offers);
                    }
                }
                assert_eq!(game.state, GameState::Playing);
                assert!(game.civilization_draft.is_none());
                assert_eq!(
                    game.six_player_layout,
                    if count == 6 {
                        SixPlayerLayout::SymmetricV1
                    } else {
                        SixPlayerLayout::Legacy
                    }
                );
                assert!(!game.map.tiles.is_empty());
                assert_same_setup(&load(save(&game)), &game, count);
                let boundary = game_api::log_length(&game);
                let seat = game.active_player();
                let progressed =
                    try_execute_action(game.clone(), Action::Playing(PlayingAction::EndTurn), seat)
                        .unwrap();
                let data = save(&progressed);
                assert_same_setup(&replay(data.clone(), Some(boundary)), &game, count);
                assert_same_setup(&replay(data, None), &progressed, count);
            }
        }
    }
}

#[test]
fn legacy_three_deal_keeps_fixed_seed() {
    let game = setup(4, CivSetupOption::DraftThree, TeamMode::None);
    // The historical DraftThree deal/seed must not shift when new sizes are added.
    assert_eq!(
        game.civilization_draft.as_ref().unwrap().offers,
        [
            ["Persia", "Maya", "Rome"],
            ["Japan", "China", "Babylonia"],
            ["India", "Egypt", "Celts"],
            ["Carthage", "Vikings", "Aztecs"],
        ]
    );
    assert_eq!(game.rng.seed, 125034168238752421650646734192024429006);
}

#[test]
fn unsupported_drafts_and_six_player_choose_fall_back_to_random() {
    for (count, option) in [
        (4, CivSetupOption::DraftFour),
        (6, CivSetupOption::DraftThree),
        (6, CivSetupOption::DraftFour),
        (6, CivSetupOption::ChooseCivilization),
    ] {
        let game = setup(count, option, TeamMode::None);
        let random = setup(count, CivSetupOption::Random, TeamMode::None);
        assert!(game.options.civilization == CivSetupOption::Random);
        assert_eq!(game.state, GameState::Playing);
        assert!(game.civilization_draft.is_none());
        assert_same_setup(&game, &random, count);
    }
}
