//! Synthetic fixed-die Routing regressions; no private/live game data.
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
fn log(g: &Game) -> String {
    data(g)["log"].to_string()
}
fn rolls(g: &Game) -> Value {
    let v = data(g)["dice_roll_outcomes"].clone();
    if v.is_null() { json!([]) } else { v }
}
fn assert_routing(g: &Game, face: u8) {
    let message = if face >= 5 {
        format!("rolls a {face} and added a hit that cannot be ignored")
    } else {
        format!("rolls a {face} (no 5 or 6)")
    };
    assert!(log(g).contains(&message), "Routing: {}", log(g));
}

// retreat.json supplies a city at C1 and an adjacent army at C2. Dice are
// popped from the BACK: three attacker rolls (1,1,5 with Infantry bonus),
// Pygmalion's 1 rerolled to 2, then the Routing die. Heavy Resistance subtracts
// three CV: 1 ordinary hit against Pygmalion, 0 against the attackers.
fn pygmalion(face: u8, heavy: bool) -> Game {
    let mut v: Value =
        serde_json::from_str(include_str!("test_games/combat/retreat.json")).unwrap();
    v["routing_casualties_from"] = json!(0);
    v["players"][0]["civilization"] = json!("India");
    v["players"][1]["civilization"] = json!("Phoenicia");
    v["players"][0]["advances"] = json!(["Farming", "Mining", "Tactics"]);
    v["players"][1]["advances"] = json!(["Farming", "Mining", "Tactics"]);
    v["players"][0]["units"] = json!([
        {"id":0,"position":"C2","unit_type":"Infantry"},
        {"id":1,"position":"C2","unit_type":"Infantry"},
        {"id":2,"position":"C2","unit_type":"Infantry"}
    ]);
    v["players"][0]["next_unit_id"] = json!(3);
    v["players"][1]["units"] = json!([
        {"id":0,"position":"C1","unit_type":{"Leader":"Pygmalion"}},
        {"id":1,"position":"C1","unit_type":"Settler"}
    ]);
    v["players"][1]["next_unit_id"] = json!(2);
    v["players"][0]["action_cards"] = json!([21]); // Routing
    v["players"][1]["action_cards"] = if heavy { json!([7]) } else { json!([]) }; // Heavy Resistance
    v["dice_roll_outcomes"] = json!([face, 2, 0, 9, 0, 0]);
    load(v)
}
fn protector(face: u8, heavy: bool) -> Game {
    let g = play(
        pygmalion(face, heavy),
        0,
        json!({"Movement":{"Move":{"units":[0,1,2],"destination":"C1","payment":{}}}}),
    );
    let g = response(g, json!({"SelectHandCards":[{"ActionCard":21}]}));
    let g = if heavy {
        response(g, json!({"SelectHandCards":[{"ActionCard":7}]}))
    } else {
        g
    };
    assert!(end(&g)["combat"]["routing_after_casualties"] == true);
    assert_eq!(
        end(&g)["attacker"]["combat_value"],
        if heavy { 5 } else { 8 }
    );
    assert_eq!(end(&g)["defender"]["combat_value"], 2);
    assert_eq!(g.active_player(), 1);
    assert!(
        request(&g).get("Payment").is_some(),
        "Protector: {}",
        request(&g)
    );
    assert_eq!(g.player(1).units.len(), 2);
    assert_eq!(rolls(&g), json!([face]), "Routing must wait for Protector");
    g
}
fn pay(g: Game) -> Game {
    response(g, json!({"Payment":[{"culture_tokens":1}]}))
}

#[test]
fn paid_protector_makes_zero_zero_then_routing_five_or_six_captures_city_and_settler() {
    for (outcome, face) in [(8, 5), (11, 6)] {
        let pending = protector(outcome, true);
        let g = pay(pending);
        assert_routing(&g, face);
        assert_eq!(rolls(&g), json!([]));
        assert!(
            g.player(1).units.iter().all(|u| u.id != 0),
            "Pygmalion must die"
        );
        assert!(
            g.player(1)
                .try_get_city(server::position::Position::from_offset("C1"))
                .is_none()
        );
        assert!(
            g.player(0)
                .try_get_city(server::position::Position::from_offset("C1"))
                .is_some()
        );
        assert!(
            g.player(1).units.iter().all(|u| u.id != 1),
            "the exposed enemy settler is captured and killed"
        );
    }
}

#[test]
fn paid_protector_routing_miss_keeps_leader_and_offers_retreat() {
    let g = pay(protector(4, true)); // index 4 is face 3
    assert_routing(&g, 3);
    assert_eq!(end(&g)["phase"], "Retreat");
    assert_eq!(request(&g)["BoolRequest"], "Do you want to retreat?");
    assert_eq!(g.player(1).units.len(), 2);
    assert!(
        g.player(1)
            .try_get_city(server::position::Position::from_offset("C1"))
            .is_some()
    );
}

