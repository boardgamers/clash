use super::warmonger_is_eligible;
use crate::action::{Action, try_execute_action};
use crate::card::HandCard;
use crate::combat_listeners::{CombatResult, on_end_combat};
use crate::combat_stats::{Battleground, CombatPlayerStats, CombatStats};
use crate::content::persistent_events::{
    EventResponse, HandCardsRequest, PersistentEventHandler, PersistentEventRequest,
    PersistentEventState, PersistentEventType,
};
use crate::events::EventOrigin;
use crate::game::{Game, GameContext};
use crate::game_setup::{GameSetupBuilder, setup_game};
use crate::log::{ActionLogAction, ActionLogTurn, TurnType, current_turn_log_mut};
use crate::objective_card::{
    CompletedObjective, SelectObjectivesInfo, objective_is_ready, present_instant_objective_cards,
    revalidate_pending_warmonger,
};
use crate::position::Position;
use crate::unit::Units;

const CARDS: [u8; 2] = [3, 4];

fn game(card: u8, civilization: &str) -> Game {
    let mut game = setup_game(
        &GameSetupBuilder::new(3)
            .seed("warmonger-own-turn".into())
            .assigned_civilizations(vec![civilization.into(), "Greece".into(), "Egypt".into()])
            .build(),
    );
    for player in &mut game.players {
        player.objective_cards.clear();
        player.action_cards.clear();
    }
    game.players[0].objective_cards = vec![card];
    game.current_player_index = 0;
    game.starting_player_index = 0;
    current_turn_log_mut(&mut game).turn_type = TurnType::Player(0);
    reload(game)
}

fn reload(game: Game) -> Game {
    let data = serde_json::from_str(&serde_json::to_string(&game.cloned_data()).unwrap()).unwrap();
    Game::from_data(data, game.cache.clone(), GameContext::Play)
}

fn infantry(n: u8) -> Units {
    Units {
        infantry: n,
        ..Units::empty()
    }
}

fn battle(attacker: usize, defender: usize, target: &str, result: CombatResult) -> CombatStats {
    CombatStats::new(
        Battleground::Land,
        false,
        CombatPlayerStats::new(attacker, infantry(2), Position::from_offset("C2")),
        CombatPlayerStats::new(defender, infantry(2), Position::from_offset(target)),
        Some(result),
        None,
    )
}

fn record(game: &mut Game, stats: CombatStats) {
    let mut action = ActionLogAction::new(Action::StartTurn, game.current_player_index, None, 0);
    action.combat_stats = Some(stats);
    current_turn_log_mut(game).actions.push(action);
    game.log_index += 1;
}

fn finish(mut game: Game, stats: CombatStats) -> Game {
    record(&mut game, stats.clone());
    on_end_combat(&mut game, stats);
    while let Some(handler) = game.current_event_handler() {
        let PersistentEventRequest::ResourceReward(request) = &handler.request else {
            break;
        };
        let response = Action::Response(EventResponse::ResourceReward(
            request.reward.payment_options.default.clone(),
        ));
        let player = game.active_player();
        game = crate::game_api::execute(game, response, player);
    }
    game
}

fn offered(game: &Game) -> bool {
    game.events.iter().any(|e| matches!(&e.event_type,
        PersistentEventType::SelectObjectives(i) if i.shown_objective.as_deref() == Some("Warmonger")))
}

fn claim(game: Game, player: usize, card: u8) -> Game {
    assert!(offered(&game));
    assert_eq!(game.active_player(), player);
    let before = game.player(player).victory_points(&game);
    let game = crate::game_api::execute(
        game,
        Action::Response(EventResponse::SelectHandCards(vec![
            HandCard::ObjectiveCard(card),
        ])),
        player,
    );
    assert_eq!(game.player(player).victory_points(&game), before + 2.0);
    assert_eq!(
        game.players[player].completed_objectives,
        vec![CompletedObjective {
            card,
            name: "Warmonger".into()
        }]
    );
    assert!(!game.players[player].objective_cards.contains(&card));
    game
}

