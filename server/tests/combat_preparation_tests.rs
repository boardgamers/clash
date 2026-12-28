use serde_json::{Value, json};
use server::{
    board_history,
    cache::Cache,
    early_choices,
    game::{Game, GameContext},
    game_data::GameData,
};

fn load(value: Value) -> Game {
    let data: GameData = serde_json::from_value(value).unwrap();
    let cache = Cache::new(&data.options);
    Game::from_data(data, cache, GameContext::Play)
}
fn data(game: &Game) -> Value {
    serde_json::to_value(game.cloned_data()).unwrap()
}
fn play(game: Game, player: usize, action: Value) -> Game {
    board_history::execute(game, serde_json::from_value(action).unwrap(), player).unwrap()
}
fn battle() -> Game {
    let mut v: Value =
        serde_json::from_str(include_str!("test_games/tactics_cards/peltasts.json")).unwrap();
    for p in [0, 1] {
        v["players"][p]["advances"]
            .as_array_mut()
            .unwrap()
            .push(json!("SteelWeapons"));
    }
    v["players"][0]["action_cards"] = json!([3, 6, 11]);
    v["players"][1]["action_cards"] = json!([4, 7, 23]);
    play(
        load(v),
        0,
        json!({"Movement":{"Move":{"units":[0,1,2],"destination":"C1","payment":{}}}}),
    )
}
fn steel(g: Game, p: usize) -> Game {
    play(g, p, json!({"Response":{"Payment":[{"ore":1}]}}))
}
fn tactics(g: Game, p: usize, card: Option<u8>) -> Game {
    let cards: Vec<_> = card
        .into_iter()
        .map(|id| json!({"ActionCard":id}))
        .collect();
    play(g, p, json!({"Response":{"SelectHandCards":cards}}))
}
fn request(g: &Game) -> Value {
    serde_json::to_value(&g.current_event_handler().unwrap().request).unwrap()
}
#[test]
fn attacker_finishes_before_defender_and_reload_keeps_hidden_card() {
    let g = battle();
    assert_eq!(g.active_player(), 0);
    assert!(request(&g).get("Payment").is_some());
    assert!(
        early_choices::offers(&g, 0)
            .iter()
            .all(|o| !o.key.ends_with("/tactics"))
    );
    let g = steel(load(data(&g)), 0);
    assert_eq!(g.active_player(), 0);
    assert!(request(&g).get("SelectHandCards").is_some());
    let g = tactics(load(data(&g)), 0, Some(3));
    assert_eq!(g.active_player(), 1);
    assert!(request(&g).get("Payment").is_some());
    assert!(!g.player(0).action_cards.contains(&3));
    let hidden = data(&server::game_api::strip_secret(g.clone(), Some(1)));
    assert_eq!(
        hidden["events"][0]["event_type"]["CombatRoundStart"]["attacker_strength"]["tactics_card"],
        json!(0)
    );
    assert!(
        !hidden["action_cards_discarded"]
            .as_array()
            .is_some_and(|cards| cards.contains(&json!(3)))
    );
    let g = steel(load(data(&g)), 1);
    assert_eq!(g.active_player(), 1);
    assert!(request(&g).get("SelectHandCards").is_some());
    let g = tactics(load(data(&g)), 1, Some(4));
    assert!(!g.player(1).action_cards.contains(&4));
}
#[test]
fn skipping_is_an_ordinary_committed_response() {
    let g = tactics(steel(battle(), 0), 0, None);
    assert_eq!(g.active_player(), 1);
    assert!(request(&g).get("Payment").is_some());
    assert!(g.player(0).action_cards.contains(&3));
    let _ = tactics(steel(g, 1), 1, None);
}
#[test]
fn combat_tactics_cannot_be_saved_as_early_choices() {
    let g = battle();
    assert!(!early_choices::can_save(&g, 0, "old/tactics", None));
}

