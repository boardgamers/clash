use super::*;
use crate::action::Action;
use crate::cache::Cache;
use crate::content::persistent_events::{EventResponse, PersistentEventRequest};
use crate::game::GameContext;
use crate::game_data::GameData;
use crate::unit::Unit;

fn setup() -> Game {
    let data: GameData = serde_json::from_str(include_str!(
        "../tests/test_games/incidents/barbarians_move.json"
    ))
    .unwrap();
    let cache = Cache::new(&data.options);
    let mut game = Game::from_data(data, cache, GameContext::Play);
    game.events.clear();
    game.barbarian_reinforcement_from = Some(0);
    game.log_index = 1;
    crate::log::current_turn_log_mut(&mut game)
        .actions
        .push(crate::log::ActionLogAction::new(
            Action::Response(EventResponse::SelectAdvance(
                crate::advance::Advance::Storage,
            )),
            0,
            None,
            0,
        ));
    let barbarian = get_barbarians_player(&game).index;
    game.players[barbarian].units.clear();
    game.players[barbarian].cities.clear();
    game
}
fn city(game: &mut Game, position: &str, units: &[UnitType]) -> Position {
    let pos = Position::from_offset(position);
    let player = get_barbarians_player(game).index;
    game.players[player].cities.push(City::new(player, pos));
    for unit in units {
        let id = game.players[player].next_unit_id;
        game.players[player].next_unit_id += 1;
        game.players[player]
            .units
            .push(Unit::new(player, pos, *unit, id));
    }
    pos
}
fn choose(game: Game, response: EventResponse) -> Game {
    let player = game.active_player();
    crate::game_api::execute(game, Action::Response(response), player)
}

#[test]
fn infantry_unlocks_all_available_types_and_full_cities_cannot_reinforce() {
    let mut game = setup();
    let pos = city(&mut game, "B3", &[UnitType::Infantry]);
    assert_eq!(
        get_barbarian_reinforcement_choices(&game, pos),
        barbarian_fighters()
    );
    on_reinforce_barbarians(&mut game, 0, vec![pos]);
    assert!(
        matches!(&game.current_event_handler().unwrap().request, PersistentEventRequest::SelectUnitType(r) if r.choices == barbarian_fighters())
    );
    // Reload a real pending decision, then resolve it exactly once.
    game = game.clone();
    game = choose(game, EventResponse::SelectUnitType(UnitType::Elephant));
    assert!(game.events.is_empty());
    assert_eq!(
        get_barbarians_player(&game)
            .get_units(pos)
            .iter()
            .map(|u| u.unit_type)
            .collect::<Vec<_>>(),
        vec![UnitType::Infantry, UnitType::Elephant]
    );
    let full = city(&mut game, "B1", &[UnitType::Infantry; 4]);
    assert!(get_barbarian_reinforcement_choices(&game, full).is_empty());
    assert!(!possible_barbarians_reinforcements(&game).contains(&full));
}

#[test]
fn first_unit_must_be_infantry_and_the_human_supply_does_not_limit_barbarians() {
    let mut game = setup();
    let pos = city(&mut game, "B3", &[]);
    let human = &mut game.players[0];
    human.units = (0..16)
        .map(|id| Unit::new(0, Position::from_offset("A1"), UnitType::Infantry, id))
        .collect();
    assert_eq!(human.available_units().infantry, 0);
    reinforce_after_move(
        &mut game,
        &EventPlayer::new(0, EventOrigin::Ability("test".into())),
    );
    assert!(game.events.is_empty());
    assert_eq!(
        get_barbarians_player(&game).get_units(pos)[0].unit_type,
        UnitType::Infantry
    );
}

#[test]
fn exhausted_barbarian_supply_excludes_empty_cities_but_keeps_cavalry_and_elephants() {
    let mut game = setup();
    let empty = city(&mut game, "B1", &[]);
    let pos = city(&mut game, "B3", &[UnitType::Infantry]);
    let player = get_barbarians_player(&game).index;
    for id in 100..119 {
        game.players[player].units.push(Unit::new(
            player,
            Position::from_offset("D2"),
            UnitType::Infantry,
            id,
        ));
    }
    assert!(get_barbarian_reinforcement_choices(&game, empty).is_empty());
    assert!(!possible_barbarians_reinforcements(&game).contains(&empty));
    assert_eq!(
        get_barbarian_reinforcement_choices(&game, pos),
        vec![UnitType::Cavalry, UnitType::Elephant]
    );
    on_reinforce_barbarians(&mut game, 0, vec![empty, pos]);
    game = choose(game, EventResponse::SelectUnitType(UnitType::Cavalry));
    assert!(game.events.is_empty());
    assert_eq!(get_barbarians_player(&game).get_units(pos).len(), 2);
}