fn stale_prompt(game: &mut Game, player: usize, card: u8, others: Vec<String>) {
    // Deliberately reconstruct a pre-fix serialized prompt, bypassing new creation checks.
    let mut info = SelectObjectivesInfo::new(others);
    info.shown_objective = Some("Warmonger".into());
    info.combat_turn_owner = Some(game.current_player_index);
    let mut state =
        PersistentEventState::new(player, PersistentEventType::SelectObjectives(info), None);
    state.player.last_priority_used = Some(9);
    state.player.handler = Some(PersistentEventHandler {
        priority: 9,
        request: PersistentEventRequest::SelectHandCards(HandCardsRequest::new(
            vec![HandCard::ObjectiveCard(card)],
            0..=1,
            "You may select a card to complete objective: Warmonger",
        )),
        response: None,
        origin: EventOrigin::Ability("Select Objective Cards to Complete".into()),
    });
    game.events.push(state);
}

#[test]
fn warmonger_claims_two_distinct_targets_same_or_different_opponents() {
    for card in CARDS {
        for civilization in ["Rome", "Japan"] {
            for opponent in [1, 2, 3] {
                // including Barbarians
                for result in [
                    CombatResult::AttackerWins,
                    CombatResult::DefenderWins,
                    CombatResult::Draw,
                ] {
                    let first = finish(
                        game(card, civilization),
                        battle(0, 1, "C1", CombatResult::AttackerWins),
                    );
                    assert!(!offered(&first));
                    let second = finish(reload(first), battle(0, opponent, "B1", result));
                    let completed = claim(reload(second), 0, card);
                    assert_eq!(reload(completed).players[0].completed_objectives.len(), 1);
                }
            }
        }
    }
}

#[test]
fn warmonger_own_turn_defense_against_barbarians_counts() {
    for card in CARDS {
        let first = finish(
            game(card, "Japan"),
            battle(0, 1, "C1", CombatResult::AttackerWins),
        );
        let second = finish(first, battle(3, 0, "B1", CombatResult::Draw));
        claim(reload(second), 0, card);
        let first = finish(
            game(card, "Rome"),
            battle(3, 0, "C1", CombatResult::DefenderWins),
        );
        let second = finish(first, battle(0, 1, "B1", CombatResult::DefenderWins));
        claim(reload(second), 0, card);
    }
}

#[test]
fn warmonger_counts_undefended_city_capture_but_not_lone_settler_or_sea() {
    for card in CARDS {
        let first = finish(
            game(card, "Rome"),
            battle(0, 1, "C1", CombatResult::AttackerWins),
        );
        for (ground, units, expected) in [
            (Battleground::City, Units::empty(), true),
            (Battleground::CityWithFortress, Units::empty(), true),
            (
                Battleground::Land,
                Units {
                    settlers: 1,
                    ..Units::empty()
                },
                false,
            ),
            (Battleground::Land, Units::empty(), false),
            (
                Battleground::Sea,
                Units {
                    ships: 2,
                    ..Units::empty()
                },
                false,
            ),
        ] {
            let mut stats = battle(0, 2, "B1", CombatResult::AttackerWins);
            stats.battleground = ground;
            stats.defender.present = units;
            let second = finish(first.clone(), stats);
            assert_eq!(offered(&second), expected);
            if expected {
                claim(reload(second), 0, card);
            }
        }
    }
}

