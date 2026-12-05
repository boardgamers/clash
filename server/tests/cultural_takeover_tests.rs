use serde_json::{Value, json};
use server::action::{Action, execute_action, try_execute_action};
use server::cache::Cache;
use server::city_pieces::Building;
use server::content::effects::{CulturalTakeoverEffect, PermanentEffect};
use server::content::persistent_events::{EventResponse, SelectedStructure};
use server::cultural_influence::InfluenceCultureAttempt;
use server::game::{Game, GameContext};
use server::game_data::GameData;
use server::map::Terrain;
use server::playing_actions::{PlayingAction, PlayingActionType};
use server::position::Position;
use server::resource_pile::ResourcePile;
use server::structure::Structure;
use server::unit::UnitType;

fn source() -> Position {
    Position::from_offset("C3")
}
fn target() -> Position {
    source().neighbors()[0]
}

// Synthetic board based only on the repository's public test fixture.
fn fixture(building: bool, owner: usize, success: bool) -> Game {
    fixture_card(building, owner, success, 15)
}

fn fixture_card(building: bool, owner: usize, success: bool, card: u8) -> Game {
    let mut data: Value =
        serde_json::from_str(include_str!("test_games/base/recruit.json")).unwrap();
    let p = &mut data["players"][0];
    p["civilization"] = json!("India");
    p["advances"] = json!(["Farming", "Mining", "Bartering"]);
    p["cities"] =
        json!([{ "position": source(), "mood_state":"Happy", "city_pieces":{"market":0}}]);
    p["units"] = json!([]);
    p["next_unit_id"] = json!(0);
    p["action_cards"] = json!([card]);
    p["objective_cards"] = json!([]);
    p["resources"] =
        json!({"food":2,"wood":7,"ore":7,"ideas":7,"gold":7,"mood_tokens":7,"culture_tokens":7});
    p["resource_limit"] = p["resources"].clone();
    data["players"][1]["objective_cards"] = json!([]);
    data["players"][1]["units"] = json!([]);
    data["players"].as_array_mut().unwrap().extend([
        json!({"id":2,"civilization":"Barbarians","next_unit_id":2}),
        json!({"id":3,"civilization":"Pirates","next_unit_id":0}),
    ]);
    data["players"][owner]["cities"] = json!([{
        "position":target(), "mood_state":"Angry",
        "city_pieces":if building { json!({"market":owner}) } else { json!({}) }
    }]);
    // Keep an eligible settlement available so the actual card can be played.
    if let Some(cities) = data["players"][2]["cities"].as_array_mut() {
        cities.push(json!({"position":source().neighbors()[1],"mood_state":"Angry"}));
    }
    if owner != 2 {
        data["players"][2]["cities"] =
            json!([{"position":source().neighbors()[1],"mood_state":"Angry"}]);
    }
    data["players"][2]["units"] = json!([
        {"id":0,"position":target(),"unit_type":"Infantry"},
        {"id":1,"position":target(),"unit_type":"Infantry"}
    ]);
    // The historical recruit fixture's header said round 2 while its log was
    // round 1. This synthetic board needs consistent turn provenance.
    data["round"] = json!(1);
    data["actions_left"] = json!(3);
    data["dice_roll_outcomes"] = if success { json!([10]) } else { json!([0]) };
    let data: GameData = serde_json::from_value(data).unwrap();
    let cache = Cache::new(&data.options);
    let mut game = Game::from_data(data, cache, GameContext::Play);
    game.map.tiles.clear();
    game.map.unexplored_blocks.clear();
    for position in std::iter::once(source()).chain(source().neighbors()) {
        game.map.tiles.insert(position, Terrain::Fertile);
    }
    execute_action(game, Action::Playing(PlayingAction::ActionCard(card)), 0)
}

fn influence(game: Game, building: bool) -> Game {
    execute_action(
        game,
        Action::Playing(PlayingAction::InfluenceCultureAttempt(
            InfluenceCultureAttempt::new(
                SelectedStructure::new(
                    target(),
                    if building {
                        Structure::Building(Building::Market)
                    } else {
                        Structure::CityCenter
                    },
                ),
                PlayingActionType::InfluenceCultureAttempt,
            ),
        )),
        0,
    )
}