#[test]
fn each_city_receives_one_unit_and_supply_is_rechecked_between_choices() {
    let mut game = setup();
    let first = city(&mut game, "B1", &[UnitType::Infantry]);
    let second = city(&mut game, "B3", &[UnitType::Infantry]);
    let player = get_barbarians_player(&game).index;
    for id in 100..103 {
        game.players[player].units.push(Unit::new(
            player,
            Position::from_offset("D2"),
            UnitType::Elephant,
            id,
        ));
    }
    on_reinforce_barbarians(&mut game, 0, vec![first, second]);
    game = choose(game, EventResponse::SelectPositions(vec![second]));
    assert!(
        matches!(&game.current_event_handler().unwrap().request, PersistentEventRequest::SelectUnitType(r) if r.description.contains(&second.to_string())),
        "unit prompt must name the selected city, not the original first city"
    );
    game = choose(game, EventResponse::SelectUnitType(UnitType::Elephant));
    assert!(
        matches!(&game.current_event_handler().unwrap().request, PersistentEventRequest::SelectUnitType(r) if r.choices == vec![UnitType::Infantry, UnitType::Cavalry])
    );
    game = game.clone();
    game = choose(game, EventResponse::SelectUnitType(UnitType::Cavalry));
    assert!(game.events.is_empty());
    assert_eq!(get_barbarians_player(&game).get_units(first).len(), 2);
    assert_eq!(get_barbarians_player(&game).get_units(second).len(), 2);
}

#[test]
fn selecting_empty_f4_places_infantry_before_asking_for_g3s_unit() {
    let mut game = setup();
    let f4 = city(&mut game, "F4", &[]);
    let g3 = city(&mut game, "G3", &[UnitType::Infantry]);
    // The pending game has the reverse event order, even though F4 is forced.
    on_reinforce_barbarians(&mut game, 0, vec![g3, f4]);
    assert_eq!(
        get_barbarians_player(&game).get_units(f4)[0].unit_type,
        UnitType::Infantry
    );
    assert!(matches!(
        &game.current_event_handler().unwrap().request,
        PersistentEventRequest::SelectUnitType(r) if r.description.contains("G3") && r.choices == barbarian_fighters()
    ));
}

#[test]
fn three_empty_cities_reinforce_automatically_when_supply_can_serve_them_all() {
    let mut game = setup();
    let cities = ["B1", "B3", "D2"].map(|pos| city(&mut game, pos, &[]));
    on_reinforce_barbarians(&mut game, 0, cities.to_vec());
    assert!(
        game.events.is_empty(),
        "forced placements must not ask for city order"
    );
    for pos in cities {
        let units = get_barbarians_player(&game).get_units(pos);
        assert_eq!(units.len(), 1);
        assert_eq!(units[0].unit_type, UnitType::Infantry);
    }
}

#[test]
fn insufficient_infantry_supply_keeps_the_city_choice() {
    let mut game = setup();
    let first = city(&mut game, "B1", &[]);
    let second = city(&mut game, "B3", &[]);
    let barbarian = get_barbarians_player(&game).index;
    let limit = game.players[barbarian].unit_limit().infantry;
    for id in 0..u32::from(limit - 1) {
        game.players[barbarian].units.push(Unit::new(
            barbarian,
            Position::from_offset("D2"),
            UnitType::Infantry,
            id,
        ));
    }
    game.players[barbarian].next_unit_id = u32::from(limit);
    on_reinforce_barbarians(&mut game, 0, vec![first, second]);
    assert!(
        matches!(&game.current_event_handler().unwrap().request, PersistentEventRequest::SelectPositions(r) if r.choices == vec![first, second])
    );
    game = choose(game, EventResponse::SelectPositions(vec![second]));
    assert!(game.events.is_empty());
    assert!(get_barbarians_player(&game).get_units(first).is_empty());
    assert_eq!(get_barbarians_player(&game).get_units(second).len(), 1);
}