#[test]
fn warmonger_wrong_turn_and_unrelated_battles_never_count_or_supply_a_win() {
    for card in CARDS {
        for civilization in ["Rome", "Japan"] {
            for result in [
                CombatResult::AttackerWins,
                CombatResult::DefenderWins,
                CombatResult::Draw,
            ] {
                // Opponent attacks a third party, then the claimant; even a
                // claimant's defensive win is not a win on their own turn.
                let mut initial = game(card, civilization);
                initial.current_player_index = 1;
                current_turn_log_mut(&mut initial).turn_type = TurnType::Player(1);
                let first = finish(
                    initial.clone(),
                    battle(1, 2, "C1", CombatResult::DefenderWins),
                );
                let second = finish(first, battle(1, 0, "B1", result.clone()));
                assert!(!offered(&second));
                assert!(!warmonger_is_eligible(&second, 0));
                // Same opponent attacks the claimant twice during that opponent's turn.
                let first = finish(initial, battle(1, 0, "C1", CombatResult::DefenderWins));
                assert!(!offered(&finish(first, battle(1, 0, "B1", result))));
            }
            // Even on the claimant's turn, their two losses cannot borrow the
            // third party's defensive win (role() formerly aliased this player).
            let mut initial = game(card, civilization);
            record(&mut initial, battle(1, 2, "A1", CombatResult::DefenderWins));
            record(&mut initial, battle(0, 1, "C1", CombatResult::DefenderWins));
            let second = finish(initial, battle(0, 2, "B1", CombatResult::Draw));
            assert!(!offered(&second));
            // Nor does one actual win plus a wholly unrelated battle make two.
            let mut initial = game(card, civilization);
            record(&mut initial, battle(1, 2, "A1", CombatResult::DefenderWins));
            let second = finish(initial, battle(0, 1, "C1", CombatResult::AttackerWins));
            assert!(!offered(&second));
        }
    }
}

#[test]
fn warmonger_rejects_one_battle_no_wins_same_target_other_turn_and_redo_tail() {
    for card in CARDS {
        let initial = game(card, "Rome");
        let first = finish(
            initial.clone(),
            battle(0, 1, "C1", CombatResult::AttackerWins),
        );
        assert!(!offered(&first));
        assert!(!offered(&finish(
            first.clone(),
            battle(0, 2, "C1", CombatResult::AttackerWins)
        )));
        let loss = finish(initial, battle(0, 1, "C1", CombatResult::DefenderWins));
        assert!(!offered(&finish(
            loss,
            battle(0, 2, "B1", CombatResult::Draw)
        )));

        let mut redo = first.clone();
        record(&mut redo, battle(0, 2, "B1", CombatResult::AttackerWins));
        redo.log_index -= 1;
        assert!(!warmonger_is_eligible(&redo, 0));
        redo.log_index += 1;
        assert!(warmonger_is_eligible(&redo, 0));
        for turn_type in [
            TurnType::Player(1),
            TurnType::StatusPhase(crate::status_phase::StatusPhaseStateType::CompleteObjectives),
        ] {
            current_turn_log_mut(&mut redo).turn_type = turn_type;
            assert!(!warmonger_is_eligible(&redo, 0));
        }
        let mut split = first;
        split
            .log
            .last_mut()
            .unwrap()
            .rounds
            .last_mut()
            .unwrap()
            .turns
            .push(ActionLogTurn::new(TurnType::Player(0)));
        split.log_index = 0;
        assert!(!offered(&finish(
            split,
            battle(0, 2, "B1", CombatResult::AttackerWins)
        )));
    }
}

#[test]
fn warmonger_stale_in_memory_claim_is_harmless_and_resumes_turn_owner() {
    for card in CARDS {
        let mut game = game(card, "Japan");
        game.current_player_index = 1;
        current_turn_log_mut(&mut game).turn_type = TurnType::Player(1);
        record(&mut game, battle(1, 2, "C1", CombatResult::DefenderWins));
        record(&mut game, battle(1, 0, "B1", CombatResult::DefenderWins));
        stale_prompt(&mut game, 0, card, vec![]);
        let score = game.player(0).victory_points(&game);
        let game = try_execute_action(
            game,
            Action::Response(EventResponse::SelectHandCards(vec![
                HandCard::ObjectiveCard(card),
            ])),
            0,
        )
        .unwrap();
        assert!(game.events.is_empty());
        assert_eq!(game.active_player(), 1);
        assert_eq!(game.player(0).victory_points(&game), score);
        assert_eq!(game.players[0].objective_cards, vec![card]);
        assert!(game.players[0].completed_objectives.is_empty());
    }
}

