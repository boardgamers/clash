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
fn warmonger_queued_invalid_opportunity_is_filtered_out() {
    for card in CARDS {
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

#[test]
fn warmonger_counts_retreated_battle_with_a_second_win_but_not_two_retreats() {
    for card in CARDS {
        let initial = game(card, "Rome");
        let after_retreat = finish(initial.clone(), battle(0, 1, "C1", CombatResult::Retreat));
        assert!(!offered(&after_retreat));
        assert!(!offered(&finish(
            after_retreat.clone(),
            battle(0, 2, "B1", CombatResult::Retreat)
        )));
        let qualified = finish(
            after_retreat,
            battle(0, 2, "B1", CombatResult::AttackerWins),
        );
        assert!(offered(&qualified));
        let claimed = claim(qualified, 0, card);
        assert_eq!(claimed.player(0).completed_objectives[0].name, "Warmonger");

        let after_win = finish(initial, battle(0, 1, "C1", CombatResult::AttackerWins));
        let retreat_second = finish(after_win, battle(0, 2, "B1", CombatResult::Retreat));
        assert!(offered(&retreat_second));
    }
}
