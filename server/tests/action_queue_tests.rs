use server::{
    action::Action,
    action_queue, board_history,
    cache::Cache,
    content::persistent_events::{EventResponse, PersistentEventRequest, PersistentEventType},
    events::EventOrigin,
    game::{Game, GameContext},
    game_data::GameData,
    map::Terrain,
    position::Position,
    resource_pile::ResourcePile,
};
fn action(value: serde_json::Value) -> Action {
    serde_json::from_value(value).unwrap()
}
fn setup() -> Game {
    let mut data: serde_json::Value =
        serde_json::from_str(include_str!("test_games/action_cards/tech_trade.json")).unwrap();
    data["round"] = serde_json::json!(2);
    data["players"][0]["advances"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!("Irrigation"));
    let data: GameData = serde_json::from_value(data).unwrap();
    let cache = Cache::new(&data.options);
    let game = Game::from_data(data, cache, GameContext::Play);
    board_history::execute(
        game,
        action(serde_json::json!({"Playing":{"ActionCard":39}})),
        0,
    )
    .unwrap()
}
// The real Explorer setup supplies hidden blocks and card 21/22. The other
// player's pending Settler choice is a synthetic off-turn interruption.
fn explorer_off_turn(id: u8) -> Game {
    let mut value: serde_json::Value =
        serde_json::from_str(include_str!("test_games/action_cards/explorer.json")).unwrap();
    let interruption: serde_json::Value = serde_json::from_str(include_str!(
        "../../web-client/scripts/async-preview-fixture.json"
    ))
    .unwrap();
    value["players"][1]["action_cards"] = serde_json::json!([id]);
    value["events"] = interruption["events"].clone();
    value["events"][0]["player"] = serde_json::json!(0);
    value["events"][0]["handler"]["request"]["SelectPositions"]["choices"] =
        serde_json::json!(["D1"]);
    let data: GameData = serde_json::from_value(value).unwrap();
    let cache = Cache::new(&data.options);
    Game::from_data(data, cache, GameContext::Play)
}

#[test]
fn explorer_hidden_resolution_cannot_enter_or_escape_a_plan() {
    for id in [21, 22] {
        let mut game = explorer_off_turn(id);
        let (key, _) = action_queue::offer(&game, 1).expect("other player choosing settler");
        let play = action(serde_json::json!({"Playing":{"ActionCard":id}}));
        let payment = action(serde_json::json!({"Response":{"Payment":[{"culture_tokens":1}]}}));
        let prefix = vec![play, payment];
        let projected = action_queue::project(&game, 1, &prefix).unwrap();
        let request = &projected.events[0].player.handler.as_ref().unwrap().request;
        let PersistentEventRequest::SelectPositions(request) = request else {
            panic!("expected Explorer choice: {request:?}")
        };
        assert_eq!(request.description, "Choose a region to explore");
        let position = *request
            .choices
            .first()
            .expect("hidden region adjacent to city");
        let explore = Action::Response(EventResponse::SelectPositions(vec![position]));
        // Without this guard, a pending resolution holds the drawn hidden block,
        // even though unexplored_blocks has not yet shrunk.
        let unsafe_result =
            server::action::try_execute_action(projected, explore.clone(), 1).unwrap();
        assert!(
            unsafe_result
                .events
                .iter()
                .any(|e| matches!(e.event_type, PersistentEventType::ExploreResolution(_)))
        );
        let error =
            action_queue::project(&game, 1, &[prefix.clone(), vec![explore.clone()]].concat())
                .err()
                .expect("hidden exploration must be rejected");
        assert!(error.contains("exploring a hidden region"), "{error}");
        assert!(
            action_queue::save(
                &mut game,
                1,
                &key,
                [prefix.clone(), vec![explore]].concat(),
                false
            )
            .is_err()
        );
        assert!(game.action_plan.is_none());
        let skip = action(serde_json::json!({"Response":{"SelectPositions":[]}}));
        let settle = action(serde_json::json!({"Response":{"SelectPositions":["D8"]}}));
        let actions = [prefix, vec![skip, settle]].concat();
        let safe = action_queue::project(&game, 1, &actions).unwrap();
        assert!(safe.events.is_empty());
        assert_eq!(safe.map.unexplored_blocks, game.map.unexplored_blocks);
        action_queue::save(&mut game, 1, &key, actions, false).unwrap();
        game = board_history::execute(
            game,
            action(serde_json::json!({"Response":{"SelectPositions":["D1"]}})),
            0,
        )
        .unwrap();
        assert!(game.action_plan.is_none());
        assert!(
            game.player(1)
                .units
                .iter()
                .any(|u| u.unit_type == server::unit::UnitType::Settler
                    && u.position.to_string() == "D8")
        );
        assert!(!game.player(1).action_cards.contains(&id));
        assert_eq!(game.map.unexplored_blocks, safe.map.unexplored_blocks);
    }
}

#[test]
fn tech_trade_plan_is_private_and_replays_after_response() {
    let mut game = setup();
    let (key, _) = action_queue::offer(&game, 0).expect("trade recipient still choosing");
    let original = game.player(0).resources.clone();
    action_queue::save(
        &mut game,
        0,
        &key,
        vec![action(serde_json::json!({"Playing":"EndTurn"}))],
        false,
    )
    .unwrap();
    assert_eq!(game.player(0).resources, original);
    assert_eq!(game.active_player(), 1);
    assert!(
        server::game_api::strip_secret(game.clone(), Some(1))
            .action_plan
            .is_none()
    );
    assert!(
        server::game_api::strip_secret(game.clone(), Some(0))
            .action_plan
            .is_some()
    );
    // Persist/reload: execution does not require the planning player's browser.
    let data: GameData =
        serde_json::from_str(&serde_json::to_string(&game.cloned_data()).unwrap()).unwrap();
    game = Game::from_data(data, game.cache.clone(), GameContext::Play);
    game = board_history::execute(
        game,
        action(serde_json::json!({"Response":{"SelectAdvance":"Fishing"}})),
        1,
    )
    .unwrap();
    assert!(game.action_plan.is_none());
    assert!(game.events.is_empty());
    assert_eq!(game.current_player_index, 1);
}
#[test]
fn queue_rejects_wrong_player_stale_key_and_nonterminal_end_turn() {
    let mut game = setup();
    let (key, _) = action_queue::offer(&game, 0).unwrap();
    assert!(action_queue::save(&mut game, 1, &key, vec![], false).is_err());
    assert!(action_queue::save(&mut game, 0, "stale", vec![], false).is_err());
    let end = action(serde_json::json!({"Playing":"EndTurn"}));
    assert!(action_queue::save(&mut game, 0, &key, vec![end.clone(), end], false).is_err());
}
#[test]
fn waiting_and_clearing_do_not_advance_the_game() {
    let mut game = setup();
    let (key, _) = action_queue::offer(&game, 0).unwrap();
    action_queue::save(&mut game, 0, &key, vec![], true).unwrap();
    assert!(game.action_plan.as_ref().unwrap().waiting);
    assert_eq!(game.active_player(), 1);
    assert_eq!(game.current_player_index, 0);
    action_queue::save(&mut game, 0, &key, vec![], false).unwrap();
    assert!(!game.action_plan.as_ref().unwrap().waiting);
}
#[test]
fn replacement_settler_resolves_before_queued_collection() {
    let mut value: serde_json::Value = serde_json::from_str(include_str!(
        "../../web-client/scripts/async-preview-fixture.json"
    ))
    .unwrap();
    value["state"] = serde_json::json!("Playing");
    value["actions_left"] = serde_json::json!(3);
    value["players"][0]["cities"][0]["activations"] = serde_json::json!(0);
    value["players"][0]["resources"]["food"] = serde_json::json!(1);
    let data: GameData = serde_json::from_value(value).unwrap();
    let cache = Cache::new(&data.options);
    let mut game = Game::from_data(data, cache, GameContext::Play);
    let (key, _) = action_queue::offer(&game, 0).unwrap();
    let collect = action(
        serde_json::json!({"Playing":{"Collect":{"city_position":"A1","collections":[{"position":"A1","pile":{"food":1},"times":1}],"action_type":"Collect"}}}),
    );
    action_queue::save(&mut game, 0, &key, vec![collect], false).unwrap();
    assert_eq!(game.player(0).resources.food, 1);
    let units = game.player(1).units.len();
    game = board_history::execute(
        game,
        action(serde_json::json!({"Response":{"SelectPositions":["B2"]}})),
        1,
    )
    .unwrap();
    assert_eq!(game.player(1).units.len(), units + 1);
    assert_eq!(game.player(0).resources.food, 2);
    assert!(game.action_plan.is_none());
}
#[test]
fn battles_and_illegal_moves_cannot_enter_the_plan() {
    let mut game = setup();
    let (key, _) = action_queue::offer(&game, 0).unwrap();
    let enemy = game.players[1]
        .units
        .iter()
        .find(|u| u.unit_type != server::unit::UnitType::Settler)
        .unwrap()
        .position
        .to_string();
    let attack = action(serde_json::json!({"Movement":{"Move":{"units":[0],"destination":enemy}}}));
    assert!(action_queue::save(&mut game, 0, &key, vec![attack], false).is_err());
    assert!(game.action_plan.is_none());
    assert!(action_queue::save(&mut game, 0, &key, vec![Action::Undo], false).is_err());
}
#[test]
fn event_triggering_research_is_not_queued() {
    let mut game = setup();
    game.player_mut(0).incident_tokens = 1;
    let (key, _) = action_queue::offer(&game, 0).unwrap();
    let research = action(
        serde_json::json!({"Playing":{"Advance":{"advance":"Husbandry","payment":{"food":2}}}}),
    );
    let projected = action_queue::project(&game, 0, &[]).unwrap();
    assert!(server::action::try_execute_action(projected, research.clone(), 0).is_ok());
    assert!(action_queue::save(&mut game, 0, &key, vec![research], false).is_err());
    assert!(game.action_plan.is_none());
}