#[test]
fn warmonger_cleanup_removes_only_invalid_pending_data_without_rolling_back_history() {
    for card in CARDS {
        let mut game = game(card, "Japan");
        game.current_player_index = 1;
        current_turn_log_mut(&mut game).turn_type = TurnType::Player(1);
        record(&mut game, battle(1, 2, "C1", CombatResult::DefenderWins));
        record(&mut game, battle(1, 0, "B1", CombatResult::DefenderWins));
        stale_prompt(&mut game, 0, card, vec![]);
        game.players[0]
            .completed_objectives
            .push(CompletedObjective {
                card: if card == 3 { 4 } else { 3 },
                name: "Warmonger".into(),
            });
        objective_is_ready(game.player_mut(0), "Warmonger");
        let score = game.player(0).victory_points(&game);
        let mut game = reload(game);
        revalidate_pending_warmonger(&mut game);
        assert!(game.events.is_empty());
        assert!(game.players[0].objective_opportunities.is_empty());
        assert_eq!(game.players[0].completed_objectives.len(), 1);
        assert_eq!(game.player(0).victory_points(&game), score);
        assert_eq!(game.active_player(), 1);
        // A regular move must be possible, not a dead empty SelectObjectives event.
        try_execute_action(
            game,
            Action::Playing(crate::playing_actions::PlayingAction::EndTurn),
            1,
        )
        .unwrap();
    }
}

#[test]
fn warmonger_cleanup_preserves_other_ready_objectives_and_valid_pending_reload() {
    for card in CARDS {
        let mut initial = game(card, "Rome");
        record(&mut initial, battle(0, 1, "C1", CombatResult::AttackerWins));
        let valid = finish(initial, battle(0, 2, "B1", CombatResult::DefenderWins));
        let before = serde_json::to_value(valid.cloned_data()).unwrap();
        let mut valid = reload(valid);
        revalidate_pending_warmonger(&mut valid);
        assert_eq!(serde_json::to_value(valid.cloned_data()).unwrap(), before);
        claim(valid, 0, card);

        let mut stale = game(card, "Rome");
        stale.players[0].objective_cards.push(5); // General
        let mut stale = reload(stale);
        stale_prompt(
            &mut stale,
            0,
            card,
            vec!["Warmonger".into(), "General".into()],
        );
        let mut stale = reload(stale);
        revalidate_pending_warmonger(&mut stale);
        assert!(!offered(&stale));
        assert!(matches!(&stale.current_event().event_type,
            PersistentEventType::SelectObjectives(i) if i.shown_objective.as_deref() == Some("General")));
        let stale = crate::game_api::execute(
            stale,
            Action::Response(EventResponse::SelectHandCards(vec![
                HandCard::ObjectiveCard(5),
            ])),
            0,
        );
        assert_eq!(stale.players[0].completed_objectives[0].name, "General");
        assert_eq!(stale.players[0].objective_cards, vec![card]);

        let mut queued = game(card, "Rome");
        objective_is_ready(queued.player_mut(0), "Warmonger");
        present_instant_objective_cards(&mut queued, Some(0));
        assert!(queued.events.is_empty());
        assert!(queued.players[0].objective_opportunities.is_empty());
    }
}

#[test]
fn warmonger_both_cards_use_exact_printed_text() {
    for card in CARDS {
        let game = game(card, "Rome");
        let objective = game
            .cache
            .get_objective_card(card)
            .objectives
            .iter()
            .find(|o| o.name == "Warmonger")
            .unwrap();
        assert_eq!(
            objective.description,
            "After having fought two battles on your turn against two different Armies or cities (including Barbarians) and winning/capturing at least one."
        );
    }
}

