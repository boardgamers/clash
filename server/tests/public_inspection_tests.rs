use serde_json::Value;
use server::{
    cache::Cache,
    game::{Game, GameContext},
    game_data::GameData,
};

fn fixture(name: &str) -> Game {
    let path = format!(
        "{}/tests/test_games/{name}.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let data: GameData = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let cache = Cache::new(&data.options);
    {
        let mut game = Game::from_data(data, cache, GameContext::Play);
        for name in ["Barbarians", "Pirates"] {
            if !game.players.iter().any(|p| p.civilization.name == name) {
                game.players.push(server::player::Player::new(
                    game.cache.get_civilization(name),
                    game.players.len(),
                ));
            }
        }
        game
    }
}
fn no_actions(value: &Value) {
    match value {
        Value::Object(object) => {
            for (key, value) in object {
                assert!(
                    ![
                        "action",
                        "actions",
                        "choices",
                        "actionCards",
                        "objectiveCards",
                        "wonderCards"
                    ]
                    .contains(&key.as_str()),
                    "{key}"
                );
                no_actions(value);
            }
        }
        Value::Array(values) => values.iter().for_each(no_actions),
        _ => {}
    }
}
#[test]
fn public_inspection_is_hand_identity_invariant_and_has_no_actions() {
    let mut game = fixture("advances/trade_routes");
    for player in game.players.iter_mut().filter(|p| p.is_human()) {
        player.action_cards = vec![1, 2];
        player.objective_cards = vec![16];
        player.wonder_cards = vec![server::wonder::Wonder::GreatLibrary];
    }
    let game_with_private_listeners =
        Game::from_data(game.cloned_data(), game.cache.clone(), game.context.clone());
    let before =
        server::web_view::view(&game_with_private_listeners, None)["publicInspection"].clone();
    for player in game.players.iter_mut().filter(|p| p.is_human()) {
        player.action_cards = vec![3, 4];
        player.objective_cards = vec![1];
        player.wonder_cards = vec![server::wonder::Wonder::GreatMausoleum];
    }
    let game = Game::from_data(game.cloned_data(), game.cache.clone(), game.context.clone());
    let after = server::web_view::view(&game, None)["publicInspection"].clone();
    assert_eq!(before, after);
    let stripped = server::game_api::strip_secret(game.clone(), None);
    assert_eq!(
        after,
        server::web_view::view(&stripped, None)["publicInspection"]
    );
    assert!(!after.as_array().unwrap().is_empty());
    no_actions(&after);
    for player in after.as_array().unwrap() {
        for section in [
            "collect",
            "advances",
            "cities",
            "recruit",
            "happiness",
            "move",
            "influence",
            "abilities",
        ] {
            assert!(player["sections"][section].is_array(), "{section}");
        }
        assert!(!player["sections"]["recruit"].as_array().unwrap().is_empty());
        assert!(
            !player["sections"]["influence"]
                .as_array()
                .unwrap()
                .is_empty()
        );
    }
}

#[test]
fn public_reference_is_identical_for_spectator_and_waiting_player() {
    let game = fixture("advances/trade_routes");
    let spectator = server::web_view::view(&game, None);
    for seat in 0..2 {
        let seated = server::game_api::strip_secret(game.clone(), Some(seat));
        assert_eq!(
            spectator["publicInspection"],
            server::web_view::view(&seated, Some(seat))["publicInspection"]
        );
    }
}

#[test]
fn card_dependent_abilities_are_described_without_resolving_hidden_cards() {
    for name in ["civilizations/greece/idol", "advances/bartering"] {
        let game = fixture(name);
        let before = server::web_view::view(&game, None)["publicInspection"].clone();
        let mut hidden = server::game_api::strip_secret(game, None);
        for p in hidden.players.iter_mut().filter(|p| p.is_human()) {
            p.action_cards = vec![0, 0];
            p.objective_cards = vec![0];
        }
        let after = server::web_view::view(&hidden, None)["publicInspection"].clone();
        assert_eq!(before, after, "{name}");
        assert!(
            after
                .as_array()
                .unwrap()
                .iter()
                .any(|p| !p["sections"]["abilities"].as_array().unwrap().is_empty()),
            "{name}"
        );
        no_actions(&after);
    }
}

#[test]
fn warbeasts_reference_keeps_mandatory_replacement_without_affordable_payment() {
    use server::{
        player::CostTrigger,
        recruit::recruit_cost_without_replaced,
        resource_pile::ResourcePile,
        unit::{UnitType, Units},
    };
    let game = fixture("civilizations/greece/sparta_draft");
    let mut data = serde_json::to_value(game.cloned_data()).unwrap();
    let p = &mut data["players"][0];
    p["civilization"] = "Carthage".into();
    p["available_leaders"] = serde_json::json!(["Hanno"]);
    p["advances"] = serde_json::json!(["Husbandry"]);
    p["cities"][0]["city_pieces"] = serde_json::json!({});
    p["resources"] = serde_json::json!({"food":2});
    let mut game = Game::from_data(
        serde_json::from_value(data).unwrap(),
        game.cache.clone(),
        GameContext::Play,
    );
    let city = game.player(0).cities[0].position;
    let mut units = Units::empty();
    units += &UnitType::Elephant;
    assert!(
        recruit_cost_without_replaced(
            &game,
            game.player(0),
            &units,
            city,
            CostTrigger::NoModifiers
        )
        .is_err()
    );
    let before = server::web_view::view(&game, None)["publicInspection"].clone();
    let elephant = |inspection: &Value| {
        inspection[0]["sections"]["recruit"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["name"] == "Elephant" && row["position"] == serde_json::json!(city))
            .unwrap()["payment"]
            .clone()
    };
    assert_eq!(elephant(&before), serde_json::json!({"food":1,"gold":1}));
    game.players[0].resources.gold = 1;
    let cost = recruit_cost_without_replaced(
        &game,
        game.player(0),
        &units,
        city,
        CostTrigger::NoModifiers,
    )
    .unwrap();
    let reference: ResourcePile = serde_json::from_value(elephant(&before)).unwrap();
    assert!(cost.cost.is_valid_payment(&reference));
    assert!(!cost.cost.is_valid_payment(&ResourcePile::food(2)));
    let after = server::web_view::view(&game, None)["publicInspection"].clone();
    assert_eq!(elephant(&before), elephant(&after));
    no_actions(&after);
}

#[test]
fn waiting_influence_reference_ignores_current_turn_success_and_affordability() {
    let mut game = fixture("advances/trade_routes");
    assert_eq!(game.active_player(), 0);
    game.players[1].resources.culture_tokens = 20;
    let before = server::web_view::view(&game, None)["publicInspection"].clone();
    let influence = &before[1]["sections"]["influence"];
    assert!(
        influence
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["reason"].is_null()
                && row["origins"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|origin| origin["payment"]["culture_tokens"].as_u64().unwrap_or(0) > 0)),
        "must exercise a priced, legal target: {influence}"
    );
    game.successful_cultural_influence = true;
    game.players[1].resources.culture_tokens = 0;
    let after = server::web_view::view(&game, None)["publicInspection"].clone();
    assert_eq!(influence, &after[1]["sections"]["influence"]);
    // The active subject's reference costs survive too, without relaxing execution.
    assert_eq!(
        before[0]["sections"]["influence"],
        after[0]["sections"]["influence"]
    );
    let results = server::cultural_influence::available_influence_culture(
        &game,
        0,
        &server::playing_actions::PlayingActionType::InfluenceCultureAttempt,
    );
    assert!(results.iter().any(|(_, result)| {
        result
            .as_ref()
            .err()
            .is_some_and(|reason| reason == "Cultural influence already used")
    }));
    no_actions(&after);
}

#[test]
fn public_panel_metadata_matches_public_city_state_without_action_payloads() {
    let game = fixture("base/cultural_influence_instant");
    let public = server::web_view::view(&game, None)["publicInspection"].clone();
    for data in public.as_array().unwrap() {
        let subject = data["subject"].as_u64().unwrap() as usize;
        let seated = server::web_view::view(&game, Some(subject));
        for city in data["cityDetails"].as_array().unwrap() {
            let normal = seated["cities"]
                .as_array()
                .unwrap()
                .iter()
                .find(|normal| normal["position"] == city["position"])
                .unwrap();
            for field in [
                "capacity",
                "canActivate",
                "activationMood",
                "activationCapacity",
            ] {
                assert_eq!(city[field], normal[field], "{field}");
            }
        }
        for target in data["sections"]["influence"].as_array().unwrap() {
            assert!(
                !target["structure"].is_null(),
                "map selection needs explicit public structure identity"
            );
        }
        no_actions(data);
    }
}