fn pending_incident(id: u8, third_player: bool) -> Game {
    let mut value: serde_json::Value = serde_json::from_str(include_str!(
        "test_games/incidents/great_persons/great_artist.outcome.json"
    ))
    .unwrap();
    value["events"][0]["event_type"]["Incident"]["incident_id"] = serde_json::json!(id);
    value["events"][0]["handler"]["origin"] = serde_json::json!({"Incident": id});
    value["events"][0]["handler"]["request"]["Payment"][0]["cost"]["origin"] =
        serde_json::json!({"Incident": id});
    if third_player {
        let mut extra = value["players"][1].clone();
        extra["id"] = serde_json::json!(2);
        extra["civilization"] = serde_json::json!("Egypt");
        extra["cities"] = serde_json::json!([]);
        extra["units"] = serde_json::json!([]);
        value["players"][2]["id"] = serde_json::json!(3);
        value["players"].as_array_mut().unwrap().insert(2, extra);
    }
    let data: GameData = serde_json::from_value(value).unwrap();
    let cache = Cache::new(&data.options);
    Game::from_data(data, cache, GameContext::Play)
}

#[test]
fn great_person_queue_and_wait_survive_pass_to_next_player() {
    let mut game = pending_incident(19, true);
    let (key, _) = action_queue::offer(&game, 0).unwrap();
    assert!(action_queue::offer(&game, 2).is_none());
    action_queue::save(
        &mut game,
        0,
        &key,
        vec![action(serde_json::json!({"Playing":"EndTurn"}))],
        true,
    )
    .unwrap();
    game = board_history::execute(
        game,
        action(serde_json::json!({"Response":{"Payment":[{}]}})),
        1,
    )
    .unwrap();
    assert_eq!(game.active_player(), 2);
    assert_eq!(action_queue::offer(&game, 0).unwrap().0, key);
    assert!(game.action_plan.as_ref().unwrap().waiting);
    assert_eq!(game.action_plan.as_ref().unwrap().actions.len(), 1);
    assert_eq!(game.current_player_index, 0);
    game = board_history::execute(
        game.clone(),
        action(serde_json::json!({"Response":{"Payment":[{"culture_tokens":2}]}})),
        2,
    )
    .unwrap();
    assert!(game.action_plan.is_none());
    assert_eq!(game.current_player_index, 1);
    assert!(game.player(2).action_cards.contains(&119));
}

#[test]
fn population_boom_and_migration_allow_waiting_for_settler_placement() {
    use server::content::persistent_events::{
        PersistentEventRequest, PersistentEventType, PositionRequest,
    };
    for id in [27, 28, 34, 35] {
        let mut game = pending_incident(id, false);
        let positions = game
            .player(1)
            .cities
            .iter()
            .map(|city| city.position)
            .collect();
        let event = game.events.last_mut().unwrap();
        if let PersistentEventType::Incident(info) = &mut event.event_type {
            info.selected_player = Some(1);
        }
        event.player.last_priority_used = Some(11);
        let handler = event.player.handler.as_mut().unwrap();
        handler.priority = 11;
        handler.request = PersistentEventRequest::SelectPositions(PositionRequest::new(
            positions,
            1..=1,
            "Select a city to gain 1 settler",
        ));
        let (key, label) = action_queue::offer(&game, 0).unwrap();
        assert_eq!(label, "Placing a settler");
        action_queue::save(&mut game, 0, &key, vec![], true).unwrap();
        assert!(game.action_plan.as_ref().unwrap().waiting);
        assert_eq!(game.active_player(), 1);
        action_queue::save(
            &mut game,
            0,
            &key,
            vec![action(serde_json::json!({"Playing":"EndTurn"}))],
            false,
        )
        .unwrap();
        let count = game.player(1).units.len();
        let position = game.player(1).cities[0].position.to_string();
        game = board_history::execute(
            game.clone(),
            action(serde_json::json!({"Response":{"SelectPositions":[position]}})),
            1,
        )
        .unwrap();
        assert_eq!(game.player(1).units.len(), count + 1);
        assert!(game.action_plan.is_none());
        assert_eq!(game.current_player_index, 1);
    }
}

#[test]
fn great_diplomat_partner_choice_keeps_the_queue() {
    let mut game = pending_incident(57, true);
    let (key, _) = action_queue::offer(&game, 0).unwrap();
    action_queue::save(
        &mut game,
        0,
        &key,
        vec![action(serde_json::json!({"Playing":"EndTurn"}))],
        false,
    )
    .unwrap();
    game = board_history::execute(
        game,
        action(serde_json::json!({"Response":{"Payment":[{"culture_tokens":2}]}})),
        1,
    )
    .unwrap();
    assert_eq!(game.active_player(), 1);
    assert_eq!(action_queue::offer(&game, 0).unwrap().0, key);
    assert_eq!(game.action_plan.as_ref().unwrap().actions.len(), 1);
    game = board_history::execute(
        game,
        action(serde_json::json!({"Response":{"SelectPlayer":0}})),
        1,
    )
    .unwrap();
    assert!(game.action_plan.is_none());
    assert_eq!(game.current_player_index, 1);
    assert!(!game.permanent_effects.is_empty());
}

#[test]
fn declining_a_great_person_during_research_opens_planning() {
    let data: GameData = serde_json::from_str(include_str!(
        "test_games/incidents/great_persons/great_engineer.json"
    ))
    .unwrap();
    let cache = Cache::new(&data.options);
    let game = Game::from_data(data, cache, GameContext::Play);
    let game = board_history::execute(
        game,
        action(serde_json::json!({"Playing":{"Advance":{
            "advance":"Storage", "payment":{"food":2}
        }}})),
        0,
    )
    .unwrap();
    assert!(action_queue::offer(&game, 0).is_none());
    let game = board_history::execute(
        game,
        action(serde_json::json!({"Response":{"Payment":[{}]}})),
        0,
    )
    .unwrap();
    assert_eq!(game.active_player(), 1);
    assert!(action_queue::offer(&game, 0).is_some());
}

fn era_of_stability_game(third_player: bool) -> Game {
    let mut value: serde_json::Value = serde_json::from_str(include_str!(
        "test_games/incidents/trade/era_of_stability.json"
    ))
    .unwrap();
    if third_player {
        let mut extra = value["players"][1].clone();
        extra["id"] = serde_json::json!(2);
        extra["civilization"] = serde_json::json!("Egypt");
        extra["cities"] = serde_json::json!([
            {"position": "B3", "mood_state": "Happy", "city_pieces": {"temple": 2}}
        ]);
        extra["units"] = serde_json::json!([]);
        value["players"][2]["id"] = serde_json::json!(3);
        value["players"].as_array_mut().unwrap().insert(2, extra);
    }
    let data: GameData = serde_json::from_value(value).unwrap();
    let cache = Cache::new(&data.options);
    Game::from_data(data, cache, GameContext::Play)
}

fn trigger_era_of_stability(game: Game) -> Game {
    board_history::execute(
        game,
        action(serde_json::json!({"Playing":{"Advance":{
            "advance":"Storage", "payment":{"gold":2}
        }}})),
        0,
    )
    .unwrap()
}

fn token_reward(game: Game, player: usize, reward: ResourcePile) -> Game {
    board_history::execute(
        game,
        Action::Response(EventResponse::ResourceReward(reward)),
        player,
    )
    .unwrap()
}

fn pending_era_of_stability(third_player: bool) -> Game {
    // Exercise the real incident listeners, including the turn owner's reward,
    // rather than manufacturing a ResourceReward handler for incident 47.
    let game = trigger_era_of_stability(era_of_stability_game(third_player));
    assert_eq!(game.active_player(), 0);
    assert!(action_queue::offer(&game, 0).is_none());
    let game = token_reward(game, 0, ResourcePile::culture_tokens(1));
    assert_eq!(game.active_player(), 1);
    assert_eq!(game.events.len(), 1);
    game
}

fn collect_at_a1() -> Action {
    action(serde_json::json!({"Playing":{"Collect":{
        "city_position":"A1",
        "collections":[{"position":"A1","pile":{"food":1},"times":1}],
        "action_type":"Collect"
    }}}))
}

fn end_turn() -> Action {
    action(serde_json::json!({"Playing":"EndTurn"}))
}

#[test]
fn era_of_stability_off_turn_reward_only_after_exhausted_land_and_own_choice() {
    let mut game = era_of_stability_game(false);
    // The original fixture has only one eligible land tile (auto-resolved).
    // Add a second so the actual exhausted-land choice must be answered.
    game.map
        .tiles
        .insert(Position::from_offset("A2"), Terrain::Fertile);
    let game = trigger_era_of_stability(game);
    let handler = game.current_event_handler().unwrap();
    assert!(matches!(
        handler.request,
        PersistentEventRequest::SelectPositions(_)
    ));
    assert_eq!(handler.origin, EventOrigin::Incident(47));
    assert!(handler.priority > 0);
    assert!(action_queue::offer(&game, 0).is_none());
    // Even if it were another player's exhausted-land choice, it is not safe
    // to project past a map-changing base effect.
    let mut off_turn = game.clone();
    off_turn.events[0].player.index = 1;
    assert!(action_queue::offer(&off_turn, 0).is_none());

    let game = board_history::execute(
        game,
        Action::Response(EventResponse::SelectPositions(vec![Position::from_offset(
            "A2",
        )])),
        0,
    )
    .unwrap();
    assert!(matches!(
        game.map.get(Position::from_offset("A2")),
        Some(Terrain::Exhausted(_))
    ));
    assert_eq!(game.active_player(), 0);
    assert!(matches!(
        game.current_event_handler().unwrap().request,
        PersistentEventRequest::ResourceReward(_)
    ));
    assert!(action_queue::offer(&game, 0).is_none());
    assert!(action_queue::project(&game, 0, &[]).is_err());

    let game = token_reward(game, 0, ResourcePile::culture_tokens(1));
    let (_, label) = action_queue::offer(&game, 0).expect("another player's Era reward");
    assert_eq!(label, "Choose resources");
    assert_eq!(game.current_event_handler().unwrap().priority, 0);
    assert!(action_queue::offer(&game, 1).is_none());
    assert!(action_queue::offer(&game, 2).is_none());
    let projected = action_queue::project(&game, 0, &[collect_at_a1()]).unwrap();
    assert_eq!(
        projected.player(0).resources.food,
        game.player(0).resources.food + 1
    );
    assert!(projected.events.is_empty());
    assert_eq!(
        game.events.len(),
        1,
        "the authoritative incident stays pending"
    );
}

