use crate::action::{Action, try_execute_action};
use crate::cache::Cache;
use crate::card::HandCard;
use crate::content::persistent_events::{EventResponse, PersistentEventRequest};
use crate::game::{Game, GameContext};
use crate::game_api::execute;
use crate::game_data::GameData;
use crate::movement::{MoveUnits, MovementAction};
use crate::position::Position;
use crate::resource_pile::ResourcePile;

#[derive(Clone, Copy, Debug)]
enum Civilization {
    Egypt,
    Vikings,
    Japan,
}

fn game(civilization: Civilization) -> Game {
    let mut data: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/test_games/tactics_cards/heavy_resistance.json"
    ))
    .unwrap();
    for player in data["players"].as_array_mut().unwrap() {
        player["objective_cards"] = serde_json::json!([]);
        player["action_cards"] = serde_json::json!([]);
        player["advances"] = serde_json::json!(["Farming", "Mining", "Tactics"]);
        player["units"] = serde_json::json!(
            (0..4)
                .map(|id| serde_json::json!({
                    "id": id,
                    "position": if player["id"] == 0 { "C2" } else { "C1" },
                    "unit_type": "Infantry",
                }))
                .collect::<Vec<_>>()
        );
        player["next_unit_id"] = serde_json::json!(4);
    }
    match civilization {
        Civilization::Egypt => {
            data["players"][0]["civilization"] = serde_json::json!("Egypt");
            data["players"][0]["advances"] =
                serde_json::json!(["Farming", "Mining", "Rituals", "Tactics"]);
            data["players"][0]["resources"]["culture_tokens"] = serde_json::json!(4);
        }
        Civilization::Vikings => {
            data["players"][0]["civilization"] = serde_json::json!("Vikings");
            data["players"][0]["advances"] =
                serde_json::json!(["Farming", "Mining", "Rituals", "Tactics"]);
        }
        Civilization::Japan => {
            data["players"][0]["civilization"] = serde_json::json!("Japan");
            data["players"][0]["recruited_leaders"] = serde_json::json!(["Jimmu"]);
            data["players"][0]["units"][0]["unit_type"] = serde_json::json!({"Leader":"Jimmu"});
            data["players"][0]["resources"]["culture_tokens"] = serde_json::json!(2);
            data["action_cards_discarded"] = serde_json::json!([]);
        }
    }
    data["retreat_objectives_from"] = serde_json::json!(0);
    data["dice_roll_outcomes"] = serde_json::json!(vec![6; 8]);
    let data: GameData = serde_json::from_value(data).unwrap();
    let cache = Cache::new(&data.options);
    Game::from_data(data, cache, GameContext::Play)
}

fn save(game: &Game) -> serde_json::Value {
    serde_json::to_value(game.cloned_data()).unwrap()
}

fn load(value: serde_json::Value) -> Game {
    let data: GameData = serde_json::from_value(value).unwrap();
    let cache = Cache::new(&data.options);
    Game::from_data(data, cache, GameContext::Play)
}

fn reload(game: Game) -> Game {
    load(save(&game))
}

fn attack(game: Game) -> Game {
    execute(
        game,
        Action::Movement(MovementAction::Move(MoveUnits::new(
            vec![0, 1, 2, 3],
            Position::from_offset("C1"),
            None,
            ResourcePile::empty(),
        ))),
        0,
    )
}

fn retreat(mut game: Game) -> Game {
    loop {
        match &game.current_event_handler().unwrap().request {
            PersistentEventRequest::SelectUnits(request)
                if request.request.description.starts_with("Remove") =>
            {
                let needed = *request.request.needed.start() as usize;
                let casualties = request
                    .request
                    .choices
                    .iter()
                    .copied()
                    .filter(|id| *id != 0)
                    .take(needed)
                    .collect::<Vec<_>>();
                assert_eq!(casualties.len(), needed);
                game = execute(
                    reload(game),
                    Action::Response(EventResponse::SelectUnits(casualties)),
                    0,
                );
            }
            PersistentEventRequest::BoolRequest(text) if text == "Do you want to retreat?" => {
                return execute(reload(game), Action::Response(EventResponse::Bool(true)), 0);
            }
            other => panic!("unexpected event: {other:?}"),
        }
    }
}

#[test]
fn embalming_retreat_reward_uses_real_combat_and_culture_limit() {
    for (culture, expected) in [(4, 5), (5, 5)] {
        let mut initial = game(Civilization::Egypt);
        initial.players[0].resources.culture_tokens = culture;
        let game = retreat(attack(reload(initial)));
        assert_eq!(game.player(0).resources.culture_tokens, expected);
        assert!(game.events.is_empty());
        assert!(
            game.player(1)
                .try_get_city(Position::from_offset("C1"))
                .is_some()
        );
    }
}

