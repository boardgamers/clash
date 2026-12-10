use serde_json::{Value, json};
use server::{
    action::{Action, try_execute_action},
    cache::Cache,
    collect::{Collect, PositionCollection},
    game::{CivSetupOption, Game, GameContext, GameOptions, GameState},
    game_data::GameData,
    game_setup::{GameSetupBuilder, setup_game},
    map::{Block, BlockPosition, HomeLayout, MapPreset, Terrain, block_for_position},
    playing_actions::{PlayingAction, PlayingActionType},
    position::Position,
    resource_pile::ResourcePile,
};
use std::collections::HashSet;

const SEED: &str = "community-map-integration";
const LAYOUTS: [HomeLayout; 2] = [HomeLayout::Legacy, HomeLayout::ClockwiseV1];

fn setup(count: usize, layout: HomeLayout, map: MapPreset, civilization: CivSetupOption) -> Game {
    setup_game(
        &GameSetupBuilder::new(count)
            .seed(SEED.into())
            .home_layout(layout)
            .options(GameOptions {
                map,
                civilization,
                ..GameOptions::default()
            })
            .build(),
    )
}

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

fn regions(game: &Game) -> Value {
    server::web_view::view(game, None)["regions"].clone()
}

fn homes(game: &Game) -> Vec<Position> {
    game.players
        .iter()
        .filter(|player| player.is_human())
        .map(|player| player.cities[0].position)
        .collect()
}

fn assert_same_board(actual: &Game, expected: &Game) {
    assert_eq!(actual.options.map, expected.options.map);
    assert_eq!(actual.home_layout, expected.home_layout);
    // Include the hidden block deal, not just public terrain and region geometry.
    assert_eq!(saved(actual)["map"], saved(expected)["map"]);
    assert_eq!(homes(actual), homes(expected));
    assert_eq!(regions(actual), regions(expected));
}

// Frozen POST7 V1 home anchors, independent of the runtime setup lookup.
fn community_home(count: usize, layout: HomeLayout, player: usize) -> BlockPosition {
    let mut homes = match count {
        2 => vec![("C1", 3), ("D6", 0)],
        3 => vec![("F1", 3), ("B6", 5), ("H6", 1)],
        4 => vec![("D1", 3), ("I4", 2), ("A7", 5), ("G8", 0)],
        _ => unreachable!(),
    };
    if layout == HomeLayout::ClockwiseV1 {
        match count {
            3 => homes.swap(1, 2),
            4 => homes.swap(2, 3),
            _ => {}
        }
    }
    let (anchor, rotation) = homes[player];
    BlockPosition::new(Position::from_offset(anchor), rotation)
}

fn assert_regions_cover_board(game: &Game, count: usize) {
    let regions = regions(game);
    assert_eq!(regions.as_array().unwrap().len(), [10, 15, 17][count - 2]);
    let mut seen = HashSet::new();
    let mut home_players = HashSet::new();
    for region in regions.as_array().unwrap() {
        let tiles: Vec<Position> = serde_json::from_value(region["tiles"].clone()).unwrap();
        assert_eq!(tiles.len(), 4, "each region is a complete block");
        for tile in &tiles {
            assert!(game.map.is_inside(*tile));
            assert!(seen.insert(*tile), "regions must not overlap at {tile}");
        }
        if let Some(player) = region["homePlayer"].as_u64() {
            let player = player as usize;
            assert!(player < count);
            assert!(home_players.insert(player));
            let position = community_home(count, game.home_layout, player);
            let expected: Vec<_> = Block::new(std::array::from_fn(|_| Terrain::Unexplored))
                .tiles(&position, position.rotation)
                .into_iter()
                .map(|(tile, _)| tile)
                .collect();
            assert_eq!(tiles, expected);
            assert_eq!(game.player(player).cities[0].position, expected[0]);
        }
    }
    assert_eq!(home_players.len(), count);
    assert_eq!(seen.len(), game.map.tiles.len());
}