#[test]
fn era_of_stability_queue_keeps_narrow_incident_and_game_guards() {
    let game = pending_era_of_stability(false);
    assert!(action_queue::offer(&game, 0).is_some());
    let value = serde_json::to_value(game.cloned_data()).unwrap();
    // Each variant retains an off-turn reward but breaks one required guard.
    for (pointer, replacement) in [
        (
            "/events/0/event_type/Incident/incident_id",
            serde_json::json!(54),
        ),
        (
            "/events/0/event_type/Incident/active_player",
            serde_json::json!(1),
        ),
        (
            "/events/0/handler/origin",
            serde_json::json!({"Incident": 54}),
        ),
        (
            "/events/0/handler/origin",
            serde_json::json!({"Advance": "Nationalism"}),
        ),
        ("/events/0/handler/priority", serde_json::json!(1)),
        ("/events/0/handler/priority", serde_json::json!(10)),
        (
            "/events/0/event_type",
            serde_json::json!({"CityActivationMoodDecreased":"C1"}),
        ),
        ("/round", serde_json::json!(4)),
    ] {
        let mut changed = value.clone();
        *changed.pointer_mut(pointer).unwrap() = replacement;
        let data: GameData = serde_json::from_value(changed).unwrap();
        let changed = Game::from_data(data, game.cache.clone(), GameContext::Play);
        assert!(
            action_queue::offer(&changed, 0).is_none(),
            "guard: {pointer}"
        );
    }
    for field in ["consumed", "replaced_by_sacrifice", "selected_player"] {
        let mut changed = value.clone();
        changed["events"][0]["event_type"]["Incident"][field] = if field == "selected_player" {
            serde_json::json!(1)
        } else {
            serde_json::json!(true)
        };
        let data: GameData = serde_json::from_value(changed).unwrap();
        let changed = Game::from_data(data, game.cache.clone(), GameContext::Play);
        assert!(action_queue::offer(&changed, 0).is_none(), "guard: {field}");
    }
    let mut nested = game.clone();
    nested.events.push(nested.events[0].clone());
    assert!(action_queue::offer(&nested, 0).is_none());
    let mut drafting = game;
    drafting.civilization_draft = Some(
        serde_json::from_value(serde_json::json!({
            "offers":[], "choices":[], "ready":[], "random_map":false
        }))
        .unwrap(),
    );
    assert!(action_queue::offer(&drafting, 0).is_none());
}

#[test]
fn other_incident_rewards_do_not_open_queue_but_pestilence_myths_and_mood_do() {
    let game = pending_era_of_stability(false);
    // Cross-player and non-reward incidents must still fail closed even at priority 0.
    for id in [1, 26, 40, 42, 43, 48] {
        let mut other = game.clone();
        if let PersistentEventType::Incident(i) = &mut other.events[0].event_type {
            i.incident_id = id;
        }
        let handler = other.events[0].player.handler.as_mut().unwrap();
        handler.origin = EventOrigin::Incident(id);
        if let PersistentEventRequest::ResourceReward(r) = &mut handler.request {
            r.reward.payment_options.origin = EventOrigin::Incident(id);
        }
        assert!(action_queue::offer(&other, 0).is_none(), "incident {id}");
    }
    // Real off-turn Myths payment for Pestilence opens planning for the turn owner,
    // survives declining Myths into mood loss, and replays once resolved.
    let data: GameData = serde_json::from_str(include_str!(
        "test_games/incidents/famine/pestilence.outcome2.json"
    ))
    .unwrap();
    let cache = Cache::new(&data.options);
    let mut game = Game::from_data(data, cache, GameContext::Play);
    assert_eq!(game.current_player_index, 0);
    assert_eq!(game.active_player(), 1);
    assert!(matches!(
        game.current_event_handler().unwrap().request,
        PersistentEventRequest::Payment(_)
    ));
    let (key, label) = action_queue::offer(&game, 0).expect("off-turn Pestilence opens queue");
    assert_eq!(label, "Pestilence");
    assert_eq!(
        action_queue::offer(&server::game_api::strip_secret(game.clone(), Some(0)), 0).unwrap(),
        (key.clone(), label)
    );
    action_queue::save(&mut game, 0, &key, vec![end_turn()], true).unwrap();
    // Opponent declines Myths -> moves to Pestilence mood loss (priority 9), preserving the plan.
    game = board_history::execute(
        game,
        action(serde_json::json!({"Response":{"Payment":[{}]}})),
        1,
    )
    .unwrap();
    assert_eq!(game.active_player(), 1);
    assert_eq!(action_queue::offer(&game, 0).unwrap().0, key);
    let PersistentEventRequest::SelectPositions(req) =
        &game.current_event_handler().unwrap().request
    else {
        panic!("expected Pestilence mood loss");
    };
    let city = req.choices[0];
    game = board_history::execute(
        game,
        Action::Response(EventResponse::SelectPositions(vec![city])),
        1,
    )
    .unwrap();
    assert!(game.events.is_empty());
    assert!(game.action_plan.is_none());
    assert_eq!(game.current_player_index, 1);
}

#[test]
fn era_of_stability_queue_and_wait_survive_all_recipients_then_replay() {
    let mut game = pending_era_of_stability(true);
    let (key, _) = action_queue::offer(&game, 0).unwrap();
    let before = game.player(0).resources.clone();
    let actions_left = game.actions_left;
    let actions = vec![collect_at_a1(), end_turn()];
    action_queue::save(&mut game, 0, &key, actions.clone(), true).unwrap();
    let saved = game.action_plan.clone();
    assert_eq!(game.player(0).resources, before);
    assert_eq!(game.actions_left, actions_left);
    assert!(
        server::game_api::strip_secret(game.clone(), Some(1))
            .action_plan
            .is_none()
    );

    let reward_before = game.player(1).resources.culture_tokens;
    game = token_reward(game, 1, ResourcePile::culture_tokens(1));
    assert_eq!(game.player(1).resources.culture_tokens, reward_before + 1);
    assert_eq!(game.active_player(), 2);
    assert_eq!(game.current_player_index, 0);
    assert_eq!(game.events.len(), 1);
    assert_eq!(
        game.action_plan, saved,
        "handoff must not replay or reset Wait"
    );
    assert_eq!(action_queue::offer(&game, 0).unwrap().0, key);
    assert_eq!(game.player(0).resources, before);
    assert_eq!(game.actions_left, actions_left);
    assert!(action_queue::offer(&game, 1).is_none());
    assert!(action_queue::offer(&game, 2).is_none());

    // Reload during the second recipient's choice: server replay must not
    // depend on the planning player being connected.
    let data = serde_json::from_str(&serde_json::to_string(&game.cloned_data()).unwrap()).unwrap();
    game = Game::from_data(data, game.cache.clone(), GameContext::Play);
    assert_eq!(game.action_plan, saved);
    assert_eq!(action_queue::offer(&game, 0).unwrap().0, key);
    let reward_before = game.player(2).resources.mood_tokens;
    game = token_reward(game, 2, ResourcePile::mood_tokens(1));
    assert_eq!(game.player(2).resources.mood_tokens, reward_before + 1);
    assert_eq!(game.player(0).resources.food, before.food + 1);
    assert_eq!(
        game.current_player_index, 1,
        "End turn replays only after all rewards"
    );
    assert!(game.events.is_empty());
    assert!(game.action_plan.is_none());
}

#[test]
fn era_of_stability_wait_only_survives_handoff_without_ending_turn() {
    let mut game = pending_era_of_stability(true);
    let (key, _) = action_queue::offer(&game, 0).unwrap();
    let before = game.player(0).resources.clone();
    let actions_left = game.actions_left;
    action_queue::save(&mut game, 0, &key, vec![], true).unwrap();
    game = token_reward(game, 1, ResourcePile::mood_tokens(1));
    assert_eq!(action_queue::offer(&game, 0).unwrap().0, key);
    assert!(game.action_plan.as_ref().unwrap().waiting);
    assert!(game.action_plan.as_ref().unwrap().actions.is_empty());
    game = token_reward(game, 2, ResourcePile::culture_tokens(1));
    assert!(game.events.is_empty());
    assert!(game.action_plan.is_none());
    assert_eq!(game.current_player_index, 0);
    assert_eq!(game.actions_left, actions_left);
    assert_eq!(game.player(0).resources, before);
}

#[test]
fn era_of_stability_end_turn_is_terminal_and_queued_collection_can_be_undone() {
    let mut game = pending_era_of_stability(false);
    let (key, _) = action_queue::offer(&game, 0).unwrap();
    assert!(
        action_queue::save(&mut game, 0, &key, vec![end_turn(), collect_at_a1()], false).is_err()
    );
    action_queue::save(&mut game, 0, &key, vec![collect_at_a1(), end_turn()], false).unwrap();
    let before = game.player(0).resources.clone();
    let actions_left = game.actions_left;
    // The UI's queued Undo replaces the plan, not the authoritative history.
    game = board_history::execute(
        game,
        Action::QueueMoves {
            key: key.clone(),
            actions: vec![collect_at_a1()],
            waiting: false,
        },
        0,
    )
    .unwrap();
    assert_eq!(game.active_player(), 1);
    assert_eq!(game.player(0).resources, before);
    game = token_reward(game, 1, ResourcePile::mood_tokens(1));
    assert_eq!(game.current_player_index, 0);
    assert_eq!(game.actions_left, actions_left - 1);
    assert_eq!(game.player(0).resources.food, before.food + 1);
    assert!(game.events.is_empty());
    assert!(game.action_plan.is_none());
    assert!(game.can_undo());
    game = board_history::execute(game, Action::Undo, 0).unwrap();
    assert_eq!(game.player(0).resources, before);
    assert_eq!(game.actions_left, actions_left);
    assert!(
        game.events.is_empty(),
        "undo collection must not reopen the incident"
    );
    assert!(
        game.action_plan.is_none(),
        "undo must not immediately replay collection"
    );
}