#[test]
fn rune_stone_real_retreat_prompt_accepts_and_declines_after_reload() {
    for accept in [false, true] {
        let game = retreat(attack(game(Civilization::Vikings)));
        assert!(matches!(
            &game.current_event_handler().unwrap().request,
            PersistentEventRequest::BoolRequest(text)
                if text == "Do you want to convert an Obelisk to a Rune Stone?"
        ));
        let before = game
            .player(0)
            .destroyed_structures
            .get_building(crate::city_pieces::Building::Obelisk);
        let points = game.player(0).special_victory_points.len();
        let game = execute(
            reload(game),
            Action::Response(EventResponse::Bool(accept)),
            0,
        );
        assert!(game.events.is_empty());
        assert_eq!(
            game.player(0)
                .destroyed_structures
                .get_building(crate::city_pieces::Building::Obelisk),
            before + usize::from(accept)
        );
        assert_eq!(
            game.player(0).special_victory_points.len(),
            points + usize::from(accept)
        );
    }
}

#[test]
fn mythical_real_retreat_recovers_used_tactics_only_after_response() {
    for recover in [false, true] {
        let mut initial = game(Civilization::Japan);
        initial.players[0].action_cards = vec![1]; // Peltasts, legal for either combat role.
        initial = reload(initial);
        let game = attack(initial);
        let game = execute(
            game,
            Action::Response(EventResponse::SelectHandCards(vec![HandCard::ActionCard(
                1,
            )])),
            0,
        );
        assert!(game.action_cards_discarded.contains(&1));
        assert!(!game.player(0).action_cards.contains(&1));
        let game = retreat(game);
        assert!(matches!(
            &game.current_event_handler().unwrap().request,
            PersistentEventRequest::SelectHandCards(request)
                if request.choices == vec![HandCard::ActionCard(1)]
        ));
        let culture = game.player(0).resources.culture_tokens;
        let selected = if recover {
            vec![HandCard::ActionCard(1)]
        } else {
            vec![]
        };
        let game = execute(
            reload(game),
            Action::Response(EventResponse::SelectHandCards(selected)),
            0,
        );
        assert!(game.events.is_empty());
        assert_eq!(
            game.player(0).resources.culture_tokens,
            culture - u8::from(recover)
        );
        assert_eq!(game.player(0).action_cards.contains(&1), recover);
        assert_eq!(game.action_cards_discarded.contains(&1), !recover);
    }
}

#[test]
fn rune_stone_response_chain_survives_undo_redo() {
    let initial = game(Civilization::Vikings);
    let pending = attack(initial);
    let offered = retreat(pending);
    let before = offered
        .player(0)
        .destroyed_structures
        .get_building(crate::city_pieces::Building::Obelisk);
    let completed = execute(
        reload(offered.clone()),
        Action::Response(EventResponse::Bool(true)),
        0,
    );
    assert!(completed.events.is_empty());
    assert_eq!(
        completed
            .player(0)
            .destroyed_structures
            .get_building(crate::city_pieces::Building::Obelisk),
        before + 1
    );
    assert!(
        completed.can_undo(),
        "Rune Stone response should be undoable"
    );
    let undone = try_execute_action(completed.clone(), Action::Undo, 0).unwrap();
    assert_eq!(
        undone
            .player(0)
            .destroyed_structures
            .get_building(crate::city_pieces::Building::Obelisk),
        before
    );
    assert!(matches!(
        &undone.current_event_handler().unwrap().request,
        PersistentEventRequest::BoolRequest(text)
            if text == "Do you want to convert an Obelisk to a Rune Stone?"
    ));
    let redone = try_execute_action(undone, Action::Redo, 0).unwrap();
    assert_eq!(save(&redone), save(&completed));
}

#[test]
fn mythical_response_chain_survives_undo_redo() {
    let mut initial = game(Civilization::Japan);
    initial.players[0].action_cards = vec![1];
    let pending = attack(reload(initial));
    let played = execute(
        pending,
        Action::Response(EventResponse::SelectHandCards(vec![HandCard::ActionCard(
            1,
        )])),
        0,
    );
    let offered = retreat(played);
    let culture = offered.player(0).resources.culture_tokens;
    let completed = execute(
        reload(offered.clone()),
        Action::Response(EventResponse::SelectHandCards(vec![HandCard::ActionCard(
            1,
        )])),
        0,
    );
    assert!(completed.events.is_empty());
    assert_eq!(completed.player(0).resources.culture_tokens, culture - 1);
    assert!(completed.player(0).action_cards.contains(&1));
    assert!(!completed.action_cards_discarded.contains(&1));
    assert!(completed.can_undo(), "Mythical response should be undoable");
    let undone = try_execute_action(completed.clone(), Action::Undo, 0).unwrap();
    assert_eq!(undone.player(0).resources.culture_tokens, culture);
    assert!(!undone.player(0).action_cards.contains(&1));
    assert!(undone.action_cards_discarded.contains(&1));
    assert!(matches!(
        &undone.current_event_handler().unwrap().request,
        PersistentEventRequest::SelectHandCards(request)
            if request.choices == vec![HandCard::ActionCard(1)]
    ));
    let redone = try_execute_action(undone, Action::Redo, 0).unwrap();
    assert_eq!(save(&redone), save(&completed));
}

