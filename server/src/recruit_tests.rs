use super::*;
use crate::action::{Action, execute_action, try_execute_action};
use crate::cache::Cache;
use crate::game::GameContext;
use crate::game_data::GameData;
use crate::playing_actions::PlayingAction;
use serde_json::{Value, json};

fn fleet() -> Game {
    let mut data: Value = serde_json::from_str(include_str!(
        "../tests/test_games/civilizations/greece/sparta_draft.json"
    ))
    .unwrap();
    let p = &mut data["players"][0];
    p["civilization"] = json!("Carthage");
    p["advances"] = json!(["Farming", "Mining", "Fishing", "Navigation"]);
    p["resources"] = json!({"food":7,"wood":7,"ore":7,"gold":7});
    p["cities"] = json!([
        {"position":"C2","mood_state":"Neutral","city_pieces":{"port":0},"port_position":"C3"}
    ]);
    p["action_cards"] = json!([]);
    p["objective_cards"] = json!([]);
    // Four colored ships and two allied pirates, split into legal three-ship
    // fleets. Replacing a pirate would pass the separate four-ships-per-space
    // check but incorrectly allow a fifth colored ship across the board.
    p["units"] = json!([
        {"id":0,"position":"C3","unit_type":"Ship"},
        {"id":1,"position":"C3","unit_type":"Ship"},
        {"id":2,"position":"C4","unit_type":"Ship"},
        {"id":3,"position":"C4","unit_type":"Ship"},
        {"id":4,"position":"C3","unit_type":"Ship","pirate":true},
        {"id":5,"position":"C4","unit_type":"Ship","pirate":true}
    ]);
    p["next_unit_id"] = json!(6);
    data["players"][3]["units"] = json!([]);
    data["players"][3]["held_units"] = json!({"ships":2});
    let data: GameData = serde_json::from_value(data).unwrap();
    let cache = Cache::new(&data.options);
    Game::from_data(data, cache, GameContext::Play)
}

fn recruit(ships: u8, replaced: &[u32]) -> Recruit {
    Recruit::new(
        &Units::new(0, 0, ships, 0, 0, None),
        Position::from_offset("C2"),
        ResourcePile::wood(ships * 2),
    )
    .with_replaced_units(replaced)
}

fn play(game: Game, r: Recruit) -> Result<Game, String> {
    try_execute_action(game, Action::Playing(PlayingAction::Recruit(r)), 0)
}

fn query(game: &Game, ships: u8, replaced: &[u32]) -> Result<Value, String> {
    crate::web_view::query(
        game,
        0,
        json!({
            "kind":"recruit", "city":"C2", "units":{"ships":ships}, "replaced":replaced
        }),
    )
}

fn assert_fleet(game: &Game, colored: usize, allied: usize) {
    let ships: Vec<_> = game
        .player(0)
        .units
        .iter()
        .filter(|u| u.is_ship())
        .collect();
    assert_eq!(ships.iter().filter(|u| !u.pirate).count(), colored);
    assert_eq!(ships.iter().filter(|u| u.pirate).count(), allied);
    assert_eq!(game.player(3).held_units.ships as usize, allied);
}

#[test]
fn allied_pirates_cannot_replace_colored_supply_in_queries_or_actions() {
    let game = fleet();
    assert_eq!(game.player(0).available_units().ships, 0);
    for (ships, replaced) in [(1, vec![4]), (1, vec![5]), (2, vec![0, 4])] {
        let r = recruit(ships, &replaced);
        assert_eq!(
            recruit_cost(
                &game,
                game.player(0),
                &r.units,
                r.city_position,
                &r.replaced_units,
                CostTrigger::NoModifiers
            )
            .unwrap_err(),
            "Invalid replacement"
        );
        assert_eq!(
            query(&game, ships, &replaced).unwrap_err(),
            "Invalid replacement"
        );
        assert_eq!(play(game.clone(), r).err().unwrap(), "Invalid replacement");
    }
    assert_fleet(&game, 4, 2);
}

#[test]
fn colored_ship_replacement_preserves_allies_supply_and_undo_redo() {
    for (ships, replaced) in [(1, vec![0]), (2, vec![0, 2])] {
        let before = fleet();
        assert!(query(&before, ships, &replaced).is_ok());
        let after = play(before.clone(), recruit(ships, &replaced)).unwrap();
        assert_fleet(&after, 4, 2);
        assert_eq!(after.player(0).available_units().ships, 0);
        assert_eq!(
            after.player(0).resources.wood,
            before.player(0).resources.wood - ships * 2
        );
        assert!(after.can_undo());
        let reloaded = Game::from_data(after.cloned_data(), after.cache.clone(), GameContext::Play);
        let undone = execute_action(reloaded, Action::Undo, 0);
        assert_eq!(
            serde_json::to_value(undone.cloned_data()).unwrap()["players"][0]["units"],
            serde_json::to_value(before.cloned_data()).unwrap()["players"][0]["units"]
        );
        assert_fleet(&undone, 4, 2);
        let redone = execute_action(undone, Action::Redo, 0);
        assert_eq!(
            serde_json::to_value(redone.cloned_data()).unwrap()["players"][0]["units"],
            serde_json::to_value(after.cloned_data()).unwrap()["players"][0]["units"]
        );
        assert_fleet(&redone, 4, 2);
    }
}

#[test]
fn allied_ships_do_not_consume_colored_supply_but_still_count_toward_port_limit() {
    let mut game = fleet();
    game.player_mut(0).units.retain(|u| u.id != 3);
    assert_eq!(game.player(0).available_units().ships, 1);
    assert!(query(&game, 1, &[]).is_ok());
    let after = play(game, recruit(1, &[])).unwrap();
    assert_fleet(&after, 4, 2);
    assert_eq!(
        after.player(0).get_units(Position::from_offset("C3")).len(),
        4
    );
    // A colored replacement in the other sea space does not make room at this port.
    assert_eq!(
        play(after, recruit(1, &[2])).err().unwrap(),
        "Carthage may have at most 4 Ships in one space"
    );
}

#[test]
fn historical_pirate_replacement_remains_replayable_but_is_not_live_permission() {
    let mut history = fleet();
    history.historical_actions = true;
    // This is the old accepted action; its recorded result must stay reproducible.
    let after = play(history, recruit(1, &[4])).unwrap();
    assert_fleet(&after, 5, 1);
    let undone = execute_action(after, Action::Undo, 0);
    // Loading a save never restores the internal historical-execution flag.
    let live = Game::from_data(
        undone.cloned_data(),
        undone.cache.clone(),
        GameContext::Play,
    );
    assert!(!live.historical_actions);
    assert_eq!(
        play(live.clone(), recruit(1, &[4])).err().unwrap(),
        "Invalid replacement"
    );
    let redone = execute_action(live, Action::Redo, 0);
    assert_fleet(&redone, 5, 1);
    assert!(!redone.historical_actions);
}