#[test]
fn era_of_stability_revalidates_after_last_reward_and_retains_failed_suffix() {
    let mut game = pending_era_of_stability(true);
    let (key, _) = action_queue::offer(&game, 0).unwrap();
    let actions = vec![collect_at_a1(), end_turn()];
    action_queue::save(&mut game, 0, &key, actions.clone(), false).unwrap();
    game = token_reward(game, 1, ResourcePile::culture_tokens(1));
    assert!(game.action_plan.as_ref().unwrap().error.is_none());
    // Simulate an authoritative change since planning. Replay must validate
    // the real board again rather than trust a previously valid projection.
    game.actions_left = 0;
    let before = game.player(0).resources.clone();
    game = token_reward(game, 2, ResourcePile::mood_tokens(1));
    assert!(game.events.is_empty());
    assert_eq!(
        game.current_player_index, 0,
        "failed collection must not run End turn"
    );
    assert_eq!(game.player(0).resources, before);
    let plan = game.action_plan.as_ref().unwrap();
    assert_eq!(plan.key, key);
    assert_eq!(plan.actions, actions);
    assert!(plan.error.is_some());
    assert!(action_queue::offer(&game, 0).is_none());
    action_queue::save(&mut game, 0, &key, vec![], false).unwrap();
    assert!(game.action_plan.is_none());
}

#[test]
fn normal_round_research_generates_pirate_raid_and_replays_queued_turn() {
    // Only the starting board and deterministic incident deck are arranged here:
    // no pending event, handler, or incident state is imported from an outcome.
    let mut value: serde_json::Value =
        serde_json::from_str(include_str!("test_games/base/construct_port.json")).unwrap();
    value["players"][1]["cities"][0]["position"] = serde_json::json!("B2");
    for unit in value["players"][1]["units"].as_array_mut().unwrap() {
        unit["position"] = serde_json::json!("B2");
    }
    value["incidents_left"] = serde_json::json!([54]);
    let data: GameData = serde_json::from_value(value).unwrap();
    let cache = Cache::new(&data.options);
    let mut game = Game::from_data(data, cache, GameContext::Play);
    assert!(game.events.is_empty());
    game = board_history::execute(
        game,
        action(serde_json::json!({"Playing":{"Advance":{
            "advance":"Storage", "payment":{"gold":2}
        }}})),
        0,
    )
    .unwrap();
    assert_eq!(game.events.len(), 1);
    assert!(matches!(&game.events[0].event_type,
        PersistentEventType::Incident(i) if i.incident_id == 54));
    for position in ["A2", "C3"] {
        let PersistentEventRequest::SelectPositions(request) =
            &game.current_event_handler().unwrap().request
        else {
            panic!("engine must request pirate placement");
        };
        assert!(request.choices.contains(&Position::from_offset(position)));
        game = board_history::execute(
            game,
            action(serde_json::json!({"Response":{"SelectPositions":[position]}})),
            0,
        )
        .unwrap();
    }
    assert_eq!(game.player(3).units.len(), 2);
    assert_eq!(game.events.len(), 1);
    if game.active_player() == 0 {
        game = pirate_bribe(game, 0);
    }
    assert_eq!(
        game.active_player(),
        1,
        "player 1 must be asked to bribe pirates"
    );
    let handler = game.current_event_handler().unwrap();
    assert_eq!(handler.origin, EventOrigin::Incident(54));
    assert_eq!(handler.priority, 102);
    let PersistentEventRequest::Payment(requests) = &handler.request else {
        panic!("engine must request player 1's bribe");
    };
    assert_eq!(requests.len(), 1);
    assert!(!requests[0].optional);
    assert_eq!(
        requests[0].name,
        "Pay 1 Resource or token to bribe the pirates"
    );
    let (key, label) = action_queue::offer(&game, 0).expect("normal-round pirate queue");
    assert_eq!(label, "Pirate raid");
    let stripped = server::game_api::strip_secret(game.clone(), Some(0));
    assert_eq!(
        action_queue::offer(&stripped, 0).unwrap(),
        (key.clone(), label)
    );
    let food = game.player(0).resources.food;
    action_queue::save(&mut game, 0, &key, vec![collect_at_a1(), end_turn()], true).unwrap();
    assert_eq!(game.player(0).resources.food, food);
    game = pirate_bribe(game, 1);
    assert!(game.events.is_empty());
    assert!(game.action_plan.is_none());
    assert_eq!(game.player(0).resources.food, food + 1);
    assert_eq!(game.current_player_index, 1);
}

fn pirate_raid_game(third_payer: bool) -> Game {
    // This is a real, already placed pirate raid with its first bribe pending.
    // The stock fixture is inside a status FreeAdvance; remove that outer event
    // to model the same incident triggered during a normal playing turn.
    let mut value: serde_json::Value = serde_json::from_str(include_str!(
        "test_games/incidents/pirates_spawn.outcome3.json"
    ))
    .unwrap();
    value["events"].as_array_mut().unwrap().remove(0);
    value["players"][1]["resources"] = serde_json::json!({"food": 2});
    if third_payer {
        let mut extra = value["players"][1].clone();
        extra["id"] = serde_json::json!(2);
        extra["civilization"] = serde_json::json!("Egypt");
        extra["cities"] = serde_json::json!([{"position":"B2", "mood_state":"Happy"}]);
        extra["units"] = serde_json::json!([]);
        extra["resources"] = serde_json::json!({"food": 2});
        value["players"][2]["id"] = serde_json::json!(3);
        value["players"].as_array_mut().unwrap().insert(2, extra);
    }
    let data: GameData = serde_json::from_value(value).unwrap();
    let cache = Cache::new(&data.options);
    Game::from_data(data, cache, GameContext::Play)
}

fn pirate_bribe(game: Game, player: usize) -> Game {
    board_history::execute(
        game,
        action(serde_json::json!({"Response":{"Payment":[{"food":1}]}})),
        player,
    )
    .unwrap()
}

#[test]
fn pirate_raid_wait_and_plan_survive_other_payers_and_reload() {
    let mut game = pirate_raid_game(true);
    assert!(action_queue::offer(&game, 0).is_none(), "owner pays first");
    game = pirate_bribe(game, 0);
    assert_eq!(game.active_player(), 1);
    let (key, label) = action_queue::offer(&game, 0).expect("opponent bribe");
    assert_eq!(label, "Pirate raid");
    assert_eq!(
        action_queue::offer(&server::game_api::strip_secret(game.clone(), Some(0)), 0)
            .unwrap()
            .0,
        key
    );
    let before = game.player(0).resources.food;
    let actions = vec![collect_at_a1(), end_turn()];
    game = board_history::execute(
        game,
        Action::QueueMoves {
            key: key.clone(),
            actions: actions.clone(),
            waiting: true,
        },
        0,
    )
    .unwrap();
    assert_eq!(game.player(0).resources.food, before);
    assert!(
        server::game_api::strip_secret(game.clone(), Some(1))
            .action_plan
            .is_none()
    );
    game = pirate_bribe(game, 1);
    assert_eq!(game.active_player(), 2);
    assert_eq!(game.action_plan.as_ref().unwrap().actions, actions);
    assert!(game.action_plan.as_ref().unwrap().waiting);
    assert_eq!(action_queue::offer(&game, 0).unwrap().0, key);
    let data = serde_json::from_str(&serde_json::to_string(&game.cloned_data()).unwrap()).unwrap();
    game = Game::from_data(data, game.cache.clone(), GameContext::Play);
    assert_eq!(action_queue::offer(&game, 0).unwrap().0, key);
    game = pirate_bribe(game, 2);
    assert!(game.events.is_empty());
    assert!(game.action_plan.is_none());
    assert_eq!(game.player(0).resources.food, before + 1);
    assert_eq!(game.current_player_index, 1);
}

#[test]
fn pirate_raid_revalidates_and_keeps_failed_suffix_private() {
    let mut game = pirate_bribe(pirate_raid_game(false), 0);
    let (key, _) = action_queue::offer(&game, 0).unwrap();
    let actions = vec![collect_at_a1(), end_turn()];
    action_queue::save(&mut game, 0, &key, actions.clone(), true).unwrap();
    game.actions_left = 0;
    let before = game.player(0).resources.food;
    game = pirate_bribe(game, 1);
    assert!(game.events.is_empty());
    assert_eq!(game.player(0).resources.food, before);
    assert_eq!(game.action_plan.as_ref().unwrap().actions, actions);
    assert!(game.action_plan.as_ref().unwrap().error.is_some());
    assert!(
        server::game_api::strip_secret(game.clone(), Some(1))
            .action_plan
            .is_none()
    );
    action_queue::save(&mut game, 0, &key, vec![], false).unwrap();
    assert!(game.action_plan.is_none());
}

#[test]
fn pirate_raid_gate_excludes_other_prompts_and_owner_mood() {
    let game = pirate_bribe(pirate_raid_game(false), 0);
    assert!(action_queue::offer(&game, 0).is_some());
    let original = serde_json::to_value(game.cloned_data()).unwrap();
    for (pointer, replacement) in [
        ("/events/0/handler/priority", serde_json::json!(101)),
        (
            "/events/0/handler/origin",
            serde_json::json!({"Ability":"Pirates"}),
        ),
        (
            "/events/0/handler/request/Payment/0/name",
            serde_json::json!("Other payment"),
        ),
        (
            "/events/0/handler/request/Payment/0/optional",
            serde_json::json!(true),
        ),
        (
            "/events/0/event_type/Incident/incident_id",
            serde_json::json!(47),
        ),
        (
            "/events/0/event_type/Incident/active_player",
            serde_json::json!(1),
        ),
        ("/round", serde_json::json!(4)),
    ] {
        let mut changed = original.clone();
        *changed.pointer_mut(pointer).unwrap() = replacement;
        let data = serde_json::from_value(changed).unwrap();
        let changed = Game::from_data(data, game.cache.clone(), GameContext::Play);
        assert!(action_queue::offer(&changed, 0).is_none(), "{pointer}");
    }
    let mut nested = game.clone();
    nested.events.push(nested.events[0].clone());
    assert!(action_queue::offer(&nested, 0).is_none());
    let mut owner_mood = game.clone();
    if let PersistentEventType::Incident(i) = &mut owner_mood.events[0].event_type {
        i.barbarians.as_mut().unwrap().must_reduce_mood.push(0);
    }
    assert!(action_queue::offer(&owner_mood, 0).is_none());
    let mut mood_prompt = game;
    mood_prompt.events[0]
        .player
        .handler
        .as_mut()
        .unwrap()
        .request = PersistentEventRequest::SelectPositions(
        server::content::persistent_events::PositionRequest::new(
            vec![Position::from_offset("C1")],
            1..=1,
            "Select a city to reduce Mood",
        ),
    );
    assert!(action_queue::offer(&mood_prompt, 0).is_none());
}

