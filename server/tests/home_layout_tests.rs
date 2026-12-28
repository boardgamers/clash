use serde_json::Value;
use server::{
    action::{Action, try_execute_action},
    cache::Cache,
    game::{CivSetupOption, Game, GameContext, GameOptions},
    game_data::GameData,
    game_setup::{GameSetupBuilder, setup_game},
    playing_actions::PlayingAction,
};

fn saved(game: &Game) -> Value {
    serde_json::to_value(game.cloned_data()).unwrap()
}
fn reload(value: Value) -> Game {
    let data: GameData = serde_json::from_value(value).unwrap();
    let cache = Cache::new(&data.options);
    Game::from_data(data, cache, GameContext::Play)
}
fn replay(value: Value, to: Option<usize>) -> Game {
    server::replay::replay(serde_json::from_value(value).unwrap(), to).unwrap()
}
fn homes(game: &Game) -> Vec<String> {
    game.players
        .iter()
        .filter(|p| p.is_human())
        .map(|p| p.cities[0].position.to_string())
        .collect()
}
fn regions(game: &Game) -> Value {
    server::web_view::view(game, None)["regions"].clone()
}
fn setup(count: usize, civilization: CivSetupOption) -> Game {
    setup_game(
        &GameSetupBuilder::new(count)
            .seed("clockwise-layout".into())
            .options(GameOptions {
                civilization,
                ..GameOptions::default()
            })
            .build(),
    )
}

#[test]
fn clockwise_layout_survives_save_replay_and_playable_branch() {
    for count in 2..=4 {
        let mut game = setup(count, CivSetupOption::Random);
        let expected_homes = homes(&game);
        let expected_regions = regions(&game);
        let initial_length = server::game_api::log_length(&game);
        let player = game.active_player();
        game = try_execute_action(game, Action::Playing(PlayingAction::EndTurn), player).unwrap();
        let data = saved(&game);
        assert!(data.get("home_layout").is_none());
        for restored in [
            reload(data.clone()),
            replay(data.clone(), None),
            replay(data, Some(initial_length)),
        ] {
            assert_eq!(homes(&restored), expected_homes);
            assert_eq!(regions(&restored), expected_regions);
            let player = restored.active_player();
            let branch =
                try_execute_action(restored, Action::Playing(PlayingAction::EndTurn), player)
                    .unwrap();
            let again = replay(saved(&branch), None);
            assert_eq!(homes(&again), expected_homes);
        }
    }
}

#[test]
fn custom_map_reload_keeps_empty_map() {
    let custom = setup_game(&GameSetupBuilder::new(4).skip_random_map().build());
    assert!(custom.map.tiles.is_empty());
    let reloaded = reload(saved(&custom));
    assert!(reloaded.map.tiles.is_empty());
    assert_eq!(regions(&reloaded), serde_json::json!([]));
}

#[test]
fn draft_and_choose_keep_clockwise_homes_and_metadata() {
    for count in 2..=4 {
        for option in [
            CivSetupOption::Random,
            CivSetupOption::ChooseCivilization,
            CivSetupOption::DraftThree,
        ] {
            let mut game = setup(count, option.clone());
            if option == CivSetupOption::DraftThree {
                assert!(game.map.tiles.is_empty());
                let offers = game.civilization_draft.as_ref().unwrap().offers.clone();
                game = reload(saved(&game));
                for (player, offer) in offers.iter().enumerate() {
                    let action = Action::ChooseCivilization(offer[0].clone());
                    game = try_execute_action(game, action, player).unwrap();
                }
            } else if option == CivSetupOption::ChooseCivilization {
                let choices = ["Rome", "Greece", "Egypt", "China"];
                for _ in 0..count {
                    let player = game.active_player();
                    let action = Action::ChooseCivilization(choices[player].into());
                    game = try_execute_action(game, action, player).unwrap();
                }
            }
            for player in 0..count {
                let home = game.player(player).cities[0].position;
                let region = regions(&game)[player].clone();
                assert_eq!(region["homePlayer"], player);
                assert!(
                    region["tiles"]
                        .as_array()
                        .unwrap()
                        .contains(&serde_json::json!(home))
                );
            }
            assert_eq!(homes(&replay(saved(&game), None)), homes(&game));
        }
    }
}
