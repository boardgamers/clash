use common::move_action;
use server::achievements;
use server::action::{Action, try_execute_action};
use server::advance::Advance;
use server::cache::Cache;
use server::card::{HandCard, HandCardLocation};
use server::city::City;
use server::city_pieces::Building;
use server::content::advances::trade_routes::find_trade_routes;
use server::content::persistent_events::SelectedStructure;
use server::cultural_influence::{
    InfluenceCultureAttempt, InfluenceUnit, available_influence_culture,
};
use server::events::EventOrigin;
use server::game::{
    CivSetupOption, Game, GameContext, GameLength, GameOptions, GameState, TeamMode,
};
use server::game_api;
use server::game_data::GameData;
use server::game_setup::{GameSetupBuilder, setup_game};
use server::log::{
    ActionLogAction, ActionLogAge, ActionLogEntry, ActionLogItem, ActionLogRound, ActionLogTurn,
    TurnType,
};
use server::map::{HomeLayout, MapPreset, Terrain};
use server::movement::possible_move_routes;
use server::player::CostTrigger;
use server::playing_actions::{PlayingAction, PlayingActionType};
use server::position::Position;
use server::recruit::{Recruit, recruit_cost_without_replaced};
use server::replay::{ReplayGameData, replay};
use server::resource_pile::ResourcePile;
use server::structure::Structure;
use server::unit::{Unit, UnitType, Units};
use server::victory_points::{SpecialVictoryPoints, VictoryPointAttribution};
use server::web_view;
use server::wonder::Wonder;

mod common;