#[test]
fn great_person_pirate_raid_allows_queue_after_card_is_claimed() {
    // Reproduces claiming a PiratesSpawnAndRaid Great Person (e.g. Great Seer)
    // which sets consumed=true and selected_player=Some(0), while later players
    // still resolve the pirate raid bribe at priority 102.
    let mut game = pirate_bribe(pirate_raid_game(false), 0);
    let gp_incident = game
        .cache
        .get_incidents()
        .iter()
        .find(|inc| {
            inc.name == "Great Seer"
                && matches!(
                    inc.base_effect,
                    server::incident::IncidentBaseEffect::PiratesSpawnAndRaid
                )
        })
        .expect("Great Seer incident with PiratesSpawnAndRaid")
        .id;
    let mut value = serde_json::to_value(game.cloned_data()).unwrap();
    value["events"][0]["event_type"]["Incident"]["incident_id"] = serde_json::json!(gp_incident);
    value["events"][0]["event_type"]["Incident"]["consumed"] = serde_json::json!(true);
    value["events"][0]["event_type"]["Incident"]["selected_player"] = serde_json::json!(0);
    value["events"][0]["handler"]["origin"] = serde_json::json!({"Incident": gp_incident});
    value["events"][0]["handler"]["request"]["Payment"][0]["cost"]["origin"] =
        serde_json::json!({"Incident": gp_incident});
    game = Game::from_data(
        serde_json::from_value(value).unwrap(),
        game.cache.clone(),
        GameContext::Play,
    );
    let (key, label) = action_queue::offer(&game, 0)
        .expect("turn owner can queue while opponent pays pirate bribe after Great Person claim");
    assert_eq!(label, "Pirate raid");
    action_queue::save(&mut game, 0, &key, vec![end_turn()], true).unwrap();
    game = pirate_bribe(game, 1);
    assert!(game.events.is_empty());
    assert!(game.action_plan.is_none());
    assert_eq!(game.current_player_index, 1);
}

fn postcombat_objective_battle(
    attacker: usize,
    attacker_cards: &[u8],
    defender_cards: &[u8],
    attacker_advances: &[&str],
    attacker_resources: serde_json::Value,
) -> Game {
    let defender = 1 - attacker;
    let mut value: serde_json::Value = serde_json::from_str(include_str!(
        "test_games/tactics_cards/heavy_resistance.json"
    ))
    .unwrap();
    value["options"] = serde_json::json!({"patch": "BalancePatch"});
    value["starting_player_index"] = serde_json::json!(attacker);
    value["current_player_index"] = serde_json::json!(attacker);
    value["log"][0]["rounds"][0]["turns"][0]["turn_type"] = serde_json::json!({"Player": attacker});
    value["actions_left"] = serde_json::json!(3);
    value["round"] = serde_json::json!(2);
    // 4 attacking Infantry vs 3 defending Infantry at C1 (dice pop from back, 3 dice per side):
    // Attacker pops [11, 11, 11] (3x7=21 -> 4 hits, wipes all 3 defenders -> Warlord/General + Conqueror).
    // Defender pops [5, 5, 5] (3x4=12 -> 2 hits, eliminates 2 attackers -> Defiance/Resistance),
    // leaving 2 attackers to capture C1 and trigger Place Settler for defender.
    value["dice_roll_outcomes"] = serde_json::json!([5, 5, 5, 11, 11, 11]);
    for p in value["players"].as_array_mut().unwrap() {
        p["objective_cards"] = serde_json::json!([]);
        p["action_cards"] = serde_json::json!([]);
        p["incident_tokens"] = serde_json::json!(2);
    }
    value["players"][attacker]["cities"] = serde_json::json!([
        {"mood_state": "Happy", "position": "A1"},
        {"mood_state": "Neutral", "position": "C2"}
    ]);
    value["players"][attacker]["units"] = serde_json::json!([
        {"position": "C2", "unit_type": "Infantry", "id": 0},
        {"position": "C2", "unit_type": "Infantry", "id": 1},
        {"position": "C2", "unit_type": "Infantry", "id": 2},
        {"position": "C2", "unit_type": "Infantry", "id": 3},
        {"position": "C2", "unit_type": "Settler", "id": 30}
    ]);
    value["players"][attacker]["next_unit_id"] = serde_json::json!(31);
    value["players"][attacker]["advances"] = serde_json::json!(attacker_advances);
    value["players"][attacker]["objective_cards"] = serde_json::json!(attacker_cards);
    value["players"][attacker]["resources"] = attacker_resources;

    value["players"][defender]["cities"] = serde_json::json!([
        {"mood_state": "Angry", "position": "C1"},
        {"mood_state": "Neutral", "position": "B1"},
        {"mood_state": "Neutral", "position": "B3"}
    ]);
    value["players"][defender]["units"] = serde_json::json!([
        {"position": "C1", "unit_type": "Infantry", "id": 0},
        {"position": "C1", "unit_type": "Infantry", "id": 1},
        {"position": "C1", "unit_type": "Infantry", "id": 2}
    ]);
    value["players"][defender]["next_unit_id"] = serde_json::json!(10);
    value["players"][defender]["advances"] = serde_json::json!(["Farming", "Mining", "Tactics"]);
    value["players"][defender]["objective_cards"] = serde_json::json!(defender_cards);

    let data: GameData = serde_json::from_value(value).unwrap();
    let cache = Cache::new(&data.options);
    let game = Game::from_data(data, cache, GameContext::Play);
    board_history::execute(
        game,
        action(serde_json::json!({
            "Movement": {"Move": {"units": [0, 1, 2, 3], "destination": "C1", "payment": {}}}
        })),
        attacker,
    )
    .unwrap()
}

fn select_cards(cards: &[u8]) -> Action {
    Action::Response(EventResponse::SelectHandCards(
        cards
            .iter()
            .map(|&id| server::card::HandCard::ObjectiveCard(id))
            .collect(),
    ))
}

fn place_settler(position: &str) -> Action {
    Action::Response(EventResponse::SelectPositions(vec![Position::from_offset(
        position,
    )]))
}

fn stop_movement() -> Action {
    action(serde_json::json!({"Movement": "Stop"}))
}

fn select_objectives_info(game: &Game) -> serde_json::Value {
    let data = serde_json::to_value(game.cloned_data()).unwrap();
    data["events"].as_array().unwrap().last().unwrap()["event_type"]["SelectObjectives"].clone()
}

#[test]
fn earned_objectives_project_immediately_and_writing_idea_funds_followup() {
    let mut game = postcombat_objective_battle(
        0,
        &[2, 5], // Conqueror (2) and General / Warlord (5)
        &[],
        &["Farming", "Mining", "Tactics", "Writing"],
        serde_json::json!({}),
    );
    // The attacker now answers both objectives before the defender's Settler.
    assert_eq!(game.active_player(), 0);
    assert_eq!(game.events.len(), 2);
    assert_eq!(
        select_objectives_info(&game)["shown_objective"],
        serde_json::json!("Conqueror")
    );
    assert!(board_history::execute(game.clone(), end_turn(), 0).is_err());
    let mut skipped = board_history::execute(game.clone(), select_cards(&[]), 0).unwrap();
    assert_eq!(
        select_objectives_info(&skipped)["shown_objective"],
        serde_json::json!("General")
    );
    assert!(board_history::execute(skipped.clone(), end_turn(), 0).is_err());
    skipped = board_history::execute(skipped, select_cards(&[]), 0).unwrap();
    assert_eq!(skipped.active_player(), 1);

    game = board_history::execute(game, select_cards(&[]), 0).unwrap();
    game = board_history::execute(game, select_cards(&[5]), 0).unwrap();
    assert_eq!(
        game.active_player(),
        1,
        "objectives precede defender's Settler"
    );
    assert_eq!(game.player(0).completed_objectives[0].name, "General");
    assert_eq!(
        game.player(0).resources.ideas,
        1,
        "Writing pays before Settler"
    );
    let (key, label) = action_queue::offer(&game, 0).expect("attacker can plan");
    assert_eq!(label, "Placing a settler");

    // Wait for the defender's Settler saves cleanly, then clears on response.
    let mut waiting_game = game.clone();
    action_queue::save(&mut waiting_game, 0, &key, vec![], true).unwrap();
    assert!(waiting_game.action_plan.as_ref().unwrap().waiting);
    waiting_game = board_history::execute(waiting_game, place_settler("B1"), 1).unwrap();
    assert!(waiting_game.action_plan.is_none());
    assert_eq!(waiting_game.active_player(), 0);
    assert!(waiting_game.events.is_empty());

    // Attacker started with 0 resources and gained 1 gold from capturing C1.
    // Claiming Warlord (General, card 5) grants +1 idea from Writing before
    // planning: 1 idea + 1 gold funds Irrigation in the follow-up queued action.
    let research_irrigation = action(serde_json::json!({
        "Playing": {"Advance": {"advance": "Irrigation", "payment": {"ideas": 1, "gold": 1}}}
    }));
    // Skipping both leaves only 1 gold (0 ideas), so Irrigation cannot be researched.
    assert!(
        action_queue::project(&skipped, 0, &[stop_movement(), research_irrigation.clone()],)
            .is_err()
    );

    let actions = vec![stop_movement(), research_irrigation, end_turn()];
    let after_plan = action_queue::project(&game, 0, &actions).unwrap();
    let stripped = server::game_api::strip_secret(game.clone(), Some(0));
    let stripped_plan = action_queue::project(&stripped, 0, &actions).unwrap();
    assert_eq!(
        stripped_plan.player(0).completed_objectives[0].name,
        "General"
    );
    assert!(
        stripped_plan
            .player(0)
            .advances
            .contains(server::advance::Advance::Irrigation)
    );
    assert_eq!(after_plan.player(0).completed_objectives.len(), 1);
    assert_eq!(after_plan.player(0).completed_objectives[0].name, "General");
    assert!(
        after_plan
            .player(0)
            .advances
            .contains(server::advance::Advance::Irrigation)
    );
    assert_eq!(after_plan.player(0).resources.ideas, 0);
    assert_eq!(after_plan.player(0).resources.gold, 0);

    action_queue::save(&mut game, 0, &key, actions, false).unwrap();
    game = board_history::execute(game, place_settler("B1"), 1).unwrap();
    assert!(game.events.is_empty());
    assert!(game.action_plan.is_none());
    assert_eq!(game.current_player_index, 1);
    assert_eq!(game.player(0).completed_objectives.len(), 1);
    assert_eq!(game.player(0).completed_objectives[0].name, "General");
    assert!(
        game.player(0)
            .advances
            .contains(server::advance::Advance::Irrigation)
    );
    assert_eq!(game.player(0).resources.ideas, 0);
    assert_eq!(game.player(0).resources.gold, 0);
}

