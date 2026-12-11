use serde_json::{Value, json};
use server::action::Action;
use server::cache::Cache;
use server::content::persistent_events::{EventResponse, PersistentEventRequest};
use server::game::{Game, GameContext};
use server::game_data::GameData;
use server::playing_actions::{PlayingAction, PlayingActionType};
use server::position::Position;
use server::resource_pile::ResourcePile;
use server::wonder::Wonder;
use server::{game_api, web_view};

fn growth_game(stock: ResourcePile) -> Game {
    let mut data: Value =
        serde_json::from_str(include_str!("test_games/wonders/colosseum.json")).unwrap();
    let setup =
        server::game_setup::setup_game(&server::game_setup::GameSetupBuilder::new(2).build());
    let setup = serde_json::to_value(setup.data()).unwrap();
    data["players"]
        .as_array_mut()
        .unwrap()
        .extend(setup["players"].as_array().unwrap().iter().skip(2).cloned());
    let player = &mut data["players"][0];
    player["civilization"] = json!("Aztecs");
    player["resources"] = json!(stock);
    player["units"] = json!([{"id":0,"position":"A1","unit_type":{"Leader":"Acamapichtli"}}]);
    player["next_unit_id"] = json!(1);
    player["recruited_leaders"] = json!(["Acamapichtli"]);
    player["captives"] = json!(
        (0..4)
            .map(|id| { json!({"id":id,"owner":1,"unit_type":"Infantry"}) })
            .collect::<Vec<_>>()
    );
    // Both cities otherwise qualify, so only Growth can distinguish them.
    player["cities"][1]["mood_state"] = json!("Happy");
    player["cities"][1]["activations"] = json!(0);
    data["players"][1]["held_units"] = json!({"infantry":4});
    let data: GameData = serde_json::from_value(data).unwrap();
    let cache = Cache::new(&data.options);
    Game::from_data(data, cache, GameContext::Play)
}

fn captive_payment() -> ResourcePile {
    // Colosseum costs 3 food + 4 wood + 5 ore + 5 culture.
    // Four captives replace 3 food + 4 wood + 1 ore, not the culture.
    ResourcePile::ore(4) + ResourcePile::culture_tokens(5) + ResourcePile::captives(4)
}

#[test]
fn growth_enables_and_pays_for_a_wonder_only_affordable_with_captives() {
    let stock = ResourcePile::new(2, 3, 2, 0, 4, 0, 5) + ResourcePile::captives(4);
    let game = growth_game(stock.clone());
    let actions = game.actions_left;
    assert!(
        PlayingActionType::WonderCard(Wonder::Colosseum)
            .is_available(&game, 0)
            .is_ok()
    );
    assert!(!web_view::view(&game, Some(0))["wonderCards"][0]["action"].is_null());

    let game = game_api::execute(
        game,
        Action::Playing(PlayingAction::WonderCard(Wonder::Colosseum)),
        0,
    );
    // The other happy city is unaffordable, so the leader city is auto-selected.
    assert!(matches!(
        game.current_event_handler().unwrap().request,
        PersistentEventRequest::Payment(_)
    ));
    assert_eq!(game.player(0).resources, stock);
    let payment = ResourcePile::ore(2)
        + ResourcePile::gold(2)
        + ResourcePile::culture_tokens(5)
        + ResourcePile::captives(4);
    let view = web_view::view(&game, Some(0));
    let field = &view["decision"]["fields"][0];
    if let Some(choices) = field["choices"].as_array() {
        assert!(choices.contains(&json!(payment)));
    } else {
        assert!(
            field["resources"]
                .as_array()
                .unwrap()
                .contains(&json!("captives"))
        );
    }
    let quote = web_view::query(
        &game,
        0,
        json!({"kind":"decision", "values":[], "payments":[payment]}),
    )
    .unwrap();
    let mut underpayment = payment.clone();
    underpayment.captives -= 1;
    assert!(
        web_view::query(
            &game,
            0,
            json!({"kind":"decision", "values":[], "payments":[underpayment]})
        )
        .is_err()
    );
    let paid = game_api::execute(
        game,
        serde_json::from_value(quote["action"].clone()).unwrap(),
        0,
    );
    let mut expected = stock;
    expected -= payment;
    assert_eq!(paid.player(0).resources, expected);
    assert!(paid.player(0).captives.is_empty());
    assert_eq!(paid.player(1).held_units.infantry, 0);
    assert!(
        paid.player(0)
            .get_city(Position::from_offset("A1"))
            .pieces
            .wonders
            .contains(&Wonder::Colosseum)
    );
    assert_eq!(paid.actions_left, actions - 1);
}

#[test]
fn growth_does_not_allow_captive_payment_in_another_city() {
    let stock = ResourcePile::new(3, 4, 5, 0, 0, 0, 5) + ResourcePile::captives(4);
    let game = game_api::execute(
        growth_game(stock.clone()),
        Action::Playing(PlayingAction::WonderCard(Wonder::Colosseum)),
        0,
    );
    let PersistentEventRequest::SelectPositions(request) =
        &game.current_event_handler().unwrap().request
    else {
        panic!("Both happy cities should be selectable with sufficient normal resources");
    };
    assert!(request.choices.contains(&Position::from_offset("A1")));
    assert!(request.choices.contains(&Position::from_offset("C2")));
    let game = game_api::execute(
        game,
        Action::Response(EventResponse::SelectPositions(vec![Position::from_offset(
            "C2",
        )])),
        0,
    );
    assert!(
        web_view::query(
            &game,
            0,
            json!({"kind":"decision", "values":[], "payments":[captive_payment()]})
        )
        .is_err()
    );
    let payment = ResourcePile::new(3, 4, 5, 0, 0, 0, 5);
    let quote = web_view::query(
        &game,
        0,
        json!({"kind":"decision", "values":[], "payments":[payment]}),
    )
    .unwrap();
    let paid = game_api::execute(
        game,
        serde_json::from_value(quote["action"].clone()).unwrap(),
        0,
    );
    let mut expected = stock;
    expected -= payment;
    assert_eq!(paid.player(0).resources, expected);
    assert_eq!(paid.player(0).captives.len(), 4);
    assert_eq!(paid.player(1).held_units.infantry, 4);
    assert!(
        paid.player(0)
            .get_city(Position::from_offset("C2"))
            .pieces
            .wonders
            .contains(&Wonder::Colosseum)
    );
}