fn assert_consumed(game: &Game) {
    assert!(!game.permanent_effects.iter().any(|e| matches!(
        e,
        PermanentEffect::CulturalTakeover | PermanentEffect::CulturalTakeoverPending(_)
    )));
}

#[test]
fn cultural_takeover_does_not_replace_army_after_building_influence() {
    for owner in [2, 1] {
        let game = fixture(true, owner, true);
        let barbarians = game
            .player(2)
            .units
            .iter()
            .map(|u| (u.id, u.position, u.unit_type))
            .collect::<Vec<_>>();
        let game = influence(game, true);
        assert_eq!(game.get_any_city(target()).player_index, owner);
        assert_eq!(
            game.get_any_city(target())
                .pieces
                .building_owner(Building::Market),
            Some(0)
        );
        assert_eq!(
            game.player(2)
                .units
                .iter()
                .map(|u| (u.id, u.position, u.unit_type))
                .collect::<Vec<_>>(),
            barbarians
        );
        assert!(game.player(0).units.is_empty());
        assert!(
            game.current_event_handler().is_none(),
            "building influence must not ask for a replacement unit"
        );
        assert!(game.successful_cultural_influence);
        assert_consumed(&game);
    }
}

#[test]
fn cultural_takeover_transfers_settlement_and_replaces_army() {
    let game = influence(fixture(false, 2, true), false);
    assert_eq!(game.get_any_city(target()).player_index, 0);
    assert!(game.player(2).units.is_empty());
    assert!(game.current_event_handler().is_some());
    assert_consumed(&game);
    let game = execute_action(
        game,
        Action::Response(EventResponse::SelectUnitType(UnitType::Infantry)),
        0,
    );
    assert_eq!(game.player(0).units.len(), 1);
    assert_eq!(game.player(0).units[0].unit_type, UnitType::Infantry);
    assert_eq!(game.player(0).units[0].position, target());
    assert!(game.current_event_handler().is_none());
}

#[test]
fn cultural_takeover_failed_influence_leaves_city_and_army_unchanged() {
    for building in [false, true] {
        let game = fixture(building, 2, false);
        let barbarians = game
            .player(2)
            .units
            .iter()
            .map(|u| (u.id, u.position, u.unit_type))
            .collect::<Vec<_>>();
        let game = influence(game, building);
        let game = execute_action(
            game,
            Action::Response(EventResponse::Payment(vec![ResourcePile::empty()])),
            0,
        );
        assert_eq!(game.get_any_city(target()).player_index, 2);
        if building {
            assert_eq!(
                game.get_any_city(target())
                    .pieces
                    .building_owner(Building::Market),
                Some(2)
            );
        }
        assert_eq!(
            game.player(2)
                .units
                .iter()
                .map(|u| (u.id, u.position, u.unit_type))
                .collect::<Vec<_>>(),
            barbarians
        );
        assert!(game.player(0).units.is_empty());
        assert!(game.current_event_handler().is_none());
        assert!(!game.successful_cultural_influence);
        assert_consumed(&game);
    }
}

#[test]
fn cultural_takeover_empty_settlement_needs_no_replacement() {
    let mut game = fixture(false, 2, true);
    game.player_mut(2).units.clear();
    let game = influence(game, false);
    assert_eq!(game.get_any_city(target()).player_index, 0);
    assert!(game.player(0).units.is_empty());
    assert!(game.current_event_handler().is_none());
    assert_consumed(&game);
}

#[test]
fn cultural_takeover_does_not_allow_large_or_other_player_settlements() {
    for (building, owner) in [(true, 2), (false, 1)] {
        let game = fixture(building, owner, true);
        assert!(
            server::cultural_influence::influence_culture_boost_cost(
                &game,
                0,
                &SelectedStructure::new(target(), Structure::CityCenter),
                &PlayingActionType::InfluenceCultureAttempt,
                false,
                false,
                owner,
            )
            .is_err()
        );
    }
}