#[test]
fn team_mode_options_accept_legacy_booleans_and_canonical_strings() {
    for (input, mode, serialized) in [
        ("{}", TeamMode::None, None),
        (r#"{"teams":false}"#, TeamMode::None, None),
        (r#"{"teams":true}"#, TeamMode::Opposite, Some("opposite")),
        (r#"{"teams":"none"}"#, TeamMode::None, None),
        (
            r#"{"teams":"opposite"}"#,
            TeamMode::Opposite,
            Some("opposite"),
        ),
        (
            r#"{"teams":"adjacent"}"#,
            TeamMode::Adjacent,
            Some("adjacent"),
        ),
        (r#"{"teams":"None"}"#, TeamMode::None, None),
        (
            r#"{"teams":"Opposite"}"#,
            TeamMode::Opposite,
            Some("opposite"),
        ),
        (
            r#"{"teams":"Adjacent"}"#,
            TeamMode::Adjacent,
            Some("adjacent"),
        ),
    ] {
        let options: GameOptions = serde_json::from_str(input).unwrap();
        assert_eq!(options.teams, mode, "{input}");
        let value = serde_json::to_value(&options).unwrap();
        assert_eq!(value.get("teams").and_then(|v| v.as_str()), serialized);
        assert_eq!(
            serde_json::from_value::<GameOptions>(value).unwrap().teams,
            mode
        );
    }
    for (mode, canonical) in [
        (TeamMode::None, "none"),
        (TeamMode::Opposite, "opposite"),
        (TeamMode::Adjacent, "adjacent"),
    ] {
        assert_eq!(serde_json::to_value(mode).unwrap(), canonical);
        assert_eq!(
            serde_json::from_str::<TeamMode>(&format!("\"{canonical}\"")).unwrap(),
            mode
        );
    }
    for invalid in [
        "null",
        "0",
        "1",
        "\"true\"",
        "\"false\"",
        "\"Side by side\"",
        "{}",
        "[]",
    ] {
        assert!(
            serde_json::from_str::<GameOptions>(&format!(r#"{{"teams":{invalid}}}"#)).is_err(),
            "should reject {invalid}"
        );
    }
}

fn team_options() -> GameOptions {
    GameOptions {
        teams: TeamMode::Opposite,
        ..GameOptions::default()
    }
}

fn new_team_game(seed: &str) -> Game {
    game_api::init(4, seed.into(), team_options())
}

fn add_unit(game: &mut Game, seat: usize, pos: Position, kind: UnitType) -> u32 {
    let id = game.players[seat].next_unit_id;
    game.players[seat].next_unit_id += 1;
    game.players[seat]
        .units
        .push(Unit::new(seat, pos, kind, id));
    id
}

fn can_move_to(game: &Game, player_index: usize, units: &[u32], destination: Position) -> bool {
    let player = game.player(player_index);
    possible_move_routes(
        player,
        game,
        units,
        player.get_unit(units[0]).position,
        None,
    )
    .unwrap_or_default()
    .iter()
    .any(|route| route.destination == destination)
}

// Give each seat distinct private card identities while leaving the game setup intact.
fn seeded_hands(game: &mut Game) {
    let action_ids: Vec<_> = game
        .cache
        .get_action_cards()
        .iter()
        .filter(|c| !c.public)
        .take(4)
        .map(|c| c.id)
        .collect();
    let objective_ids: Vec<_> = game
        .cache
        .get_objective_cards()
        .iter()
        .take(4)
        .map(|c| c.id)
        .collect();
    let wonder_ids: Vec<_> = game
        .cache
        .get_wonders()
        .iter()
        .take(4)
        .map(|w| w.wonder)
        .collect();
    assert_eq!(
        (action_ids.len(), objective_ids.len(), wonder_ids.len()),
        (4, 4, 4)
    );
    for i in 0..4 {
        game.players[i].action_cards = vec![action_ids[i]];
        game.players[i].objective_cards = vec![objective_ids[i]];
        game.players[i].wonder_cards = vec![wonder_ids[i]];
    }
}

#[test]
fn team_strip_secret_shares_only_teammate_hands() {
    let mut game = new_team_game("shared-hands");
    seeded_hands(&mut game);
    for player in game.players.iter_mut().take(4) {
        player.secrets.push("Private draw information".into());
        player.settings.keep_government = Some(true);
        player
            .event_info
            .insert("Instant objective offered: private".into(), "yes".into());
    }
    let original = game.clone();
    for viewer in [Some(0), Some(1), Some(2), Some(3), None, Some(99)] {
        let stripped = game_api::strip_secret(game.clone(), viewer);
        for owner in 0..4 {
            let visible =
                viewer == Some(owner) || viewer.is_some_and(|v| game.are_teammates(v, owner));
            let p = &stripped.players[owner];
            let source = &original.players[owner];
            assert_eq!(
                p.action_cards,
                if visible {
                    source.action_cards.clone()
                } else {
                    vec![0]
                },
                "action {viewer:?} {owner}"
            );
            assert_eq!(
                p.objective_cards,
                if visible {
                    source.objective_cards.clone()
                } else {
                    vec![0]
                },
                "objective {viewer:?} {owner}"
            );
            assert_eq!(
                p.wonder_cards,
                if visible {
                    source.wonder_cards.clone()
                } else {
                    vec![Wonder::Hidden]
                },
                "wonder {viewer:?} {owner}"
            );
            if viewer != Some(owner) {
                assert!(p.secrets.is_empty(), "other secrets must stay private");
                assert!(p.settings.is_empty(), "teammate settings stay private");
                assert!(
                    !p.event_info
                        .contains_key("Instant objective offered: private")
                );
            } else {
                assert_eq!(p.secrets, source.secrets);
                assert_eq!(p.settings.keep_government, Some(true));
                assert!(
                    p.event_info
                        .contains_key("Instant objective offered: private")
                );
            }
        }
    }
    // 4-player free-for-all and unsupported team counts never share hands.
    game.options.teams = TeamMode::None;
    let ffa = game_api::strip_secret(game.clone(), Some(0));
    assert_eq!(ffa.players[1].action_cards, vec![0]);
    assert_eq!(ffa.players[1].objective_cards, vec![0]);
    assert_eq!(ffa.players[1].wonder_cards, vec![Wonder::Hidden]);
}

#[test]
fn teammate_hands_do_not_unmask_private_log_or_queued_selections() {
    let mut game = new_team_game("shared-hands-log");
    seeded_hands(&mut game);
    game.early_choices.push(server::early_choices::SavedChoice {
        player: 1,
        key: "private teammate selection".into(),
        response: server::content::persistent_events::EventResponse::SelectHandCards(vec![
            HandCard::ObjectiveCard(game.players[1].objective_cards[0]),
        ]),
    });
    let mut action = ActionLogAction::new(
        Action::Response(
            server::content::persistent_events::EventResponse::SelectHandCards(vec![
                HandCard::ActionCard(game.players[1].action_cards[0]),
            ]),
        ),
        1,
        None,
        0,
    );
    let ids = (0..4)
        .map(|i| game.players[i].action_cards[0])
        .collect::<Vec<_>>();
    for (card, from, to) in [
        (
            ids[1],
            HandCardLocation::DrawPile,
            HandCardLocation::Hand(1),
        ),
        (
            ids[2],
            HandCardLocation::DrawPile,
            HandCardLocation::Hand(2),
        ),
        (
            ids[3],
            HandCardLocation::Hand(3),
            HandCardLocation::PlayToDiscardFaceDown,
        ),
        (ids[2], HandCardLocation::Hand(2), HandCardLocation::Public),
    ] {
        action.items.push(ActionLogItem::new(
            1,
            ActionLogEntry::HandCard {
                card: HandCard::ActionCard(card),
                from,
                to,
            },
            server::events::EventOrigin::Advance(Advance::Tactics),
            vec![],
        ));
    }
    game.log = vec![ActionLogAge {
        age: 1,
        rounds: vec![ActionLogRound {
            round: 1,
            turns: vec![ActionLogTurn {
                turn_type: TurnType::Player(1),
                actions: vec![action],
            }],
        }],
    }];
    for viewer in [Some(0), Some(1), Some(2), None] {
        let public = game_api::strip_secret(game.clone(), viewer);
        assert_eq!(public.early_choices.len(), usize::from(viewer == Some(1)));
        let logged = &public.log[0].rounds[0].turns[0].actions[0];
        assert!(logged.undo.is_empty());
        assert_eq!(
            logged.action,
            Action::Response(
                server::content::persistent_events::EventResponse::SelectHandCards(vec![])
            )
        );
        let seen = logged
            .items
            .iter()
            .map(|item| match &item.entry {
                ActionLogEntry::HandCard {
                    card: HandCard::ActionCard(id),
                    ..
                } => *id,
                _ => panic!("expected hand transfer"),
            })
            .collect::<Vec<_>>();
        assert_eq!(
            seen,
            vec![
                if viewer == Some(1) { ids[1] } else { 0 },
                if viewer == Some(2) { ids[2] } else { 0 },
                if viewer == Some(3) { ids[3] } else { 0 },
                ids[2]
            ],
            "historical secret transfers remain owner-only; public reveals stay public"
        );
    }
}

#[test]
fn ally_card_gain_blocks_otherwise_safe_team_undo() {
    let game = new_team_game("shared-hands-undo");
    let actor = game.active_player();
    let ally = if actor % 2 == 0 { actor + 1 } else { actor - 1 };
    let before = game.clone();
    let after = try_execute_action(game, Action::Playing(PlayingAction::EndTurn), actor)
        .expect("ordinary end turn should hand off to another team");
    assert_ne!(after.active_player(), actor);
    assert!(
        game_api::can_undo_move(&before, &after, actor),
        "control: clean handoff must be undoable"
    );
    let mut gained = after.clone();
    let new_card = before
        .cache
        .get_action_cards()
        .iter()
        .find(|c| !before.players[ally].action_cards.contains(&c.id))
        .unwrap()
        .id;
    gained.players[ally].action_cards.push(new_card);
    assert!(
        !game_api::can_undo_move(&before, &gained, actor),
        "ally gain must lock undo too"
    );
    assert!(
        !game_api::can_undo_move(
            &game_api::strip_secret(before, Some(actor)),
            &game_api::strip_secret(after, Some(actor)),
            actor
        ),
        "filtered saves cannot be used to authorize undo"
    );
}

#[test]
fn shared_objectives_compare_viewer_and_owner_progress_without_changing_the_game() {
    let mut game = new_team_game("shared-objective-progress");
    seeded_hands(&mut game);
    // Include a resource objective, a relative lead, and instant objectives.
    game.players[1].objective_cards = vec![10, 11, 16];
    game.players[0].resources = ResourcePile::new(3, 7, 1, 0, 0, 0, 0);
    game.players[1].resources = ResourcePile::new(3, 3, 3, 0, 0, 0, 0);
    let before = game.cloned_data();
    let filtered = game_api::strip_secret(game.clone(), Some(0));
    let view = web_view::view(&filtered, Some(0));
    let shared = view["teammateCards"][0]["objectiveCards"]
        .as_array()
        .unwrap();
    let owner = web_view::view(&game_api::strip_secret(game.clone(), Some(1)), Some(1));
    let mut hypothetical = filtered.clone();
    hypothetical.players[0].objective_cards = game.players[1].objective_cards.clone();
    let own = web_view::view(&hypothetical, Some(0));
    for (index, card) in shared.iter().enumerate() {
        for (objective_index, objective) in
            card["objectives"].as_array().unwrap().iter().enumerate()
        {
            let expected_viewer = &own["objectiveCards"][index]["objectives"][objective_index];
            let expected_owner = &owner["objectiveCards"][index]["objectives"][objective_index];
            for field in ["progress", "conditionMet"] {
                assert_eq!(objective[field], expected_viewer[field]);
                assert_eq!(objective["teammateProgress"][field], expected_owner[field]);
                // The card owner's own-hand comparison must reverse the perspective,
                // not repeat the owner's counters in both columns.
                assert_eq!(expected_owner["teammateProgress"][field], objective[field]);
                assert_eq!(
                    expected_viewer["teammateProgress"][field],
                    expected_owner[field]
                );
            }
            assert!(objective.get("action").is_none());
            assert!(objective.get("response").is_none());
            if objective["timing"] == "Instant" {
                assert_eq!(objective["conditionMet"], false);
                assert_eq!(objective["teammateProgress"]["conditionMet"], false);
            }
        }
    }
    let storage = &shared[0]["objectives"][0];
    assert_eq!(storage["name"], "Optimized Storage");
    assert_eq!(storage["progress"][1]["current"], 1);
    assert_eq!(storage["conditionMet"], false);
    assert_eq!(storage["teammateProgress"]["progress"][1]["current"], 3);
    assert_eq!(storage["teammateProgress"]["conditionMet"], true);
    assert!(
        before == game.cloned_data(),
        "Viewing must not mutate the game"
    );

    game.players[0].resources.ore = 3;
    game.players[1].resources.food = 2;
    let updated = web_view::view(&game_api::strip_secret(game.clone(), Some(0)), Some(0));
    let storage = &updated["teammateCards"][0]["objectiveCards"][0]["objectives"][0];
    assert_eq!(storage["conditionMet"], true);
    assert_eq!(storage["teammateProgress"]["conditionMet"], false);
    let owner = web_view::view(&game_api::strip_secret(game, Some(1)), Some(1));
    let owned_storage = &owner["objectiveCards"][0]["objectives"][0];
    assert_eq!(owned_storage["conditionMet"], false);
    assert_eq!(owned_storage["teammateProgress"]["conditionMet"], true);
    assert_eq!(
        owned_storage["progress"],
        storage["teammateProgress"]["progress"]
    );
    assert_eq!(
        owned_storage["teammateProgress"]["progress"],
        storage["progress"]
    );
}

#[test]
fn teammate_card_view_is_read_only_and_absent_for_opponents_and_spectators() {
    let mut game = new_team_game("shared-hands-view");
    seeded_hands(&mut game);
    for viewer in 0..4 {
        let filtered = game_api::strip_secret(game.clone(), Some(viewer));
        let view = web_view::view(&filtered, Some(viewer));
        let ally = if viewer % 2 == 0 {
            viewer + 1
        } else {
            viewer - 1
        };
        let teammate = view["teammateCards"].as_array().unwrap();
        assert_eq!(teammate.len(), 1);
        let cards = &teammate[0];
        assert_eq!(cards["playerIndex"], ally);
        assert_eq!(cards["playerName"], game.player_name(ally));
        assert_eq!(cards["civilization"], game.players[ally].civilization.name);
        assert_eq!(
            cards["actionCards"][0]["id"],
            game.players[ally].action_cards[0]
        );
        assert_eq!(
            cards["objectiveCards"][0]["id"],
            game.players[ally].objective_cards[0]
        );
        assert_eq!(
            cards["wonderCards"][0]["id"],
            serde_json::json!(game.players[ally].wonder_cards[0])
        );
        assert!(cards["actionCards"][0]["action"].is_null());
        assert_eq!(cards["actionCards"][0]["cost"], serde_json::json!({}));
        assert!(cards["wonderCards"][0]["action"].is_null());
        assert!(cards["objectiveCards"][0].get("action").is_none());
        assert!(cards["objectiveCards"][0].get("response").is_none());
        for objective in cards["objectiveCards"][0]["objectives"].as_array().unwrap() {
            assert!(objective.get("action").is_none());
            assert!(objective.get("response").is_none());
        }
        assert!(
            view["actionCards"]
                .as_array()
                .unwrap()
                .iter()
                .all(|c| c["id"] != cards["actionCards"][0]["id"])
        );
        assert!(
            view["objectiveCards"]
                .as_array()
                .unwrap()
                .iter()
                .all(|c| c["id"] != cards["objectiveCards"][0]["id"])
        );
        assert!(
            view["wonderCards"]
                .as_array()
                .unwrap()
                .iter()
                .all(|c| c["id"] != cards["wonderCards"][0]["id"])
        );
        assert!(!cards["actionCards"][0]["reason"].is_null());
        assert!(
            cards["actionCards"][0]["researchAdvances"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        for enemy in 0..4 {
            if enemy != viewer && enemy != ally {
                assert_eq!(view["players"][enemy]["handCounts"]["action"], 1);
                assert_eq!(filtered.players[enemy].action_cards, vec![0]);
                assert_eq!(filtered.players[enemy].objective_cards, vec![0]);
                assert_eq!(filtered.players[enemy].wonder_cards, vec![Wonder::Hidden]);
                assert_eq!(view["players"][enemy]["handCounts"]["objective"], 1);
                assert_eq!(view["players"][enemy]["handCounts"]["wonder"], 1);
                assert_ne!(cards["playerIndex"], enemy);
                assert_ne!(
                    cards["objectiveCards"][0]["id"],
                    serde_json::json!(game.players[enemy].objective_cards[0])
                );
                assert_ne!(
                    cards["wonderCards"][0]["id"],
                    serde_json::json!(game.players[enemy].wonder_cards[0])
                );
            }
        }
    }
    let public = game_api::strip_secret(game.clone(), None);
    let spectator = web_view::view(&public, None);
    for key in [
        "teammateCards",
        "actionCards",
        "objectiveCards",
        "wonderCards",
    ] {
        assert_eq!(spectator[key], serde_json::json!([]), "spectator {key}");
    }
    assert!(
        web_view::view(&public, None)["teammateCards"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert!(
        web_view::view(&public, Some(99))["teammateCards"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    game.options.teams = TeamMode::None;
    let ffa = game_api::strip_secret(game, Some(0));
    let ffa_view = web_view::view(&ffa, Some(0));
    for card in ffa_view["objectiveCards"].as_array().unwrap() {
        for objective in card["objectives"].as_array().unwrap() {
            assert!(objective.get("teammateProgress").is_none());
        }
    }
    assert!(ffa_view["teammateCards"].as_array().unwrap().is_empty());
}

#[test]
fn teams_export_and_serialization_compatibility() {
    // Non-team games return None and omit `teams` from serialized options.
    for count in [2, 3, 4] {
        let game = game_api::init(count, "ffa".into(), GameOptions::default());
        assert!(!game.is_team_game());
        assert_eq!(game_api::teams(&game), None);
        let serialized = serde_json::to_string(&game.options).unwrap();
        assert!(
            !serialized.contains("teams"),
            "default omits teams: {serialized}"
        );
    }

    // Legacy saves without `teams` deserialize cleanly with teams = false.
    let legacy: GameOptions = serde_json::from_str("{}").unwrap();
    assert_eq!(legacy.teams, TeamMode::None);

    // Non-4p games with teams: TeamMode::Opposite do not activate 2v2 team mode.
    for count in [2, 3] {
        let game = game_api::init(count, "non-4p".into(), team_options());
        assert!(!game.is_team_game());
        assert_eq!(game_api::teams(&game), None);
    }

    // 4p team game exposes ["A", "A", "B", "B"] right after init (even before civ draft finishes).
    let draft_options = GameOptions {
        civilization: CivSetupOption::DraftThree,
        teams: TeamMode::Opposite,
        ..GameOptions::default()
    };
    let game = game_api::init(4, "team-draft".into(), draft_options);
    assert!(game.civilization_draft.is_some());
    assert!(game.is_team_game());
    assert_eq!(
        game_api::teams(&game),
        Some(vec!["A".into(), "A".into(), "B".into(), "B".into()])
    );

    // Round-trip save/load preserves teams option and assignments.
    let saved = serde_json::to_string(&game.cloned_data()).unwrap();
    let loaded_data = serde_json::from_str(&saved).unwrap();
    let loaded = Game::from_data(loaded_data, Cache::new(&game.options), GameContext::Play);
    assert_eq!(loaded.options.teams, TeamMode::Opposite);
    assert_eq!(
        game_api::teams(&loaded),
        Some(vec!["A".into(), "A".into(), "B".into(), "B".into()])
    );
}

#[test]
fn team_seating_maps_opposite_corners_and_alternating_clockwise_ring() {
    for map_preset in [MapPreset::Standard, MapPreset::CommunityV1] {
        let ffa = game_api::init(
            4,
            "seat-check".into(),
            GameOptions {
                map: map_preset,
                ..GameOptions::default()
            },
        );
        let team = game_api::init(
            4,
            "seat-check".into(),
            GameOptions {
                map: map_preset,
                teams: TeamMode::Opposite,
                ..GameOptions::default()
            },
        );

        assert_eq!(team.player_team(0), Some("A"));
        assert_eq!(team.player_team(1), Some("A"));
        assert_eq!(team.player_team(2), Some("B"));
        assert_eq!(team.player_team(3), Some("B"));
        assert_eq!(team.player_team(4), None); // Barbarians
        assert_eq!(team.player_team(5), None); // Pirates
        assert!(team.are_teammates(0, 1));
        assert!(team.are_teammates(2, 3));
        assert!(!team.are_teammates(0, 0));
        assert!(!team.are_teammates(0, 2));
        assert!(!team.are_teammates(0, 3));

        // Clockwise ring interleaves teams: [0, 2, 1, 3] (A1 -> B1 -> A2 -> B2).
        assert_eq!(team.turn_order_ring(), vec![0, 2, 1, 3]);
        assert_eq!(team.human_players_sorted(0), vec![0, 2, 1, 3]);
        assert_eq!(team.human_players_sorted(2), vec![2, 1, 3, 0]);
        assert_eq!(team.human_players_sorted(1), vec![1, 3, 0, 2]);
        assert_eq!(team.human_players_sorted(3), vec![3, 0, 2, 1]);

        let team_order: Vec<_> = team
            .human_players_sorted(0)
            .iter()
            .map(|&p| team.player_team(p).unwrap())
            .collect();
        assert_eq!(team_order, vec!["A", "B", "A", "B"]);

        // Clockwise map corners match FFA slots [0, 1, 2, 3] assigned along ring [0, 2, 1, 3]:
        // Team A (seats 0 & 1) take opposite corners (FFA slots 0 & 2);
        // Team B (seats 2 & 3) take opposite corners (FFA slots 1 & 3).
        let ffa_capitals: Vec<Position> =
            (0..4).map(|i| ffa.players[i].cities[0].position).collect();
        let team_capitals: Vec<Position> =
            (0..4).map(|i| team.players[i].cities[0].position).collect();
        assert_eq!(team_capitals[0], ffa_capitals[0], "{map_preset:?} seat 0");
        assert_eq!(team_capitals[2], ffa_capitals[1], "{map_preset:?} seat 2");
        assert_eq!(
            team_capitals[1], ffa_capitals[2],
            "{map_preset:?} seat 1 opposite seat 0"
        );
        assert_eq!(
            team_capitals[3], ffa_capitals[3],
            "{map_preset:?} seat 3 opposite seat 2"
        );

        // web_view regions homePlayer matches each seat's actual capital tile.
        let view = web_view::view(&team, None);
        let regions = view["regions"].as_array().unwrap();
        for seat in 0..4 {
            let cap = team_capitals[seat].to_string();
            let home_region = regions
                .iter()
                .find(|r| r["homePlayer"] == seat)
                .expect("home region for seat");
            let tiles: Vec<&str> = home_region["tiles"]
                .as_array()
                .unwrap()
                .iter()
                .map(|t| t.as_str().unwrap())
                .collect();
            assert!(
                tiles.contains(&cap.as_str()),
                "seat {seat} capital {cap} in region"
            );
        }
    }
}

#[test]
fn turn_advancement_wraparound_and_status_phase_follow_alternating_ring() {
    let mut game = new_team_game("turn-ring");
    game.starting_player_index = 0;
    game.current_player_index = 0;
    game.round = 1;
    game.age = 1;

    // Full round 1 cycle: 0 (A) -> 2 (B) -> 1 (A) -> 3 (B) -> round 2, 0 (A).
    let expected_sequence = [
        (0, 1),
        (2, 1),
        (1, 1),
        (3, 1),
        (0, 2),
        (2, 2),
        (1, 2),
        (3, 2),
    ];
    for &(expected_seat, expected_round) in &expected_sequence {
        assert_eq!(game.current_player_index, expected_seat);
        assert_eq!(game.round, expected_round);
        game.actions_left = 0;
        game = try_execute_action(game, Action::Playing(PlayingAction::EndTurn), expected_seat)
            .expect("EndTurn should advance along alternating ring");
    }

    // Round 3 ends -> enters Status Phase with player order [0, 2, 1, 3].
    assert_eq!(game.round, 3);
    assert_eq!(game.current_player_index, 0);
    for expected_seat in [0, 2, 1, 3] {
        assert_eq!(game.current_player_index, expected_seat);
        game.actions_left = 0;
        game = try_execute_action(game, Action::Playing(PlayingAction::EndTurn), expected_seat)
            .expect("EndTurn in round 3");
    }
    assert_eq!(
        game.round, 4,
        "should enter Status Phase after seat 3 finishes round 3"
    );
    // First player to act in Status Phase (FreeAdvance) follows starting_player_index = 0, then 2, 1, 3.
    assert_eq!(
        game.human_players_sorted(game.starting_player_index),
        vec![0, 2, 1, 3]
    );

    // Changing starting_player_index to seat 2 (Team B) starts Age 2 with [2, 1, 3, 0].
    let mut next_age_game = new_team_game("turn-ring-start2");
    next_age_game.starting_player_index = 2;
    next_age_game.current_player_index = 2;
    next_age_game.round = 1;
    for expected_seat in [2, 1, 3, 0] {
        assert_eq!(next_age_game.current_player_index, expected_seat);
        assert_eq!(next_age_game.round, 1);
        next_age_game.actions_left = 0;
        next_age_game = try_execute_action(
            next_age_game,
            Action::Playing(PlayingAction::EndTurn),
            expected_seat,
        )
        .expect("EndTurn from seat 2 start");
    }
    assert_eq!(next_age_game.round, 2);
    assert_eq!(next_age_game.current_player_index, 2);
}

#[test]
fn single_drop_skips_cleanly_along_ring_and_advances_starting_player_along_ring() {
    let mut game = new_team_game("ring-drop-skip");
    game.age = 2;
    game.starting_player_index = 0;
    game.current_player_index = 0;
    game.round = 1;

    // Drop seat 2 (Team B, next in ring [0, 2, 1, 3] after seat 0).
    let mut after_drop = game_api::drop_player(game, 2);
    assert!(!game_api::ended(&after_drop));
    assert_eq!(after_drop.human_players_sorted(0), vec![0, 1, 3]);

    // Ending seat 0's turn skips dropped seat 2 -> seat 1 -> seat 3 -> round 2 seat 0!
    for &(expected_seat, expected_round) in &[(0, 1), (1, 1), (3, 1), (0, 2)] {
        assert_eq!(after_drop.current_player_index, expected_seat);
        assert_eq!(after_drop.round, expected_round);
        after_drop.actions_left = 0;
        after_drop = try_execute_action(
            after_drop,
            Action::Playing(PlayingAction::EndTurn),
            expected_seat,
        )
        .expect("EndTurn skipping dropped seat along ring");
    }

    // Dropping the starting player (seat 0) while seat 1 is active advances starting_player_index
    // clockwise along the ring [0, 2, 1, 3] to seat 2 (NOT seat 1!).
    let mut start_drop = new_team_game("ring-start-drop");
    start_drop.age = 2;
    start_drop.starting_player_index = 0;
    start_drop.current_player_index = 1;
    let after_start_drop = game_api::drop_player(start_drop, 0);
    assert_eq!(
        after_start_drop.starting_player_index, 2,
        "starting_player_index should advance clockwise along [0, 2, 1, 3] from 0 to 2"
    );
}

#[test]
fn teams_cannot_attack_teammates_but_can_attack_opponents_and_npcs() {
    let mut game = new_team_game("team-combat");
    game.current_player_index = 0;

    let origin = Position::from_offset("E4");
    let neighbors = origin.neighbors();
    let ally_tile = neighbors[0];
    let enemy_tile = neighbors[1];
    let barb_tile = neighbors[2];
    for pos in [origin, ally_tile, enemy_tile, barb_tile] {
        game.map.tiles.insert(pos, Terrain::Fertile);
    }

    // Seat 0 (Team A) army at E4 (Tactics enables army movement).
    game.players[0].advances.insert(Advance::Tactics);
    let attacker_unit = add_unit(&mut game, 0, origin, UnitType::Infantry);
    // Seat 1 (Team A teammate) army at ally_tile.
    let _ally_unit = add_unit(&mut game, 1, ally_tile, UnitType::Infantry);
    // Seat 2 (Team B opponent) army at enemy_tile.
    let _enemy_unit = add_unit(&mut game, 2, enemy_tile, UnitType::Infantry);
    // Barbarian army at barb_tile.
    let _barb_unit = add_unit(&mut game, 4, barb_tile, UnitType::Infantry);

    assert!(!game.can_attack_player(0, 1));
    assert!(!game.can_attack_player(1, 0));
    assert!(!game.can_attack_player(2, 3));
    assert!(game.can_attack_player(0, 2));
    assert!(game.can_attack_player(0, 3));
    assert!(game.can_attack_player(0, 4));
    assert!(game.can_attack_player(0, 5));

    // Cannot move into / attack teammate (seat 1).
    assert!(!can_move_to(&game, 0, &[attacker_unit], ally_tile));
    let err = try_execute_action(game.clone(), move_action(vec![attacker_unit], ally_tile), 0)
        .err()
        .expect("must reject attack on teammate");
    assert!(err.contains("Teams"), "expected Teams error, got: {err}");

    // Undefended teammate settler and city are also protected.
    let mut settler_game = game.clone();
    settler_game.players[1]
        .units
        .retain(|u| u.position != ally_tile);
    add_unit(&mut settler_game, 1, ally_tile, UnitType::Settler);
    assert!(!can_move_to(&settler_game, 0, &[attacker_unit], ally_tile));

    let mut city_game = game.clone();
    city_game.players[1]
        .units
        .retain(|u| u.position != ally_tile);
    city_game.players[1].cities.push(City::new(1, ally_tile));
    assert!(!can_move_to(&city_game, 0, &[attacker_unit], ally_tile));

    // Can still attack opponents (seat 2) and Barbarians.
    assert!(can_move_to(&game, 0, &[attacker_unit], enemy_tile));
    assert!(can_move_to(&game, 0, &[attacker_unit], barb_tile));

    // Standard space rule: cannot collect from a tile occupied by a teammate.
    assert_eq!(game.enemy_player(0, ally_tile), Some(1));
}

#[test]
fn teams_cannot_recruit_ships_into_teammate_fleet_but_can_into_enemy_fleet() {
    let mut game = new_team_game("team-port-recruit");
    game.current_player_index = 0;

    let city_pos = Position::from_offset("E4");
    let port_pos = Position::from_offset("F4");
    game.map.tiles.insert(city_pos, Terrain::Fertile);
    game.map.tiles.insert(port_pos, Terrain::Water);

    let mut city = City::new(0, city_pos);
    city.pieces.port = Some(0);
    city.port_position = Some(port_pos);
    game.players[0].cities.push(city);
    game.players[0].resources = ResourcePile::wood(10) + ResourcePile::gold(10);

    let units = Units::new(0, 0, 1, 0, 0, None);
    let recruit_action = Action::Playing(PlayingAction::Recruit(Recruit::new(
        &units,
        city_pos,
        ResourcePile::wood(2),
    )));

    // Teammate (seat 1) ship in port water blocks ship recruitment.
    let ally_ship = add_unit(&mut game, 1, port_pos, UnitType::Ship);
    let err = recruit_cost_without_replaced(
        &game,
        &game.players[0],
        &units,
        city_pos,
        CostTrigger::NoModifiers,
    )
    .err()
    .expect("recruiting into teammate fleet must be rejected");
    assert!(err.contains("Teams"), "expected Teams error, got: {err}");
    let exec_err = try_execute_action(game.clone(), recruit_action.clone(), 0)
        .err()
        .expect("executing recruit into teammate fleet must be rejected");
    assert!(
        exec_err.contains("Teams"),
        "expected Teams error, got: {exec_err}"
    );

    // Opponent (seat 2) ship in port water is allowed (triggers naval combat).
    game.players[1].units.retain(|u| u.id != ally_ship);
    add_unit(&mut game, 2, port_pos, UnitType::Ship);
    assert!(
        recruit_cost_without_replaced(
            &game,
            &game.players[0],
            &units,
            city_pos,
            CostTrigger::NoModifiers,
        )
        .is_ok()
    );
}

#[test]
fn teams_block_cultural_influence_against_teammates_but_allow_enemy_buildings_in_allied_cities() {
    let mut game = new_team_game("team-influence");
    game.current_player_index = 0;

    let my_city_pos = Position::from_offset("E4");
    let neighbors = my_city_pos.neighbors();
    let ally_city_pos = neighbors[0];
    let ally_size1_pos = neighbors[1];
    let enemy_city_pos = neighbors[2];
    let reclaim_city_pos = neighbors[3];
    for pos in [
        my_city_pos,
        ally_city_pos,
        ally_size1_pos,
        enemy_city_pos,
        reclaim_city_pos,
    ] {
        game.map.tiles.insert(pos, Terrain::Fertile);
    }

    // Seat 0 uninfluenced origin city + a second city with an enemy-influenced temple (reclaimable).
    game.players[0].cities.push(City::new(0, my_city_pos));
    let mut reclaim_city = City::new(0, reclaim_city_pos);
    reclaim_city.pieces.temple = Some(2);
    game.players[0].cities.push(reclaim_city);
    game.players[0].resources = ResourcePile::culture_tokens(5);
    game.players[0].advances.insert(Advance::Myths);
    game.players[0].advances.insert(Advance::Bartering);

    // Seat 1 (teammate) cities: one with a teammate temple & enemy-influenced market, plus a size-1 city.
    let mut ally_city = City::new(1, ally_city_pos);
    ally_city.pieces.temple = Some(1);
    ally_city.pieces.market = Some(2); // Enemy-influenced building in allied city!
    game.players[1].cities.push(ally_city);
    game.players[1].cities.push(City::new(1, ally_size1_pos));

    // Seat 2 (enemy) city with an enemy temple & teammate-influenced market.
    let mut enemy_city = City::new(2, enemy_city_pos);
    enemy_city.pieces.temple = Some(2);
    enemy_city.pieces.market = Some(1); // Teammate-owned building in enemy city!
    game.players[2].cities.push(enemy_city);

    let offers = available_influence_culture(&game, 0, &PlayingActionType::InfluenceCultureAttempt);
    let ok_targets: Vec<SelectedStructure> = offers
        .into_iter()
        .filter_map(|(target, res)| res.ok().map(|_| target))
        .collect();

    // Teammate city center, teammate building in allied city, and teammate building in enemy city are blocked.
    for blocked in [
        SelectedStructure::new(ally_size1_pos, Structure::CityCenter),
        SelectedStructure::new(ally_city_pos, Structure::Building(Building::Temple)),
        // Teammate-owned building in enemy city is also blocked.
        SelectedStructure::new(enemy_city_pos, Structure::Building(Building::Market)),
    ] {
        assert!(!ok_targets.contains(&blocked), "must block {blocked:?}");
        let err = try_execute_action(
            game.clone(),
            Action::Playing(PlayingAction::InfluenceCultureAttempt(
                InfluenceCultureAttempt::new(
                    blocked.clone(),
                    PlayingActionType::InfluenceCultureAttempt,
                ),
            )),
            0,
        )
        .err()
        .expect("must reject cultural influence against teammate");
        assert!(
            err.contains("Teams"),
            "expected Teams error for {blocked:?}, got: {err}"
        );
    }

    // Enemy-owned building in allied city, enemy-owned building in enemy city, and reclaiming enemy building in own city ARE allowed.
    for allowed in [
        SelectedStructure::new(ally_city_pos, Structure::Building(Building::Market)),
        SelectedStructure::new(enemy_city_pos, Structure::Building(Building::Temple)),
        SelectedStructure::new(reclaim_city_pos, Structure::Building(Building::Temple)),
    ] {
        let res =
            available_influence_culture(&game, 0, &PlayingActionType::InfluenceCultureAttempt)
                .into_iter()
                .find(|(s, _)| s == &allowed)
                .map(|(_, r)| r);
        assert!(
            ok_targets.contains(&allowed),
            "should allow {allowed:?}, got {res:?}"
        );
    }

    // Executing Cultural Influence on the opponent-owned Market in the teammate's city
    // succeeds and transfers the Market from opponent (2) to seat 0 without affecting
    // the teammate's city ownership or Temple.
    let target = SelectedStructure::new(ally_city_pos, Structure::Building(Building::Market));
    let mut after = try_execute_action(
        game.clone(),
        Action::Playing(PlayingAction::InfluenceCultureAttempt(
            InfluenceCultureAttempt::new(target, PlayingActionType::InfluenceCultureAttempt),
        )),
        0,
    )
    .expect("must allow influencing enemy-owned building in teammate city");
    if let Some(event) = after.events.last()
        && let server::content::persistent_events::PersistentEventType::InfluenceCultureBoost(boost) =
            &event.event_type
    {
        let needed = boost.roll_boost_cost.default.clone();
        after = try_execute_action(
            after,
            Action::Response(server::content::persistent_events::EventResponse::Payment(
                vec![needed],
            )),
            0,
        )
        .expect("boost payment should resolve influence on enemy building in allied city");
    }
    let ally_after = after.get_any_city(ally_city_pos);
    assert_eq!(ally_after.player_index, 1, "teammate keeps city ownership");
    assert_eq!(
        ally_after.pieces.temple,
        Some(1),
        "teammate keeps own temple"
    );
    assert_eq!(
        ally_after.pieces.market,
        Some(0),
        "opponent's market transfers to seat 0"
    );
}

#[test]
fn teams_block_zoroastrianism_unit_influence_on_teammate() {
    let mut game = new_team_game("team-zoro");
    game.current_player_index = 0;

    let my_city_pos = Position::from_offset("E4");
    let neighbors = my_city_pos.neighbors();
    let ally_pos = neighbors[0];
    let enemy_pos = neighbors[1];
    for pos in [my_city_pos, ally_pos, enemy_pos] {
        game.map.tiles.insert(pos, Terrain::Fertile);
    }

    game.players[0].civilization = game.cache.get_civilization("Persia");
    game.players[0].cities.push(City::new(0, my_city_pos));
    game.players[0].resources = ResourcePile::culture_tokens(5);
    game.players[0].advances.insert(Advance::Myths);
    game.players[0].advances.insert(Advance::Rituals);
    game.players[0].advances.insert(Advance::Priesthood);
    game.players[0].advances.insert(Advance::StateReligion);
    let zoro = game.players[0]
        .civilization
        .special_advances
        .iter()
        .find(|a| a.name == "Zoroastrianism")
        .expect("Persia has Zoroastrianism")
        .advance;
    game.players[0].special_advances.insert(zoro);
    let mut game = Game::from_data(
        game.cloned_data(),
        Cache::new(&game.options),
        GameContext::Play,
    );

    let ally_unit = add_unit(&mut game, 1, ally_pos, UnitType::Infantry);
    let _enemy_unit = add_unit(&mut game, 2, enemy_pos, UnitType::Infantry);

    let mut ally_attempt = InfluenceCultureAttempt::new(
        SelectedStructure::new(ally_pos, Structure::CityCenter),
        PlayingActionType::InfluenceCultureAttempt,
    );
    ally_attempt.target_unit = Some(InfluenceUnit {
        player: 1,
        unit: ally_unit,
    });
    let err = try_execute_action(
        game.clone(),
        Action::Playing(PlayingAction::InfluenceCultureAttempt(ally_attempt)),
        0,
    )
    .err()
    .expect("must reject Zoroastrianism on teammate unit");
    assert!(err.contains("Teams"), "expected Teams error, got: {err}");

    // Opponent unit still shows up in web_view influence offers.
    let view = web_view::view(&game, Some(0));
    let zoro_offers: Vec<&str> = view["influence"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|item| item["variant"] == "Zoroastrianism")
        .map(|item| item["position"].as_str().unwrap())
        .collect();
    assert!(zoro_offers.contains(&enemy_pos.to_string().as_str()));
    assert!(!zoro_offers.contains(&ally_pos.to_string().as_str()));
}

#[test]
fn trade_routes_allowed_with_teammates_and_viking_raiding_applies_to_allies_and_opponents() {
    let mut game = new_team_game("team-trade");
    game.current_player_index = 0;

    let origin = Position::from_offset("E4");
    let neighbors = origin.neighbors();
    let ally_city_pos = neighbors[0];
    let enemy_city_pos = neighbors[1];
    game.map.tiles.insert(origin, Terrain::Water);
    game.map.tiles.insert(ally_city_pos, Terrain::Fertile);
    game.map.tiles.insert(enemy_city_pos, Terrain::Fertile);

    game.players[0].civilization = game.cache.get_civilization("Vikings");
    game.players[0].advances.insert(Advance::Bartering);
    game.players[0].advances.insert(Advance::TradeRoutes);
    let raiding = game.players[0]
        .civilization
        .special_advances
        .iter()
        .find(|a| a.name == "Raiding")
        .expect("Vikings have Raiding")
        .advance;
    game.players[0].special_advances.insert(raiding);
    // Two ships at `origin` so both adjacent cities (teammate and opponent) get a trade route.
    add_unit(&mut game, 0, origin, UnitType::Ship);
    add_unit(&mut game, 0, origin, UnitType::Ship);

    game.players[1].cities.push(City::new(1, ally_city_pos));
    game.players[2].cities.push(City::new(2, enemy_city_pos));
    let mut game = Game::from_data(
        game.cloned_data(),
        Cache::new(&game.options),
        GameContext::Play,
    );

    let routes = find_trade_routes(&game, &game.players[0], false);
    assert!(
        routes.iter().any(|r| r.to == ally_city_pos),
        "trade route to teammate city should be allowed"
    );
    assert!(
        routes.iter().any(|r| r.to == enemy_city_pos),
        "trade route to enemy city should be allowed"
    );

    // Advancing from seat 3 (previous in ring [0, 2, 1, 3]) to seat 0 triggers start-of-turn
    // Trade Routes + Viking Raiding: both the teammate (seat 1) and opponent (seat 2) are raided.
    game.starting_player_index = 0;
    game.current_player_index = 3;
    game.actions_left = 0;
    let after_trade = try_execute_action(game, Action::Playing(PlayingAction::EndTurn), 3)
        .expect("ending seat 3's turn should start seat 0's turn and run Trade Routes");
    assert_eq!(after_trade.current_player_index, 0);
    assert!(
        after_trade.players[1]
            .event_info
            .contains_key("viking_raid"),
        "teammate should be raided by Viking trade route just like an opponent"
    );
    assert!(
        after_trade.players[2]
            .event_info
            .contains_key("viking_raid"),
        "opponent should still be raided by Viking trade route"
    );
}

#[test]
fn combined_team_scoring_tiebreakers_and_rankings() {
    let mut game = new_team_game("team-scoring");

    // Reset all players to equal baseline (1 city, 0 advances, 0 special VP) so scores are exact.
    for player in &mut game.players[0..4] {
        player.cities.truncate(1);
        player.advances.clear();
        player.special_advances.clear();
        player.completed_objectives.clear();
        player.wonders_built.clear();
        player.wonders_owned.clear();
        player.special_victory_points.clear();
        player.captured_leaders.clear();
    }

    // Seat 2 (Team B) has the highest individual VP (10), while Team A (0 + 1) has 6 + 6 = 12 vs Team B's 10 + 1 = 11!
    let add_events = |game: &mut Game, seat: usize, pts: f32| {
        game.players[seat]
            .special_victory_points
            .push(SpecialVictoryPoints::new(
                pts,
                EventOrigin::Ability("Test".into()),
                VictoryPointAttribution::Events,
            ));
    };
    add_events(&mut game, 0, 5.0); // 1 + 5 = 6
    add_events(&mut game, 1, 5.0); // 1 + 5 = 6 -> Team A = 12
    add_events(&mut game, 2, 9.0); // 1 + 9 = 10 -> highest individual
    // Seat 3 has 1 -> Team B = 11

    assert_eq!(game_api::scores(&game), vec![6.0, 6.0, 10.0, 1.0]);
    assert_eq!(game_api::rankings(&game), vec![1, 1, 3, 3]);

    // Tie on total VP (12 vs 12), broken by combined City pieces (Team B has an extra city).
    game.players[3]
        .cities
        .push(City::new(3, Position::from_offset("E4"))); // Team B: 3 city pieces + 9 events = 12; Team A: 2 city pieces + 10 events = 12
    assert_eq!(game_api::scores(&game), vec![6.0, 6.0, 10.0, 2.0]);
    assert_eq!(game_api::rankings(&game), vec![3, 3, 1, 1]);

    // Full tie on total VP AND all 6 categories -> [1, 1, 1, 1].
    for player in &mut game.players[0..4] {
        player.cities.truncate(1);
        player.special_victory_points.clear();
    }
    add_events(&mut game, 0, 3.0);
    add_events(&mut game, 1, 1.0); // Team A: 2 city + 4 events = 6
    add_events(&mut game, 2, 2.0);
    add_events(&mut game, 3, 2.0); // Team B: 2 city + 4 events = 6
    assert_eq!(game_api::rankings(&game), vec![1, 1, 1, 1]);
}

#[test]
fn drop_player_continues_after_age_one_and_cancels_during_setup() {
    let mut game = new_team_game("team-drops");
    game.age = 2;
    // Drop one player on Team B (seat 2) -> game continues (Team A has 2, Team B has 1).
    let after_one_drop = game_api::drop_player(game, 2);
    assert!(!game_api::ended(&after_one_drop));
    assert_eq!(after_one_drop.active_teams(), vec!["A", "B"]);

    // Drop the second player on Team B (seat 3) -> game ends immediately with Team A winning!
    let after_team_drop = game_api::drop_player(after_one_drop, 3);
    assert!(game_api::ended(&after_team_drop));
    assert_eq!(after_team_drop.active_teams(), vec!["A"]);
    assert_eq!(game_api::rankings(&after_team_drop), vec![1, 1, 3, 3]);
    assert!(
        after_team_drop
            .messages
            .iter()
            .any(|m| format!("{m:?}").contains("Team A wins"))
    );

    // The first setup draft withdrawal cancels the whole game, without a team winner.
    let draft_game = game_api::init(
        4,
        "team-draft-drop".into(),
        GameOptions {
            civilization: CivSetupOption::DraftThree,
            teams: TeamMode::Opposite,
            ..GameOptions::default()
        },
    );
    let draft_after_one = game_api::drop_player(draft_game, 0);
    assert!(game_api::ended(&draft_after_one));
    assert!(game_api::cancelled(&draft_after_one));
    assert!(draft_after_one.civilization_draft.is_none());
    assert!(achievements::achievements(&draft_after_one).is_empty());
    let saved = serde_json::to_value(draft_after_one.cloned_data()).unwrap();
    let draft_after_two = game_api::drop_player(draft_after_one, 1);
    assert_eq!(
        serde_json::to_value(draft_after_two.cloned_data()).unwrap(),
        saved,
        "repeat setup drops are idempotent after cancellation"
    );
}

#[test]
fn team_achievements_award_both_winning_teammates_and_handle_early_withdrawal_and_pyramids() {
    let mut game = setup_game(
        &GameSetupBuilder::new(4)
            .seed("team-ach".into())
            .options(GameOptions {
                length: GameLength::Standard,
                teams: TeamMode::Opposite,
                ..GameOptions::default()
            })
            .build(),
    );
    for player in &mut game.players[0..4] {
        player.cities.truncate(1);
        player.advances.clear();
        player.special_advances.clear();
        player.special_victory_points.clear();
    }
    game.age = 6;
    game.players[0].civilization = game.cache.get_civilization("Rome");
    game.players[1].civilization = game.cache.get_civilization("Egypt");
    game.players[2].civilization = game.cache.get_civilization("Greece");
    game.players[3].civilization = game.cache.get_civilization("China");

    // Team A (0 & 1) wins: Seat 0 has 10 VP, Seat 1 has 2 VP (Team A = 12) vs Seat 2 (5) + Seat 3 (5) = 10.
    game.players[0]
        .special_victory_points
        .push(SpecialVictoryPoints::new(
            9.0,
            EventOrigin::Ability("Test".into()),
            VictoryPointAttribution::Events,
        ));
    game.players[1]
        .special_victory_points
        .push(SpecialVictoryPoints::new(
            1.0,
            EventOrigin::Ability("Test".into()),
            VictoryPointAttribution::Events,
        ));
    game.players[2]
        .special_victory_points
        .push(SpecialVictoryPoints::new(
            4.0,
            EventOrigin::Ability("Test".into()),
            VictoryPointAttribution::Events,
        ));
    game.players[3]
        .special_victory_points
        .push(SpecialVictoryPoints::new(
            4.0,
            EventOrigin::Ability("Test".into()),
            VictoryPointAttribution::Events,
        ));
    game.state = GameState::Finished;

    let results = achievements::achievements(&game);
    assert_eq!(results.len(), 4);
    assert_eq!(results[0].outcome, "win");
    assert_eq!(results[1].outcome, "win");
    assert_eq!(results[2].outcome, "loss");
    assert_eq!(results[3].outcome, "loss");

    assert!(results[0].earned.contains(&"win-standard".into()));
    assert!(results[0].earned.contains(&"win-rome".into()));
    assert!(results[1].earned.contains(&"win-standard".into()));
    assert!(results[1].earned.contains(&"win-egypt".into()));
    assert!(!results[2].earned.contains(&"win-standard".into()));
    assert!(!results[3].earned.contains(&"win-standard".into()));
    for result in &results {
        assert_eq!(
            result.earned.contains(&"win-teams".into()),
            result.seat < 2,
            "both winning teammates, including the lower-scoring seat, earn Win Teams"
        );
    }
    let before = serde_json::to_value(game.cloned_data()).unwrap();
    assert_eq!(results, achievements::achievements(&game));
    assert_eq!(before, serde_json::to_value(game.cloned_data()).unwrap());
    let restored = Game::from_data(
        serde_json::from_value(before).unwrap(),
        game.cache.clone(),
        GameContext::Play,
    );
    assert_eq!(results, achievements::achievements(&restored));

    let mut ineligible = game.clone();
    ineligible.options.teams = TeamMode::None;
    assert!(
        achievements::achievements(&ineligible)
            .iter()
            .all(|r| !r.earned.contains(&"win-teams".into()))
    );
    ineligible.options.teams = TeamMode::Opposite;
    ineligible.state = GameState::Playing;
    assert!(achievements::achievements(&ineligible).is_empty());
    ineligible.state = GameState::Finished;
    ineligible.secrets_stripped = true;
    assert!(achievements::achievements(&ineligible).is_empty());
    ineligible.secrets_stripped = false;
    ineligible.dropped_players.push(1);
    let awards = achievements::achievements(&ineligible);
    assert!(awards.iter().all(|r| r.seat != 1));
    assert!(
        awards
            .iter()
            .any(|r| r.seat == 0 && r.earned.contains(&"win-teams".into()))
    );

    let mut tied = game.clone();
    for player in &mut tied.players[0..4] {
        player.special_victory_points.clear();
    }
    let tied_results = achievements::achievements(&tied);
    assert!(tied_results.iter().all(|r| r.outcome == "draw"));
    assert!(
        tied_results
            .iter()
            .all(|r| !r.earned.contains(&"win-teams".into()))
    );

    // Great Pyramids 0.1 VP tiebreaker in team game: Team A ties on real VP and wins solely from Pyramids.
    let mut pyr = game.clone();
    for player in &mut pyr.players[0..4] {
        player.special_victory_points.clear();
    }
    pyr.players[0].wonders_built.push(Wonder::Pyramids); // +5.1 VP (real 5.0)
    pyr.players[2]
        .special_victory_points
        .push(SpecialVictoryPoints::new(
            5.0,
            EventOrigin::Ability("Test".into()),
            VictoryPointAttribution::Events,
        )); // Team A = 7.1 (real 7.0), Team B = 7.0 (real 7.0)
    let pyr_results = achievements::achievements(&pyr);
    for result in &pyr_results {
        assert_eq!(result.earned.contains(&"win-teams".into()), result.seat < 2);
    }
    assert!(
        pyr_results[0]
            .earned
            .contains(&"pyramids-tiebreaker".into())
    );
    assert!(
        !pyr_results[1]
            .earned
            .contains(&"pyramids-tiebreaker".into())
    );

    // Early withdrawal after Age I (whole opposing team dropped) withholds win/completion achievements.
    let mut early_game = new_team_game("early-drop");
    early_game.age = 2;
    let early = game_api::drop_player(game_api::drop_player(early_game, 2), 3);
    assert!(game_api::ended(&early));
    let early_ach = achievements::achievements(&early);
    assert_eq!(early_ach.len(), 2);
    for seat in &early_ach {
        assert_eq!(seat.outcome, "win");
        assert!(!seat.earned.contains(&"complete-standard".into()));
        assert!(!seat.earned.contains(&"win-standard".into()));
        assert!(!seat.earned.contains(&"win-teams".into()));
    }

    let mut final_age = early;
    final_age.age = final_age.options.length.ages();
    let final_ach = achievements::achievements(&final_age);
    assert_eq!(final_ach.len(), 2);
    assert!(
        final_ach
            .iter()
            .all(|r| r.earned.contains(&"win-teams".into()))
    );
}

#[test]
fn web_view_exposes_team_membership_turn_order_and_combined_team_scores() {
    let mut game = new_team_game("team-view");
    for player in &mut game.players[0..4] {
        player.cities.truncate(1);
        player.advances.clear();
        player.special_advances.clear();
        player.special_victory_points.clear();
    }
    game.players[0]
        .special_victory_points
        .push(SpecialVictoryPoints::new(
            3.0,
            EventOrigin::Ability("Test".into()),
            VictoryPointAttribution::Events,
        ));

    for seat in [None, Some(0)] {
        let view = web_view::view(&game, seat);
        assert_eq!(view["players"][0]["team"], "A");
        assert_eq!(view["players"][1]["team"], "A");
        assert_eq!(view["players"][2]["team"], "B");
        assert_eq!(view["players"][3]["team"], "B");
        assert_eq!(view["turnOrder"], serde_json::json!([0, 2, 1, 3]));

        let teams = view["teams"].as_array().expect("teams array in team game");
        assert_eq!(teams.len(), 2);
        assert_eq!(teams[0]["id"], "A");
        assert_eq!(teams[0]["players"], serde_json::json!([0, 1]));
        assert_eq!(teams[0]["score"], 5.0);
        assert_eq!(teams[0]["rank"], 1);
        assert_eq!(teams[1]["id"], "B");
        assert_eq!(teams[1]["players"], serde_json::json!([2, 3]));
        assert_eq!(teams[1]["score"], 2.0);
        assert_eq!(teams[1]["rank"], 2);
    }

    // Non-team game exposes null teams and linear turnOrder [0, 1, 2, 3].
    let ffa = game_api::init(4, "ffa-view".into(), GameOptions::default());
    let ffa_view = web_view::view(&ffa, Some(0));
    assert!(ffa_view["teams"].is_null());
    assert!(ffa_view["players"][0]["team"].is_null());
    assert_eq!(ffa_view["turnOrder"], serde_json::json!([0, 1, 2, 3]));
}

/// Compute the *physical* corner order from the capital coordinates, not
/// the seat/home indices (Legacy indexes are not clockwise).
fn physical_corner_ring(capitals: &[Position]) -> Vec<usize> {
    let points: Vec<_> = capitals
        .iter()
        .map(|p| {
            (
                1.5 * f64::from(p.q),
                3.0_f64.sqrt() * (f64::from(p.r) + f64::from(p.q) / 2.0),
            )
        })
        .collect();
    let center = points.iter().fold((0.0, 0.0), |(x, y), p| {
        (x + p.0 / points.len() as f64, y + p.1 / points.len() as f64)
    });
    let mut seats: Vec<usize> = (0..points.len()).collect();
    seats.sort_by(|&a, &b| {
        let angle = |p: (f64, f64)| (p.1 - center.1).atan2(p.0 - center.0);
        angle(points[a]).total_cmp(&angle(points[b]))
    });
    seats
}

#[test]
fn team_modes_keep_assignments_and_ring_but_change_home_geometry_in_both_layouts() {
    for preset in [MapPreset::Standard, MapPreset::CommunityV1] {
        for layout in [HomeLayout::Legacy, HomeLayout::ClockwiseV1] {
            let setup = |mode| {
                setup_game(
                    &GameSetupBuilder::new(4)
                        .seed("team-modes-layout".into())
                        .home_layout(layout)
                        .options(GameOptions {
                            map: preset,
                            teams: mode,
                            ..GameOptions::default()
                        })
                        .build(),
                )
            };
            let ffa = setup(TeamMode::None);
            let ffa_homes: Vec<_> = (0..4).map(|i| ffa.players[i].cities[0].position).collect();
            for mode in [TeamMode::Opposite, TeamMode::Adjacent] {
                let slots = match (mode, layout) {
                    // Exact pre-mode `teams: true` permutation, including Legacy.
                    (TeamMode::Opposite, _) => [0, 2, 1, 3],
                    (TeamMode::Adjacent, _) => [0, 1, 2, 3],
                    _ => unreachable!(),
                };
                let game = setup(mode);
                let capitals: Vec<_> = (0..4)
                    .map(|seat| game.players[seat].cities[0].position)
                    .collect();
                let physical = physical_corner_ring(&capitals);
                for (a, b) in [(0, 1), (2, 3)] {
                    let i = physical.iter().position(|&s| s == a).unwrap();
                    let j = physical.iter().position(|&s| s == b).unwrap();
                    let separation = (i.max(j) - i.min(j)).min(4 - i.max(j) + i.min(j));
                    assert_eq!(
                        separation,
                        // Legacy boolean saves must retain their original geometry,
                        // even though their home indexes were not clockwise.
                        if mode == TeamMode::Opposite && layout == HomeLayout::ClockwiseV1 {
                            2
                        } else {
                            1
                        },
                        "{mode:?} teammates ({a}, {b}) at {capitals:?}, physical ring {physical:?}, {preset:?} {layout:?}"
                    );
                }
                assert_eq!(game.options.teams, mode);
                assert!(game.is_team_game());
                assert_eq!(game.turn_order_ring(), vec![0, 2, 1, 3]);
                assert_eq!(game.human_players_sorted(0), vec![0, 2, 1, 3]);
                assert_eq!(
                    game_api::teams(&game),
                    Some(vec!["A".into(), "A".into(), "B".into(), "B".into()])
                );
                assert!(game.are_teammates(0, 1));
                assert!(game.are_teammates(2, 3));
                assert!(!game.are_teammates(0, 2));
                for seat in 0..4 {
                    assert_eq!(
                        game.players[seat].cities[0].position, ffa_homes[slots[seat]],
                        "{mode:?} {preset:?} {layout:?} seat {seat}"
                    );
                    let regions = web_view::view(&game, None)["regions"]
                        .as_array()
                        .unwrap()
                        .clone();
                    let home = regions.iter().find(|r| r["homePlayer"] == seat).unwrap();
                    assert!(
                        home["tiles"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .any(|tile| tile == &game.players[seat].cities[0].position.to_string())
                    );
                }
                // Civilizations can supply different starting blocks, so moving
                // those civilizations changes home terrain, but not the board footprint
                // or any of the dealt unexplored tiles.
                assert_eq!(
                    game.map
                        .tiles
                        .keys()
                        .collect::<std::collections::HashSet<_>>(),
                    ffa.map
                        .tiles
                        .keys()
                        .collect::<std::collections::HashSet<_>>()
                );
                assert_eq!(
                    game.map
                        .tiles
                        .iter()
                        .filter(|(_, t)| **t == Terrain::Unexplored)
                        .map(|(p, _)| p)
                        .collect::<std::collections::HashSet<_>>(),
                    ffa.map
                        .tiles
                        .iter()
                        .filter(|(_, t)| **t == Terrain::Unexplored)
                        .map(|(p, _)| p)
                        .collect::<std::collections::HashSet<_>>()
                );
            }
            assert_eq!(ffa.turn_order_ring(), vec![0, 1, 2, 3]);
        }
    }
}

#[test]
fn team_modes_survive_save_full_and_partial_seed_replay_and_branch() {
    for mode in [TeamMode::Opposite, TeamMode::Adjacent] {
        for preset in [MapPreset::Standard, MapPreset::CommunityV1] {
            for layout in [HomeLayout::Legacy, HomeLayout::ClockwiseV1] {
                let game = setup_game(
                    &GameSetupBuilder::new(4)
                        .seed("team-mode-replay".into())
                        .home_layout(layout)
                        .options(GameOptions {
                            map: preset,
                            teams: mode,
                            ..GameOptions::default()
                        })
                        .build(),
                );
                let initial_log_length = game_api::log_length(&game);
                let actor = game.active_player();
                let progressed = try_execute_action(
                    game.clone(),
                    Action::Playing(PlayingAction::EndTurn),
                    actor,
                )
                .unwrap();
                let saved = serde_json::to_value(progressed.cloned_data()).unwrap();
                assert_eq!(saved["options"]["teams"], serde_json::json!(mode));
                let data = serde_json::from_value(saved.clone()).unwrap();
                let loaded = Game::from_data(data, Cache::new(&game.options), GameContext::Play);
                let full =
                    server::replay::replay(serde_json::from_value(saved.clone()).unwrap(), None)
                        .unwrap();
                let partial = server::replay::replay(
                    serde_json::from_value(saved).unwrap(),
                    Some(initial_log_length),
                )
                .unwrap();
                for restored in [loaded, full, partial] {
                    assert_eq!(restored.options.teams, mode);
                    assert_eq!(restored.home_layout, layout);
                    assert_eq!(restored.turn_order_ring(), vec![0, 2, 1, 3]);
                    assert_eq!(restored.map.tiles, game.map.tiles);
                    assert_eq!(
                        restored
                            .players
                            .iter()
                            .take(4)
                            .map(|p| p.cities[0].position)
                            .collect::<Vec<_>>(),
                        game.players
                            .iter()
                            .take(4)
                            .map(|p| p.cities[0].position)
                            .collect::<Vec<_>>()
                    );
                    let next = restored.active_player();
                    let branched =
                        try_execute_action(restored, Action::Playing(PlayingAction::EndTurn), next)
                            .unwrap();
                    assert_eq!(branched.options.teams, mode);
                }
            }
        }
    }
}

#[test]
fn legacy_boolean_teams_roundtrip_through_full_save_and_replay() {
    for (legacy, mode) in [(false, TeamMode::None), (true, TeamMode::Opposite)] {
        for layout in [HomeLayout::Legacy, HomeLayout::ClockwiseV1] {
            let game = setup_game(
                &GameSetupBuilder::new(4)
                    .seed(format!("legacy-bool-{legacy}-{layout:?}"))
                    .home_layout(layout)
                    .options(GameOptions {
                        teams: mode,
                        ..GameOptions::default()
                    })
                    .build(),
            );
            let actor = game.active_player();
            let played =
                try_execute_action(game, Action::Playing(PlayingAction::EndTurn), actor).unwrap();
            let mut saved = serde_json::to_value(played.cloned_data()).unwrap();
            saved["options"]["teams"] = serde_json::json!(legacy);

            let data: GameData = serde_json::from_value(saved.clone()).unwrap();
            assert_eq!(data.options.teams, mode);
            let canonical = serde_json::to_value(&data).unwrap();
            if legacy {
                assert_eq!(canonical["options"]["teams"], "opposite");
            } else {
                assert!(canonical["options"].get("teams").is_none());
            }
            let loaded = Game::from_data(data, Cache::new(&played.options), GameContext::Play);
            assert_eq!(loaded.options.teams, mode);
            assert_eq!(loaded.turn_order_ring(), played.turn_order_ring());

            let history: ReplayGameData = serde_json::from_value(saved).unwrap();
            let replay_json = serde_json::to_value(&history).unwrap();
            assert!(replay_json.get("cancelled").is_none());
            if legacy {
                assert_eq!(replay_json["options"]["teams"], "opposite");
            } else {
                assert!(replay_json["options"].get("teams").is_none());
            }
            let roundtripped: ReplayGameData = serde_json::from_value(replay_json).unwrap();
            let restored = replay(roundtripped, None).unwrap();
            assert_eq!(restored.options.teams, mode);
            assert_eq!(restored.home_layout, layout);
            assert_eq!(restored.turn_order_ring(), played.turn_order_ring());
            assert_eq!(restored.current_player_index, played.current_player_index);
            assert!(!restored.cancelled);
            assert_eq!(restored.map.tiles, played.map.tiles);
            assert_eq!(
                restored
                    .players
                    .iter()
                    .take(4)
                    .map(|p| p.cities[0].position)
                    .collect::<Vec<_>>(),
                played
                    .players
                    .iter()
                    .take(4)
                    .map(|p| p.cities[0].position)
                    .collect::<Vec<_>>()
            );
        }
    }
}