#[test]
fn forced_retreat_triggers_civilization_listeners_without_a_retreat_response() {
    for civilization in [
        Civilization::Egypt,
        Civilization::Vikings,
        Civilization::Japan,
    ] {
        let mut initial = game(civilization);
        if matches!(civilization, Civilization::Japan) {
            initial.players[0].action_cards = vec![1];
        }
        initial
            .permanent_effects
            .push(crate::content::effects::PermanentEffect::SolarEclipse);
        let mut game = attack(reload(initial));
        if matches!(civilization, Civilization::Japan) {
            game = execute(
                game,
                Action::Response(EventResponse::SelectHandCards(vec![HandCard::ActionCard(
                    1,
                )])),
                0,
            );
        }
        // Solar Eclipse forces the retreat after casualty resolution; no Bool
        // Retreat response may be required before the civilization listener.
        while matches!(
            game.current_event_handler().map(|handler| &handler.request),
            Some(PersistentEventRequest::SelectUnits(_))
        ) {
            let request = match &game.current_event_handler().unwrap().request {
                PersistentEventRequest::SelectUnits(request) => request,
                _ => unreachable!(),
            };
            let needed = *request.request.needed.start() as usize;
            let casualties = request
                .request
                .choices
                .iter()
                .copied()
                .filter(|id| *id != 0)
                .take(needed)
                .collect::<Vec<_>>();
            game = execute(
                reload(game),
                Action::Response(EventResponse::SelectUnits(casualties)),
                0,
            );
        }
        match civilization {
            Civilization::Egypt => {
                assert_eq!(game.player(0).resources.culture_tokens, 5);
                assert!(game.events.is_empty());
            }
            Civilization::Vikings => {
                assert!(matches!(
                    &game.current_event_handler().unwrap().request,
                    PersistentEventRequest::BoolRequest(text)
                        if text == "Do you want to convert an Obelisk to a Rune Stone?"
                ));
            }
            Civilization::Japan => {
                assert!(matches!(
                    &game.current_event_handler().unwrap().request,
                    PersistentEventRequest::SelectHandCards(request)
                        if request.choices == vec![HandCard::ActionCard(1)]
                ));
            }
        }
    }
}

#[test]
fn legacy_civilization_retreats_preserve_serialized_states() {
    for civilization in [
        Civilization::Egypt,
        Civilization::Vikings,
        Civilization::Japan,
    ] {
        let mut initial = game(civilization);
        initial.retreat_objectives_from = Some(usize::MAX);
        initial.historical_actions = true;
        let initial_save = save(&initial);
        let mut actions = vec![Action::Movement(MovementAction::Move(MoveUnits::new(
            vec![0, 1, 2, 3],
            Position::from_offset("C1"),
            None,
            ResourcePile::empty(),
        )))];
        if matches!(civilization, Civilization::Japan) {
            actions.push(Action::Response(EventResponse::SelectUnits(vec![1, 2, 3])));
        }
        actions.push(Action::Response(EventResponse::Bool(true)));
        let mut recorded = initial;
        let mut states = Vec::new();
        for (index, action) in actions.iter().enumerate() {
            recorded = try_execute_action(recorded, action.clone(), 0).unwrap();
            match index {
                0 if matches!(civilization, Civilization::Japan) => {
                    assert!(matches!(
                        &recorded.current_event_handler().unwrap().request,
                        PersistentEventRequest::SelectUnits(_)
                    ));
                }
                0 => {
                    assert!(matches!(
                        &recorded.current_event_handler().unwrap().request,
                        PersistentEventRequest::BoolRequest(text) if text == "Do you want to retreat?"
                    ));
                }
                1 if matches!(civilization, Civilization::Japan) => {
                    assert!(matches!(
                        &recorded.current_event_handler().unwrap().request,
                        PersistentEventRequest::BoolRequest(text) if text == "Do you want to retreat?"
                    ));
                }
                _ => {
                    assert!(
                        recorded.events.is_empty(),
                        "legacy civilization invented a prompt"
                    );
                }
            }
            states.push(save(&recorded));
            recorded = reload(recorded);
            recorded.historical_actions = true;
        }
        let mut historical = load(initial_save);
        historical.historical_actions = true;
        for (action, expected) in actions.iter().zip(states) {
            historical = try_execute_action(historical, action.clone(), 0).unwrap();
            assert_eq!(save(&historical), expected, "legacy {civilization:?}");
        }
    }
}
