use server::{
    action::{Action, execute_action, try_execute_action},
    card::HandCard,
    content::persistent_events::EventResponse,
    game::{CivSetupOption, Game, GameContext, GameOptions, GameState},
    game_api,
    game_data::GameData,
    game_setup::{GameSetupBuilder, setup_game},
    map::{MapPreset, Terrain, block_for_position, region_tiles_for_position},
    playing_actions::PlayingAction,
    position::Position,
};
use std::collections::HashSet;

fn setup() -> Game {
    setup_game(
        &GameSetupBuilder::new(6)
            .seed("six-player-map-integration".into())
            .build(),
    )
}

#[test]
fn six_player_standard_board_has_31_regions_including_a_singleton_sea() {
    let game = setup();
    let center = Position::from_offset("G7");
    assert_eq!(game.options.map, MapPreset::Standard);
    assert_eq!(game.map.tiles.len(), 121);
    assert_eq!(game.map.unexplored_blocks.len(), 24);
    assert_eq!(game.map.get(center), Some(&Terrain::Water));
    // A civilization may replace home terrain with additional water.
    assert!(game.map.tiles.values().any(Terrain::is_water));
    assert_eq!(block_for_position(&game, center).0, 31);
    assert_eq!(region_tiles_for_position(&game, center), vec![center]);
    let view = server::web_view::view(&game, None);
    let regions = view["regions"].as_array().expect("regions in game view");
    assert_eq!(regions.len(), 31);
    let mut covered = HashSet::new();
    for (i, region) in regions.iter().enumerate() {
        let tiles: Vec<Position> = serde_json::from_value(region["tiles"].clone()).unwrap();
        assert_eq!(tiles.len(), if i == 30 { 1 } else { 4 });
        for p in tiles {
            assert!(covered.insert(p), "overlapping region {i} at {p}");
        }
    }
    assert_eq!(covered, game.map.tiles.keys().copied().collect());
}

#[test]
fn same_seed_and_save_load_keep_six_player_hidden_deal_and_center() {
    let game = setup();
    let same = setup();
    assert!(game.map.cloned_data() == same.map.cloned_data());
    let saved = serde_json::to_value(game.cloned_data()).unwrap();
    let data: GameData = serde_json::from_value(saved).unwrap();
    let restored = Game::from_data(
        data,
        server::cache::Cache::new(&GameOptions::default()),
        GameContext::Play,
    );
    assert!(restored.map.cloned_data() == game.map.cloned_data());
    assert_eq!(
        block_for_position(&restored, Position::from_offset("G7")).0,
        31
    );
}

#[test]
fn six_player_enforces_random_civilizations_and_blocks_draft_three() {
    for requested in [
        CivSetupOption::Random,
        CivSetupOption::ChooseCivilization,
        CivSetupOption::DraftThree,
    ] {
        let game = setup_game(
            &GameSetupBuilder::new(6)
                .seed("six-player-civ-enforcement".into())
                .options(GameOptions {
                    civilization: requested,
                    ..GameOptions::default()
                })
                .build(),
        );
        assert!(game.options.civilization == CivSetupOption::Random);
        assert_eq!(game.state, GameState::Playing);
        assert!(game.civilization_draft.is_none());
        assert_eq!(game.total_human_players(), 6);
        assert_eq!(game.players.len(), 8); // 6 humans + Barbarians + Pirates
        let civs: HashSet<_> = game
            .players
            .iter()
            .filter(|p| p.is_human())
            .map(|p| p.civilization.name.as_str())
            .collect();
        assert_eq!(civs.len(), 6);
    }
}

#[test]
fn six_player_turn_cycle_analysis_drop_and_great_seer_work_for_all_six_seats() {
    let mut game = setup();
    let starting = game.active_player();
    // Cycle a full round of turns through all 6 human seats.
    let mut seen_turns = Vec::new();
    for _ in 0..6 {
        let active = game.active_player();
        seen_turns.push(active);
        game = execute_action(game, Action::Playing(PlayingAction::EndTurn), active);
    }
    assert_eq!(seen_turns.len(), 6);
    assert_eq!(seen_turns.iter().copied().collect::<HashSet<_>>().len(), 6);
    assert_eq!(game.active_player(), starting);

    // Analysis mode works on a 6-player board (uses doubled 32-tile region supply).
    let branch = server::analysis::create(game.clone(), Some(0), "six-player-analysis-seed")
        .expect("analysis mode should support 6-player maps");
    assert_eq!(branch.map.unexplored_blocks.len(), 24);
    assert_eq!(
        branch.map.get(Position::from_offset("G7")),
        Some(&Terrain::Water)
    );

    // Great Seer assigns 6 objective cards in turn order across all 6 players.
    let mut seer_game = game.clone();
    let active = seer_game.active_player();
    seer_game.player_mut(active).action_cards.push(158);
    seer_game = try_execute_action(
        seer_game,
        Action::Playing(PlayingAction::ActionCard(158)),
        active,
    )
    .expect("play Great Seer in 6-player game");
    // 5 manual choices for seats 0..5; the 6th and final card auto-assigns to seat 5.
    for step in 0..5 {
        let view = server::web_view::view(&seer_game, Some(active));
        let decision = view["decision"]
            .as_object()
            .unwrap_or_else(|| panic!("Great Seer decision missing at step {step}"));
        let desc = decision["description"]
            .as_str()
            .expect("Great Seer description should be generated for all 6 seats");
        assert!(desc.starts_with("Choose "), "step {step}: {desc}");
        let card = seer_game.objective_cards_left[0];
        seer_game = try_execute_action(
            seer_game,
            Action::Response(EventResponse::SelectHandCards(vec![
                HandCard::ObjectiveCard(card),
            ])),
            active,
        )
        .expect("assign Great Seer objective card");
    }
    assert!(
        seer_game.events.is_empty(),
        "Great Seer finished after 6 assignments"
    );
    let assigned_count = seer_game
        .permanent_effects
        .iter()
        .find_map(|e| match e {
            server::content::effects::PermanentEffect::GreatSeer(g) => {
                Some(g.assigned_objectives.len())
            }
            _ => None,
        })
        .expect("Great Seer permanent effect should be recorded");
    assert_eq!(assigned_count, 6);

    // Scores and dropping a player work cleanly for 6 seats.
    assert_eq!(game_api::scores(&game).len(), 6);
    let dropped = game_api::drop_player(game, 5);
    assert_eq!(dropped.dropped_players, vec![5]);
    assert_eq!(game_api::scores(&dropped).len(), 6);
}