fn snapshot(game: &Game) -> Game {
    let saved = serde_json::to_value(crate::game_data::cloned_data(game)).unwrap();
    let data: GameData = serde_json::from_value(saved).unwrap();
    let cache = Cache::new(&data.options);
    Game::from_data(data, cache, GameContext::Play)
}

#[test]
fn mixed_reinforcements_place_all_empty_cities_before_offering_occupied_cities() {
    let mut game = setup();
    let a = city(&mut game, "B1", &[UnitType::Infantry]);
    let b = city(&mut game, "B3", &[UnitType::Infantry]);
    let empty_a = city(&mut game, "F4", &[]);
    let empty_b = city(&mut game, "G3", &[]);
    on_reinforce_barbarians(&mut game, 0, vec![a, empty_a, b, empty_b]);
    for pos in [empty_a, empty_b] {
        assert_eq!(
            get_barbarians_player(&game).get_units(pos)[0].unit_type,
            UnitType::Infantry
        );
    }
    let PersistentEventRequest::SelectPositions(request) =
        &game.current_event_handler().unwrap().request
    else {
        panic!("choose an occupied city")
    };
    assert_eq!(request.choices, vec![a, b]);
    let view = crate::web_view::view(&game, Some(0));
    let options = view["decision"]["options"].as_array().unwrap();
    assert_eq!(
        options.len(),
        2,
        "empty cities must not appear in city choices"
    );
    assert!(
        options
            .iter()
            .all(|o| o["value"] != serde_json::json!(empty_a)
                && o["value"] != serde_json::json!(empty_b))
    );
    game = snapshot(&game);
    game = choose(game, EventResponse::SelectPositions(vec![b]));
    assert!(matches!(&game.current_event_handler().unwrap().request,
        PersistentEventRequest::SelectUnitType(r) if r.description.contains("B3")));
    game = choose(game, EventResponse::SelectUnitType(UnitType::Cavalry));
    game = snapshot(&game);
    game = choose(game, EventResponse::SelectUnitType(UnitType::Elephant));
    assert!(game.events.is_empty());
    assert_eq!(get_barbarians_player(&game).get_units(a).len(), 2);
    assert_eq!(get_barbarians_player(&game).get_units(b).len(), 2);
}

#[test]
fn scarce_infantry_keeps_mixed_city_selection_and_rechecks_after_placement() {
    let mut game = setup();
    let occupied = city(&mut game, "B1", &[UnitType::Infantry]);
    let first = city(&mut game, "F4", &[]);
    let second = city(&mut game, "G3", &[]);
    let barbarian = get_barbarians_player(&game).index;
    let limit = game.players[barbarian].unit_limit().infantry;
    for id in 0..u32::from(limit - 2) {
        game.players[barbarian].units.push(Unit::new(
            barbarian,
            Position::from_offset("D2"),
            UnitType::Infantry,
            id + 100,
        ));
    }
    on_reinforce_barbarians(&mut game, 0, vec![occupied, first, second]);
    assert!(matches!(&game.current_event_handler().unwrap().request,
        PersistentEventRequest::SelectPositions(r) if r.choices.len() == 3 && r.choices.contains(&occupied) && r.choices.contains(&first) && r.choices.contains(&second)));
    game = choose(game, EventResponse::SelectPositions(vec![second]));
    assert_eq!(get_barbarians_player(&game).get_units(second).len(), 1);
    assert!(get_barbarians_player(&game).get_units(first).is_empty());
    assert!(matches!(&game.current_event_handler().unwrap().request,
        PersistentEventRequest::SelectUnitType(r) if r.description.contains("B1")));
}

