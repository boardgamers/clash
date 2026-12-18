//! Synthetic Immortals combat prompts and history compatibility.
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
fn response(g: Game, a: Value) -> Game {
    let p = g.active_player();
    play(load(data(&g)), p, json!({"Response": a}))
}
fn request(g: &Game) -> Value {
    serde_json::to_value(&g.current_event_handler().unwrap().request).unwrap()
}
fn fixture(role: usize, culture: u8, boundary: Value) -> Game {
    let mut v: Value =
        serde_json::from_str(include_str!("test_games/combat/retreat.json")).unwrap();
    v["immortals_payment_from"] = boundary;
    v["players"][role]["civilization"] = json!("Persia");
    v["players"][1 - role]["civilization"] = json!("India");
    v["players"][role]["advances"] = json!(["Farming", "Mining", "Tactics", "Draft"]);
    v["players"][role]["resources"]["culture_tokens"] = json!(culture);
    v["players"][role]["resources"]["gold"] = json!(7);
    v["players"][0]["action_cards"] = json!([]);
    v["players"][1]["action_cards"] = json!([]);
    v["players"][0]["units"] = json!([{"id":0,"position":"C2","unit_type":"Infantry"}]);
    v["players"][0]["next_unit_id"] = json!(1);
    v["players"][1]["units"] = json!([{"id":0,"position":"C1","unit_type":"Infantry"}]);
    v["players"][1]["next_unit_id"] = json!(1);
    load(v)
}
fn start(g: Game) -> Game {
    play(
        g,
        0,
        json!({"Movement":{"Move":{"units":[0],"destination":"C1","payment":{}}}}),
    )
}
fn advance_to_persia(g: Game) -> Game {
    let mut g = g;
    for _ in 0..10 {
        if g.active_player() == 1 && request(&g).get("Payment").is_some() {
            return g;
        }
        if data(&g)["events"][0]["event_type"]
            .get("CombatRoundEnd")
            .is_some()
        {
            return g;
        }
        if data(&g)["events"].as_array().is_none_or(Vec::is_empty) {
            return g;
        }
        let p = g.active_player();
        let r = request(&g);
        g = if r.get("SelectHandCards").is_some() {
            response(g, json!({"SelectHandCards":[]}))
        } else if r.get("Payment").is_some() {
            response(g, json!({"Payment":[{}]}))
        } else {
            panic!("unexpected request for {p}: {r}")
        };
    }
    panic!("Persia request not reached")
}
#[test]
fn no_culture_skips_immortals_for_both_roles_even_with_gold() {
    for role in [0, 1] {
        let g = start(fixture(role, 0, json!(0)));
        assert!(
            data(&g)["events"][0]["event_type"]
                .to_string()
                .contains("\"skip_empty_immortals\":true"),
            "role={role}, events={}",
            data(&g)["events"]
        );
        if role == 0 {
            assert_ne!(request(&g).get("Payment").is_some(), true);
        } else {
            let g = advance_to_persia(g);
            assert_ne!(request(&g).get("Payment").is_some(), true);
        }
    }
}
#[test]
fn culture_offers_optional_bounded_payment_and_decline() {
    for culture in [1, 4, 7] {
        let g = start(fixture(0, culture, json!(0)));
        let r = request(&g);
        assert!(r.get("Payment").is_some(), "{r}");
        let max = culture.min(4);
        assert_eq!(r["Payment"][0]["optional"], true);
        assert_eq!(
            r["Payment"][0]["cost"]["default"]["culture_tokens"],
            json!(4)
        );
        assert_eq!(
            r["Payment"][0]["cost"]["conversions"][0]["from"],
            json!([{"culture_tokens":1}])
        );
        let g = response(g, json!({"Payment":[{}]}));
        assert_eq!(g.player(0).resources.culture_tokens, culture);
        let g = start(fixture(0, culture, json!(0)));
        let g = response(g, json!({"Payment":[{"culture_tokens":max}]}));
        assert_eq!(g.player(0).resources.culture_tokens, culture - max);
        assert!(
            data(&g)
                .to_string()
                .contains(&format!("Immortals adds +{max}"))
        );
        if culture == 1 {
            assert_eq!(request(&g)["BoolRequest"], "Do you want to retreat?");
            let next = response(g, json!({"Bool":false}));
            assert_eq!(next.player(0).resources.culture_tokens, 0);
            assert!(data(&next)["log"].to_string().contains("\"round\":2"));
            assert!(data(&next)["events"].as_array().is_none_or(Vec::is_empty));
        }
    }
}
#[test]
fn old_pending_zero_prompt_remains_respondable_after_reload_and_boundary_change() {
    let g = start(fixture(0, 0, json!(10000)));
    assert!(request(&g).get("Payment").is_some());
    let mut saved = data(&g);
    assert!(
        saved["events"][0]["event_type"]["CombatRoundStart"]["combat"]
            .get("skip_empty_immortals")
            .is_none()
    );
    saved["immortals_payment_from"] = json!(0);
    let g = load(saved);
    assert!(request(&g).get("Payment").is_some());
    let g = response(g, json!({"Payment":[{}]}));
    assert_eq!(g.player(0).resources.culture_tokens, 0);
    assert_eq!(request(&g)["BoolRequest"], "Do you want to retreat?");
    let next = response(g, json!({"Bool":false}));
    assert!(
        request(&next).get("Payment").is_some(),
        "legacy second round retains the zero-culture prompt"
    );
    assert_eq!(
        data(&next)["events"][0]["event_type"]["CombatRoundStart"]["combat"]["stats"]["round"],
        2
    );
}

#[test]
fn five_culture_and_gold_are_not_valid_immortals_payments() {
    let g = start(fixture(0, 7, json!(0)));
    for payment in [json!({"culture_tokens":5}), json!({"gold":1})] {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            board_history::execute(
                load(data(&g)),
                serde_json::from_value(json!({"Response":{"Payment":[payment]}})).unwrap(),
                0,
            )
        }));
        assert!(
            result.is_err() || result.unwrap().is_err(),
            "Immortals must accept culture only, capped at four"
        );
    }
}

#[test]
fn defender_with_culture_can_pay_or_decline() {
    let g = advance_to_persia(start(fixture(1, 4, json!(0))));
    assert_eq!(g.active_player(), 1);
    assert!(request(&g).get("Payment").is_some());
    let paid = response(load(data(&g)), json!({"Payment":[{"culture_tokens":4}]}));
    assert_eq!(paid.player(1).resources.culture_tokens, 0);
    assert!(data(&paid).to_string().contains("Immortals adds +4"));
    let declined = response(g, json!({"Payment":[{}]}));
    assert_eq!(declined.player(1).resources.culture_tokens, 4);
}