fn end_turn(game: Game) -> Game {
    let player = game.active_player();
    try_execute_action(game, Action::Playing(PlayingAction::EndTurn), player).unwrap()
}

#[test]
fn community_map_survives_reload_full_and_partial_seed_replay_and_branching() {
    for count in 2..=4 {
        for layout in LAYOUTS {
            let initial = setup(
                count,
                layout,
                MapPreset::CommunityV1,
                CivSetupOption::Random,
            );
            let standard = setup(count, layout, MapPreset::Standard, CivSetupOption::Random);
            assert_ne!(regions(&initial), regions(&standard));
            assert_regions_cover_board(&initial, count);
            assert_same_board(
                &setup(
                    count,
                    layout,
                    MapPreset::CommunityV1,
                    CivSetupOption::Random,
                ),
                &initial,
            );
            let initial_length = server::game_api::log_length(&initial);
            let progressed = end_turn(initial.clone());
            let data = saved(&progressed);
            assert_eq!(data["options"]["map"], "CommunityV1");
            for restored in [
                reload(data.clone()),
                replay(data.clone(), None),
                replay(data, Some(initial_length)),
            ] {
                assert_same_board(&restored, &initial);
                assert_regions_cover_board(&restored, count);
                let branch = end_turn(restored);
                assert_same_board(&replay(saved(&branch), None), &branch);
            }
        }
    }
}

// Captured by compiling pre-change commit 270b6391 in an isolated temporary
// source archive. Includes the secret block deal, all players, starting seat,
// and post-setup RNG, so this is not a comparison of two new-code paths.
#[test]
fn missing_map_keeps_pre_change_standard_seed_geometry_and_rng_exactly() {
    use sha2::{Digest, Sha256};
    let expected = [
        [
            "83a3088b495a076186a575b23d8c2c4ee644269610b1a7a55a7cdceb1b26d73a",
            "83a3088b495a076186a575b23d8c2c4ee644269610b1a7a55a7cdceb1b26d73a",
        ],
        [
            "059cd33e41431ba11771d517346ad22cacabca529ae84c3f43f86f02261e095f",
            "841f5989d0ef249754980b62932036069a89720efb15e91e114274740625067e",
        ],
        [
            "b615eb7f053993fa7d930bb836157cd9b9eeb86e858c078b6e2b3ff9efbc8ffc",
            "15acb706ffd70c0b67d21469358d97be1a9c2ee2a672e77678723b1388c812a6",
        ],
    ];
    for count in 2..=4 {
        for (index, layout) in LAYOUTS.into_iter().enumerate() {
            let options: GameOptions = serde_json::from_str("{}").unwrap();
            let game = setup_game(
                &GameSetupBuilder::new(count)
                    .seed(SEED.into())
                    .home_layout(layout)
                    .options(options)
                    .build(),
            );
            let value = saved(&game);
            let payload = json!({"map":value["map"],"rng":value["rng"],"players":value["players"],"starting_player_index":value["starting_player_index"]});
            let digest = format!(
                "{:x}",
                Sha256::digest(serde_json::to_vec(&payload).unwrap())
            );
            assert_eq!(digest, expected[count - 2][index]);
        }
    }
}