#[test]
fn legacy_mixed_position_answer_survives_reload_and_live_boundary_stamp() {
    let mut game = setup();
    game.barbarian_reinforcement_from = None;
    let empty = city(&mut game, "F4", &[]);
    let occupied = city(&mut game, "G3", &[UnitType::Infantry]);
    on_reinforce_barbarians(&mut game, 0, vec![occupied, empty]);
    assert!(matches!(&game.current_event_handler().unwrap().request,
        PersistentEventRequest::SelectPositions(r) if r.choices.contains(&occupied) && r.choices.contains(&empty)));
    let choices = crate::web_view::view(&game, Some(0))["decision"]["options"]
        .as_array()
        .unwrap()
        .clone();
    assert!(
        choices
            .iter()
            .any(|o| o["value"] == serde_json::json!(empty))
    );
    game = snapshot(&game);
    game = choose(game, EventResponse::SelectPositions(vec![occupied]));
    assert!(game.barbarian_reinforcement_from.is_some());
    assert!(get_barbarians_player(&game).get_units(empty).is_empty());
    assert!(matches!(&game.current_event_handler().unwrap().request,
        PersistentEventRequest::SelectUnitType(r) if r.description.contains("G3")));
    game = snapshot(&game);
    game = choose(game, EventResponse::SelectUnitType(UnitType::Elephant));
    assert_eq!(get_barbarians_player(&game).get_units(empty).len(), 1);
    assert!(game.events.is_empty());
}

#[test]
fn unstamped_legacy_reinforcement_keeps_city_choice_after_first_city_completes() {
    let mut game = setup();
    game.barbarian_reinforcement_from = None;
    let first = city(&mut game, "G3", &[UnitType::Infantry]);
    let empty = city(&mut game, "F4", &[]);
    let second = city(&mut game, "B3", &[UnitType::Infantry]);
    on_reinforce_barbarians(&mut game, 0, vec![first, empty, second]);
    // Old pending saves did not carry this flag. The live city answer must
    // stamp the boundary without changing any remaining request rules.
    game.current_event_mut().barbarian_reinforcement_legacy = None;
    game = snapshot(&game);
    assert!(matches!(&game.current_event_handler().unwrap().request,
        PersistentEventRequest::SelectPositions(r) if r.choices.len() == 3 && r.choices.contains(&first) && r.choices.contains(&empty) && r.choices.contains(&second)));
    game = choose(game, EventResponse::SelectPositions(vec![first]));
    assert!(game.barbarian_reinforcement_from.is_some());
    game = choose(game, EventResponse::SelectUnitType(UnitType::Cavalry));
    assert!(get_barbarians_player(&game).get_units(empty).is_empty());
    assert!(matches!(&game.current_event_handler().unwrap().request,
        PersistentEventRequest::SelectPositions(r) if r.choices.len() == 2 && r.choices.contains(&empty) && r.choices.contains(&second)));
}

#[test]
fn recorded_legacy_and_new_mixed_responses_replay_without_changing_request_order() {
    for legacy in [true, false] {
        let mut initial = setup();
        initial.barbarian_reinforcement_from = Some(if legacy { usize::MAX } else { 0 });
        let empty = city(&mut initial, "F4", &[]);
        let occupied = city(&mut initial, "G3", &[UnitType::Infantry]);
        // Add another occupied city so choosing G3 leaves a meaningful follow-up.
        let other = city(&mut initial, "B3", &[UnitType::Infantry]);
        on_reinforce_barbarians(&mut initial, 0, vec![occupied, empty, other]);
        let initial_save = serde_json::to_value(crate::game_data::cloned_data(&initial)).unwrap();
        let first = if legacy {
            assert!(matches!(&initial.current_event_handler().unwrap().request,
                PersistentEventRequest::SelectPositions(r) if r.choices.contains(&empty)));
            EventResponse::SelectPositions(vec![occupied])
        } else {
            assert_eq!(get_barbarians_player(&initial).get_units(empty).len(), 1);
            EventResponse::SelectPositions(vec![other])
        };
        let actions = [first, EventResponse::SelectUnitType(UnitType::Cavalry)];
        let mut recorded = initial;
        let mut states = vec![];
        for action in &actions {
            recorded = choose(recorded, action.clone());
            states.push(serde_json::to_value(crate::game_data::cloned_data(&recorded)).unwrap());
            recorded = snapshot(&recorded);
            recorded.historical_actions = true;
        }
        let data: GameData = serde_json::from_value(initial_save).unwrap();
        let cache = Cache::new(&data.options);
        let mut replayed = Game::from_data(data, cache, GameContext::Play);
        replayed.historical_actions = true;
        for (action, expected) in actions.iter().zip(states) {
            replayed = choose(replayed, action.clone());
            assert_eq!(
                serde_json::to_value(crate::game_data::cloned_data(&replayed)).unwrap(),
                expected,
                "historical mixed response changed, legacy={legacy}"
            );
        }
        if legacy {
            assert!(get_barbarians_player(&replayed).get_units(empty).is_empty());
            assert!(matches!(&replayed.current_event_handler().unwrap().request,
                PersistentEventRequest::SelectPositions(r) if r.choices.contains(&empty)));
        }
    }
}

