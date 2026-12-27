//! Undo diff snapshots may omit history, but saves and patch application must not.
use json_patch::PatchOperation;
use serde_json::Value;
use server::{
    action::{Action, execute_action, try_execute_action},
    cache::Cache,
    collect::{Collect, PositionCollection},
    game::{Game, GameContext},
    game_data::GameData,
    game_setup::{GameSetupBuilder, setup_game},
    log::ActionLogTurn,
    playing_actions::{PlayingAction, PlayingActionType},
    position::Position,
    resource_pile::ResourcePile,
};

// Deliberately independent of the production snapshot helper: this is the old
// full-save/string-roundtrip diff, with only non-reversible paths filtered out.
const IGNORE_PATHS: [&str; 40] = [
    "/board_history",
    "/calendar_knowledge",
    "/log/",
    "/log_index",
    "/early_choices",
    "/early_choice_update",
    "/action_plan",
    "/time_increments",
    "/messages",
    "/asynchronous_combat_from",
    "/finalized_combat_from",
    "/routing_casualties_from",
    "/china_cancellation_from",
    "/immortals_payment_from",
    "/great_architect_action_cost_from",
    "/aggressor_eligibility_from",
    "/provinces_from",
    "/barbarian_movement_from",
    "/barbarian_reinforcement_from",
    "/wonderful_eligibility_from",
    "/wonderful_instant_from",
    "/final_objectives_from",
    "/battle_objectives_from",
    "/great_battle_retreat_from",
    "/retreat_objectives_from",
    "/roads_retreat_from",
    "/ship_conversion_movement_from",
    "/synergy_ship_construction_from",
    "/pandemics_contributions_from",
    "/legacy_obelisk_color_from",
    "/warmonger_eligibility_from",
    "/brutus_rules_from",
    "/action_modifier_scope_from",
    "/cultural_influence_validation_from",
    "/trade_route_markets_from",
    "/plague_rules_from",
    "/great_person_discard_from",
    "/mausoleum_draws_from",
    "/draft_objective_from",
    "/map_regions_from",
];

fn current_turn_log(game: &Game) -> &ActionLogTurn {
    game.log
        .last()
        .unwrap()
        .rounds
        .last()
        .unwrap()
        .turns
        .last()
        .unwrap()
}

fn saved(game: &Game) -> Value {
    serde_json::from_str(&serde_json::to_string(&game.cloned_data()).unwrap()).unwrap()
}

fn load(raw: &str) -> Game {
    let data: GameData = serde_json::from_str(raw).unwrap();
    let cache = Cache::new(&data.options);
    let mut game = Game::from_data(data, cache, GameContext::Play);
    // Native-format fixtures exercise the current rules, not legacy movement.
    game.ship_conversion_movement_from.get_or_insert(0);
    game.synergy_ship_construction_from.get_or_insert(0);
    game.pandemics_contributions_from.get_or_insert(0);
    game.legacy_obelisk_color_from.get_or_insert(0);
    game.cultural_influence_validation_from.get_or_insert(0);
    game
}

fn reload(game: &Game) -> Game {
    let value = saved(game);
    let restored = load(&value.to_string());
    assert_eq!(saved(&restored)["log"], value["log"]);
    restored
}

fn legacy_patch(after: &Game, before: &Game) -> Vec<PatchOperation> {
    json_patch::diff(&saved(after), &saved(before))
        .0
        .into_iter()
        .filter(|op| {
            !IGNORE_PATHS
                .iter()
                .any(|path| op.path().as_str().starts_with(path))
        })
        .collect()
}

fn play(game: Game, action: Action) -> Game {
    let player = game.active_player();
    execute_action(game, action, player)
}

fn checked_action(before: &Game, action: Action) -> Game {
    let after = play(before.clone(), action);
    assert!(after.can_undo());
    let expected = legacy_patch(&after, before);
    assert!(!expected.is_empty(), "exercise a real gameplay patch");
    let recorded = &current_turn_log(&after).actions[after.log_index - 1].undo;
    assert_eq!(
        recorded, &expected,
        "optimized patch must match the old full diff exactly"
    );
    assert!(
        recorded
            .iter()
            .all(|op| !op.path().as_str().starts_with("/log"))
    );
    after
}

fn collect(city: Position, tile: Position, pile: ResourcePile) -> Action {
    Action::Playing(PlayingAction::Collect(Collect::new(
        city,
        vec![PositionCollection::new(tile, pile)],
        PlayingActionType::Collect,
    )))
}

fn fixture_collect() -> Action {
    collect(
        Position::from_offset("C2"),
        Position::from_offset("B1"),
        ResourcePile::ore(1),
    )
}

fn fixture() -> Game {
    load(include_str!(
        "test_games/advances/collect_free_economy.json"
    ))
}