#[test]
fn declining_protector_uses_ordinary_hit_without_wasting_routing_die() {
    let g = response(protector(8, true), json!({"Payment":[{}]}));
    assert_eq!(rolls(&g), json!([8]));
    assert!(!log(&g).contains("rolls a 5 and added a hit"));
    assert!(g.player(1).units.iter().all(|u| u.id != 0));
    assert!(
        g.player(0)
            .try_get_city(server::position::Position::from_offset("C1"))
            .is_some()
    );
}

#[test]
fn saved_protector_choice_and_saved_extra_casualty_are_idempotent() {
    let pending = protector(8, true);
    assert_eq!(rolls(&load(data(&pending))), json!([8]));
    let resolved = pay(load(data(&pending)));
    assert_routing(&resolved, 5);
    assert_eq!(rolls(&resolved), json!([]));
    // In a two-defender variant the Routing hit cannot auto-kill: the pending
    // *extra* casualty decision survives a save independently of Protector.
    let mut v = data(&pygmalion(8, true));
    v["players"][1]["units"]
        .as_array_mut()
        .unwrap()
        .insert(1, json!({"id":2,"position":"C1","unit_type":"Infantry"}));
    v["players"][1]["next_unit_id"] = json!(3);
    // An additional defender requires one more ordinary combat die.
    v["dice_roll_outcomes"] = json!([8, 2, 2, 0, 9, 0, 0]);
    let g = play(
        load(v),
        0,
        json!({"Movement":{"Move":{"units":[0,1,2],"destination":"C1","payment":{}}}}),
    );
    let g = response(g, json!({"SelectHandCards":[{"ActionCard":21}]}));
    let g = response(g, json!({"SelectHandCards":[{"ActionCard":7}]}));
    assert_eq!(g.active_player(), 1);
    let g = pay(g);
    assert_eq!(g.active_player(), 1);
    assert!(
        request(&g).get("SelectUnits").is_some(),
        "extra casualty: {}",
        request(&g)
    );
    assert_eq!(rolls(&g), json!([]));
    let saved = load(data(&g));
    assert_eq!(rolls(&saved), json!([]));
    let g = response(saved, json!({"SelectUnits":[0]}));
    assert!(g.player(1).units.iter().all(|u| u.id != 0));
    assert_eq!(rolls(&g), json!([]));
}

#[test]
fn both_routing_cards_compare_actual_ordinary_losses() {
    // Cards 2 and 21 both print Routing. With 0:0 after Protector they roll;
    // when the attacker loses more than the defender, neither card rolls.
    for card in [2, 21] {
        let mut v = data(&pygmalion(8, false));
        v["players"][0]["action_cards"] = json!([card]);
        let g = play(
            load(v),
            0,
            json!({"Movement":{"Move":{"units":[0,1,2],"destination":"C1","payment":{}}}}),
        );
        let g = response(g, json!({"SelectHandCards":[{"ActionCard":card}]}));
        let g = pay(g);
        assert_routing(&g, 5);

        let mut v = data(&pygmalion(8, false));
        v["players"][0]["action_cards"] = json!([card]);
        // Attacker has 3 CV (zero hits); Pygmalion rolls a 6 (one hit).
        // No Protector offer: there is no hit to cancel. Routing must skip.
        v["dice_roll_outcomes"] = json!([8, 10, 0, 0, 0]);
        let g = play(
            load(v),
            0,
            json!({"Movement":{"Move":{"units":[0,1,2],"destination":"C1","payment":{}}}}),
        );
        let g = response(g, json!({"SelectHandCards":[{"ActionCard":card}]}));
        assert_eq!(
            rolls(&g),
            json!([8]),
            "card {card} must not roll if its owner loses more"
        );
        assert!(!log(&g).contains("rolls a 5 and added a hit"));
    }
}

#[test]
fn opposing_routing_cards_both_roll_on_zero_zero_after_protector() {
    let mut v = data(&pygmalion(4, false));
    v["players"][1]["action_cards"] = json!([2]);
    // Two Routing dice remain after the three attacker rolls and the leader's
    // reroll. Both miss, so neither result masks the other player's opportunity.
    v["dice_roll_outcomes"] = json!([6, 4, 2, 0, 9, 0, 0]);
    let g = play(
        load(v),
        0,
        json!({"Movement":{"Move":{"units":[0,1,2],"destination":"C1","payment":{}}}}),
    );
    let g = response(g, json!({"SelectHandCards":[{"ActionCard":21}]}));
    let g = response(g, json!({"SelectHandCards":[{"ActionCard":2}]}));
    assert!(request(&g).get("Payment").is_some());
    assert_eq!(rolls(&g), json!([6, 4]));
    let g = pay(g);
    assert_routing(&g, 3);
    assert_routing(&g, 4);
    assert_eq!(rolls(&g), json!([]));
    assert_eq!(end(&g)["phase"], "Retreat");
}