fn pending(game: &Game) -> &CulturalTakeoverEffect {
    game.permanent_effects
        .iter()
        .find_map(|e| match e {
            PermanentEffect::CulturalTakeoverPending(e) => Some(e),
            _ => None,
        })
        .expect("owned pending continuation")
}
fn reload(value: Value) -> Game {
    let data: GameData = serde_json::from_value(value).unwrap();
    let cache = Cache::new(&data.options);
    Game::from_data(data, cache, GameContext::Play)
}
fn legacy(game: &Game) -> Value {
    let mut value = serde_json::to_value(game.cloned_data()).unwrap();
    value["permanent_effects"] = json!(["CulturalTakeover"]);
    value
}
fn end(game: Game, player: usize) -> Game {
    execute_action(game, Action::Playing(PlayingAction::EndTurn), player)
}
fn center_legal(game: &Game, player: usize) -> bool {
    server::cultural_influence::influence_culture_boost_cost(
        game,
        player,
        &SelectedStructure::new(target(), Structure::CityCenter),
        &PlayingActionType::InfluenceCultureAttempt,
        false,
        false,
        2,
    )
    .is_ok()
}

#[test]
fn both_cards_are_owned_consumed_and_discarded_exactly_once() {
    for card in [15, 16] {
        let game = fixture_card(false, 2, true, card);
        assert_eq!(pending(&game).player, 0);
        assert_eq!(pending(&game).card, card);
        assert!(game.player(0).action_cards.is_empty());
        assert_eq!(
            game.action_cards_discarded
                .iter()
                .filter(|id| **id == card)
                .count(),
            1
        );
        let game = influence(game, false);
        assert_consumed(&game);
        assert_eq!(
            game.current_event_handler().unwrap().origin,
            server::events::EventOrigin::CivilCard(card)
        );
        let game = execute_action(
            game,
            Action::Response(EventResponse::SelectUnitType(UnitType::Infantry)),
            0,
        );
        assert_consumed(&game);
        assert_eq!(
            game.action_cards_discarded
                .iter()
                .filter(|id| **id == card)
                .count(),
            1
        );
    }
}

#[test]
fn continuation_blocks_unrelated_actions_and_stacking_but_can_be_forfeited() {
    let mut game = fixture(false, 2, true);
    game.player_mut(0).action_cards.push(16);
    for action in [
        PlayingActionType::ActionCard(16),
        PlayingActionType::Collect,
        PlayingActionType::Construct,
        PlayingActionType::Advance,
        PlayingActionType::Recruit,
        PlayingActionType::MoveUnits,
    ] {
        assert!(action.is_available(&game, 0).is_err(), "{action:?}");
    }
    assert!(PlayingActionType::EndTurn.is_available(&game, 0).is_ok());
    assert!(
        try_execute_action(
            game.clone(),
            Action::Movement(server::movement::MovementAction::Stop),
            0
        )
        .err()
        .unwrap()
        .contains("Choose influence next")
    );
    let game = end(game, 0);
    assert_consumed(&game);
    assert!(!center_legal(&game, 1));
    let game = end(game, 1);
    assert_consumed(&game);
    assert!(!center_legal(&game, 0));
}

#[test]
fn no_targets_or_actions_left_does_not_trap_the_owner() {
    let mut game = fixture(false, 2, true);
    game.player_mut(2).cities.clear();
    game.actions_left = 0;
    assert!(PlayingActionType::EndTurn.is_available(&game, 0).is_ok());
    assert_consumed(&end(game, 0));
}

#[test]
fn modern_and_proven_legacy_pending_reload_with_original_card() {
    for card in [15, 16] {
        let original = fixture_card(false, 2, true, card);
        for game in [original.clone(), reload(legacy(&original))] {
            assert_eq!(pending(&game).player, 0);
            assert_eq!(pending(&game).card, card);
            assert!(center_legal(&game, 0));
            assert!(!center_legal(&game, 1));
            let game = influence(game, false);
            assert_eq!(game.get_any_city(target()).player_index, 0);
            assert_consumed(&game);
        }
    }
}

