use serde_json::{Value, json};
use server::{
    action::{Action, try_execute_action},
    cache::Cache,
    content::persistent_events::{EventResponse, PersistentEventRequest},
    game::{Game, GameContext, GameOptions, TeamMode},
    game_api,
    game_data::GameData,
    game_setup::{GameSetupBuilder, setup_game},
    map::{block_for_position, region_tiles_for_position},
    playing_actions::PlayingAction,
    position::Position,
};
use std::collections::HashSet;

const SEED: &str = "six-player-layout-regression";
const TEAMS: [TeamMode; 3] = [TeamMode::None, TeamMode::Opposite, TeamMode::Adjacent];

fn setup(count: usize, teams: TeamMode) -> Game {
    setup_game(
        &GameSetupBuilder::new(count)
            .seed(SEED.into())
            .options(GameOptions {
                teams,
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

// Keep the entire public partition: IDs, each tile's coordinate, and home seats.
// Checking just capitals or region counts would miss a changed hidden boundary.
fn regions(game: &Game) -> Value {
    server::web_view::view(game, None)["regions"].clone()
}

fn end_turn(game: Game) -> Game {
    let active = game.active_player();
    try_execute_action(game, Action::Playing(PlayingAction::EndTurn), active).unwrap()
}

fn assert_board(actual: &Game, expected: &Game) {
    assert_eq!(regions(actual), regions(expected));
    assert_eq!(
        saved(actual)["map"],
        saved(expected)["map"],
        "secret region deal"
    );
    for seat in 0..expected.total_human_players() {
        assert_eq!(
            actual.player(seat).cities[0].position,
            expected.player(seat).cities[0].position
        );
    }
}

fn assert_complete_partition(game: &Game) {
    let view = regions(game);
    let regions = view.as_array().unwrap();
    assert_eq!(regions.len(), 31);
    let mut seen = HashSet::new();
    for (index, region) in regions.iter().enumerate() {
        assert_eq!(region["id"], index + 1);
        let tiles: Vec<Position> = serde_json::from_value(region["tiles"].clone()).unwrap();
        assert_eq!(tiles.len(), if index == 30 { 1 } else { 4 });
        if index < 6 {
            assert_eq!(region["homePlayer"], json!(index));
            assert!(tiles.contains(&game.player(index).cities[0].position));
        } else {
            assert!(region["homePlayer"].is_null());
        }
        for tile in tiles {
            assert!(seen.insert(tile), "overlapping region at {tile}");
            assert_eq!(block_for_position(game, tile).0 as usize, index + 1);
            let expected: Vec<Position> = serde_json::from_value(region["tiles"].clone()).unwrap();
            assert_eq!(region_tiles_for_position(game, tile), expected);
        }
    }
    assert_eq!(seen, game.map.tiles.keys().copied().collect());
    assert_eq!(regions[30]["tiles"], json!(["G7"]));
}

#[test]
fn six_player_symmetric_layout_and_team_modes_survive_clone_save_replay_and_continuation() {
    for teams in TEAMS {
        let initial = setup(6, teams);
        assert_complete_partition(&initial);
        assert_board(&initial.clone(), &initial);
        let after_first_turn = end_turn(initial.clone());
        let partial_cursor = game_api::log_length(&after_first_turn);
        let progressed = end_turn(after_first_turn);
        let data = saved(&progressed);
        assert!(data.get("six_player_layout").is_none());
        for restored in [
            reload(data.clone()),
            replay(data.clone(), None),
            replay(data.clone(), Some(partial_cursor)),
        ] {
            assert_board(&restored, &initial);
            assert_complete_partition(&restored);
            let branch = end_turn(restored);
            assert_board(&branch, &initial);
            assert_board(&replay(saved(&branch), None), &initial);
        }
    }
}

#[test]
fn analysis_preserves_six_player_partition_for_all_team_modes() {
    for teams in TEAMS {
        let original = setup(6, teams);
        let analysis =
            server::analysis::create(original.clone(), Some(0), "six-player-layout-analysis")
                .unwrap();
        assert_eq!(regions(&analysis), regions(&original));
        assert_eq!(analysis.map.tiles, original.map.tiles);
        assert_complete_partition(&analysis);
        let restored = reload(saved(&analysis));
        assert_eq!(regions(&restored), regions(&original));
    }
}

#[test]
fn saved_pending_region_choice_keeps_coordinates_and_ids() {
    let mut game = setup(6, TeamMode::None);
    let active = game.active_player();
    // Great Explorer (E18) is an ordinary public action-card exploration.
    // Injecting the card tests the saved pending choice, not seed replay of the
    // synthetic deal; the action and response still use the real engine.
    game.player_mut(active).action_cards.push(118);
    let pending = try_execute_action(
        game,
        Action::Playing(PlayingAction::ActionCard(118)),
        active,
    )
    .unwrap();
    let PersistentEventRequest::SelectPositions(request) =
        &pending.current_event_handler().unwrap().request
    else {
        panic!("expected a pending exploration region choice");
    };
    assert_eq!(request.description, "Choose a region to explore");
    assert!(!request.choices.is_empty());
    let before_regions = regions(&pending);
    let before_decision = server::web_view::view(&pending, Some(active))["decision"].clone();
    let loaded = reload(saved(&pending));
    assert_eq!(regions(&loaded), before_regions);
    assert_eq!(
        server::web_view::view(&loaded, Some(active))["decision"],
        before_decision
    );
    let PersistentEventRequest::SelectPositions(restored_request) =
        &loaded.current_event_handler().unwrap().request
    else {
        panic!("saved exploration choice changed request type");
    };
    assert_eq!(restored_request.choices, request.choices);
    let position = restored_request.choices[0];
    let region_id = block_for_position(&loaded, position).0;
    let revealed = try_execute_action(
        loaded,
        Action::Response(EventResponse::SelectPositions(vec![position])),
        active,
    )
    .unwrap();
    assert_eq!(regions(&revealed), before_regions);
    assert_eq!(block_for_position(&revealed, position).0, region_id);
}