#[test]
fn warmonger_actual_moves_claim_only_turn_owner_for_both_cards_and_civilizations() {
    use crate::movement::{MoveUnits, MovementAction};
    use crate::resource_pile::ResourcePile;
    use serde_json::json;
    for card in CARDS {
        for civilization in ["Japan", "Egypt"] {
            for same_opponent in [false, true] {
                for (first, second) in [(true, false), (false, true), (true, true)] {
                    let mut data: serde_json::Value = serde_json::from_str(include_str!(
                        "../../../tests/test_games/objective_cards/instant/warmonger.json"
                    ))
                    .unwrap();
                    let third = data["players"][1].clone();
                    data["players"].as_array_mut().unwrap().push(third);
                    for (player, civ) in ["Rome", civilization, "Greece"].into_iter().enumerate() {
                        data["players"][player]["id"] = json!(player);
                        data["players"][player]["civilization"] = json!(civ);
                        data["players"][player]["objective_cards"] = match player {
                            0 => json!([card]),
                            1 => json!([if card == 3 { 4 } else { 3 }]),
                            _ => json!([]),
                        };
                        data["players"][player]["action_cards"] = json!([]);
                        data["players"][player]["units"] = json!([]);
                        data["players"][player]["cities"] = json!([]);
                    }
                    data["players"][0]["cities"] =
                        json!([{ "position": "A1", "mood_state": "Happy" }]);
                    data["players"][1]["cities"] =
                        json!([{ "position": "B3", "mood_state": "Happy" }]);
                    let target = if same_opponent { 1 } else { 2 };
                    data["players"][target]["cities"]
                        .as_array_mut()
                        .unwrap()
                        .push(json!({ "position": "C1", "mood_state": "Neutral" }));
                    for (player, ids, position) in
                        [(0, 0..4, "C2"), (1, 0..2, "B1"), (target, 2..4, "C1")]
                    {
                        for id in ids {
                            data["players"][player]["units"].as_array_mut().unwrap()
                                .push(json!({ "id": id, "position": position, "unit_type": "Infantry" }));
                        }
                        data["players"][player]["next_unit_id"] = json!(4);
                    }
                    let dice = |win| {
                        if win {
                            vec![0, 0, 11, 11]
                        } else {
                            vec![11, 11, 0, 0]
                        }
                    };
                    data["dice_roll_outcomes"] = json!([dice(second), dice(first)].concat());
                    let data = serde_json::from_value(data).unwrap();
                    let cache = crate::cache::Cache::new(&crate::game::GameOptions::default());
                    let mut game = Game::from_data(data, cache, GameContext::Play);
                    for (ids, target) in [(vec![0, 1], "C1"), (vec![2, 3], "B1")] {
                        game = crate::game_api::execute(
                            reload(game),
                            Action::Movement(MovementAction::Move(MoveUnits::new(
                                ids,
                                Position::from_offset(target),
                                None,
                                ResourcePile::empty(),
                            ))),
                            0,
                        );
                    }
                    let game = claim(reload(game), 0, card);
                    assert!(!offered(&game));
                    assert!(game.players[1].completed_objectives.is_empty());
                    assert_eq!(game.current_player_index, 0);
                    assert_eq!(game.active_player(), 0);
                    assert!(
                        try_execute_action(
                            game,
                            Action::Response(EventResponse::SelectHandCards(vec![
                                HandCard::ObjectiveCard(if card == 3 { 4 } else { 3 })
                            ])),
                            1
                        )
                        .is_err()
                    );
                }
            }
        }
    }
}

fn legacy_fixture(case: &str, cursor: &str, context: GameContext) -> Game {
    let data: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/warmonger_legacy_193.json"
    ))
    .unwrap();
    let data = serde_json::from_value(data[case][cursor].clone()).unwrap();
    let cache = crate::cache::Cache::new(&crate::game::GameOptions::default());
    Game::from_data(data, cache, context)
}