#[test]
fn legacy_mixed_position_answer_redoes_with_its_original_city_prompt() {
    let mut game = setup();
    game.barbarian_reinforcement_from = Some(usize::MAX);
    let empty = city(&mut game, "F4", &[]);
    let first = city(&mut game, "G3", &[UnitType::Infantry]);
    let second = city(&mut game, "B3", &[UnitType::Infantry]);
    on_reinforce_barbarians(&mut game, 0, vec![first, empty, second]);
    game = choose(game, EventResponse::SelectPositions(vec![first]));
    game = choose(game, EventResponse::SelectUnitType(UnitType::Cavalry));
    assert!(matches!(&game.current_event_handler().unwrap().request,
        PersistentEventRequest::SelectPositions(r) if r.choices.contains(&empty)));
    let undone = choose_action(game, Action::Undo);
    let redone = choose_action(undone, Action::Redo);
    assert!(matches!(&redone.current_event_handler().unwrap().request,
        PersistentEventRequest::SelectPositions(r) if r.choices.contains(&empty)));
    assert!(get_barbarians_player(&redone).get_units(empty).is_empty());
}

fn choose_action(game: Game, action: Action) -> Game {
    let player = game.active_player();
    crate::game_api::execute(game, action, player)
}

#[test]
fn reinforcement_boundary_is_independent_and_survives_replay() {
    use crate::game_api::log_length;
    use crate::game_setup::{GameSetupBuilder, setup_game};
    let mut game = setup_game(
        &GameSetupBuilder::new(2)
            .seed("reinforcement-boundary".into())
            .build(),
    );
    assert_eq!(game.barbarian_reinforcement_from, Some(0));
    let player = game.active_player();
    game = crate::action::try_execute_action(
        game,
        Action::Playing(crate::playing_actions::PlayingAction::EndTurn),
        player,
    )
    .unwrap();
    let cursor = log_length(&game);
    let saved = serde_json::to_value(crate::game_data::cloned_data(&game)).unwrap();
    assert_eq!(snapshot(&game).barbarian_reinforcement_from, Some(0));
    let restored =
        crate::replay::replay(serde_json::from_value(saved.clone()).unwrap(), Some(cursor))
            .unwrap();
    assert_eq!(restored.barbarian_reinforcement_from, Some(0));
    let mut old = saved;
    old.as_object_mut()
        .unwrap()
        .remove("barbarian_reinforcement_from");
    let restored = crate::replay::replay(serde_json::from_value(old).unwrap(), None).unwrap();
    assert_eq!(restored.barbarian_reinforcement_from, Some(cursor + 1));
}

fn add_barbarian_units(game: &mut Game, pos: Position, units: &[UnitType]) -> Vec<u32> {
    let player = get_barbarians_player(game).index;
    units
        .iter()
        .map(|unit| {
            let id = game.players[player].next_unit_id;
            game.players[player].next_unit_id += 1;
            game.players[player]
                .units
                .push(Unit::new(player, pos, *unit, id));
            id
        })
        .collect()
}

