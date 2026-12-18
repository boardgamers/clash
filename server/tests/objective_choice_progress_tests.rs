//! New Goals previews use the same rules as the private hand, before gaining a card.
use serde_json::{Value, json};
use server::{
    action::{Action, try_execute_action},
    cache::Cache,
    content::advances::AdvanceGroup,
    game::{Game, GameContext},
    game_api,
    game_data::GameData,
    web_view,
};

fn play(game: Game, action: Value) -> Game {
    try_execute_action(game, serde_json::from_value::<Action>(action).unwrap(), 0).unwrap()
}

fn offered(cards: [u8; 2], action_card: u8) -> Game {
    let fresh = game_api::init(2, "objective-choice-progress".into(), Default::default());
    let construction: Vec<_> = fresh
        .cache
        .get_advance_group(AdvanceGroup::Construction)
        .advances
        .iter()
        .map(|a| a.advance)
        .collect();
    let mut data = serde_json::to_value(fresh.cloned_data()).unwrap();
    data["current_player_index"] = json!(0);
    data["objective_cards_left"] = json!(cards);
    data["players"][0]["action_cards"] = json!([action_card]);
    data["players"][0]["objective_cards"] = json!([1]);
    data["players"][1]["objective_cards"] = json!([2]);
    data["players"][0]["advances"] = json!(construction);
    data["players"][0]["resources"] = json!({"culture_tokens":5,"food":3,"ore":1,"wood":7});
    data["players"][0]["units"] = json!([
        {"id":0,"position":"A1","unit_type":"Infantry"},
        {"id":1,"position":"A1","unit_type":"Settler"}
    ]);
    let data: GameData = serde_json::from_value(data).unwrap();
    let cache = Cache::new(&data.options);
    let game = Game::from_data(data, cache, GameContext::Play);
    play(
        play(game, json!({"Playing":{"ActionCard":action_card}})),
        json!({"Response":{"Payment":[{"culture_tokens":1}]}}),
    )
}

fn decision(game: &Game) -> Value {
    web_view::view(&game_api::strip_secret(game.clone(), Some(0)), Some(0))["decision"].clone()
}

#[test]
fn new_choices_match_hand_progress_without_gaining_or_completing_them() {
    for action_card in [31, 32] {
        let game = offered([16, 26], action_card);
        let before = game.cloned_data();
        let choice = decision(&game);
        let keeps: Vec<_> = choice["options"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|o| o["exchangeRole"] == "keep")
            .collect();
        assert_eq!(choice["objectiveExchange"], true);
        assert_eq!(
            keeps[0]["card"]["objectives"][0]["progress"],
            json!([{"label":"Complete groups · lead by 1","current":1,"target":1}])
        );
        assert_eq!(keeps[0]["card"]["objectives"][0]["conditionMet"], true);
        let daring = &keeps[0]["card"]["objectives"][1];
        assert_eq!(daring["name"], "Bold");
        assert_eq!(daring["timing"], "Instant");
        assert_eq!(daring["progress"], json!([]));
        assert_eq!(
            daring["conditionMet"], false,
            "No retroactive battle achievement"
        );
        let military = &keeps[1]["card"]["objectives"][1];
        assert_eq!(
            military["progress"],
            json!([{"label":"Army units and ships","current":1,"target":12}])
        );
        for option in choice["options"].as_array().unwrap() {
            let id = option["value"]["ObjectiveCard"].as_u64().unwrap() as u8;
            let mut in_hand = game.clone();
            in_hand.players[0].objective_cards = vec![id];
            let hand = web_view::view(&in_hand, Some(0));
            assert_eq!(
                option["card"]["objectives"],
                hand["objectiveCards"][0]["objectives"]
            );
            if option["exchangeRole"] == "keep" {
                assert!(
                    option.get("owner").is_none(),
                    "Offered cards are not owned yet"
                );
            }
        }
        assert!(
            before == game.cloned_data(),
            "Viewing must not mutate rules state or RNG"
        );
        let mut tied = game.clone();
        tied.players[1].advances = tied.players[0].advances;
        let tied_choice = decision(&tied);
        let focused = &tied_choice["options"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["value"]["ObjectiveCard"] == 16)
            .unwrap()["card"]["objectives"][0];
        assert_eq!(
            focused["progress"][0]["target"], 2,
            "Live opposing research changes the target"
        );
        assert_eq!(focused["conditionMet"], false, "A tie is not a lead");

        let after = play(
            game,
            json!({"Response":{"SelectHandCards":[{"ObjectiveCard":16},{"ObjectiveCard":1}]}}),
        );
        assert_eq!(after.players[0].objective_cards, vec![16]);
        assert!(after.players[0].completed_objectives.is_empty());
        assert_eq!(after.players[0].resources.culture_tokens, 4);
        assert!(after.objective_cards_left.contains(&1));
        assert!(after.objective_cards_left.contains(&26));
    }
}