#[test]
fn dual_objective_postcombat_queue_works_in_both_seat_orders() {
    for attacker in [0usize, 1usize] {
        let defender = 1 - attacker;
        let mut game = postcombat_objective_battle(
            attacker,
            &[5],  // Attacker earns General (Warlord)
            &[27], // Defender earns Resistance (Defiance)
            &["Farming", "Mining", "Tactics"],
            serde_json::json!({"food": 1}),
        );
        // Both players' objectives precede the replacement Settler in ascending
        // seat order. Seat 0 attacker must answer manually before planning opens;
        // seat 1 attacker can queue their own objective while defender chooses.
        if attacker == 0 {
            assert_eq!(game.active_player(), attacker);
            assert_eq!(select_objectives_info(&game)["shown_objective"], "General");
            game = board_history::execute(game, select_cards(&[5]), attacker).unwrap();
            assert_eq!(
                game.player(attacker).completed_objectives[0].name,
                "General"
            );
        }
        assert_eq!(game.active_player(), defender);
        assert_eq!(game.events.len(), 2);
        let info = select_objectives_info(&game);
        assert_eq!(info["shown_objective"], "Resistance");
        assert_eq!(info["combat_turn_owner"], attacker);
        let (key, label) = action_queue::offer(&game, attacker).expect("attacker can plan");
        assert_eq!(label, "Choosing an objective");

        let mut actions = vec![];
        if attacker == 1 {
            actions.push(select_cards(&[5]));
            assert!(
                action_queue::project(&game, attacker, &[stop_movement(), end_turn()]).is_err()
            );
        }
        actions.extend([stop_movement(), collect_at_a1(), end_turn()]);
        // Both authoritative and attacker-stripped projections must exclude
        // defender's private objective and complete only the attacker's own.
        let auth_projected = action_queue::project(&game, attacker, &actions).unwrap();
        let stripped = server::game_api::strip_secret(game.clone(), Some(attacker));
        assert_eq!(
            action_queue::offer(&stripped, attacker),
            Some((key.clone(), label.clone()))
        );
        let stripped_projected = action_queue::project(&stripped, attacker, &actions).unwrap();
        for view in [&auth_projected, &stripped_projected] {
            assert!(view.events.is_empty());
            assert_eq!(view.player(attacker).completed_objectives.len(), 1);
            assert_eq!(
                view.player(attacker).completed_objectives[0].name,
                "General"
            );
            assert!(view.player(defender).completed_objectives.is_empty());
        }

        action_queue::save(&mut game, attacker, &key, actions, false).unwrap();
        assert!(
            server::game_api::strip_secret(game.clone(), Some(defender))
                .action_plan
                .is_none()
        );
        assert!(
            server::game_api::strip_secret(game.clone(), Some(attacker))
                .action_plan
                .is_some()
        );
        // Reload while the defender is choosing Resistance.
        let reloaded: GameData =
            serde_json::from_str(&serde_json::to_string(&game.cloned_data()).unwrap()).unwrap();
        game = Game::from_data(reloaded, game.cache.clone(), GameContext::Play);
        let planning_raw = server::game_api_wrapper::web_planning_json(&game, attacker).unwrap();
        let planning_val: serde_json::Value = serde_json::from_str(&planning_raw).unwrap();
        assert_eq!(planning_val["key"], key);
        assert_eq!(planning_val["label"], "Choosing an objective");

        // After the defender claims, seat 1 attacker's queued General response
        // automatically executes before the late Settler; later actions wait.
        game = board_history::execute(game, select_cards(&[27]), defender).unwrap();
        assert_eq!(
            game.player(defender).completed_objectives[0].name,
            "Resistance"
        );
        assert_eq!(
            game.player(attacker).completed_objectives[0].name,
            "General"
        );
        assert_eq!(game.active_player(), defender);
        assert_eq!(game.events.len(), 1);
        let handler = game.current_event_handler().unwrap();
        assert_eq!(handler.priority, -10000, "attacker={attacker}");
        assert!(matches!(
            handler.request,
            PersistentEventRequest::SelectPositions(_)
        ));
        let paused = game
            .action_plan
            .as_ref()
            .expect("remaining plan waits for Settler");
        assert!(
            paused.error.is_none(),
            "attacker={attacker}: {:?}",
            paused.error
        );
        assert_eq!(paused.actions.len(), 3, "attacker={attacker}");
        assert_eq!(game.player(attacker).resources.food, 1);

        game = board_history::execute(game, place_settler("B1"), defender).unwrap();
        assert!(game.events.is_empty(), "attacker={attacker}");
        assert!(game.action_plan.is_none(), "attacker={attacker}");
        assert_eq!(game.player(attacker).completed_objectives.len(), 1);
        assert_eq!(
            game.player(attacker).completed_objectives[0].name,
            "General"
        );
        assert_eq!(game.player(defender).completed_objectives.len(), 1);
        assert_eq!(
            game.player(defender).completed_objectives[0].name,
            "Resistance"
        );
        assert_eq!(game.player(attacker).resources.food, 2);
        assert_eq!(game.current_player_index, defender);
    }
}

fn incident_trigger_base(incident_id: u8) -> Game {
    let mut value: serde_json::Value =
        serde_json::from_str(include_str!("test_games/base/construct_port.json")).unwrap();
    value["incidents_left"] = serde_json::json!([incident_id]);
    value["players"][0]["incident_tokens"] = serde_json::json!(1);
    value["players"][0]["resources"] = serde_json::json!({"gold": 4, "food": 1});
    value["players"][0]["actions_left"] = serde_json::json!(3);
    value["actions_left"] = serde_json::json!(3);
    value["round"] = serde_json::json!(2);
    let data: GameData = serde_json::from_value(value).unwrap();
    let cache = Cache::new(&data.options);
    Game::from_data(data, cache, GameContext::Play)
}

fn trigger_incident_via_storage(game: Game) -> Game {
    board_history::execute(
        game,
        action(serde_json::json!({"Playing":{"Advance":{
            "advance":"Storage", "payment":{"gold":2}
        }}})),
        0,
    )
    .unwrap()
}

#[test]
fn pirate_raid_opponent_mood_loss_opens_queue_and_replays() {
    let mut game = pirate_raid_game(false);
    // Opponent has 0 resources and two non-Angry coastal cities -> mood loss choice at priority 101.
    game.player_mut(1).resources = ResourcePile::empty();
    let pirates_idx = game
        .players
        .iter()
        .find(|p| p.civilization.is_pirates())
        .unwrap()
        .index;
    let pos1 = game.player(1).cities[0].position;
    let pos2 = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|p| {
            *p != pos1
                && p.neighbors().iter().any(|n| {
                    game.player(pirates_idx)
                        .units
                        .iter()
                        .any(|u| u.position == *n)
                })
                && !game.map.is_sea(*p)
                && game.try_get_any_city(*p).is_none()
        })
        .expect("second coastal city adjacent to pirate");
    let mut city2 = server::city::City::new(1, pos2);
    city2.mood_state = server::city::MoodState::Happy;
    game.player_mut(1).cities.push(city2);

    game = pirate_bribe(game, 0);
    assert_eq!(game.active_player(), 1);
    let handler = game.current_event_handler().unwrap();
    assert_eq!(handler.priority, 101);
    assert!(matches!(
        handler.request,
        PersistentEventRequest::SelectPositions(_)
    ));

    let (key, label) =
        action_queue::offer(&game, 0).expect("opponent Pirate mood loss opens queue");
    assert_eq!(label, "Pirate raid");
    assert_eq!(
        action_queue::offer(&server::game_api::strip_secret(game.clone(), Some(0)), 0).unwrap(),
        (key.clone(), label)
    );

    let food = game.player(0).resources.food;
    action_queue::save(&mut game, 0, &key, vec![collect_at_a1(), end_turn()], true).unwrap();
    game = board_history::execute(
        game,
        Action::Response(EventResponse::SelectPositions(vec![pos1])),
        1,
    )
    .unwrap();
    assert!(game.events.is_empty());
    assert!(game.action_plan.is_none());
    assert_eq!(game.player(0).resources.food, food + 1);
    assert_eq!(game.current_player_index, 1);
}