#[test]
fn first_routing_hit_does_not_change_second_cards_ordinary_loss_comparison() {
    let mut v = data(&pygmalion(8, false));
    v["players"][1]["action_cards"] = json!([2]);
    v["dice_roll_outcomes"] = json!([8, 8, 2, 0, 9, 0, 0]);
    let g = play(
        load(v),
        0,
        json!({"Movement":{"Move":{"units":[0,1,2],"destination":"C1","payment":{}}}}),
    );
    let g = response(g, json!({"SelectHandCards":[{"ActionCard":21}]}));
    let g = response(g, json!({"SelectHandCards":[{"ActionCard":2}]}));
    let g = pay(g);
    assert_eq!(
        log(&g)
            .matches("rolls a 5 and added a hit that cannot be ignored")
            .count(),
        2
    );
    assert_eq!(rolls(&g), json!([]));
    assert_eq!(
        g.player(0).units.len(),
        2,
        "defender Routing must still hit"
    );
    assert!(g.player(1).units.iter().all(|u| u.id != 0));
}

#[test]
fn legacy_pending_combat_without_routing_flag_does_not_reinterpret_timing() {
    // Build the battle under the legacy rule, rather than stripping the flag
    // from a corrected pending event. Routing is evaluated *before* Protector.
    let mut v = data(&pygmalion(8, true));
    v["routing_casualties_from"] = json!(10000);
    let g = play(
        load(v),
        0,
        json!({"Movement":{"Move":{"units":[0,1,2],"destination":"C1","payment":{}}}}),
    );
    let pending = response(g, json!({"SelectHandCards":[{"ActionCard":21}]}));
    let pending = response(pending, json!({"SelectHandCards":[{"ActionCard":7}]}));
    assert_eq!(
        end(&pending)["combat"]["routing_after_casualties"],
        Value::Null
    );
    assert!(request(&pending).get("Payment").is_some());
    assert!(
        log(&pending).contains("Cannot do damage - all units already die"),
        "legacy Routing must skip before Protector: {}",
        log(&pending)
    );
    assert_eq!(rolls(&pending), json!([8]));
    let resolved = pay(load(data(&pending)));
    assert_eq!(
        rolls(&resolved),
        json!([8]),
        "legacy reload cannot insert a late Routing roll"
    );
    assert!(
        resolved.player(1).units.iter().any(|u| u.id == 0),
        "Protector saved the leader"
    );
    assert_eq!(end(&resolved)["phase"], "Retreat");
}

#[test]
fn solar_eclipse_awards_last_defender_routing_win_to_attacker() {
    let mut v = data(&pygmalion(8, true));
    v["permanent_effects"] = json!(["SolarEclipse"]);
    let g = play(
        load(v),
        0,
        json!({"Movement":{"Move":{"units":[0,1,2],"destination":"C1","payment":{}}}}),
    );
    let g = response(g, json!({"SelectHandCards":[{"ActionCard":21}]}));
    let g = response(g, json!({"SelectHandCards":[{"ActionCard":7}]}));
    assert!(request(&g).get("Payment").is_some());
    let g = pay(g);
    assert_routing(&g, 5);
    assert!(
        g.player(0)
            .try_get_city(server::position::Position::from_offset("C1"))
            .is_some()
    );
    assert!(
        !data(&g)["permanent_effects"]
            .to_string()
            .contains("SolarEclipse")
    );
    let a = &data(&g)["players"][0]["special_victory_points"];
    let d = &data(&g)["players"][1]["special_victory_points"];
    assert!(
        a.as_array().is_some_and(|p| p
            .iter()
            .any(|entry| entry["origin"] == json!({"Incident":41})
                && entry["points"].as_f64() == Some(1.0))),
        "attacker: {a}"
    );
    assert!(
        !d.as_array().is_some_and(|p| p
            .iter()
            .any(|entry| entry["origin"] == json!({"Incident":41}))),
        "defender: {d}"
    );
}

