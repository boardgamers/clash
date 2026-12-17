//! Synthetic fixed-die China regressions; no production game is loaded.
use serde_json::{Value, json};
use server::{
    board_history,
    cache::Cache,
    game::{Game, GameContext},
    game_data::GameData,
};

fn load(v: Value) -> Game {
    let d: GameData = serde_json::from_value(v).unwrap();
    let cache = Cache::new(&d.options);
    Game::from_data(d, cache, GameContext::Play)
}
fn data(g: &Game) -> Value {
    serde_json::to_value(g.cloned_data()).unwrap()
}
fn play(g: Game, p: usize, a: Value) -> Game {
    board_history::execute(g, serde_json::from_value(a).unwrap(), p).unwrap()
}
fn response(g: Game, r: Value) -> Game {
    let p = g.active_player();
    play(load(data(&g)), p, json!({"Response":r}))
}
fn end(g: &Game) -> Value {
    data(g)["events"].as_array().unwrap().last().unwrap()["event_type"]["CombatRoundEnd"].clone()
}
fn request(g: &Game) -> Value {
    serde_json::to_value(&g.current_event_handler().unwrap().request).unwrap()
}
fn fixture(boundary: Value) -> Game {
    let mut v: Value =
        serde_json::from_str(include_str!("test_games/combat/retreat.json")).unwrap();
    v["china_cancellation_from"] = boundary;
    v["finalized_combat_from"] = json!(0);
    v["players"][0]["civilization"] = json!("India");
    v["players"][1]["civilization"] = json!("China");
    v["players"][0]["advances"] = json!(["Farming", "Mining", "Tactics"]);
    v["players"][1]["advances"] = json!(["Farming", "Mining", "Tactics", "Metallurgy"]);
    v["players"][0]["action_cards"] = json!([31]); // Flanking
    v["players"][1]["action_cards"] = json!([]);
    v["players"][0]["units"] = json!([
        {"id":0,"position":"C2","unit_type":"Infantry"},
        {"id":1,"position":"C2","unit_type":"Infantry"},
        {"id":2,"position":"C2","unit_type":"Infantry"},
        {"id":3,"position":"C2","unit_type":"Infantry"}
    ]);
    v["players"][0]["next_unit_id"] = json!(4);
    v["players"][1]["units"] = json!([
        {"id":0,"position":"C1","unit_type":{"Leader":"Qin"}},
        {"id":1,"position":"C1","unit_type":"Infantry"},
        {"id":2,"position":"C1","unit_type":"Cavalry"},
        {"id":3,"position":"C1","unit_type":"Cavalry"}
    ]);
    v["players"][1]["next_unit_id"] = json!(4);
    v["players"][1]["resources"] = json!({"culture_tokens":4,"wood":2,"ore":0,"gold":5});
    // Popped from back: attacker 6,6,6,3,3 (+4 Infantry) = 28;
    // defender 6,5,4,2 (+1 Infantry, +4 Cavalry) = 22.
    v["dice_roll_outcomes"] = json!([2, 7, 8, 10, 5, 5, 10, 10, 10]);
    load(v)
}
fn start(g: Game) -> Game {
    let g = play(
        g,
        0,
        json!({"Movement":{"Move":{"units":[0,1,2,3],"destination":"C1","payment":{}}}}),
    );
    let g = response(g, json!({"SelectHandCards":[{"ActionCard":31}]}));
    g
}
fn pending(boundary: Value) -> Game {
    start(fixture(boundary))
}
#[test]
fn two_paid_cancellations_convert_capped_draw_to_defender_win() {
    let g = pending(json!(0));
    assert_eq!(end(&g)["combat"]["china_raw_hit_cancellation"], true);
    assert_eq!(g.active_player(), 1);
    assert!(request(&g).get("Payment").is_some());
    let g = response(g, json!({"Payment":[{"culture_tokens":2}]}));
    assert_eq!(end(&g)["attacker"]["opponent_hit_cancels"], 1);
    assert_eq!(end(&g)["attacker"]["combat_value"], 28);
    assert!(
        request(&g).get("Payment").is_some(),
        "Fireworks must still be offered: {}",
        request(&g)
    );
    let g = response(load(data(&g)), json!({"Payment":[{"wood":1,"gold":1}]}));
    assert_eq!(end(&g)["attacker"]["opponent_hit_cancels"], 2);
    assert_eq!(end(&g)["final_result"], json!("DefenderWins"));
    assert_eq!(end(&g)["attacker"]["combat_value"], 28);
    assert_eq!(end(&g)["attacker"]["opponent_fighters"], 4);
    assert_eq!(request(&g)["SelectUnits"]["needed"]["start"], 3);
    let g = response(g, json!({"SelectUnits":[1,2,3]}));
    assert_eq!(g.player(1).units.len(), 1);
    assert!(g.player(0).units.is_empty());
}
#[test]
fn declining_either_payment_preserves_four_casualties_and_draw() {
    for first in [false, true] {
        let g = pending(json!(0));
        let g = response(
            g,
            if first {
                json!({"Payment":[{"culture_tokens":2}]})
            } else {
                json!({"Payment":[{}]})
            },
        );
        assert!(request(&g).get("Payment").is_some());
        let g = response(
            g,
            if first {
                json!({"Payment":[{}]})
            } else {
                json!({"Payment":[{"wood":1,"gold":1}]})
            },
        );
        assert!(
            data(&g)["events"].as_array().is_none_or(Vec::is_empty)
                || end(&g)["attacker"]["opponent_hit_cancels"] == 1
        );
        assert!(g.player(1).units.is_empty());
        assert!(g.player(0).units.is_empty());
    }
}
#[test]
fn legacy_battle_still_skips_both_capped_cancellations_on_json_resume() {
    let g = pending(json!(10000));
    assert!(data(&g)["events"].as_array().is_none_or(Vec::is_empty));
    assert!(load(data(&g)).player(1).units.is_empty());
}