#[test]
fn pandemics_multi_step_queue_preserves_plan_and_private_hand_key() {
    let mut game = incident_trigger_base(49);
    // Give player 0 Sanitation so owner finishes immediately, and give player 1 4 cities
    // (cost = 2) plus units, private action cards, and resources to exercise all 3 steps.
    game.player_mut(0)
        .advances
        .insert(server::advance::Advance::Sanitation);
    for pos in ["B4", "C4", "D4"] {
        let mut city = server::city::City::new(1, Position::from_offset(pos));
        city.mood_state = server::city::MoodState::Happy;
        game.player_mut(1).cities.push(city);
    }
    game.player_mut(1).action_cards = vec![1, 2];
    game.player_mut(1).resources = ResourcePile::food(2) + ResourcePile::wood(2);
    // Remove barbarian units so BarbariansMove resolves immediately.
    game.player_mut(2).units.clear();
    let cache = game.cache.clone();
    let game = Game::from_data(game.data(), cache, GameContext::Play);

    let mut game = trigger_incident_via_storage(game);
    assert_eq!(game.active_player(), 1);
    assert_eq!(game.current_event_handler().unwrap().priority, 2);

    let (key, label) = action_queue::offer(&game, 0).expect("Pandemics units step opens queue");
    assert_eq!(label, "Pandemics");
    let food = game.player(0).resources.food;
    action_queue::save(&mut game, 0, &key, vec![collect_at_a1(), end_turn()], true).unwrap();

    // Opponent skips unit loss -> advances to SelectHandCards (priority 1).
    game = board_history::execute(
        game,
        Action::Response(EventResponse::SelectUnits(vec![])),
        1,
    )
    .unwrap();
    assert_eq!(game.active_player(), 1);
    assert_eq!(game.current_event_handler().unwrap().priority, 1);
    assert!(matches!(
        game.current_event_handler().unwrap().request,
        PersistentEventRequest::SelectHandCards(_)
    ));
    // Verify authoritative and stripped keys match even when planning starts at SelectHandCards!
    let mut fresh = game.clone();
    fresh.action_plan = None;
    let auth_key = action_queue::offer(&fresh, 0).unwrap().0;
    let stripped_key = action_queue::offer(&server::game_api::strip_secret(fresh, Some(0)), 0)
        .unwrap()
        .0;
    assert_eq!(
        auth_key, stripped_key,
        "Pandemics SelectHandCards must not leak private hand IDs into the plan key"
    );
    assert_eq!(action_queue::offer(&game, 0).unwrap().0, key);

    // Opponent discards 1 action card -> advances to Payment (priority 0).
    game = board_history::execute(
        game,
        Action::Response(EventResponse::SelectHandCards(vec![
            server::card::HandCard::ActionCard(1),
        ])),
        1,
    )
    .unwrap();
    assert_eq!(game.active_player(), 1);
    assert_eq!(game.current_event_handler().unwrap().priority, 0);
    assert_eq!(action_queue::offer(&game, 0).unwrap().0, key);

    // Opponent pays 1 food -> Pandemics finishes and replays player 0's queued turn.
    game = board_history::execute(
        game,
        Action::Response(EventResponse::Payment(vec![ResourcePile::food(1)])),
        1,
    )
    .unwrap();
    assert!(game.events.is_empty());
    assert!(game.action_plan.is_none());
    assert_eq!(game.player(0).resources.food, food + 1);
    assert_eq!(game.current_player_index, 1);
}

#[test]
fn epidemics_and_black_death_open_queue_and_replay() {
    for (id, expected_label, needed) in [(2, "Epidemics", 1), (50, "Black Death", 1)] {
        let mut game = incident_trigger_base(id);
        game.player_mut(0).units.clear();
        let p1_city = game.player(1).cities[0].position;
        for _ in 0..4 {
            let unit_id = game.player(1).next_unit_id;
            game.player_mut(1).next_unit_id += 1;
            game.player_mut(1).units.push(server::unit::Unit::new(
                1,
                p1_city,
                server::unit::UnitType::Infantry,
                unit_id,
            ));
        }
        let cache = game.cache.clone();
        let game = Game::from_data(game.data(), cache, GameContext::Play);

        let mut game = trigger_incident_via_storage(game);
        assert_eq!(game.active_player(), 1);
        let (key, label) = action_queue::offer(&game, 0).expect("unit-loss incident opens queue");
        assert_eq!(label, expected_label);

        let food = game.player(0).resources.food;
        action_queue::save(&mut game, 0, &key, vec![collect_at_a1(), end_turn()], false).unwrap();
        let PersistentEventRequest::SelectUnits(req) =
            &game.current_event_handler().unwrap().request
        else {
            panic!("expected SelectUnits");
        };
        let killed: Vec<u32> = req.request.choices.iter().copied().take(needed).collect();
        game = board_history::execute(
            game,
            Action::Response(EventResponse::SelectUnits(killed)),
            1,
        )
        .unwrap();
        assert!(game.events.is_empty());
        assert!(game.action_plan.is_none());
        assert_eq!(game.player(0).resources.food, food + 1);
        assert_eq!(game.current_player_index, 1);
    }
}

#[test]
fn heavy_earthquake_queue_survives_structures_myths_mood_and_storm_master() {
    let mut game = incident_trigger_base(31);
    // Player 0 has <3 cities (unaffected); Player 1 is Aztecs with 3 cities, Myths, mood tokens,
    // and Marqzen at one city so Storm Master fires at priority -1000 after mood loss!
    let aztecs = game.cache.get_civilization("Aztecs").clone();
    game.player_mut(1).civilization = aztecs;
    game.player_mut(1)
        .advances
        .insert(server::advance::Advance::Myths);
    game.player_mut(1).resources = ResourcePile::mood_tokens(2);
    game.player_mut(1).cities[0].mood_state = server::city::MoodState::Happy;
    game.player_mut(1).cities[0].pieces.temple = Some(1);
    for pos in ["B4", "C4"] {
        let mut city = server::city::City::new(1, Position::from_offset(pos));
        city.mood_state = server::city::MoodState::Happy;
        city.pieces.market = Some(1);
        game.player_mut(1).cities.push(city);
    }
    let leader_pos = game.player(1).cities[0].position;
    let leader_id = game.player(1).next_unit_id;
    game.player_mut(1).next_unit_id += 1;
    game.player_mut(1).units.push(server::unit::Unit::new(
        1,
        leader_pos,
        server::unit::UnitType::Leader(server::leader::Leader::Marqzen),
        leader_id,
    ));
    let cache = game.cache.clone();
    let game = Game::from_data(game.data(), cache, GameContext::Play);

    let mut game = trigger_incident_via_storage(game);
    assert_eq!(game.active_player(), 1);
    assert_eq!(game.current_event_handler().unwrap().priority, 11);

    let (key, label) = action_queue::offer(&game, 0).expect("Heavy Earthquake opens queue");
    assert_eq!(label, "Heavy Earthquake");
    let food = game.player(0).resources.food;
    action_queue::save(&mut game, 0, &key, vec![collect_at_a1(), end_turn()], true).unwrap();

    // Opponent destroys Temple at Marqzen's city -> advances to Myths payment (priority 10).
    game = board_history::execute(
        game,
        Action::Response(EventResponse::SelectStructures(vec![
            server::content::persistent_events::SelectedStructure::new(
                leader_pos,
                server::structure::Structure::Building(server::city_pieces::Building::Temple),
            ),
        ])),
        1,
    )
    .unwrap();
    assert_eq!(game.active_player(), 1);
    assert_eq!(game.current_event_handler().unwrap().priority, 10);
    assert_eq!(action_queue::offer(&game, 0).unwrap().0, key);

    // Opponent declines Myths -> mood auto-reduces at Marqzen's city -> Storm Master (-1000)!
    game = board_history::execute(
        game,
        Action::Response(EventResponse::Payment(vec![ResourcePile::empty()])),
        1,
    )
    .unwrap();
    assert_eq!(game.active_player(), 1);
    assert_eq!(game.current_event_handler().unwrap().priority, -1000);
    assert_eq!(action_queue::offer(&game, 0).unwrap().0, key);

    // Opponent accepts Storm Master -> incident finishes and replays player 0's queued turn!
    game = board_history::execute(game, Action::Response(EventResponse::Bool(true)), 1).unwrap();
    assert!(game.events.is_empty());
    assert!(game.action_plan.is_none());
    assert_eq!(game.player(0).resources.food, food + 1);
    assert_eq!(game.current_player_index, 1);
}

#[test]
fn heavy_flood_vermin_and_fire_open_queue_while_reformation_and_pre_owner_stay_closed() {
    // 1. Heavy Flood (33): player 0 has no shore city or auto-resolves; player 1 has 2 shore cities.
    let mut flood = incident_trigger_base(33);
    flood.player_mut(0).cities[0].mood_state = server::city::MoodState::Angry;
    for c in &mut flood.player_mut(0).cities {
        c.mood_state = server::city::MoodState::Angry;
    }
    let shores: Vec<Position> = flood
        .map
        .tiles
        .iter()
        .filter(|(_, t)| matches!(t, Terrain::Water))
        .find_map(|(water, _)| {
            let s: Vec<Position> = water
                .neighbors()
                .into_iter()
                .filter(|p| {
                    flood.map.is_inside(*p)
                        && !flood.map.is_sea(*p)
                        && flood.try_get_any_city(*p).is_none()
                })
                .take(2)
                .collect();
            (s.len() == 2).then_some(s)
        })
        .expect("water tile with two coastal land neighbors");
    flood.player_mut(1).cities.clear();
    for pos in shores {
        let mut city = server::city::City::new(1, pos);
        city.mood_state = server::city::MoodState::Happy;
        flood.player_mut(1).cities.push(city);
    }
    let cache = flood.cache.clone();
    let flood =
        trigger_incident_via_storage(Game::from_data(flood.data(), cache, GameContext::Play));
    assert_eq!(flood.active_player(), 1);
    assert_eq!(action_queue::offer(&flood, 0).unwrap().1, "Heavy Flood");
    // Guard: if owner is NOT yet in players_used, offer must stay closed.
    let mut not_used = flood.clone();
    not_used.events[0].players_used.clear();
    assert!(action_queue::offer(&not_used, 0).is_none());

    // 2. Famine: Vermin (51): player 1 has Storage, 0 food, 2 Happy cities.
    let mut vermin = incident_trigger_base(51);
    vermin
        .player_mut(0)
        .advances
        .insert(server::advance::Advance::Irrigation);
    vermin
        .player_mut(1)
        .advances
        .insert(server::advance::Advance::Storage);
    vermin.player_mut(1).resources = ResourcePile::empty();
    vermin.player_mut(1).cities[0].mood_state = server::city::MoodState::Happy;
    let mut extra = server::city::City::new(1, Position::from_offset("B4"));
    extra.mood_state = server::city::MoodState::Happy;
    vermin.player_mut(1).cities.push(extra);
    let cache = vermin.cache.clone();
    let vermin =
        trigger_incident_via_storage(Game::from_data(vermin.data(), cache, GameContext::Play));
    assert_eq!(vermin.active_player(), 1);
    assert_eq!(action_queue::offer(&vermin, 0).unwrap().1, "Famine: Vermin");

    // 3. Fire (53): player 0 sets Forest city on fire, spreading to player 1's Forest city with Myths.
    let mut fire = incident_trigger_base(53);
    fire.player_mut(0)
        .advances
        .remove(server::advance::Advance::Myths);
    let p0_city = fire.player(0).cities[0].position;
    fire.player_mut(0).cities.truncate(1);
    let adj = p0_city
        .neighbors()
        .into_iter()
        .find(|p| fire.map.is_inside(*p) && fire.try_get_any_city(*p).is_none())
        .unwrap();
    fire.map.tiles.insert(p0_city, Terrain::Forest);
    fire.map.tiles.insert(adj, Terrain::Forest);
    fire.player_mut(1)
        .advances
        .insert(server::advance::Advance::Myths);
    fire.player_mut(1).resources = ResourcePile::mood_tokens(1);
    let mut burning = server::city::City::new(1, adj);
    burning.mood_state = server::city::MoodState::Happy;
    fire.player_mut(1).cities.push(burning);
    let cache = fire.cache.clone();
    let fire = trigger_incident_via_storage(Game::from_data(fire.data(), cache, GameContext::Play));
    assert_eq!(fire.active_player(), 1);
    assert_eq!(action_queue::offer(&fire, 0).unwrap().1, "Fire");

    // 4. Reformation (48): opponent replaces turn owner's Temple -> must stay closed!
    let mut ref_game = incident_trigger_base(48);
    ref_game.player_mut(0).cities[0].pieces.temple = Some(0);
    let mut c2 = server::city::City::new(0, Position::from_offset("B4"));
    c2.mood_state = server::city::MoodState::Happy;
    c2.pieces.temple = Some(0);
    ref_game.player_mut(0).cities.push(c2);
    let cache = ref_game.cache.clone();
    let mut ref_game =
        trigger_incident_via_storage(Game::from_data(ref_game.data(), cache, GameContext::Play));
    while ref_game.active_player() == 0 && !ref_game.events.is_empty() {
        let response = match &ref_game.current_event_handler().unwrap().request {
            PersistentEventRequest::SelectPositions(r) => {
                EventResponse::SelectPositions(vec![r.choices[0]])
            }
            PersistentEventRequest::SelectUnitType(r) => {
                EventResponse::SelectUnitType(r.choices[0])
            }
            other => panic!("unexpected reformation prompt: {other:?}"),
        };
        ref_game = board_history::execute(ref_game, Action::Response(response), 0).unwrap();
    }
    assert_eq!(ref_game.active_player(), 1);
    assert!(
        action_queue::offer(&ref_game, 0).is_none(),
        "Reformation modifies the turn owner's city and must not open planning"
    );
}