#[test]
fn warmonger_published_legacy_history_keeps_both_awards_and_live_branch_is_strict() {
    // These are actual 0.4.193 actions/awards from a synthetic initial board,
    // not a fabricated completed_objectives entry or a from-init seed fixture.
    let completed = legacy_fixture("defender", "completed", GameContext::Play);
    let recorded = crate::log::current_turn_log(&completed).actions.clone();
    let mut replayed = legacy_fixture("defender", "initial", GameContext::Play);
    replayed.historical_actions = true; // the same explicit mode used by replay()
    replayed.warmonger_eligibility_from = Some(recorded.len() + 1);
    for (cursor, item) in recorded.iter().enumerate() {
        replayed = try_execute_action(replayed, item.action.clone(), item.player).unwrap();
        assert_eq!(crate::game_api::log_length(&replayed), cursor + 1);
        if cursor == 2 {
            assert!(offered(&replayed));
            assert_eq!(replayed.active_player(), 1);
            // In-memory clones in reconstruction must not run live migration.
            assert_eq!(replayed.clone().events, replayed.events);
            // Returning this exact history cursor as a live branch must clean it.
            let mut live = replayed.clone();
            live.historical_actions = false;
            revalidate_pending_warmonger(&mut live);
            assert!(!offered(&live));
            assert!(live.players[1].completed_objectives.is_empty());
            assert!(
                try_execute_action(
                    live,
                    Action::Response(EventResponse::SelectHandCards(vec![
                        HandCard::ObjectiveCard(3)
                    ])),
                    1
                )
                .is_err()
            );
        }
    }
    for player in 0..2 {
        assert_eq!(
            replayed.players[player].completed_objectives,
            completed.players[player].completed_objectives
        );
        assert_eq!(
            replayed.players[player].victory_points(&replayed),
            completed.players[player].victory_points(&completed)
        );
    }
    replayed.historical_actions = false;
    revalidate_pending_warmonger(&mut replayed);
    assert_eq!(
        replayed.players[1].completed_objectives[0].name,
        "Warmonger"
    );
    // Even a future boundary supplied by JSON is NOT permission for new actions.
    let mut live = legacy_fixture("defender", "initial", GameContext::Play);
    live.warmonger_eligibility_from = Some(usize::MAX);
    for item in &recorded[..3] {
        live = try_execute_action(live, item.action.clone(), item.player).unwrap();
    }
    assert!(!offered(&live));
    assert!(live.players[1].completed_objectives.is_empty());
}

#[test]
fn warmonger_real_legacy_settler_award_undo_retires_unusable_redo() {
    let completed = legacy_fixture("settler", "completed", GameContext::Play);
    assert_eq!(
        completed.players[0].completed_objectives[0].name,
        "Warmonger"
    );
    assert!(completed.can_undo());
    let undone = try_execute_action(completed, Action::Undo, 0).unwrap();
    assert!(!offered(&undone));
    assert!(undone.players[0].completed_objectives.is_empty());
    assert!(undone.players[0].objective_cards.contains(&4));
    assert!(!undone.can_redo());
    assert_eq!(
        crate::log::current_turn_log(&undone).actions.len(),
        undone.log_index
    );
    assert!(try_execute_action(undone, Action::Redo, 0).is_err());
    // Loading an Undo result produced by the old binary must be just as safe.
    let old_undo = legacy_fixture("settler", "undone", GameContext::Play);
    assert!(!old_undo.can_redo());
    assert!(!offered(&old_undo));
    assert!(try_execute_action(old_undo.clone(), Action::Redo, 0).is_err());
    try_execute_action(
        old_undo,
        Action::Movement(crate::movement::MovementAction::Stop),
        0,
    )
    .unwrap();
}

#[test]
fn warmonger_valid_historical_claim_retains_working_undo_redo_and_boundaries() {
    let pending = legacy_fixture("defender", "both", GameContext::Play);
    assert!(offered(&pending));
    let mut completed = claim(pending, 0, 4);
    assert!(!offered(&completed));
    // A migrated boundary describes history and must not disappear on Undo.
    completed.warmonger_eligibility_from = Some(3);
    completed.action_modifier_scope_from = Some(3);
    let undone = try_execute_action(completed, Action::Undo, 0).unwrap();
    assert!(offered(&undone));
    assert!(undone.can_redo());
    assert_eq!(undone.warmonger_eligibility_from, Some(3));
    assert_eq!(undone.action_modifier_scope_from, Some(3));
    let redone = try_execute_action(reload(undone), Action::Redo, 0).unwrap();
    assert_eq!(redone.players[0].completed_objectives[0].name, "Warmonger");
    assert!(!offered(&redone));
    assert!(redone.players[1].completed_objectives.is_empty());
}