#[test]
fn legacy_mid_attempt_reload_consumes_on_failure_not_at_payment_prompt() {
    let original = influence(fixture(false, 2, false), false);
    assert!(original.current_event_handler().is_some());
    for game in [original.clone(), reload(legacy(&original))] {
        assert_eq!(pending(&game).player, 0);
        let game = execute_action(
            game,
            Action::Response(EventResponse::Payment(vec![ResourcePile::empty()])),
            0,
        );
        assert_consumed(&game);
        assert_eq!(game.get_any_city(target()).player_index, 2);
    }
}

#[test]
fn legacy_stale_ambiguous_cancelled_and_consumed_markers_are_dropped() {
    let original = fixture(false, 2, true);
    // Another player's turn, then the original owner's later turn: neither can inherit it.
    let next = end(original.clone(), 0);
    assert_consumed(&reload(legacy(&next)));
    assert_consumed(&reload(legacy(&end(next, 1))));
    let mut missing = legacy(&original);
    missing["log"] = json!([]);
    missing["log_index"] = json!(0);
    assert_consumed(&reload(missing));
    let mut wrong_round = legacy(&original);
    wrong_round["round"] = json!(2);
    assert_consumed(&reload(wrong_round));
    let mut undone = legacy(&original);
    undone["log_index"] = json!(0);
    assert_consumed(&reload(undone));
    let mut forged = legacy(&original);
    // Neither arbitrary prose nor a card merely present in the discard pile proves resolution.
    let actions = forged["log"].as_array_mut().unwrap().last_mut().unwrap()["rounds"]
        .as_array_mut()
        .unwrap()
        .last_mut()
        .unwrap()["turns"]
        .as_array_mut()
        .unwrap()
        .last_mut()
        .unwrap()["actions"]
        .as_array_mut()
        .unwrap();
    for action in actions {
        action["items"] = json!([]);
        action["log"] = json!(["Cultural Takeover: You may influence Barbarian cities of size 1."]);
    }
    assert_consumed(&reload(forged));
    let mut cancelled = legacy(&original);
    let actions = cancelled["log"].as_array_mut().unwrap().last_mut().unwrap()["rounds"]
        .as_array_mut()
        .unwrap()
        .last_mut()
        .unwrap()["turns"]
        .as_array_mut()
        .unwrap()
        .last_mut()
        .unwrap()["actions"]
        .as_array_mut()
        .unwrap();
    for action in actions {
        if let Some(items) = action["items"].as_array_mut() {
            for item in items {
                if item.get("HandCard").is_some() {
                    item["origin"] = json!({"SpecialAdvance":"Subterfuge"});
                }
            }
        }
    }
    assert_consumed(&reload(cancelled));
    // A completed ordinary influence cannot revive an old marker.
    let resolved = influence(fixture(true, 1, true), true);
    assert_consumed(&reload(legacy(&resolved)));
    // The replacement-unit prompt is already after consumption, not a pending attempt.
    let replacement = influence(original, false);
    assert_consumed(&reload(legacy(&replacement)));
}

#[test]
fn wrong_actor_cannot_use_or_consume_the_owned_continuation() {
    let game = fixture(false, 2, true);
    assert!(try_execute_action(game.clone(), Action::Playing(PlayingAction::EndTurn), 1).is_err());
    assert_eq!(pending(&game).player, 0);
    // Even a corrupted/stale marker owned by somebody else cannot affect a legal
    // ordinary building influence, nor be consumed by that unrelated outcome.
    let mut game = fixture(true, 1, true);
    if let PermanentEffect::CulturalTakeoverPending(e) = &mut game.permanent_effects[0] {
        e.player = 1;
    }
    let game = influence(game, true);
    assert_eq!(pending(&game).player, 1);
    assert!(game.current_event_handler().is_none());
    assert!(game.player(0).units.is_empty());
}