#[test]
fn unaffordable_choices_do_not_block_affordable_ones() {
    for (culture, wood, ore, gold, first_offer, next_offer) in
        [(0, 2, 0, 5, true, false), (4, 0, 0, 0, true, false)]
    {
        let mut v = data(&fixture(json!(0)));
        v["players"][1]["resources"]["culture_tokens"] = json!(culture);
        v["players"][1]["resources"]["wood"] = json!(wood);
        v["players"][1]["resources"]["ore"] = json!(ore);
        v["players"][1]["resources"]["gold"] = json!(gold);
        let g = start(load(v));
        assert_eq!(request(&g).get("Payment").is_some(), first_offer);
        let g = response(
            g,
            if culture == 0 {
                json!({"Payment":[{"wood":1,"gold":1}]})
            } else {
                json!({"Payment":[{"culture_tokens":2}]})
            },
        );
        assert_eq!(
            data(&g)["events"]
                .as_array()
                .is_some_and(|events| !events.is_empty()),
            next_offer
        );
    }
}

#[test]
fn old_in_flight_battle_keeps_legacy_mode_even_after_boundary_is_clamped() {
    let g = play(
        fixture(json!(10000)),
        0,
        json!({"Movement":{"Move":{"units":[0,1,2,3],"destination":"C1","payment":{}}}}),
    );
    let saved = data(&g);
    assert!(saved["events"].to_string().contains("CombatRoundStart"));
    assert!(
        !saved["events"]
            .to_string()
            .contains("china_raw_hit_cancellation")
    );
    let mut branched = saved;
    branched["china_cancellation_from"] = json!(0);
    let g = response(
        load(branched),
        json!({"SelectHandCards":[{"ActionCard":31}]}),
    );
    assert!(data(&g)["events"].as_array().is_none_or(Vec::is_empty));
    assert!(g.player(1).units.is_empty());
}

#[test]
fn attacker_china_can_cancel_capped_hits_too() {
    let mut v = data(&fixture(json!(0)));
    v["players"][0]["civilization"] = json!("China");
    v["players"][0]["advances"] = json!(["Farming", "Mining", "Tactics", "Metallurgy"]);
    v["players"][1]["civilization"] = json!("India");
    v["players"][1]["units"] = v["players"][0]["units"].clone();
    for unit in v["players"][1]["units"].as_array_mut().unwrap() {
        unit["position"] = json!("C1");
    }
    v["dice_roll_outcomes"] = json!([10, 10, 10, 10, 5, 5, 10, 10, 10]);
    let g = start(load(v));
    assert_eq!(g.active_player(), 0);
    assert_eq!(end(&g)["defender"]["combat_value"], 28);
    assert!(request(&g).get("Payment").is_some());
    let g = response(g, json!({"Payment":[{"wood":1,"gold":1}]}));
    assert_eq!(g.player(0).resources.wood, 6);
    assert_eq!(g.player(0).resources.gold, 6);
}