#[test]
fn warmonger_direct_replay_load_and_already_stripped_load_do_not_repair_private_history() {
    let historical = legacy_fixture("defender", "pending", GameContext::Replay);
    assert!(offered(&historical));
    let data = serde_json::to_value(historical.cloned_data()).unwrap();
    assert!(data.get("historical_actions").is_none());
    assert_eq!(historical.clone().events, historical.events);
    // A real already-stripped state must be loaded a second time to hit the guard.
    let stripped = crate::game_api::strip_secret(historical, Some(1));
    assert!(stripped.secrets_stripped);
    let before = serde_json::to_value(stripped.cloned_data()).unwrap();
    let reloaded = reload(stripped);
    assert_eq!(
        serde_json::to_value(reloaded.cloned_data()).unwrap(),
        before
    );
    let mut forged = data;
    forged["historical_actions"] = serde_json::json!(true);
    let cache = crate::cache::Cache::new(&crate::game::GameOptions::default());
    let live = Game::from_data(
        serde_json::from_value(forged).unwrap(),
        cache,
        GameContext::Play,
    );
    assert!(!live.historical_actions);
    assert!(!offered(&live));
}

#[test]
fn warmonger_nested_cleanup_preserves_live_handler_and_resumes_parent_without_rng_or_logs() {
    // A handlerless CombatEnd parent must continue rather than deadlock after
    // its invalid nested objective has been removed. Its listeners already ran.
    let mut nested = legacy_fixture("defender", "pending", GameContext::Replay);
    nested.historical_actions = false;
    nested.context = GameContext::Play;
    let stats = crate::log::current_turn_log(&nested).actions[1]
        .combat_stats
        .clone()
        .unwrap();
    let mut parent = PersistentEventState::new(0, PersistentEventType::CombatEnd(stats), None);
    parent.players_used = vec![0, 1];
    nested.events.insert(0, parent);
    let log = nested.log.clone();
    let rng = nested.rng.clone();
    let dice = nested.dice_roll_log.clone();
    let nested = reload(nested);
    assert!(nested.events.is_empty());
    assert!(nested.log == log);
    assert_eq!(nested.rng, rng);
    assert_eq!(nested.dice_roll_log, dice);
    assert_eq!(nested.active_player(), 0);
    assert!(reload(nested.clone()).cloned_data() == nested.cloned_data());

    // A stale event below another live choice must not consume/replace it.
    let mut nested = legacy_fixture("defender", "pending", GameContext::Replay);
    nested.historical_actions = false;
    nested.context = GameContext::Play;
    crate::objective_card::gain_objective_card(&mut nested, 1, 5);
    crate::objective_card::present_objective_cards(&mut nested, 1, vec!["General".into()]);
    let top = nested.events.last().unwrap().clone();
    let log = nested.log.clone();
    let rng = nested.rng.clone();
    let mut nested = reload(nested);
    assert_eq!(nested.events.last(), Some(&top));
    assert!(nested.log == log);
    assert_eq!(nested.rng, rng);
    assert!(nested.events[0].player.handler.is_none());
    nested = try_execute_action(
        nested,
        Action::Response(EventResponse::SelectHandCards(vec![
            HandCard::ObjectiveCard(5),
        ])),
        1,
    )
    .unwrap();
    assert!(nested.events.is_empty());
    assert_eq!(nested.players[1].completed_objectives[0].name, "General");
    assert!(nested.players[1].objective_cards.contains(&3));
}