fn setup_subterfuge_game(p0_cards: Vec<u8>) -> Game {
    let mut data: GameData =
        serde_json::from_str(include_str!("test_games/action_cards/tech_trade.json")).unwrap();
    data.options.civilization = server::game::CivSetupOption::ChooseCivilization;
    let cache = Cache::new(&data.options);
    let mut game = Game::from_data(data, cache, GameContext::Play);
    game.current_player_index = 0;
    game.actions_left = 3;
    game.round = 1;
    let greece = game.cache.get_civilization("Greece").clone();
    let japan = game.cache.get_civilization("Japan").clone();
    game.player_mut(0).civilization = greece;
    game.player_mut(1).civilization = japan;
    game.player_mut(1)
        .advances
        .insert(server::advance::Advance::Tactics);
    game.player_mut(1)
        .advances
        .insert(server::advance::Advance::Husbandry);
    game.player_mut(1)
        .advances
        .insert(server::advance::Advance::Storage);
    let p0_city = game.player(0).cities[0].position;
    game.player_mut(1).units[0].position = p0_city;
    game.player_mut(1).units[0].unit_type = server::unit::UnitType::Infantry;
    game.player_mut(0).action_cards = p0_cards;
    game.player_mut(1).action_cards = vec![9];
    game.player_mut(0).resources = ResourcePile::culture_tokens(2);
    let cache = game.cache.clone();
    Game::from_data(game.data(), cache, GameContext::Play)
}

#[test]
fn subterfuge_inspiration_queues_conditionally_and_resumes_or_cancels() {
    let game = setup_subterfuge_game(vec![4]);
    let mut declared = board_history::execute(
        game,
        action(serde_json::json!({"Playing": {"ActionCard": 4}})),
        0,
    )
    .unwrap();
    assert_eq!(declared.active_player(), 1);
    let (key, label) =
        action_queue::offer(&declared, 0).expect("Inspiration offers Subterfuge queue");
    assert_eq!(label, "Subterfuge (if allowed)");
    assert!(action_queue::offer(&declared, 1).is_none());
    let stripped_p0 = server::game_api::strip_secret(declared.clone(), Some(0));
    assert_eq!(
        action_queue::offer(&stripped_p0, 0).unwrap().0,
        key,
        "stripped and authoritative Subterfuge planning keys must match"
    );

    let queued = vec![
        action(serde_json::json!({"Response": {"SelectAdvance": "Husbandry"}})),
        action(serde_json::json!({"Playing": "EndTurn"})),
    ];
    action_queue::save(&mut declared, 0, &key, queued, false).unwrap();
    assert!(declared.action_plan.as_ref().unwrap().subterfuge);
    assert!(
        server::game_api::strip_secret(declared.clone(), Some(1))
            .action_plan
            .is_none(),
        "Japan must not see Greece's queued plan"
    );
    // Survives save/reload before Japan responds.
    let reloaded_data: GameData =
        serde_json::from_str(&serde_json::to_string(&declared.cloned_data()).unwrap()).unwrap();
    let reloaded = Game::from_data(reloaded_data, declared.cache.clone(), GameContext::Play);

    // Branch 1: Japan allows -> queued Husbandry + EndTurn execute automatically.
    let allowed = board_history::execute(
        reloaded.clone(),
        action(serde_json::json!({"Response": {"SelectHandCards": []}})),
        1,
    )
    .unwrap();
    assert!(allowed.action_plan.is_none());
    assert!(allowed.events.is_empty());
    assert!(
        allowed
            .player(0)
            .has_advance(server::advance::Advance::Husbandry)
    );
    assert_eq!(allowed.current_player_index, 1);

    // Branch 2: Japan cancels -> queue is discarded and zero queued moves run.
    let cancelled = board_history::execute(
        reloaded,
        action(serde_json::json!({"Response": {"SelectHandCards": [{"ActionCard": 9}]}})),
        1,
    )
    .unwrap();
    assert!(cancelled.action_plan.is_none());
    assert!(cancelled.events.is_empty());
    assert!(
        !cancelled
            .player(0)
            .has_advance(server::advance::Advance::Husbandry)
    );
    assert_eq!(cancelled.current_player_index, 0);
    assert_eq!(cancelled.active_player(), 0);
    assert_eq!(cancelled.actions_left, 3);
}

#[test]
fn subterfuge_assassination_queues_payment_and_preserves_culture_on_cancel() {
    let game = setup_subterfuge_game(vec![27]);
    let mut declared = board_history::execute(
        game,
        action(serde_json::json!({"Playing": {"ActionCard": 27}})),
        0,
    )
    .unwrap();
    assert_eq!(declared.active_player(), 1);
    let (key, label) =
        action_queue::offer(&declared, 0).expect("Assassination offers Subterfuge queue");
    assert_eq!(label, "Subterfuge (if allowed)");

    // Assassination asks for its 1-culture payment when allowed, after which
    // follow-up actions (like EndTurn) can be queued too.
    action_queue::save(
        &mut declared,
        0,
        &key,
        vec![
            action(serde_json::json!({"Response": {"Payment": [{"culture_tokens": 1}]}})),
            action(serde_json::json!({"Playing": "EndTurn"})),
        ],
        false,
    )
    .unwrap();

    // Branch 1: Japan allows -> culture paid, Assassination active, EndTurn runs.
    let allowed = board_history::execute(
        declared.clone(),
        action(serde_json::json!({"Response": {"SelectHandCards": []}})),
        1,
    )
    .unwrap();
    assert!(allowed.action_plan.is_none());
    assert_eq!(allowed.player(0).resources.culture_tokens, 1);
    assert_eq!(allowed.current_player_index, 1);
    // Assassination consumed 1 action from Japan when Japan's turn started after EndTurn.
    assert_eq!(allowed.actions_left, 2);

    // Branch 2: Japan cancels -> queue discarded, culture untouched, still Greece's turn.
    let cancelled = board_history::execute(
        declared,
        action(serde_json::json!({"Response": {"SelectHandCards": [{"ActionCard": 9}]}})),
        1,
    )
    .unwrap();
    assert!(cancelled.action_plan.is_none());
    assert_eq!(cancelled.player(0).resources.culture_tokens, 2);
    assert_eq!(cancelled.current_player_index, 0);
    assert_eq!(cancelled.active_player(), 0);
    assert!(!cancelled.permanent_effects.iter().any(|e| matches!(
        e,
        server::content::effects::PermanentEffect::AssassinationLoseAction(_)
    )));
}

#[test]
fn subterfuge_excludes_spy_tech_trade_and_draw_cards() {
    // Spy (7): reveals opponent's hand -> never offers Subterfuge queue.
    let spy = setup_subterfuge_game(vec![7]);
    let spy = board_history::execute(
        spy,
        action(serde_json::json!({"Playing": {"ActionCard": 7}})),
        0,
    )
    .unwrap();
    assert_eq!(spy.active_player(), 1);
    assert!(action_queue::offer(&spy, 0).is_none());

    // Technology Trade (39): hands off to partner right after owner's advance pick -> excluded during Subterfuge.
    let trade = setup_subterfuge_game(vec![39]);
    let trade = board_history::execute(
        trade,
        action(serde_json::json!({"Playing": {"ActionCard": 39}})),
        0,
    )
    .unwrap();
    assert_eq!(trade.active_player(), 1);
    assert!(action_queue::offer(&trade, 0).is_none());

    // New Goals (31): immediately draws objective cards -> excluded by deck-shrink guard.
    let mut goals = setup_subterfuge_game(vec![31]);
    goals.player_mut(0).objective_cards = vec![1];
    let goals = board_history::execute(
        goals,
        action(serde_json::json!({"Playing": {"ActionCard": 31}})),
        0,
    )
    .unwrap();
    assert_eq!(goals.active_player(), 1);
    assert!(action_queue::offer(&goals, 0).is_none());
}