#[test]
fn offered_counters_are_live_and_choices_stay_private() {
    let mut game = offered([10, 29], 31);
    let original = decision(&game);
    let keeps: Vec<_> = original["options"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|o| o["exchangeRole"] == "keep")
        .collect();
    let storage = &keeps[0]["card"]["objectives"][0];
    assert_eq!(
        storage["progress"],
        json!([
            {"label":"Food","current":3,"target":3},
            {"label":"Ore","current":1,"target":3},
            {"label":"Wood","current":7,"target":3}
        ])
    );
    assert_eq!(storage["conditionMet"], false);
    game.players[0].resources.ore = 3;
    assert_eq!(
        decision(&game)["options"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["value"]["ObjectiveCard"] == 10)
            .unwrap()["card"]["objectives"][0]["conditionMet"],
        true
    );
    // Terror Regime has a current-state counter but is still an instant objective,
    // not an end-of-age claim (nor an event replay on drawing the card).
    let terror = &keeps[1]["card"]["objectives"][1];
    assert_eq!(terror["timing"], "Instant");
    assert_eq!(terror["progress"][0]["label"], "Angry cities");
    assert_eq!(terror["conditionMet"], false);
    for seat in [Some(1), None] {
        assert!(web_view::view(&game, seat)["decision"].is_null());
        let hidden = game_api::strip_secret(game.clone(), seat);
        assert!(web_view::view(&hidden, seat)["decision"].is_null());
        assert!(hidden.players[0].objective_cards.iter().all(|id| *id == 0));
        // Even querying the chooser's view of an opponent-filtered state cannot
        // recover offered identities or progress from the stripped request.
        assert!(
            web_view::view(&hidden, Some(0))["decision"]["options"]
                .as_array()
                .is_none_or(Vec::is_empty)
        );
    }
    let after = play(game, json!({"Response":{"SelectHandCards":[]}}));
    assert_eq!(after.players[0].objective_cards, vec![1]);
    assert!(after.players[0].completed_objectives.is_empty());
}

#[test]
fn spy_objective_options_compare_viewer_and_target_progress_and_swap_is_undoable() {
    let fresh = game_api::init(2, "spy-objective-comparison".into(), Default::default());
    let mut data = serde_json::to_value(fresh.cloned_data()).unwrap();
    data["current_player_index"] = json!(0);
    data["players"][0]["action_cards"] = json!([7]);
    data["players"][0]["objective_cards"] = json!([10]);
    data["players"][1]["objective_cards"] = json!([16, 26]);
    data["players"][0]["resources"] = json!({"culture_tokens":5,"food":3,"ore":3,"wood":3});
    data["players"][1]["resources"] = json!({"culture_tokens":1,"food":1,"ore":0,"wood":1});
    let data: GameData = serde_json::from_value(data).unwrap();
    let cache = Cache::new(&data.options);
    let game = Game::from_data(data, cache, GameContext::Play);
    let dialog = play(
        play(game, json!({"Playing":{"ActionCard":7}})),
        json!({"Response":{"Payment":[{"culture_tokens":1}]}}),
    );
    assert!(!dialog.can_undo(), "cannot undo seeing the opponent hand");

    let choice = decision(&dialog);
    let target_civ = dialog.players[1].civilization.name.clone();
    let options = choice["options"].as_array().unwrap();
    let own_card = options
        .iter()
        .find(|o| o["value"]["ObjectiveCard"] == 10)
        .unwrap();
    let opp_card = options
        .iter()
        .find(|o| o["value"]["ObjectiveCard"] == 26)
        .unwrap();
    // Both viewer's and opponent's objective cards report viewer's progress as
    // primary and the spied opponent's progress in otherProgress.
    let own_storage = &own_card["card"]["objectives"][0];
    assert_eq!(own_storage["conditionMet"], true);
    assert_eq!(
        own_storage["progress"],
        json!([
            {"label":"Food","current":3,"target":3},
            {"label":"Ore","current":3,"target":3},
            {"label":"Wood","current":3,"target":3}
        ])
    );
    assert_eq!(own_storage["otherProgress"]["civilization"], target_civ);
    assert_eq!(own_storage["otherProgress"]["conditionMet"], false);
    assert_eq!(
        own_storage["otherProgress"]["progress"],
        json!([
            {"label":"Food","current":1,"target":3},
            {"label":"Ore","current":0,"target":3},
            {"label":"Wood","current":1,"target":3}
        ])
    );
    for objective in opp_card["card"]["objectives"].as_array().unwrap() {
        assert_eq!(objective["otherProgress"]["civilization"], target_civ);
        assert!(objective["progress"].is_array());
        assert!(objective["otherProgress"]["progress"].is_array());
    }

    // Swapping an objective card is undoable back to the Spy dialog, and cannot
    // undo past the reveal boundary.
    let swapped = play(
        dialog,
        json!({"Response":{"SelectHandCards":[{"ObjectiveCard":10},{"ObjectiveCard":16}]}}),
    );
    assert!(swapped.can_undo());
    assert_eq!(swapped.players[0].objective_cards, vec![16]);
    assert_eq!(swapped.players[1].objective_cards, vec![10, 26]);

    let back = play(swapped, json!("Undo"));
    assert!(!back.can_undo(), "undo stops at the Spy swap dialog");
    assert_eq!(back.players[0].objective_cards, vec![10]);
    assert_eq!(back.players[1].objective_cards, vec![16, 26]);
    assert_eq!(decision(&back)["name"], "Spy");

    // Choosing a different card after undoing works cleanly.
    let reswapped = play(
        back,
        json!({"Response":{"SelectHandCards":[{"ObjectiveCard":10},{"ObjectiveCard":26}]}}),
    );
    assert_eq!(reswapped.players[0].objective_cards, vec![26]);
    assert_eq!(reswapped.players[1].objective_cards, vec![10, 16]);
}