fn fixture(name: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(format!("tests/test_games/{name}.json")).unwrap())
        .unwrap()
}
fn attack(v: Value) -> Game {
    play(
        load(v),
        0,
        json!({"Movement":{"Move":{"units":[0,1,2],"destination":"C1","payment":{}}}}),
    )
}
#[test]
fn no_steel_and_free_metallurgy_do_not_add_a_payment_step() {
    for metallurgy in [false, true] {
        let mut v = fixture("tactics_cards/peltasts");
        v["players"][1]["action_cards"] = json!([4]);
        if metallurgy {
            v["players"][0]["advances"]
                .as_array_mut()
                .unwrap()
                .extend([json!("SteelWeapons"), json!("Metallurgy")]);
        }
        let g = attack(v);
        assert_eq!(g.active_player(), 0);
        assert!(request(&g).get("SelectHandCards").is_some());
        if metallurgy {
            let round = &data(&g)["events"][0]["event_type"]["CombatRoundStart"];
            assert!(
                round["combat"]["modifiers"]
                    .as_array()
                    .unwrap()
                    .contains(&json!("SteelWeaponsAttacker"))
            );
        }
        let g = tactics(g, 0, None);
        assert_eq!(g.active_player(), 1);
        assert!(request(&g).get("SelectHandCards").is_some());
    }
}
#[test]
fn siegecraft_stays_before_attacker_card_and_defender_steel() {
    let mut v = fixture("tactics_cards/peltasts");
    v["players"][0]["advances"]
        .as_array_mut()
        .unwrap()
        .extend([json!("SteelWeapons"), json!("Siegecraft")]);
    v["players"][1]["advances"]
        .as_array_mut()
        .unwrap()
        .push(json!("SteelWeapons"));
    v["players"][1]["cities"][0]["city_pieces"] = json!({"fortress":1});
    let g = steel(attack(v), 0);
    assert_eq!(g.active_player(), 0);
    assert_eq!(request(&g)["Payment"].as_array().unwrap().len(), 2);
    let g = play(
        load(data(&g)),
        0,
        json!({"Response":{"Payment":[{"wood":2},{"ore":2}]}}),
    );
    assert_eq!(g.active_player(), 0);
    assert!(request(&g).get("SelectHandCards").is_some());
    let g = tactics(g, 0, None);
    assert_eq!(g.active_player(), 1);
    assert_eq!(request(&g)["Payment"].as_array().unwrap().len(), 1);
}
#[test]
fn naval_steel_is_not_offered_and_martyr_still_requires_sacrifice_after_both_cards() {
    let mut v = fixture("tactics_cards/martyr");
    for p in [0, 1] {
        v["players"][p]["advances"]
            .as_array_mut()
            .unwrap()
            .push(json!("SteelWeapons"));
    }
    let g = play(
        load(v),
        0,
        json!({"Movement":{"Move":{"units":[7,8],"destination":"D2","payment":{}}}}),
    );
    assert!(request(&g).get("SelectHandCards").is_some());
    let g = tactics(g, 0, Some(6));
    assert_eq!(g.active_player(), 1);
    assert!(request(&g).get("SelectHandCards").is_some());
    let g = tactics(g, 1, Some(24));
    assert_eq!(g.active_player(), 0);
    assert!(request(&g).get("SelectUnits").is_some());
    let g = play(load(data(&g)), 0, json!({"Response":{"SelectUnits":[7]}}));
    assert!(request(&g).get("SelectUnits").is_some());
    let _ = play(g, 0, json!({"Response":{"SelectUnits":[2]}}));
}
#[test]
fn own_payment_undo_redo_is_deterministic_but_committed_tactics_cannot_be_revised() {
    let start = battle();
    let paid = steel(start, 0);
    assert!(paid.can_undo());
    let before = data(&paid);
    let undone = play(paid, 0, json!("Undo"));
    assert_eq!(undone.active_player(), 0);
    assert!(request(&undone).get("Payment").is_some());
    let redone = play(undone, 0, json!("Redo"));
    for field in ["players", "events", "rng"] {
        assert_eq!(data(&redone)[field], before[field], "{field}");
    }
    let committed = tactics(redone, 0, Some(3));
    assert!(!committed.can_undo());
    let rejected = server::action::try_execute_action(
        committed,
        serde_json::from_value(json!({"Response":{"SelectHandCards":[]}})).unwrap(),
        0,
    );
    assert!(rejected.is_err());
}

#[test]
fn later_rounds_do_not_repeat_battle_start_payments() {
    let mut g = battle();
    g.dice_roll_outcomes = vec![0; 40];
    let g = tactics(steel(tactics(steel(g, 0), 0, None), 1), 1, None);
    assert!(request(&g).get("BoolRequest").is_some(), "{}", request(&g));
    let g = play(g, 0, json!({"Response":{"Bool":false}}));
    assert_eq!(g.active_player(), 0);
    assert!(request(&g).get("SelectHandCards").is_some());
    let round = &data(&g)["events"][0]["event_type"]["CombatRoundStart"];
    assert_eq!(round["combat"]["stats"]["round"], json!(2));
    assert_eq!(round["preparation"], Value::Null);
    assert_eq!(round["combat"]["modifiers"].as_array().unwrap().len(), 2);
    let g = tactics(g, 0, None);
    assert_eq!(g.active_player(), 1);
    assert!(request(&g).get("SelectHandCards").is_some());
}

// Real Negotiations (24) has the Martyr tactics half. Its cancellation listener
// is installed on BOTH combatants, including Cyrus even when he plays no card.
#[test]
fn strategist_and_attacking_martyr_have_distinct_reveal_priorities() {
    for cyrus in [0, 1] {
        let mut v = fixture("tactics_cards/peltasts");
        v["players"][cyrus]["civilization"] = json!("Persia");
        v["players"][cyrus]["units"][0]["unit_type"] = json!({"Leader":"Cyrus"});
        v["players"][0]["action_cards"] = json!([24]);
        v["players"][1]["action_cards"] = json!([6]);
        let g = tactics(attack(v), 0, Some(24));
        let g = tactics(g, 1, Some(6));
        assert_eq!(g.active_player(), cyrus);
        assert!(
            request(&g).get("BoolRequest").is_some(),
            "{:?}",
            request(&g)
        );
    }
}

