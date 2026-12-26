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

#[test]
fn six_player_teams_supports_2v2v2_opposite_and_adjacent_with_three_teams() {
    use server::game::TeamMode;

    for (mode, expected_capitals) in [
        (TeamMode::Opposite, ["G2", "G12", "L4", "B9", "L9", "B4"]),
        (TeamMode::Adjacent, ["G2", "L4", "L9", "G12", "B9", "B4"]),
    ] {
        let mut game = setup_game(
            &GameSetupBuilder::new(6)
                .seed("six-player-teams".into())
                .options(GameOptions {
                    teams: mode,
                    ..GameOptions::default()
                })
                .build(),
        );
        assert!(game.is_team_game());
        assert_eq!(
            game_api::teams(&game),
            Some(vec![
                "A".to_string(),
                "A".to_string(),
                "B".to_string(),
                "B".to_string(),
                "C".to_string(),
                "C".to_string(),
            ])
        );
        assert_eq!(game.turn_order_ring(), vec![0, 2, 4, 1, 3, 5]);
        let capitals: Vec<String> = (0..6)
            .map(|seat| game.player(seat).cities[0].position.to_string())
            .collect();
        assert_eq!(capitals, expected_capitals);

        // Teammates cannot attack each other; opposing teams can.
        for (a, b) in [(0, 1), (2, 3), (4, 5)] {
            assert!(!game.can_attack_player(a, b));
            assert!(!game.can_attack_player(b, a));
        }
        assert!(game.can_attack_player(0, 2));
        assert!(game.can_attack_player(0, 4));
        assert!(game.can_attack_player(2, 4));

        // Web view exposes all 3 teams, alternating ring, and each seat's 1 teammate.
        let view = server::web_view::view(&game, Some(4));
        assert_eq!(view["turnOrder"], serde_json::json!([0, 2, 4, 1, 3, 5]));
        assert_eq!(view["teamTrading"]["teammate"], serde_json::json!(5));
        let teams = view["teams"].as_array().expect("teams array in view");
        assert_eq!(teams.len(), 3);
        assert_eq!(teams[0]["id"], "A");
        assert_eq!(teams[1]["id"], "B");
        assert_eq!(teams[2]["id"], "C");
        game.age = 2; // Exercise team withdrawal after the Age-I cancellation window.

        // Three-team rankings: Team A > Team B > Team C => [1, 1, 3, 3, 5, 5].
        game.player_mut(0).special_victory_points.push(
            server::victory_points::SpecialVictoryPoints::new(
                5.0,
                server::events::EventOrigin::Ability("Test".into()),
                server::victory_points::VictoryPointAttribution::Events,
            ),
        );
        game.player_mut(2).special_victory_points.push(
            server::victory_points::SpecialVictoryPoints::new(
                2.0,
                server::events::EventOrigin::Ability("Test".into()),
                server::victory_points::VictoryPointAttribution::Events,
            ),
        );
        assert_eq!(game_api::rankings(&game), vec![1, 1, 3, 3, 5, 5]);

        // Dropping one entire team (Team C) leaves Teams A & B active; game continues.
        let after_c = game_api::drop_player(game_api::drop_player(game, 4), 5);
        assert!(!game_api::ended(&after_c));
        assert_eq!(after_c.active_teams(), vec!["A", "B"]);

        // Dropping a second entire team (Team B) finishes the game with Team A winning.
        let after_b = game_api::drop_player(game_api::drop_player(after_c, 2), 3);
        assert!(game_api::ended(&after_b));
        assert_eq!(after_b.active_teams(), vec!["A"]);
    }
}
