use serde_json::{Value, json};
use server::{
    action::Action,
    cache::Cache,
    game::{Game, GameContext},
    game_api,
    game_data::GameData,
    replay::{ReplayGameData, replay},
};

fn save(game: &Game) -> Value {
    serde_json::to_value(game.cloned_data()).unwrap()
}

fn load(value: Value) -> Game {
    let data: GameData = serde_json::from_value(value).unwrap();
    let cache = Cache::new(&data.options);
    Game::from_data(data, cache, GameContext::Play)
}

#[test]
fn new_games_save_routing_boundary_and_old_saves_default_to_none() {
    let game = game_api::init(2, "routing-casualties-save".into(), Default::default());
    assert_eq!(game.routing_casualties_from, Some(0));
    let mut value = save(&game);
    assert_eq!(value["routing_casualties_from"], json!(0));
    assert_eq!(load(value.clone()).routing_casualties_from, Some(0));
    value
        .as_object_mut()
        .unwrap()
        .remove("routing_casualties_from");
    assert_eq!(load(value).routing_casualties_from, None);
}

#[test]
fn replay_keeps_recorded_boundary_and_branches_missing_history_at_cursor() {
    let game = game_api::init(2, "routing-casualties-replay".into(), Default::default());
    let player = game.active_player();
    let first = game_api::execute(
        game,
        Action::Playing(server::playing_actions::PlayingAction::EndTurn),
        player,
    );
    let cursor = game_api::log_length(&first);
    let recorded = game_api::execute(
        first,
        Action::Playing(server::playing_actions::PlayingAction::EndTurn),
        1 - player,
    );
    let value = save(&recorded);
    let full = replay(
        serde_json::from_value::<ReplayGameData>(value.clone()).unwrap(),
        None,
    )
    .unwrap();
    assert_eq!(full.routing_casualties_from, Some(0));

    let mut old = value;
    old.as_object_mut()
        .unwrap()
        .remove("routing_casualties_from");
    let historical = replay(serde_json::from_value(old.clone()).unwrap(), None).unwrap();
    assert_eq!(
        historical.routing_casualties_from,
        Some(game_api::log_length(&historical) + 1)
    );
    let branch = replay(serde_json::from_value(old).unwrap(), Some(cursor)).unwrap();
    assert_eq!(branch.routing_casualties_from, Some(cursor + 1));
}

#[test]
fn undo_redo_keeps_routing_boundary_but_new_branch_clamps_it() {
    let mut game = game_api::init(2, "routing-casualties-undo".into(), Default::default());
    game.routing_casualties_from = Some(100);
    let player = game.active_player();
    let action: Action = serde_json::from_value(
        json!({"Playing":{"Advance":{"advance":"Storage","payment":{"food":2}}}}),
    )
    .unwrap();
    let paid = game_api::execute(game, action.clone(), player);
    let undone = game_api::execute(paid, Action::Undo, player);
    assert_eq!(undone.routing_casualties_from, Some(100));
    let redone = game_api::execute(undone, Action::Redo, player);
    assert_eq!(redone.routing_casualties_from, Some(100));
    let undone = game_api::execute(redone, Action::Undo, player);
    let next = game_api::log_length(&undone) + 1;
    let branch = game_api::execute(undone, action, player);
    assert_eq!(branch.routing_casualties_from, Some(next));
    let undone = game_api::execute(branch, Action::Undo, player);
    assert_eq!(undone.routing_casualties_from, Some(next));
    let redone = game_api::execute(undone, Action::Redo, player);
    assert_eq!(redone.routing_casualties_from, Some(next));
}
