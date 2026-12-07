use crate::action::{Action, after_action};
use crate::game::Game;
use crate::log::{current_turn_log, current_turn_log_mut};
use crate::movement::execute_movement_action;
use json_patch::{PatchOperation, patch};
use serde_json::Value;

const IGNORE_PATHS: [&str; 19] = [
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
    "/great_architect_action_cost_from",
    "/aggressor_eligibility_from",
    "/provinces_from",
    "/barbarian_movement_from",
    "/wonderful_eligibility_from",
    "/wonderful_instant_from",
    "/warmonger_eligibility_from",
    "/action_modifier_scope_from",
    "/trade_route_markets_from",
];

pub(crate) fn clean_patch(mut patch: Vec<PatchOperation>) -> Vec<PatchOperation> {
    patch.retain(|op| {
        IGNORE_PATHS
            .iter()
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
    let p = std::mem::take(&mut item.undo);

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
    Ok(Game::from_data(
        serde_json::from_value(v).map_err(|e| format!("Failed to deserialize game: {e}"))?,
        game.cache,
        game.context,
    ))
}

pub(crate) fn to_serde_value(game: &Game) -> Value {
    let s = serde_json::to_string(&game.cloned_data()).expect("game should be serializable");
    serde_json::from_str(&s).expect("game should be serializable")
}

pub fn redo(game: &mut Game, player_index: usize) -> Result<(), String> {
    let copy = current_turn_log(game).last_action(game).clone();
    game.log_index += 1;

    let historical = game.historical_actions;
    game.historical_actions = true;
    let a = copy.action;
    let result = match a {
        Action::Playing(action) => action.execute(game, player_index, true),
        Action::Movement(action) => execute_movement_action(game, action, player_index),
        Action::Response(action) => action.redo(game, player_index),
        _ => Err(format!("{a:?} can't be redone")),
    };
    if result.is_ok() {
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
    use super::{clean_patch, undo};
    use crate::game_setup::{GameSetupBuilder, setup_game};
    use crate::log::{add_start_turn_action_if_needed, current_turn_log_mut};

    #[test]
    fn clean_patch_ignores_messages_paths() {
        let patch: Vec<json_patch::PatchOperation> = serde_json::from_value(serde_json::json!([
            {"op": "remove", "path": "/messages/0"},
            {"op": "replace", "path": "/messages", "value": []},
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