#[test]
fn duplicate_saved_markers_are_normalized_without_stacking() {
    let mut game = fixture(false, 2, true);
    game.permanent_effects
        .push(game.permanent_effects[0].clone());
    game.permanent_effects
        .push(PermanentEffect::CulturalTakeover);
    let game = game.clone();
    assert_eq!(game.permanent_effects.len(), 1);
    assert_consumed(&influence(game, false));
}

#[test]
fn collection_modifiers_keep_their_flow_and_legacy_saves_can_forfeit() {
    use server::collect::{Collect, PositionCollection};
    use server::content::custom_actions::PlayingActionModifier;
    use server::content::effects::CollectEffect;
    for (card, effect) in [
        (19, CollectEffect::ProductionFocus),
        (29, CollectEffect::MassProduction),
    ] {
        for modified in [false, true] {
            let mut value: Value = serde_json::from_str(include_str!(
                "test_games/advances/collect_free_economy.json"
            ))
            .unwrap();
            value["players"][0]["action_cards"] = json!([card]);
            for p in value["players"].as_array_mut().unwrap() {
                p["objective_cards"] = json!([]);
            }
            let game = reload(value);
            let game = execute_action(game, Action::Playing(PlayingAction::ActionCard(card)), 0);
            assert!(
                game.permanent_effects
                    .contains(&PermanentEffect::Collect(effect.clone()))
            );
            assert!(PlayingActionType::Advance.is_available(&game, 0).is_err());
            assert!(
                try_execute_action(
                    game.clone(),
                    Action::Movement(server::movement::MovementAction::Stop),
                    0
                )
                .is_err()
            );
            assert!(PlayingActionType::Collect.is_available(&game, 0).is_ok());
            assert!(PlayingActionType::EndTurn.is_available(&game, 0).is_ok());
            let modifier = PlayingActionModifier::FreeEconomyCollect.playing_action_type();
            assert!(modifier.is_available(&game, 0).is_ok());
            let mut no_targets = game.clone();
            no_targets.player_mut(0).cities.clear();
            no_targets.actions_left = 0;
            let ended = end(no_targets.clone(), 0);
            assert!(
                !ended
                    .permanent_effects
                    .iter()
                    .any(|e| matches!(e, PermanentEffect::Collect(_)))
            );
            let game = execute_action(
                game,
                Action::Playing(PlayingAction::Collect(Collect::new(
                    Position::from_offset("C2"),
                    vec![PositionCollection::new(
                        Position::from_offset("B1"),
                        ResourcePile::ore(1),
                    )],
                    if modified {
                        modifier
                    } else {
                        PlayingActionType::Collect
                    },
                ))),
                0,
            );
            let game = if game.current_event_handler().is_some() {
                execute_action(
                    game,
                    Action::Response(EventResponse::Payment(vec![ResourcePile::mood_tokens(1)])),
                    0,
                )
            } else {
                game
            };
            assert!(
                !game
                    .permanent_effects
                    .iter()
                    .any(|e| matches!(e, PermanentEffect::Collect(_)))
            );
            assert!(PlayingActionType::Advance.is_available(&game, 0).is_ok());
        }
    }
}

#[test]
fn actual_previous_engine_saves_recover_pending_but_not_egypts_stale_marker() {
    // Frozen outputs of the previous WASM, playing cards on the public
    // action_cards/cultural_takeover fixture; not regenerated by this engine.
    let game = reload(
        serde_json::from_str(include_str!("fixtures/cultural_awe_legacy_pending.json")).unwrap(),
    );
    assert_eq!(pending(&game).player, 0);
    assert_eq!(pending(&game).card, 16);
    let game = reload(
        serde_json::from_str(include_str!("fixtures/cultural_awe_legacy_stale.json")).unwrap(),
    );
    assert_eq!(game.current_player_index, 1);
    assert_consumed(&game);
    assert!(
        server::cultural_influence::influence_culture_boost_cost(
            &game,
            1,
            &SelectedStructure::new(Position::from_offset("B3"), Structure::CityCenter),
            &PlayingActionType::InfluenceCultureAttempt,
            false,
            false,
            2,
        )
        .is_err()
    );
}

