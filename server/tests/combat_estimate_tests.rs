use serde_json::{Value, json};
use server::{
    cache::Cache,
    game::{Game, GameContext},
    game_api,
    game_data::GameData,
    web_view,
};

fn steel_battle(eclipse: bool) -> Game {
    let mut v: Value = serde_json::from_str(include_str!(
        "test_games/combat/direct_capture_city_metallurgy.json"
    ))
    .unwrap();
    for seat in 0..2 {
        v["players"][seat]["advances"] = json!(["Farming", "Mining", "SteelWeapons", "Tactics"]);
        v["players"][seat]["units"] = Value::Array((0..if seat == 0 { 4 } else { 3 }).map(|id| json!({
            "id": id, "position": if seat == 0 { "C2" } else { "C1" },
            "unit_type": if id == 0 { json!({"Leader":"Caesar"}) } else { json!("Infantry") }
        })).collect());
        v["players"][seat]["next_unit_id"] = json!(4);
    }
    v["asynchronous_combat_from"] = json!(0);
    v["finalized_combat_from"] = json!(0);
    v["permanent_effects"] = if eclipse {
        json!(["SolarEclipse"])
    } else {
        json!([])
    };
    let d: GameData = serde_json::from_value(v).unwrap();
    let cache = Cache::new(&d.options);
    let game = Game::from_data(d, cache, GameContext::Play);
    game_api::execute(
        game,
        serde_json::from_value(json!({"Movement":{"Move":{
            "units":[0,1,2,3], "destination":"C1", "payment":{}
        }}}))
        .unwrap(),
        0,
    )
}

#[test]
fn live_steel_choices_finish_with_and_without_solar_eclipse() {
    for eclipse in [false, true] {
        let mut game = steel_battle(eclipse);
        for seat in [0, 1] {
            assert_eq!(game.active_player(), seat);
            let before = serde_json::to_value(game.cloned_data()).unwrap();
            let paid = json!({"Response":{"Payment":[{"ore":1}]}});
            let query = |state: &Game, action: Value| {
                web_view::query(
                    state,
                    seat,
                    json!({
                        "kind":"combatEstimate", "action":action, "samples":64
                    }),
                )
                .unwrap()
            };
            let visible = game_api::strip_secret(game.clone(), Some(seat));
            assert_eq!(
                web_view::view(&visible, Some(seat))["decision"]["name"],
                "Steel Weapons"
            );
            let result = query(&visible, paid.clone());
            assert_eq!(result["samples"], 64);
            assert_eq!(
                result["wins"].as_u64().unwrap()
                    + result["draws"].as_u64().unwrap()
                    + result["losses"].as_u64().unwrap(),
                64
            );
            assert!(result["ownLosses"].as_u64().unwrap() > 0);
            assert!(result["enemyLosses"].as_u64().unwrap() > 0);
            assert_eq!(result, query(&game, paid.clone()));
            assert_eq!(result, query(&visible, paid.clone()));
            assert_ne!(
                result,
                query(&visible, json!({"Response":{"Payment":[{}]}}))
            );
            assert_eq!(serde_json::to_value(game.cloned_data()).unwrap(), before);
            game = game_api::execute(game, serde_json::from_value(paid).unwrap(), seat);
        }
    }
}