#[test]
fn standard_remains_the_default_and_missing_map_options_keep_old_saves_standard() {
    assert_eq!(GameOptions::default().map, MapPreset::Standard);
    assert!(
        serde_json::to_value(GameOptions::default())
            .unwrap()
            .get("map")
            .is_none()
    );
    for count in 2..=4 {
        let default_game = setup_game(&GameSetupBuilder::new(count).seed(SEED.into()).build());
        assert_eq!(default_game.home_layout, HomeLayout::ClockwiseV1);
        assert_same_board(
            &default_game,
            &setup(
                count,
                HomeLayout::ClockwiseV1,
                MapPreset::Standard,
                CivSetupOption::Random,
            ),
        );
        for layout in LAYOUTS {
            let game = setup(count, layout, MapPreset::Standard, CivSetupOption::Random);
            let mut data = saved(&game);
            if let Some(options) = data.get_mut("options").and_then(Value::as_object_mut) {
                options.remove("map");
            }
            assert_same_board(&reload(data.clone()), &game);
            assert_same_board(&replay(data, None), &game);
        }
    }
    let fixture: Value =
        serde_json::from_str(include_str!("fixtures/legacy_ballcourts_history.json")).unwrap();
    assert!(fixture["options"].get("map").is_none());
    let historical = replay(fixture, None);
    assert_eq!(historical.options.map, MapPreset::Standard);
    assert_eq!(historical.home_layout, HomeLayout::Legacy);
    assert_eq!(
        homes(&historical),
        [Position::from_offset("D2"), Position::from_offset("D7")]
    );
    assert_same_board(&reload(saved(&historical)), &historical);
}

#[test]
fn community_draft_preserves_deal_and_locked_choices_across_reload() {
    for count in 2..=4 {
        for layout in LAYOUTS {
            let mut direct = setup(
                count,
                layout,
                MapPreset::CommunityV1,
                CivSetupOption::DraftThree,
            );
            let standard = setup(
                count,
                layout,
                MapPreset::Standard,
                CivSetupOption::DraftThree,
            );
            assert!(direct.map.tiles.is_empty());
            assert_eq!(regions(&direct), json!([]));
            let offers = direct.civilization_draft.as_ref().unwrap().offers.clone();
            assert_eq!(offers, standard.civilization_draft.as_ref().unwrap().offers);
            assert_eq!(direct.starting_player_index, standard.starting_player_index);
            let mut restored = reload(saved(&direct));
            for (player, offer) in offers.iter().enumerate() {
                let action = Action::ChooseCivilization(offer[player % offer.len()].clone());
                direct = try_execute_action(direct, action.clone(), player).unwrap();
                restored = try_execute_action(restored, action, player).unwrap();
                restored = reload(saved(&restored));
                assert_eq!(restored.options.map, MapPreset::CommunityV1);
                if player + 1 < count {
                    assert!(restored.map.tiles.is_empty());
                    let draft = restored.civilization_draft.as_ref().unwrap();
                    assert_eq!(draft.offers, offers);
                    assert!(draft.ready[player]);
                    assert_eq!(
                        draft.choices[player].as_ref(),
                        Some(&offer[player % offer.len()])
                    );
                }
            }
            assert_eq!(restored.state, GameState::Playing);
            assert!(restored.civilization_draft.is_none());
            assert_same_board(&restored, &direct);
            assert_eq!(restored.rng.seed, direct.rng.seed);
            assert_eq!(restored.current_player_index, direct.current_player_index);
            assert_regions_cover_board(&restored, count);
            for player in 0..count {
                assert_eq!(
                    restored.player(player).civilization.name,
                    direct.player(player).civilization.name
                );
            }
            let initial_length = server::game_api::log_length(&restored);
            let progressed = end_turn(restored);
            assert_same_board(&replay(saved(&progressed), None), &direct);
            assert_same_board(&replay(saved(&progressed), Some(initial_length)), &direct);
        }
    }
}

fn civilization_block(name: &str) -> Block {
    use Terrain::{Barren, Fertile, Forest, Mountain, Water};
    Block::new(match name {
        "Egypt" => [Fertile, Mountain, Barren, Barren],
        "Maya" => [Fertile, Mountain, Forest, Mountain],
        "Vikings" | "Phoenicia" | "Carthage" => [Fertile, Mountain, Forest, Water],
        _ => panic!("expected a civilization with a special starting block"),
    })
}

