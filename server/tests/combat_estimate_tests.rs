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

#[test]
fn exact_solver_produces_exact_naval_40_20_40_and_land_and_fortress_odds() {
    // 1. Exact 1v1 Ship battle: 40% win / 20% draw / 40% loss, 0.6 expected losses each!
    let mut ship_v: Value =
        serde_json::from_str(include_str!("test_games/combat/ship_combat.json")).unwrap();
    ship_v["state"] = json!("Playing");
    ship_v["players"][0]["units"] = json!([{"id": 7, "position": "C3", "unit_type": "Ship"}]);
    ship_v["players"][1]["units"] = json!([{"id": 1, "position": "D2", "unit_type": "Ship"}]);
    ship_v["players"][0]["advances"] = json!(["Farming", "Mining", "Fishing", "Navigation"]);
    ship_v["players"][1]["advances"] = json!(["Farming", "Mining", "Fishing", "Navigation"]);
    let d: GameData = serde_json::from_value(ship_v).unwrap();
    let cache = Cache::new(&d.options);
    let ship_game = Game::from_data(d, cache, GameContext::Play);
    let ship_action = web_view::query(&ship_game, 0, json!({"kind": "movement", "units": [7]}))
        .unwrap()["destinations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["position"] == "D2" && d["attack"] == true)
        .unwrap()["action"]
        .clone();
    let ship_res = web_view::query(
        &ship_game,
        0,
        json!({"kind": "combatEstimate", "action": ship_action, "samples": 64}),
    )
    .unwrap();
    assert_eq!(ship_res["exact"], json!(true));
    assert!((ship_res["winProb"].as_f64().unwrap() - 0.4).abs() < 1e-9);
    assert!((ship_res["drawProb"].as_f64().unwrap() - 0.2).abs() < 1e-9);
    assert!((ship_res["lossProb"].as_f64().unwrap() - 0.4).abs() < 1e-9);
    assert!((ship_res["ownLossAvg"].as_f64().unwrap() - 0.6).abs() < 1e-9);
    assert!((ship_res["enemyLossAvg"].as_f64().unwrap() - 0.6).abs() < 1e-9);
    assert_eq!(
        ship_res["wins"].as_u64().unwrap()
            + ship_res["draws"].as_u64().unwrap()
            + ship_res["losses"].as_u64().unwrap(),
        64
    );

    // 2. Exact 2v1 Infantry land battle (no Steel/Fortress/exotic civ abilities) & 1v1 Fortress!
    let mut land_v: Value =
        serde_json::from_str(include_str!("test_games/combat/retreat.json")).unwrap();
    for seat in 0..2 {
        land_v["players"][seat]["civilization"] = json!("Rome");
        land_v["players"][seat]["special_advances"] = json!([]);
        land_v["players"][seat]["advances"] = json!(["Farming", "Mining", "Tactics"]);
    }
    land_v["players"][0]["units"] = json!([
        {"id": 0, "position": "C2", "unit_type": "Infantry"},
        {"id": 1, "position": "C2", "unit_type": "Infantry"}
    ]);
    land_v["players"][1]["units"] = json!([
        {"id": 0, "position": "C1", "unit_type": "Infantry"}
    ]);
    land_v["players"][1]["cities"] = json!([{"position": "C1", "mood_state": "Neutral"}]);
    let d2: GameData = serde_json::from_value(land_v.clone()).unwrap();
    let cache2 = Cache::new(&d2.options);
    let land_game = Game::from_data(d2, cache2, GameContext::Play);
    let land_action = web_view::query(&land_game, 0, json!({"kind": "movement", "units": [0, 1]}))
        .unwrap()["destinations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["position"] == "C1" && d["attack"] == true)
        .unwrap()["action"]
        .clone();
    let land_res = web_view::query(
        &land_game,
        0,
        json!({"kind": "combatEstimate", "action": land_action, "samples": 64}),
    )
    .unwrap();
    assert_eq!(land_res["exact"], json!(true));
    let wp = land_res["winProb"].as_f64().unwrap();
    assert!(
        wp > 0.95 && wp < 0.985,
        "expected ~96.9% win prob for 2v1 Infantry, got {wp}"
    );

    // 2b. Exact 2v1 Infantry against a Fortress (Round 1 +1 die, +1 cancel, Draw->DefenderWins).
    let mut fort_v = land_v.clone();
    fort_v["players"][1]["cities"] =
        json!([{"position": "C1", "mood_state": "Neutral", "city_pieces": {"fortress": 1}}]);
    let df: GameData = serde_json::from_value(fort_v).unwrap();
    let cache_f = Cache::new(&df.options);
    let fort_game = Game::from_data(df, cache_f, GameContext::Play);
    let fort_res = web_view::query(
        &fort_game,
        0,
        json!({"kind": "combatEstimate", "action": land_action, "samples": 64}),
    )
    .unwrap();
    assert_eq!(fort_res["exact"], json!(true));
    let fort_wp = fort_res["winProb"].as_f64().unwrap();
    assert!(
        fort_wp < wp - 0.15,
        "Fortress must sharply reduce 2v1 Infantry win prob ({fort_wp:.3} vs {wp:.3})"
    );

    // 3. Immediate zero-dice capture of an undefended city returns exact 100% win!
    land_v["players"][1]["units"] = json!([]);
    let d3: GameData = serde_json::from_value(land_v).unwrap();
    let cache3 = Cache::new(&d3.options);
    let empty_game = Game::from_data(d3, cache3, GameContext::Play);
    let empty_res = web_view::query(
        &empty_game,
        0,
        json!({"kind": "combatEstimate", "action": land_action, "samples": 64}),
    )
    .unwrap();
    assert_eq!(empty_res["exact"], json!(true));
    assert!((empty_res["winProb"].as_f64().unwrap() - 1.0).abs() < 1e-9);
    assert!((empty_res["ownLossAvg"].as_f64().unwrap() - 0.0).abs() < 1e-9);

    // 4. Continuing from a Retreat prompt (Round 2+) also works cleanly without panicking!
    let ret_d: GameData =
        serde_json::from_str(include_str!("test_games/combat/retreat_no.outcome.json")).unwrap();
    let ret_cache = Cache::new(&ret_d.options);
    let ret_game = Game::from_data(ret_d, ret_cache, GameContext::Play);
    let ret_res = web_view::query(
        &ret_game,
        0,
        json!({"kind": "combatEstimate", "action": {"Response": {"Bool": false}}, "samples": 64}),
    )
    .unwrap();
    assert_eq!(
        ret_res["wins"].as_u64().unwrap()
            + ret_res["draws"].as_u64().unwrap()
            + ret_res["losses"].as_u64().unwrap(),
        64
    );
}