#[test]
fn ordinary_casualty_choice_precedes_routing_die_then_extra_choice_is_separate() {
    let mut v = data(&pygmalion(8, true));
    v["players"][1]["units"].as_array_mut().unwrap().extend([
        json!({"id":2,"position":"C1","unit_type":"Infantry"}),
        json!({"id":3,"position":"C1","unit_type":"Infantry"}),
    ]);
    v["players"][1]["next_unit_id"] = json!(4);
    // Three defender rolls total 6 CV (one hit), three attacker rolls total
    // 5 CV after Heavy Resistance (one hit). Equal ordinary losses enable Routing.
    v["dice_roll_outcomes"] = json!([8, 2, 2, 2, 9, 0, 0]);
    let g = play(
        load(v),
        0,
        json!({"Movement":{"Move":{"units":[0,1,2],"destination":"C1","payment":{}}}}),
    );
    let g = response(g, json!({"SelectHandCards":[{"ActionCard":21}]}));
    let g = response(g, json!({"SelectHandCards":[{"ActionCard":7}]}));
    // Declining Protector leaves exactly one ordinary casualty on each side.
    let g = response(g, json!({"Payment":[{}]}));
    assert_eq!(rolls(&g), json!([8]));
    assert_eq!(g.active_player(), 1);
    assert_eq!(request(&g)["SelectUnits"]["needed"]["start"], 1);
    let g = response(g, json!({"SelectUnits":[2]}));
    assert_routing(&g, 5);
    assert_eq!(rolls(&g), json!([]));
    assert_eq!(g.active_player(), 1);
    assert_eq!(request(&g)["SelectUnits"]["needed"]["start"], 1);
    assert!(g.player(1).units.iter().any(|u| u.id == 0));
    let g = response(load(data(&g)), json!({"SelectUnits":[3]}));
    assert!(g.player(1).units.iter().any(|u| u.id == 0));
    assert_eq!(end(&g)["phase"], "Retreat");
}

#[test]
fn defender_routing_checks_post_protector_losses_and_can_hit_attackers() {
    for pay_protector in [true, false] {
        let mut v = data(&pygmalion(8, false));
        v["players"][0]["action_cards"] = json!([]);
        v["players"][1]["action_cards"] = json!([21]);
        let g = play(
            load(v),
            0,
            json!({"Movement":{"Move":{"units":[0,1,2],"destination":"C1","payment":{}}}}),
        );
        let g = response(g, json!({"SelectHandCards":[{"ActionCard":21}]}));
        let g = response(
            g,
            if pay_protector {
                json!({"Payment":[{"culture_tokens":1}]})
            } else {
                json!({"Payment":[{}]})
            },
        );
        if pay_protector {
            assert_routing(&g, 5);
            assert_eq!(rolls(&g), json!([]));
            assert_eq!(g.player(0).units.len(), 2);
            assert_eq!(end(&g)["phase"], "Retreat");
        } else {
            assert_eq!(rolls(&g), json!([8]));
            assert!(g.player(0).units.len() == 3);
            assert!(g.player(1).units.iter().all(|u| u.id != 0));
        }
    }
}

#[test]
fn dido_is_offered_only_when_she_survives_routing_casualties() {
    for (routing_index, survives) in [(4, true), (8, false)] {
        let mut v = data(&pygmalion(routing_index, false));
        v["players"][1]["civilization"] = json!("Carthage");
        v["players"][1]["units"][0]["unit_type"] = json!({"Leader":"QueenDido"});
        v["players"][1]["units"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id":2,"position":"C1","unit_type":"Infantry"}));
        v["players"][1]["next_unit_id"] = json!(3);
        // Dido's +2 gives the defender 6 CV (one hit) against the attackers'
        // 8 CV (one hit): equal ordinary losses. Keep Dido for the extra hit.
        v["dice_roll_outcomes"] = json!([routing_index, 2, 2, 9, 0, 0]);
        let g = play(
            load(v),
            0,
            json!({"Movement":{"Move":{"units":[0,1,2],"destination":"C1","payment":{}}}}),
        );
        let g = response(g, json!({"SelectHandCards":[{"ActionCard":21}]}));
        assert_eq!(request(&g)["SelectUnits"]["needed"]["start"], 1);
        let g = response(g, json!({"SelectUnits":[2]}));
        assert_eq!(rolls(&g), json!([]));
        if survives {
            assert_routing(&g, 3);
            assert!(
                request(&g)["BoolRequest"]
                    .as_str()
                    .is_some_and(|s| s.starts_with("Sacrifice"))
            );
            let g = response(g, json!({"Bool":false}));
            assert_eq!(end(&g)["phase"], "Retreat");
        } else {
            assert_routing(&g, 5);
            assert!(
                g.events.is_empty(),
                "a dead Dido cannot ask to sacrifice or retreat"
            );
            assert!(g.player(1).units.iter().all(|u| u.id != 0));
        }
    }
}