#[test]
fn every_leader_and_pair_of_tactics_cards_fit_the_reserved_priority_bands() {
    let cache = Cache::new(&Default::default());
    let cards: Vec<_> = cache
        .get_action_cards()
        .iter()
        .filter_map(|c| c.tactics_card.clone())
        .collect();
    assert!(cards.iter().any(|card| card.id == 24));
    assert!(
        cache
            .get_civilizations()
            .iter()
            .any(|civ| civ.name == "Persia")
    );
    for civ in cache.get_civilizations() {
        for leader in &civ.leaders {
            let mut v = fixture("tactics_cards/peltasts");
            v["players"][0]["civilization"] = json!(civ.name);
            v["players"][0]["units"][0]["unit_type"] = json!({"Leader":leader.leader});
            let mut g = load(v);
            for attacker in &cards {
                for defender in &cards {
                    if attacker.id == defender.id {
                        continue;
                    }
                    // Production installs BOTH cards on BOTH combatants.
                    for player in [0, 1] {
                        attacker.listeners.init_with_prio_delta(&mut g, player, 100);
                        defender.listeners.init(&mut g, player);
                    }
                    for player in [0, 1] {
                        attacker.listeners.deinit(&mut g, player);
                        defender.listeners.deinit(&mut g, player);
                    }
                }
            }
        }
    }
}

#[test]
fn strategist_precedes_martyr_effects_on_first_and_later_rounds_and_resumes_old_priority() {
    for cyrus in [0, 1] {
        for round_number in [1, 2] {
            for replace in [false, true] {
                let mut v = fixture("tactics_cards/peltasts");
                v["players"][cyrus]["civilization"] = json!("Persia");
                v["players"][cyrus]["units"][0]["unit_type"] = json!({"Leader":"Cyrus"});
                v["players"][0]["action_cards"] = json!([24]);
                v["players"][1]["action_cards"] = json!([6]);
                let g = tactics(attack(v), 0, Some(24));
                let mut v = data(&g);
                if round_number == 2 {
                    let r = &mut v["events"][0]["event_type"]["CombatRoundStart"];
                    r["combat"]["stats"]["round"] = json!(2);
                    r.as_object_mut().unwrap().remove("preparation");
                    r["phase"] = json!("Default");
                    v["events"][0]["players_used"] = json!([0]);
                }
                let g = tactics(load(v), 1, Some(6));
                assert_eq!(g.active_player(), cyrus);
                assert!(request(&g).get("BoolRequest").is_some());
                let mut v = data(&g);
                let round = &v["events"][0]["event_type"]["CombatRoundStart"];
                assert_eq!(round["phase"], json!("RevealTacticsCard"));
                assert_eq!(round["attacker_strength"]["tactics_card"], json!(24));
                assert_eq!(round["defender_strength"]["tactics_card"], json!(6));
                // Old pending decisions are still consumable by Strategist,
                // not by the attacker card now occupying priority 100.
                if round_number == 2 {
                    v["events"][0]["handler"]["priority"] = json!(100);
                    v["events"][0]["last_priority_used"] = json!(100);
                }
                let g = play(load(v), cyrus, json!({"Response":{"Bool":replace}}));
                let log = data(&g)["log"].to_string();
                if replace {
                    assert!(
                        data(&g)
                            .to_string()
                            .contains("Strategist adds +2 combat value")
                    );
                }
                if replace && cyrus == 0 {
                    // Replacing Martyr disables cancellation AND sacrifice.
                    assert!(!log.contains("sacrifices"));
                    assert!(!request(&g).to_string().contains("sacrifice"));
                    assert!(
                        data(&g)
                            .to_string()
                            .contains("High Morale added 2 combat value")
                    );
                } else {
                    let v = data(&g);
                    let round = &v["events"][0]["event_type"]["CombatRoundStart"];
                    assert_eq!(round["phase"], json!("TacticsCard"));
                    assert!(round["defender_strength"]["tactics_card"].is_null());
                    if replace {
                        assert_eq!(round["defender_strength"]["extra_combat_value"], json!(2));
                    }
                    assert!(request(&g).to_string().contains("sacrifice"));
                    let before = g.player(0).units.len();
                    let g = play(g, 0, json!({"Response":{"SelectUnits":[2]}}));
                    assert_eq!(g.player(0).units.len(), before - 1);
                    assert!(request(&g).to_string().contains("sacrifice"));
                    assert_eq!(g.active_player(), 1);
                    let g = play(g, 1, json!({"Response":{"SelectUnits":[1]}}));
                    assert!(!g.player(1).units.iter().any(|u| u.id == 1));
                }
            }
        }
    }
}