#[test]
fn full_diff_equivalence_and_retained_history_survive_reload_undo_redo_and_branch() {
    let start = fixture();
    let first = checked_action(&start, fixture_collect());
    let second = checked_action(&first, fixture_collect());
    let second_log = saved(&second)["log"].clone();
    let undone = play(reload(&second), Action::Undo);
    assert!(legacy_patch(&undone, &first).is_empty());
    let actions = &current_turn_log(&undone).actions;
    assert_eq!(actions.len(), current_turn_log(&second).actions.len());
    // Undo must retain both the earlier action's details and the redo tail.
    assert_eq!(
        serde_json::to_value(&actions[0]).unwrap(),
        serde_json::to_value(&current_turn_log(&first).actions[0]).unwrap()
    );
    let tail = actions.last().unwrap();
    assert_eq!(tail.action, fixture_collect());
    assert!(tail.items.is_empty());
    assert!(tail.log.is_empty());
    assert!(tail.undo.is_empty());
    assert!(tail.combat_stats.is_none());
    assert!(undone.can_redo());

    let twice_undone = play(reload(&undone), Action::Undo);
    assert!(legacy_patch(&twice_undone, &start).is_empty());
    assert!(twice_undone.can_redo());
    let redone_once = checked_action(&reload(&twice_undone), Action::Redo);
    let redone = checked_action(&redone_once, Action::Redo);
    assert!(legacy_patch(&redone, &second).is_empty());
    assert_eq!(saved(&redone)["log"], second_log);

    // Replace an undone collection with a genuinely different action.
    let branch = play(reload(&redone), Action::Undo);
    let branch_action = collect(
        Position::from_offset("C2"),
        Position::from_offset("C2"),
        ResourcePile::wood(1),
    );
    let branched = checked_action(&branch, branch_action.clone());
    assert!(!branched.can_redo());
    assert_eq!(
        current_turn_log(&branched).actions.len(),
        current_turn_log(&second).actions.len()
    );
    assert_eq!(
        current_turn_log(&branched).actions.last().unwrap().action,
        branch_action
    );
    let restored = play(reload(&branched), Action::Undo);
    assert!(legacy_patch(&restored, &first).is_empty());
    let restored = play(restored, Action::Undo);
    assert!(legacy_patch(&restored, &start).is_empty());
}

#[test]
fn partial_and_full_replay_rebuild_playable_undo_patches() {
    // Generate public, deterministic history rather than replaying a production save.
    let start = setup_game(
        &GameSetupBuilder::new(2)
            .seed("undo-snapshot-regression".into())
            .assigned_civilizations(vec!["Rome".into(), "Greece".into()])
            .build(),
    );
    let city = start.player(start.active_player()).cities[0].position;
    let action = collect(city, city, ResourcePile::food(1));
    let first = checked_action(&start, action.clone());
    let second = checked_action(&first, action.clone());
    let history = saved(&second);
    for (cursor, expected, previous) in [
        (Some(server::game_api::log_length(&first)), &first, &start),
        (None, &second, &first),
    ] {
        let replayed =
            server::replay::replay(serde_json::from_value(history.clone()).unwrap(), cursor)
                .unwrap();
        assert_eq!(replayed.context, GameContext::Play);
        assert!(legacy_patch(&replayed, expected).is_empty());
        assert!(replayed.can_undo());
        assert_eq!(
            current_turn_log(&replayed).actions[replayed.log_index - 1].undo,
            legacy_patch(expected, previous),
        );
        let undone = play(reload(&replayed), Action::Undo);
        assert!(legacy_patch(&undone, previous).is_empty());
        assert!(undone.can_redo());
        let redone = checked_action(&undone, Action::Redo);
        assert!(legacy_patch(&redone, expected).is_empty());
        assert_eq!(saved(&redone)["log"], saved(&replayed)["log"]);
        let branched = checked_action(&play(redone, Action::Undo), action.clone());
        assert!(!branched.can_redo());
    }
}

#[test]
fn player_change_and_information_reveal_do_not_record_undo_patches() {
    let start = fixture();
    let player = start.active_player();
    let ended = play(start, Action::Playing(PlayingAction::EndTurn));
    assert_ne!(ended.active_player(), player);
    assert!(!ended.can_undo());
    assert!(
        current_turn_log(&ended)
            .actions
            .iter()
            .all(|a| a.undo.is_empty())
    );

    // Spy's payment reveals private cards without changing the active player.
    let start = load(include_str!("test_games/action_cards/spy.json"));
    let declared = checked_action(&start, Action::Playing(PlayingAction::ActionCard(7)));
    let player = declared.active_player();
    let revealed = play(
        declared,
        serde_json::from_value(serde_json::json!({
            "Response": {"Payment": [{"culture_tokens": 1}]}
        }))
        .unwrap(),
    );
    assert_eq!(revealed.active_player(), player);
    assert!(!revealed.can_undo());
    assert!(
        current_turn_log(&revealed)
            .actions
            .last()
            .unwrap()
            .undo
            .is_empty()
    );
    let restored = reload(&revealed);
    assert!(!restored.can_undo());
    assert!(try_execute_action(restored, Action::Undo, player).is_err());
}