fn assert_civilization_home(game: &Game, player: usize, name: &str) {
    let city = game.player(player).cities[0].position;
    let (id, actual_position) = block_for_position(game, city);
    let count = game
        .players
        .iter()
        .filter(|player| player.is_human())
        .count();
    let position = community_home(count, game.home_layout, player);
    assert_eq!(actual_position, position);
    let expected = civilization_block(name).tiles(&position, position.rotation);
    assert_eq!(
        city, expected[0].0,
        "capital must remain at terrain slot zero"
    );
    assert_eq!(game.player(player).civilization.name, name);
    let regions = regions(game);
    let region = regions
        .as_array()
        .unwrap()
        .iter()
        .find(|region| region["homePlayer"] == json!(player))
        .unwrap();
    assert_eq!(region["id"], id);
    for (tile, terrain) in expected {
        assert!(region["tiles"].as_array().unwrap().contains(&json!(tile)));
        assert_eq!(
            game.map.get(tile),
            Some(&terrain),
            "{name}, player {player}, tile {tile}"
        );
    }
}

#[test]
fn choose_civilization_rotates_every_special_start_block_at_each_home() {
    let civilizations = ["Egypt", "Maya", "Vikings", "Phoenicia", "Carthage"];
    for count in 2..=4 {
        for layout in LAYOUTS {
            // Cycle all five special civilizations through every seat, including
            // rotations whose capital is not the block's unrotated anchor.
            for offset in 0..civilizations.len() {
                let mut game = setup(
                    count,
                    layout,
                    MapPreset::CommunityV1,
                    CivSetupOption::ChooseCivilization,
                );
                let initial_regions = regions(&game);
                let initial_homes = homes(&game);
                for _ in 0..count {
                    let player = game.active_player();
                    let name = civilizations[(player + offset) % civilizations.len()];
                    game =
                        try_execute_action(game, Action::ChooseCivilization(name.into()), player)
                            .unwrap();
                    assert_civilization_home(&game, player, name);
                    game = reload(saved(&game));
                    assert_civilization_home(&game, player, name);
                    assert_eq!(regions(&game), initial_regions);
                    assert_eq!(homes(&game), initial_homes);
                }
                assert_eq!(game.state, GameState::Playing);
                assert_regions_cover_board(&game, count);
                let replayed = replay(saved(&game), None);
                assert_same_board(&replayed, &game);
                for player in 0..count {
                    assert_civilization_home(
                        &replayed,
                        player,
                        civilizations[(player + offset) % civilizations.len()],
                    );
                }
            }
        }
    }
}

#[test]
fn community_map_and_home_metadata_survive_collection_undo_redo_after_reload() {
    for count in 2..=4 {
        for layout in LAYOUTS {
            let mut initial = setup(
                count,
                layout,
                MapPreset::CommunityV1,
                CivSetupOption::Random,
            );
            initial.map_regions_from = None;
            let player = initial.active_player();
            let city = initial.player(player).cities[0].position;
            let action = Action::Playing(PlayingAction::Collect(Collect::new(
                city,
                vec![PositionCollection::new(city, ResourcePile::food(1))],
                PlayingActionType::Collect,
            )));
            let collected = try_execute_action(initial.clone(), action, player).unwrap();
            assert_eq!(collected.actions_left + 1, initial.actions_left);
            let boundary = collected.map_regions_from;
            assert_eq!(boundary, Some(server::game_api::log_length(&initial) + 1));
            let undone =
                try_execute_action(reload(saved(&collected)), Action::Undo, player).unwrap();
            assert_eq!(undone.actions_left, initial.actions_left);
            assert_same_board(&undone, &initial);
            assert_eq!(undone.map_regions_from, boundary);
            let branch = end_turn(undone.clone());
            assert_eq!(branch.map_regions_from, boundary);
            assert_eq!(replay(saved(&branch), None).map_regions_from, boundary);
            let redone = try_execute_action(reload(saved(&undone)), Action::Redo, player).unwrap();
            assert_eq!(redone.actions_left, collected.actions_left);
            assert_eq!(redone.map_regions_from, boundary);
            assert_same_board(&redone, &collected);
            assert_eq!(saved(&redone)["players"], saved(&collected)["players"]);
            assert_same_board(&replay(saved(&redone), None), &collected);
        }
    }
}