#[test]
fn warmonger_published_from_init_replay_preserves_awards_and_repairs_live_cursors() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/warmonger_legacy_history_193.json"
    ))
    .unwrap();
    let replay = |cursor: Option<usize>| {
        crate::replay::replay(
            serde_json::from_value(fixture["history"].clone()).unwrap(),
            cursor,
        )
        .unwrap()
    };
    let at = |key: &str| fixture[key].as_u64().unwrap() as usize;
    for cursor in [None, Some(at("full")), Some(at("completedCursor"))] {
        let game = replay(cursor);
        assert_eq!(
            game.players[0].completed_objectives,
            vec![CompletedObjective {
                card: 3,
                name: "Warmonger".into()
            }]
        );
        assert_eq!(
            crate::game_api::scores(&game),
            serde_json::from_value::<Vec<f32>>(fixture["expected"]["scores"].clone()).unwrap()
        );
        assert_eq!(
            game.rng.seed.to_string(),
            fixture["expected"]["rng"].as_str().unwrap()
        );
        assert!(!game.historical_actions);
        assert_eq!(
            game.warmonger_eligibility_from,
            Some(cursor.unwrap_or(at("full")) + 1)
        );
        assert!(crate::log::uses_scoped_action_modifiers(&game));
        assert_eq!(
            reload(game.clone()).players[0].completed_objectives,
            game.players[0].completed_objectives
        );
    }
    let pending = replay(Some(at("pendingCursor")));
    assert!(!offered(&pending));
    assert!(pending.events.is_empty());
    assert!(pending.players[0].objective_cards.contains(&3));
    assert!(pending.players[0].completed_objectives.is_empty());
    assert!(
        try_execute_action(
            pending.clone(),
            Action::Response(EventResponse::SelectHandCards(vec![
                HandCard::ObjectiveCard(3)
            ])),
            0
        )
        .is_err()
    );
    let resumed = try_execute_action(
        pending,
        Action::Movement(crate::movement::MovementAction::Stop),
        0,
    )
    .unwrap();
    // Replaying the newly saved mixed-format history must repeat the migration
    // before its new action, not wait until the entire replay has finished.
    let mixed = crate::replay::replay(
        serde_json::from_value(serde_json::to_value(resumed.cloned_data()).unwrap()).unwrap(),
        None,
    )
    .unwrap();
    assert!(mixed.events.is_empty());
    assert!(mixed.players[0].completed_objectives.is_empty());
    assert_eq!(mixed.state, resumed.state);

    let mut branch = replay(Some(at("before")));
    let historical = replay(None);
    for item in crate::log::linear_action_entries(&historical)
        .into_iter()
        .skip(at("before"))
        .take(2)
    {
        branch = try_execute_action(branch, item.action.clone(), item.player).unwrap();
    }
    assert!(!offered(&branch));
    assert!(branch.players[0].completed_objectives.is_empty());
    // Undo of an actually replayed bad claim must not enable an invalid Redo.
    let completed = replay(Some(at("completedCursor")));
    let undone = try_execute_action(completed, Action::Undo, 0).unwrap();
    assert!(!offered(&undone));
    assert!(!undone.can_redo());
    assert!(try_execute_action(undone, Action::Redo, 0).is_err());
}

#[test]
fn warmonger_and_modifier_format_boundaries_are_history_only_and_not_undoable() {
    let mut game = game(3, "Rome");
    let cursor = crate::game_api::log_length(&game);
    for boundary in [None, Some(0), Some(cursor + 1), Some(usize::MAX)] {
        game.warmonger_eligibility_from = boundary;
        game.action_modifier_scope_from = boundary;
        assert!(super::warmonger_uses_corrected_rules(&game));
        assert!(crate::log::uses_scoped_action_modifiers(&game));
        game.historical_actions = true;
        let expected = boundary.is_some_and(|from| cursor >= from);
        assert_eq!(super::warmonger_uses_corrected_rules(&game), expected);
        assert_eq!(crate::log::uses_scoped_action_modifiers(&game), expected);
        assert_eq!(
            crate::log::uses_scoped_action_modifiers(&game.clone()),
            expected
        );
        game.historical_actions = false;
    }
    let patch = serde_json::from_value(serde_json::json!([
        {"op":"remove", "path":"/warmonger_eligibility_from"},
        {"op":"remove", "path":"/action_modifier_scope_from"},
        {"op":"replace", "path":"/actions_left", "value":3}
    ]))
    .unwrap();
    let cleaned = crate::undo::clean_patch(patch);
    assert_eq!(cleaned.len(), 1);
    assert_eq!(cleaned[0].path().as_str(), "/actions_left");
}