#[test]
fn barbarian_move_destinations_respects_stack_limit_and_unmoved_units_in_normal_and_hunnic_modes() {
    let mut game = setup();
    game.barbarian_movement_from = Some(0);
    // In Odd-Q coordinates, B2=(1,1) is distance 2 from C1=(2,-1) with land steps B1=(1,0) and C2=(2,0).
    let a3 = Position::from_offset("A3");
    let b1 = Position::from_offset("B1");
    let b2 = Position::from_offset("B2");
    let b3 = Position::from_offset("B3");
    let c1 = Position::from_offset("C1");
    let c2 = Position::from_offset("C2");
    game.players[1].cities.clear();
    game.players[0].cities = vec![City::new(0, c1)];

    let moved_on_b2 = add_barbarian_units(&mut game, b2, &[UnitType::Cavalry, UnitType::Cavalry]);
    let _unmoved_on_b2 =
        add_barbarian_units(&mut game, b2, &[UnitType::Infantry, UnitType::Infantry]);
    add_barbarian_units(
        &mut game,
        b1,
        &[UnitType::Infantry, UnitType::Infantry, UnitType::Infantry],
    );
    add_barbarian_units(&mut game, c2, &[UnitType::Infantry, UnitType::Infantry]);

    let state = BarbariansEventState {
        moved_units: moved_on_b2,
        ..BarbariansEventState::new()
    };
    // Normal branch: 2 unmoved on B2 + 3 on B1 = 5 > STACK_LIMIT (excluded); 2 + 2 on C2 = 4 (included).
    assert_eq!(barbarian_move_destinations(&game, 0, &state, b2), vec![c2]);

    // Legacy boundary preserves stack_size = 0 in the normal branch.
    game.barbarian_movement_from = Some(usize::MAX);
    let mut legacy_dests = barbarian_move_destinations(&game, 0, &state, b2);
    legacy_dests.sort();
    assert_eq!(legacy_dests, vec![b1, c2]);

    // Hunnic Tribes branch: 2 already-moved + 2 unmoved on B2.
    let mut hun_game = setup();
    hun_game.barbarian_movement_from = Some(0);
    let moved_on_b2 =
        add_barbarian_units(&mut hun_game, b2, &[UnitType::Cavalry, UnitType::Cavalry]);
    let _unmoved_on_b2 =
        add_barbarian_units(&mut hun_game, b2, &[UnitType::Infantry, UnitType::Infantry]);
    add_barbarian_units(&mut hun_game, b3, &[UnitType::Infantry, UnitType::Infantry]);
    add_barbarian_units(
        &mut hun_game,
        b1,
        &[UnitType::Infantry, UnitType::Infantry, UnitType::Infantry],
    );
    let hun_state = BarbariansEventState {
        hunnic_tribes: true,
        moved_units: moved_on_b2,
        ..BarbariansEventState::new()
    };
    let dests = barbarian_move_destinations(&hun_game, 0, &hun_state, b2);
    assert!(dests.contains(&b3), "2 unmoved + 2 on B3 <= 4");
    assert!(dests.contains(&a3), "2 unmoved + 0 on A3 <= 4");
    assert!(!dests.contains(&b1), "2 unmoved + 3 on B1 = 5 > 4");

    // Legacy Hunnic Tribes counted all 4 units on B2, excluding B3 (4 + 2 > 4).
    hun_game.barbarian_movement_from = Some(usize::MAX);
    let legacy_hun = barbarian_move_destinations(&hun_game, 0, &hun_state, b2);
    assert!(!legacy_hun.contains(&b3));
    assert!(legacy_hun.contains(&a3));
}

#[test]
fn map_guide_matches_corrected_barbarian_move_destinations() {
    let mut game = setup();
    game.barbarian_movement_from = Some(0);
    let b1 = Position::from_offset("B1");
    let b2 = Position::from_offset("B2");
    let c1 = Position::from_offset("C1");
    let c2 = Position::from_offset("C2");
    game.players[1].cities.clear();
    game.players[0].cities = vec![City::new(0, c1)];
    add_barbarian_units(&mut game, b2, &[UnitType::Infantry, UnitType::Infantry]);
    add_barbarian_units(
        &mut game,
        b1,
        &[UnitType::Infantry, UnitType::Infantry, UnitType::Infantry],
    );
    add_barbarian_units(&mut game, c2, &[UnitType::Infantry, UnitType::Infantry]);

    let guide = map_guide(&game, 0);
    let b2_moves: Vec<&str> = guide["moves"]
        .as_array()
        .expect("moves array")
        .iter()
        .filter(|m| m["from"] == "B2")
        .map(|m| m["to"].as_str().expect("destination string"))
        .collect();
    assert_eq!(b2_moves, vec!["C2"]);
}