#[test]
fn effect_owner_and_source_do_not_follow_the_response_actor() {
    let mut game = influence(fixture_card(false, 2, false, 16), false);
    game.events.last_mut().unwrap().player.index = 1;
    assert_eq!(game.active_player(), 1);
    for game in [game.clone(), reload(legacy(&game))] {
        assert_eq!(pending(&game).player, 0);
        assert_eq!(pending(&game).card, 16);
        assert!(center_legal(&game, 0));
        assert!(!center_legal(&game, 1));
        let view = server::web_view::view(&game, Some(1));
        let effects = view["activeEffects"].as_array().unwrap();
        let effect = effects
            .iter()
            .find(|e| e["name"] == "Cultural Takeover")
            .unwrap();
        assert_eq!(effect["players"], json!([0]));
        assert_eq!(effect["source"]["id"], 16);
    }
}

#[test]
fn a_failed_attempt_allows_a_second_distinct_card_without_stacking() {
    let mut game = fixture(false, 2, false);
    game.player_mut(0).action_cards.push(16);
    assert!(
        PlayingActionType::ActionCard(16)
            .is_available(&game, 0)
            .is_err()
    );
    let game = influence(game, false);
    let mut game = execute_action(
        game,
        Action::Response(EventResponse::Payment(vec![ResourcePile::empty()])),
        0,
    );
    assert_consumed(&game);
    game.dice_roll_outcomes = vec![10];
    let game = execute_action(game, Action::Playing(PlayingAction::ActionCard(16)), 0);
    assert_eq!(pending(&game).card, 16);
    assert_eq!(game.permanent_effects.len(), 1);
    let game = influence(game, false);
    assert_consumed(&game);
    assert_eq!(
        game.current_event_handler().unwrap().origin,
        server::events::EventOrigin::CivilCard(16)
    );
    for id in [15, 16] {
        assert_eq!(
            game.action_cards_discarded
                .iter()
                .filter(|card| **card == id)
                .count(),
            1
        );
    }
}

#[test]
fn undo_redo_pending_card_preserves_owner_source_and_single_discard() {
    let game = fixture_card(false, 2, true, 16);
    let undone = execute_action(game, Action::Undo, 0);
    assert_consumed(&undone);
    assert_eq!(undone.player(0).action_cards, vec![16]);
    let redone = execute_action(undone, Action::Redo, 0);
    assert_eq!(pending(&redone).player, 0);
    assert_eq!(pending(&redone).card, 16);
    assert_eq!(
        redone
            .action_cards_discarded
            .iter()
            .filter(|id| **id == 16)
            .count(),
        1
    );
    assert_consumed(&influence(redone, false));
}

