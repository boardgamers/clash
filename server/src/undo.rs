use crate::action::{Action, after_action};
use crate::game::Game;
use crate::log::{current_turn_log, current_turn_log_mut};
use crate::movement::execute_movement_action;
use json_patch::{PatchOperation, patch};
use serde_json::Value;

const LIVE_TRADE_PATHS: [&str; 4] = [
    "/trade_offers",
    "/trade_marks",
    "/next_trade_id",
    "/trade_asks_this_turn",
];

const IGNORE_PATHS: [&str; 41] = [
    // Immutable setup geometry must not be changed by retained undo patches.
    "/six_player_layout",
    "/board_history",
    "/calendar_knowledge",
    "/log/",
    "/log_index",
    "/early_choices",
    "/early_choice_update",
    "/action_plan",
    "/time_increments",
    "/messages",
    // A format boundary describes retained history, not reversible gameplay.
    // Once a new branch replaces old actions, undo must not restore their switch
    // point and accidentally make redo execute a newly recorded battle as legacy.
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

pub(crate) fn clean_patch(mut patch: Vec<PatchOperation>) -> Vec<PatchOperation> {
    patch.retain(|op| {
        IGNORE_PATHS
            .iter()
            .chain(&LIVE_TRADE_PATHS)
            .all(|ignore| !op.path().as_str().starts_with(ignore))
    });
    patch
}

pub(crate) fn undo(mut game: Game) -> Result<Game, String> {
    game.log_index -= 1;
    let l = &mut current_turn_log_mut(&mut game).actions;
    let Some(i) = l.iter().rposition(|a| !a.undo.is_empty()) else {
        return Err("No undoable action".to_string());
    };

    let item = l.get_mut(i).expect("should have undoable action");
    item.items.clear();
    item.log.clear();
    item.combat_stats = None;
    let mut p = std::mem::take(&mut item.undo);
    // Older persisted patches may predate the metadata exclusions. Filter them
    // before applying: an obsolete nested offer path can fail even if we were
    // to restore the current metadata afterwards.
    p.retain(|op| {
        LIVE_TRADE_PATHS
            .iter()
            .all(|path| !op.path().as_str().starts_with(path))
    });

    match &item.action {
        Action::Undo => return Err("undo action can't be undone".to_string()),
        Action::Redo => return Err("redo action can't be undone".to_string()),
        Action::StartTurn => return Err("start turn action can't be undone".to_string()),
        _ => {}
    }

    let mut v = to_serde_value(&game);

    let floor = game.undo_limit;
    patch(&mut v, &p).map_err(|e| format!("Failed to apply patch: {e}"))?;

    v["undo_limit"] = serde_json::json!(floor.max(v["undo_limit"].as_u64().unwrap_or(0) as usize));
    let mut restored = Game::from_data(
        serde_json::from_value(v).map_err(|e| format!("Failed to deserialize game: {e}"))?,
        game.cache,
        game.context,
    );
    // Live offers and marks stay outside the patch. Keep the latest choices,
    // but prune trades that restored resources or card ownership cannot supply.
    crate::team_trading::prune(&mut restored);
    Ok(restored)
}

pub(crate) fn to_serde_value(game: &Game) -> Value {
    snapshot(&game.cloned_data())
}

/// Snapshot for generating a patch, not for applying one. Both sides omit the
/// history that `clean_patch` excludes; `undo()` still needs the complete save.
pub(crate) fn diff_snapshot(game: &Game) -> Value {
    snapshot(&crate::game_data::cloned_data_without_log(game))
}

fn snapshot(data: &crate::game_data::GameData) -> Value {
    // Keep the JSON roundtrip: to_value widens f32 values differently, changing
    // the numeric representation in persisted patches.
    let s = serde_json::to_string(data).expect("game should be serializable");
    serde_json::from_str(&s).expect("game should be serializable")
}

pub fn redo(game: &mut Game, player_index: usize) -> Result<(), String> {
    let copy = current_turn_log(game).last_action(game).clone();
    if let Action::Trade(action) = &copy.action
        && !crate::team_trading::can_redo_recorded(game, action)
    {
        return Err("Trade consent changed since Undo".into());
    }
    game.log_index += 1;

    let historical = game.historical_actions;
    game.historical_actions = true;
    let a = copy.action;
    let trade = matches!(a, Action::Trade(_));
    let result = match a {
        Action::Playing(action) => action.execute(game, player_index, true),
        Action::Movement(action) => execute_movement_action(game, action, player_index),
        Action::Response(action) => action.redo(game, player_index),
        Action::Trade(action) => crate::team_trading::redo_recorded(game, &action),
        _ => Err(format!("{a:?} can't be redone")),
    };
    if result.is_ok() && !trade {
        after_action(game, player_index);
    }
    game.historical_actions = historical;
    result?;
    crate::content::action_cards::cultural_takeover::normalize_cultural_takeover(game);
    crate::objective_card::revalidate_pending_warmonger(game);
    crate::objective_card::present_current_condition_objectives(game);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{clean_patch, diff_snapshot, to_serde_value, undo};
    use crate::game_setup::{GameSetupBuilder, setup_game};
    use crate::log::{add_start_turn_action_if_needed, current_turn_log_mut};

    #[test]
    fn diff_snapshot_omits_only_history_and_preserves_legacy_patches() {
        let mut game = setup_game(
            &GameSetupBuilder::new(2)
                .seed("undo-snapshot".into())
                .build(),
        );
        add_start_turn_action_if_needed(&mut game, 0);
        let old_full = to_serde_value(&game);
        let old_diff = diff_snapshot(&game);
        let mut expected = old_full.clone();
        assert!(
            expected
                .as_object_mut()
                .expect("object")
                .remove("log")
                .is_some()
        );
        assert_eq!(old_diff, expected);
        assert_eq!(old_diff["log_index"], old_full["log_index"]);

        // The growing history contains nested undo patches. Its shape must not
        // affect the reversible-state snapshot, but full saves must retain it.
        let mut item = current_turn_log_mut(&mut game).actions[0].clone();
        item.undo = serde_json::from_value(serde_json::json!([
            {"op": "replace", "path": "/actions_left", "value": 3}
        ]))
        .expect("valid patch");
        for _ in 0..100 {
            current_turn_log_mut(&mut game).actions.push(item.clone());
        }
        assert_eq!(diff_snapshot(&game), old_diff);
        assert_ne!(to_serde_value(&game)["log"], old_full["log"]);
        game.actions_left = game.actions_left.saturating_sub(1);
        let legacy = clean_patch(json_patch::diff(&to_serde_value(&game), &old_full).0);
        let optimized = clean_patch(json_patch::diff(&diff_snapshot(&game), &old_diff).0);
        assert!(!legacy.is_empty());
        assert_eq!(optimized, legacy);
    }

    #[test]
    fn clean_patch_ignores_messages_and_immutable_layout() {
        let patch: Vec<json_patch::PatchOperation> = serde_json::from_value(serde_json::json!([
            {"op": "remove", "path": "/messages/0"},
            {"op": "replace", "path": "/messages", "value": []},
            {"op": "remove", "path": "/six_player_layout"},
            {"op": "replace", "path": "/six_player_layout", "value": "Legacy"},
            {"op": "replace", "path": "/actions_left", "value": 3}
        ]))
        .expect("valid json patch");
        let cleaned = clean_patch(patch);
        assert_eq!(cleaned.len(), 1);
        assert_eq!(cleaned[0].path().as_str(), "/actions_left");
    }

    #[test]
    fn undo_rejects_start_turn_even_with_stale_patch() {
        let mut game = setup_game(
            &GameSetupBuilder::new(2)
                .seed("start-turn-undo-guard".into())
                .build(),
        );
        add_start_turn_action_if_needed(&mut game, 0);
        game.messages.clear();
        game.log_index = 1;
        game.undo_limit = 0;
        current_turn_log_mut(&mut game).actions[0].undo =
            serde_json::from_value(serde_json::json!([
                {"op": "remove", "path": "/messages/0"}
            ]))
            .expect("valid json patch");
        let Err(err) = undo(game) else {
            panic!("StartTurn must not be undone");
        };
        assert_eq!(err, "start turn action can't be undone");
    }
}