#[test]
fn recorded_legacy_completed_takeover_keeps_its_historical_result() {
    // Published 0.4.193's actual output, not recomputed expectations. This is a
    // snapshot-backed action replay (not a fabricated seed/from-init history).
    let expected: Value =
        serde_json::from_str(include_str!("fixtures/cultural_awe_legacy_completed.json")).unwrap();
    let mut initial: Value = serde_json::from_str(include_str!(
        "test_games/action_cards/cultural_takeover.json"
    ))
    .unwrap();
    for p in initial["players"].as_array_mut().unwrap() {
        p["action_cards"] = json!([]);
        p["objective_cards"] = json!([]);
    }
    initial["players"][0]["action_cards"] = json!([15]);
    initial["players"][1]["civilization"] = json!("Egypt");
    initial["dice_roll_outcomes"] = json!([10]);
    initial["action_modifier_scope_from"] = json!(6);
    let data: GameData = serde_json::from_value(initial).unwrap();
    let cache = Cache::new(&data.options);
    let mut game = Game::from_data(data, cache, GameContext::Replay);
    // The historical predicate must work even when execution uses Play context.
    game.context = GameContext::Play;
    for age in expected["log"].as_array().unwrap() {
        for round in age["rounds"].as_array().unwrap() {
            for turn in round["turns"].as_array().unwrap() {
                for entry in turn["actions"].as_array().unwrap() {
                    let action: Action = serde_json::from_value(entry["action"].clone()).unwrap();
                    game = execute_action(game, action, entry["player"].as_u64().unwrap() as usize);
                    if game.current_player_index == 1 && game.log_index == 0 {
                        assert!(
                            game.permanent_effects
                                .contains(&PermanentEffect::CulturalTakeover)
                        );
                        // Loading this old historical cursor as a new live branch
                        // removes the stale global effect instead of inheriting it.
                        let live = reload(serde_json::to_value(game.cloned_data()).unwrap());
                        assert_consumed(&live);
                    }
                }
            }
        }
    }
    let actual = serde_json::to_value(game.cloned_data()).unwrap();
    assert_eq!(actual["players"], expected["players"]);
    assert_eq!(actual["actions_left"], expected["actions_left"]);
    assert_eq!(
        actual["action_cards_discarded"],
        expected["action_cards_discarded"]
    );
    assert_consumed(&game);
}

#[test]
fn old_influence_undo_redo_can_use_the_safely_migrated_pending_card() {
    // Real old A16 range-payment save. Undo retains the migrated marker;
    // historical Redo must understand it without reopening a global bonus.
    let game = reload(
        serde_json::from_str(include_str!(
            "fixtures/cultural_awe_legacy_mid_attempt.json"
        ))
        .unwrap(),
    );
    assert_eq!(pending(&game).card, 16);
    let game = execute_action(game, Action::Undo, 0);
    assert_eq!(pending(&game).card, 16);
    let game = execute_action(game, Action::Redo, 0);
    assert_eq!(pending(&game).card, 16);
    let game = execute_action(
        game,
        Action::Response(EventResponse::Payment(vec![ResourcePile::culture_tokens(
            2,
        )])),
        0,
    );
    assert_consumed(&game);
    // This fixture has no Settlers left: its sole Infantry replacement is automatic.
    assert!(game.current_event_handler().is_none());
    assert_eq!(
        game.get_any_city(Position::from_offset("B3")).player_index,
        0
    );
    assert_eq!(
        game.action_cards_discarded
            .iter()
            .filter(|id| **id == 16)
            .count(),
        1
    );
}

#[test]
fn recorded_legacy_collection_modifiers_remain_permissive_until_a_live_branch() {
    for card in [19, 29] {
        let mut value: Value = serde_json::from_str(include_str!(
            "test_games/advances/collect_free_economy.json"
        ))
        .unwrap();
        value["players"][0]["action_cards"] = json!([card]);
        for p in value["players"].as_array_mut().unwrap() {
            p["objective_cards"] = json!([]);
        }
        value["action_modifier_scope_from"] = json!(100);
        let data: GameData = serde_json::from_value(value).unwrap();
        let cache = Cache::new(&data.options);
        let mut game = Game::from_data(data, cache, GameContext::Replay);
        game.context = GameContext::Play;
        let game = execute_action(game, Action::Playing(PlayingAction::ActionCard(card)), 0);
        assert!(PlayingActionType::Advance.is_available(&game, 0).is_ok());
        let game = execute_action(
            game,
            Action::Movement(server::movement::MovementAction::Stop),
            0,
        );
        let game = end(game, 0);
        assert!(
            game.permanent_effects
                .iter()
                .any(|e| matches!(e, PermanentEffect::Collect(_)))
        );
        let live = reload(serde_json::to_value(game.cloned_data()).unwrap());
        assert!(PlayingActionType::Advance.is_available(&live, 1).is_err());
        assert!(PlayingActionType::EndTurn.is_available(&live, 1).is_ok());
        let live = end(live, 1);
        assert!(
            !live
                .permanent_effects
                .iter()
                .any(|e| matches!(e, PermanentEffect::Collect(_)))
        );
    }
}
