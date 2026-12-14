use crate::action::Action;
use crate::cache::Cache;
use crate::card::HandCard;
use crate::city::City;
use crate::combat_listeners::{CombatResult, on_end_combat};
use crate::combat_stats::{Battleground, CombatPlayerStats, CombatStats};
use crate::content::persistent_events::{
    EventResponse, PersistentEventRequest, PersistentEventType,
};
use crate::game::{Game, GameContext};
use crate::game_api;
use crate::game_data::GameData;
use crate::leader::Leader;
use crate::log::{ActionLogAction, current_turn_log_mut, current_turn_log_without_redo};
use crate::movement::{MoveUnits, MovementAction};
use crate::playing_actions::PlayingAction;
use crate::position::Position;
use crate::resource_pile::ResourcePile;
use crate::unit::{Unit, UnitType, Units};

// Printed Defiance is internally Resistance, not the Defiance/Against All Odds objective.
const CARDS: [u8; 2] = [27, 28];

fn test_game(owner: usize, cards: &[u8], barbarians: bool) -> Game {
    test_game_with_cards(
        if owner == 0 { cards } else { &[] },
        if owner == 1 { cards } else { &[] },
        barbarians,
    )
}

fn test_game_with_cards(attacker_cards: &[u8], defender_cards: &[u8], barbarians: bool) -> Game {
    let mut data: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/test_games/tactics_cards/heavy_resistance.json"
    ))
    .unwrap();
    for p in data["players"].as_array_mut().unwrap() {
        p["objective_cards"] = serde_json::json!([]);
        p["action_cards"] = serde_json::json!([]);
        p["advances"] = serde_json::json!(["Farming", "Mining", "Tactics"]);
    }
    data["players"][0]["objective_cards"] = serde_json::json!(attacker_cards);
    data["players"][1]["objective_cards"] = serde_json::json!(defender_cards);
    if barbarians {
        let opponent = usize::from(!attacker_cards.is_empty());
        data["players"][opponent]["civilization"] = serde_json::json!("Barbarians");
    }
    let data: GameData = serde_json::from_value(data).unwrap();
    let cache = Cache::new(&data.options);
    Game::from_data(data, cache, GameContext::Play)
}

fn infantry(amount: u8) -> Units {
    Units {
        infantry: amount,
        ..Units::empty()
    }
}

fn combat_stats(
    defending: bool,
    result: CombatResult,
    losses: Units,
    battleground: Battleground,
) -> CombatStats {
    let mut stats = CombatStats::new(
        battleground,
        false,
        CombatPlayerStats::new(
            usize::from(defending),
            infantry(3),
            Position::from_offset("C2"),
        ),
        CombatPlayerStats::new(
            usize::from(!defending),
            infantry(2),
            Position::from_offset("C1"),
        ),
        Some(result),
        None,
    );
    let opponent = if defending {
        &mut stats.attacker
    } else {
        &mut stats.defender
    };
    opponent.present = losses.clone();
    opponent.present.infantry += 1;
    opponent.losses = losses;
    stats
}

fn finish_combat(mut game: Game, stats: CombatStats) -> Game {
    game.log_index = 1;
    current_turn_log_mut(&mut game)
        .actions
        .push(ActionLogAction::new(
            Action::Playing(PlayingAction::EndTurn),
            0,
            None,
            0,
        ));
    on_end_combat(&mut game, stats);
    // Barbarian rewards resolve before combat objectives are checked.
    while let Some(handler) = game.current_event_handler() {
        let PersistentEventRequest::ResourceReward(request) = &handler.request else {
            break;
        };
        let response = Action::Response(EventResponse::ResourceReward(
            request.reward.payment_options.default.clone(),
        ));
        let player = game.active_player();
        game = game_api::execute(game, response, player);
    }
    game
}

fn has_defiance_prompt(game: &Game) -> bool {
    game.events.iter().any(|event| {
        matches!(&event.event_type, PersistentEventType::SelectObjectives(info)
            if info.shown_objective.as_deref() == Some("Resistance"))
    })
}

fn qualifies(card: u8, stats: CombatStats, barbarians: bool) -> bool {
    let game = finish_combat(test_game(0, &[card], barbarians), stats);
    has_defiance_prompt(&game)
}

#[test]
fn defiance_accepts_defender_wins_losses_and_draws_against_humans_and_barbarians() {
    for card in CARDS {
        for barbarians in [false, true] {
            for result in [
                CombatResult::DefenderWins,
                CombatResult::AttackerWins,
                CombatResult::Draw,
            ] {
                for battleground in [
                    Battleground::Land,
                    Battleground::City,
                    Battleground::CityWithFortress,
                ] {
                    assert!(
                        qualifies(
                            card,
                            combat_stats(true, result.clone(), infantry(2), battleground),
                            barbarians,
                        ),
                        "card {card}, barbarians {barbarians}, {result:?}, {battleground:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn defiance_never_qualifies_as_attacker() {
    for card in CARDS {
        for barbarians in [false, true] {
            for result in [
                CombatResult::DefenderWins,
                CombatResult::AttackerWins,
                CombatResult::Draw,
            ] {
                assert!(!qualifies(
                    card,
                    combat_stats(false, result, infantry(3), Battleground::Land),
                    barbarians,
                ));
            }
        }
    }
}

#[test]
fn defiance_requires_two_army_casualties_not_just_two_units() {
    let insufficient_losses = [
        Units::empty(),
        infantry(1),
        Units {
            settlers: 2,
            ..Units::empty()
        },
        Units {
            ships: 2,
            ..Units::empty()
        },
        Units {
            infantry: 1,
            settlers: 1,
            ..Units::empty()
        },
        Units {
            infantry: 1,
            ships: 1,
            ..Units::empty()
        },
        Units {
            settlers: 2,
            ships: 2,
            leader: Some(Leader::Alexander),
            ..Units::empty()
        },
    ];
    for card in CARDS {
        for barbarians in [false, true] {
            for losses in &insufficient_losses {
                for battleground in [Battleground::Land, Battleground::Sea] {
                    assert!(!qualifies(
                        card,
                        combat_stats(
                            true,
                            CombatResult::DefenderWins,
                            losses.clone(),
                            battleground,
                        ),
                        barbarians,
                    ));
                }
            }
        }
    }
}

#[test]
fn defiance_counts_all_army_types_including_leaders_and_ignores_extra_nonarmy_losses() {
    for card in CARDS {
        for losses in [
            Units {
                cavalry: 1,
                elephants: 1,
                ..Units::empty()
            },
            Units {
                infantry: 1,
                leader: Some(Leader::Alexander),
                ..Units::empty()
            },
            Units {
                infantry: 2,
                settlers: 1,
                ships: 1,
                ..Units::empty()
            },
        ] {
            // The card has no land-battle restriction: count lost army units, not
            // fighter_losses(), which counts only ships in a sea battle.
            for battleground in [Battleground::Land, Battleground::Sea] {
                assert!(qualifies(
                    card,
                    combat_stats(true, CombatResult::Draw, losses.clone(), battleground),
                    false,
                ));
            }
        }
    }
}

#[test]
fn defiance_does_not_count_own_losses_or_nonbattle_events() {
    for card in CARDS {
        let mut stats = combat_stats(
            true,
            CombatResult::AttackerWins,
            infantry(1),
            Battleground::Land,
        );
        stats.defender.losses = infantry(2);
        assert!(!qualifies(card, stats, false));

        let mut stats = combat_stats(
            true,
            CombatResult::AttackerWins,
            infantry(2),
            Battleground::Land,
        );
        stats.defender.present = Units::empty();
        assert!(!stats.is_battle());
        assert!(!qualifies(card, stats, false));
    }
}

#[test]
fn defiance_description_and_both_card_mappings_match_the_printed_rule() {
    let game = test_game(0, &CARDS, false);
    for card in CARDS {
        let objective = game
            .cache
            .get_objective_card(card)
            .objectives
            .iter()
            .find(|o| o.name == "Resistance")
            .expect("both printed Defiance cards must use Resistance");
        assert_eq!(
            objective.description,
            "Immediately after a battle where you were attacked and eliminated at least 2 army units (including barbarian army units)."
        );
        assert!(!objective.requires_player_combat);
        assert!(objective.status_phase_check.is_none());
    }
}

#[test]
fn defiance_can_be_claimed_after_a_real_defender_loss_or_draw_and_save_reload() {
    for card in CARDS {
        for result in [CombatResult::AttackerWins, CombatResult::Draw] {
            let mut game = test_game(1, &CARDS, false);
            let attacker_count = if result == CombatResult::AttackerWins {
                3
            } else {
                2
            };
            game.players[0].units = (0..attacker_count)
                .map(|id| Unit::new(0, Position::from_offset("C2"), UnitType::Infantry, id))
                .collect();
            game.players[0].next_unit_id = attacker_count;
            // A lost city offers a replacement settler after the objective prompt.
            for position in ["B1", "B3"] {
                game.players[1]
                    .cities
                    .push(City::new(1, Position::from_offset(position)));
            }
            // Two defending infantry eliminate two attackers, whether or not
            // an attacker survives to win. The defenders both die in either case.
            game.dice_roll_outcomes = vec![11; attacker_count as usize + 2];
            assert!(game.players[1].objective_opportunities.is_empty());
            let mut game = game_api::execute(
                game,
                Action::Movement(MovementAction::Move(MoveUnits::new(
                    (0..attacker_count).collect(),
                    Position::from_offset("C1"),
                    None,
                    ResourcePile::empty(),
                ))),
                0,
            );
            let turn_log = current_turn_log_without_redo(&game);
            let stats = turn_log
                .actions
                .iter()
                .find_map(|action| action.combat_stats.as_ref())
                .expect("the actual battle must record its result and casualties");
            assert_eq!(stats.result, Some(result.clone()));
            assert_eq!(stats.attacker.losses, infantry(2));
            assert_eq!(stats.defender.losses, infantry(2));

            assert!(has_defiance_prompt(&game));
            assert!(game.players[1].objective_opportunities.is_empty());
            assert_eq!(game.active_player(), 1);
            let PersistentEventRequest::SelectHandCards(request) =
                &game.current_event_handler().unwrap().request
            else {
                panic!("expected a Defiance objective card choice");
            };
            assert_eq!(
                request.choices,
                vec![HandCard::ObjectiveCard(27), HandCard::ObjectiveCard(28)]
            );
            assert!(game.players[1].completed_objectives.is_empty());

            game = game_api::execute(
                reload(game), // persistence must preserve the pending objective choice
                Action::Response(EventResponse::SelectHandCards(vec![
                    HandCard::ObjectiveCard(card),
                ])),
                1,
            );
            let completed = &game.players[1].completed_objectives;
            assert_eq!(completed.len(), 1);
            assert_eq!(completed[0].card, card);
            assert_eq!(completed[0].name, "Resistance");
            assert_eq!(
                game.players[1].objective_cards,
                CARDS
                    .into_iter()
                    .filter(|&id| id != card)
                    .collect::<Vec<_>>(),
                "one battle only completes one copy of Defiance"
            );
            if result == CombatResult::AttackerWins {
                assert_settler_prompt(&game);
                game = place_replacement_settler(game);
                assert_eq!(settler_count(&game), 1);
            }
            assert!(game.events.is_empty());
        }
    }
}

// Exercise the printed objective through the actual Martyr tactics request, die
// casualties, postcombat request ordering, and serialized pending choices.
fn reload(game: Game) -> Game {
    let data = serde_json::from_str(&serde_json::to_string(&game.cloned_data()).unwrap()).unwrap();
    Game::from_data(data, game.cache.clone(), GameContext::Play)
}

fn assert_settler_prompt(game: &Game) {
    assert!(matches!(
        game.current_event_handler().map(|h| &h.request),
        Some(PersistentEventRequest::SelectPositions(_))
    ));
    assert_eq!(game.active_player(), 1);
}

fn settler_count(game: &Game) -> usize {
    game.players[1]
        .units
        .iter()
        .filter(|unit| unit.unit_type == UnitType::Settler)
        .count()
}

fn place_replacement_settler(game: Game) -> Game {
    assert_settler_prompt(&game);
    assert_eq!(settler_count(&game), 0);
    let game = game_api::execute(
        reload(game),
        Action::Response(EventResponse::SelectPositions(vec![Position::from_offset(
            "B1",
        )])),
        1,
    );
    assert_eq!(settler_count(&game), 1);
    game
}

fn assert_objective_choice(game: &Game, name: &str, cards: &[u8]) {
    assert!(matches!(
        &game.events.last().unwrap().event_type,
        PersistentEventType::SelectObjectives(info) if info.shown_objective.as_deref() == Some(name)
    ));
    assert!(matches!(
        &game.current_event_handler().unwrap().request,
        PersistentEventRequest::SelectHandCards(request)
            if request.choices == cards.iter().map(|&id| HandCard::ObjectiveCard(id)).collect::<Vec<_>>()
    ));
}

fn martyr_battle(card: u8, die_casualty: bool) -> Game {
    let mut game = test_game(1, &[6, card], false);
    game.players[1].action_cards = vec![24];
    game.players[0].units = (0..4)
        .map(|id| Unit::new(0, Position::from_offset("C2"), UnitType::Infantry, id))
        .collect();
    game.players[0].next_unit_id = 4;
    // Six starting army units also qualify Great Battle (card 6).
    // Martyr sacrifices one defender and one attacker; the defender's die
    // determines whether there is a second attacking casualty.
    game.players[1].units = (0..2)
        .map(|id| Unit::new(1, Position::from_offset("C1"), UnitType::Infantry, id))
        .collect();
    game.players[1].next_unit_id = 2;
    for position in ["B1", "B3"] {
        game.players[1]
            .cities
            .push(City::new(1, Position::from_offset(position)));
    }
    // Rolls pop from the end: the attacker eliminates the remaining defender;
    // the defender's single die eliminates either one or zero attackers.
    game.dice_roll_outcomes = vec![if die_casualty { 11 } else { 0 }, 11, 11, 11];
    let game = game_api::execute(
        game,
        Action::Movement(MovementAction::Move(MoveUnits::new(
            vec![0, 1, 2, 3],
            Position::from_offset("C1"),
            None,
            ResourcePile::empty(),
        ))),
        0,
    );
    assert!(matches!(
        &game.current_event_handler().unwrap().request,
        PersistentEventRequest::SelectHandCards(_)
    ));
    assert_eq!(game.active_player(), 1);
    let game = game_api::execute(
        reload(game),
        Action::Response(EventResponse::SelectHandCards(vec![HandCard::ActionCard(
            24,
        )])),
        1,
    );
    assert!(matches!(
        &game.current_event_handler().unwrap().request,
        PersistentEventRequest::SelectUnits(request) if request.request.choices.len() == 4
    ));
    let game = game_api::execute(
        reload(game),
        Action::Response(EventResponse::SelectUnits(vec![0])),
        0,
    );
    assert!(matches!(
        &game.current_event_handler().unwrap().request,
        PersistentEventRequest::SelectUnits(request) if request.request.choices.len() == 2
    ));
    let game = game_api::execute(
        reload(game),
        Action::Response(EventResponse::SelectUnits(vec![0])),
        1,
    );
    assert_eq!(
        game.players[0].units.len(),
        if die_casualty { 2 } else { 3 }
    );
    assert!(game.players[1].units.is_empty());
    assert_objective_choice(&game, "Great Battle", &[6]);
    assert_eq!(settler_count(&game), 0);
    game
}

#[test]
fn martyr_and_one_die_casualty_offer_defiance_before_replacement_settler() {
    for card in CARDS {
        for claim in [false, true] {
            let mut game = martyr_battle(card, true);
            let log = current_turn_log_without_redo(&game);
            let stats = log
                .actions
                .iter()
                .find_map(|action| action.combat_stats.as_ref())
                .expect("finished battle must record losses");
            assert_eq!(stats.attacker.losses, infantry(2));
            assert!(matches!(
                &game.events[0].event_type,
                PersistentEventType::CombatEnd(stats) if stats.objectives_before_settler
            ));
            assert!(!has_defiance_prompt(&game), "Great Battle is offered first");
            assert_objective_choice(&game, "Great Battle", &[6]);
            game = game_api::execute(
                reload(game),
                Action::Response(EventResponse::SelectHandCards(vec![])),
                1,
            );
            assert!(has_defiance_prompt(&game), "card {card}");
            assert_objective_choice(&game, "Resistance", &[card]);
            assert_eq!(settler_count(&game), 0);
            game = game_api::execute(
                reload(game),
                Action::Response(EventResponse::SelectHandCards(if claim {
                    vec![HandCard::ObjectiveCard(card)]
                } else {
                    vec![]
                })),
                1,
            );
            assert_eq!(
                game.players[1].completed_objectives.len(),
                usize::from(claim)
            );
            if claim {
                assert_eq!(game.players[1].completed_objectives[0].name, "Resistance");
                assert_eq!(game.players[1].completed_objectives[0].card, card);
            }
            assert_eq!(game.players[1].objective_cards.contains(&card), !claim);
            assert_settler_prompt(&game);
            game = place_replacement_settler(game);
            assert!(game.events.is_empty());
            assert_eq!(settler_count(&reload(game.clone())), 1);
            assert_eq!(
                game.players[1].completed_objectives.len(),
                usize::from(claim)
            );
        }
    }
}

#[test]
fn martyr_only_one_attacking_casualty_does_not_offer_defiance_after_battle_end() {
    for card in CARDS {
        let game = martyr_battle(card, false);
        let log = current_turn_log_without_redo(&game);
        let stats = log
            .actions
            .iter()
            .find_map(|action| action.combat_stats.as_ref())
            .expect("finished battle must record losses");
        assert_eq!(stats.attacker.losses, infantry(1));
        assert!(!has_defiance_prompt(&game));
        assert_objective_choice(&game, "Great Battle", &[6]);
        let game = game_api::execute(
            reload(game),
            Action::Response(EventResponse::SelectHandCards(vec![])),
            1,
        );
        assert!(
            !has_defiance_prompt(&game),
            "card {card}: one Martyr loss is insufficient"
        );
        assert_settler_prompt(&game);
        let game = place_replacement_settler(game);
        assert!(game.events.is_empty());
        assert_eq!(settler_count(&game), 1);
        assert!(game.players[1].completed_objectives.is_empty());
        assert!(game.players[1].objective_cards.contains(&card));
    }
}

#[test]
fn postcombat_queue_survives_settler_objective_reload_and_claim_or_skip() {
    use crate::{action_queue, board_history};
    for result in [
        CombatResult::AttackerWins,
        CombatResult::Draw,
        CombatResult::DefenderWins,
    ] {
        for claim in [false, true] {
            let mut game = test_game(1, &CARDS, false);
            let attackers = if result == CombatResult::AttackerWins {
                3
            } else {
                2
            };
            game.players[0].units = (0..attackers)
                .map(|id| Unit::new(0, Position::from_offset("C2"), UnitType::Infantry, id))
                .collect();
            game.players[0].units.push(Unit::new(
                0,
                Position::from_offset("C2"),
                UnitType::Settler,
                30,
            ));
            game.players[0].next_unit_id = 31;
            if result == CombatResult::DefenderWins {
                game.players[1].units.push(Unit::new(
                    1,
                    Position::from_offset("C1"),
                    UnitType::Infantry,
                    20,
                ));
            }
            for position in ["B1", "B3"] {
                game.players[1]
                    .cities
                    .push(City::new(1, Position::from_offset(position)));
            }
            game.dice_roll_outcomes = vec![11; 8];
            let mut game = board_history::execute(
                game,
                Action::Movement(MovementAction::Move(MoveUnits::new(
                    (0..attackers).collect(),
                    Position::from_offset("C1"),
                    None,
                    ResourcePile::empty(),
                ))),
                0,
            )
            .unwrap();
            let (key, _) = action_queue::offer(&game, 0).expect("postcombat off-turn choice");
            let actions = vec![Action::Movement(MovementAction::Stop)];
            let before_log = crate::game_api::log_length(&game);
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
            assert_eq!(crate::game_api::log_length(&game), before_log);
            assert!(has_defiance_prompt(&game));
            if result == CombatResult::AttackerWins {
                assert_eq!(game.events.len(), 2);
                assert!(matches!(
                    game.events[0].event_type,
                    PersistentEventType::CombatEnd(_)
                ));
                assert_eq!(settler_count(&game), 0);
            } else {
                assert_eq!(game.events.len(), 1);
            }
            let mut fresh = game.clone();
            fresh.action_plan = None;
            let stripped = game_api::strip_secret(fresh.clone(), Some(0));
            assert_eq!(
                action_queue::offer(&fresh, 0),
                action_queue::offer(&stripped, 0)
            );
            assert!(action_queue::project(&stripped, 0, &actions).is_ok());
            assert_eq!(action_queue::offer(&game, 0).unwrap().0, key);
            assert_eq!(
                action_queue::offer(&game, 0).unwrap().1,
                "Choosing an objective"
            );
            assert!(action_queue::offer(&game, 1).is_none());
            assert!(action_queue::save(&mut game, 0, "stale", vec![], false).is_err());
            assert!(action_queue::save(&mut game, 1, &key, vec![], false).is_err());
            let data =
                serde_json::from_str(&serde_json::to_string(&game.cloned_data()).unwrap()).unwrap();
            game = Game::from_data(data, game.cache.clone(), GameContext::Play);
            assert_eq!(action_queue::offer(&game, 0).unwrap().0, key);
            assert!(game.action_plan.as_ref().unwrap().waiting);
            assert_eq!(game.action_plan.as_ref().unwrap().actions, actions);
            for viewer in [None, Some(1)] {
                assert!(
                    game_api::strip_secret(game.clone(), viewer)
                        .action_plan
                        .is_none()
                );
            }
            assert!(
                matches!(&game.state, crate::game::GameState::Movement(m) if m.movement_actions_left == 2)
            );
            let projected = action_queue::project(&game, 0, &[]).unwrap();
            assert_eq!(projected.state, game.state);
            assert!(game.players[1].completed_objectives.is_empty());
            for variant in 0..4 {
                let mut blocked = game.clone();
                match variant {
                    0 => blocked.round = 4,
                    1 => {
                        if let PersistentEventType::SelectObjectives(i) =
                            &mut blocked.events.last_mut().unwrap().event_type
                        {
                            i.combat_turn_owner = None;
                        }
                    }
                    2 => blocked.events.push(blocked.events.last().unwrap().clone()),
                    _ => blocked.events.last_mut().unwrap().player.index = 0,
                }
                assert!(action_queue::offer(&blocked, 0).is_none());
            }
            game = board_history::execute(
                game,
                Action::Response(EventResponse::SelectHandCards(if claim {
                    vec![HandCard::ObjectiveCard(27)]
                } else {
                    vec![]
                })),
                1,
            )
            .unwrap();
            if result == CombatResult::AttackerWins {
                assert_settler_prompt(&game);
                assert!(game.action_plan.as_ref().unwrap().waiting);
                assert_eq!(settler_count(&game), 0);
                game = board_history::execute(
                    reload(game),
                    Action::Response(EventResponse::SelectPositions(vec![Position::from_offset(
                        "B1",
                    )])),
                    1,
                )
                .unwrap();
                assert_eq!(settler_count(&game), 1);
            }
            assert!(game.events.is_empty());
            assert!(game.action_plan.is_none());
            assert_eq!(game.state, crate::game::GameState::Playing);
            assert_eq!(game.current_player_index, 0);
            assert_eq!(
                game.players[1].completed_objectives.len(),
                usize::from(claim)
            );
        }
    }
}

#[test]
fn queued_stop_and_end_turn_wait_for_both_objectives_and_replacement_settler() {
    use crate::{action::try_execute_action, action_queue, board_history};

    let mut game = test_game_with_cards(&[6], &[6, 27], false);
    game.players[0].units = (0..4)
        .map(|id| Unit::new(0, Position::from_offset("C2"), UnitType::Infantry, id))
        .collect();
    game.players[0].next_unit_id = 4;
    for position in ["B1", "B3"] {
        game.players[1]
            .cities
            .push(City::new(1, Position::from_offset(position)));
    }
    game.dice_roll_outcomes = vec![11; 8];
    let mut game = board_history::execute(
        game,
        Action::Movement(MovementAction::Move(MoveUnits::new(
            vec![0, 1, 2, 3],
            Position::from_offset("C1"),
            None,
            ResourcePile::empty(),
        ))),
        0,
    )
    .unwrap();
    // The turn owner's Great Battle must be answered before the defender's
    // nested checkpoint can offer an off-turn plan.
    assert_objective_choice(&game, "Great Battle", &[6]);
    assert_eq!(game.active_player(), 0);
    game = board_history::execute(
        reload(game),
        Action::Response(EventResponse::SelectHandCards(vec![
            HandCard::ObjectiveCard(6),
        ])),
        0,
    )
    .unwrap();
    assert_eq!(game.players[0].completed_objectives.len(), 1);
    assert_objective_choice(&game, "Great Battle", &[6]);
    assert_eq!(game.active_player(), 1);
    assert_eq!(game.events.len(), 2);
    assert!(matches!(
        game.events[0].event_type,
        PersistentEventType::CombatEnd(_)
    ));
    assert!(try_execute_action(game.clone(), Action::Playing(PlayingAction::EndTurn), 0).is_err());

    let (key, label) =
        action_queue::offer(&game, 0).expect("nested defender objective should allow planning");
    assert_eq!(label, "Choosing an objective");
    let mut fresh = game.clone();
    fresh.action_plan = None;
    assert_eq!(
        action_queue::offer(&fresh, 0),
        action_queue::offer(&game_api::strip_secret(fresh, Some(0)), 0)
    );
    let actions = vec![
        Action::Movement(MovementAction::Stop),
        Action::Playing(PlayingAction::EndTurn),
    ];
    assert!(action_queue::project(&game, 0, &actions).is_ok());
    let round = game.round;
    let before_log = game_api::log_length(&game);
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
    assert_eq!(game_api::log_length(&game), before_log);
    assert_eq!(game.round, round);
    assert_eq!(game.current_player_index, 0);
    assert_eq!(game.action_plan.as_ref().unwrap().actions, actions);
    assert!(try_execute_action(game.clone(), Action::Playing(PlayingAction::EndTurn), 0).is_err());
    game = board_history::execute(
        reload(game),
        Action::Response(EventResponse::SelectHandCards(vec![])),
        1,
    )
    .unwrap();
    assert_objective_choice(&game, "Resistance", &[27]);
    assert_eq!(game.action_plan.as_ref().unwrap().actions, actions);
    assert_eq!(game_api::log_length(&game), before_log + 1);
    assert_eq!(game.round, round);
    assert_eq!(game.current_player_index, 0);
    assert!(try_execute_action(game.clone(), Action::Playing(PlayingAction::EndTurn), 0).is_err());
    game = board_history::execute(
        reload(game),
        Action::Response(EventResponse::SelectHandCards(vec![
            HandCard::ObjectiveCard(27),
        ])),
        1,
    )
    .unwrap();
    assert_eq!(game.players[1].completed_objectives.len(), 1);
    assert_settler_prompt(&game);
    assert_eq!(game.action_plan.as_ref().unwrap().actions, actions);
    assert_eq!(game.round, round);
    assert_eq!(game.current_player_index, 0);
    assert!(try_execute_action(game.clone(), Action::Playing(PlayingAction::EndTurn), 0).is_err());
    game = board_history::execute(
        reload(game),
        Action::Response(EventResponse::SelectPositions(vec![Position::from_offset(
            "B1",
        )])),
        1,
    )
    .unwrap();
    assert!(game.events.is_empty());
    assert!(game.action_plan.is_none());
    assert_eq!(settler_count(&game), 1);
    assert_eq!(game.players[0].completed_objectives.len(), 1);
    assert_eq!(game.players[1].completed_objectives.len(), 1);
    assert_ne!(game.current_player_index, 0);
    assert!(game_api::log_length(&game) >= before_log + 4);
}

#[test]
fn legacy_pending_settler_continues_before_objectives_after_reload() {
    let mut game = test_game(1, &[6, 27], false);
    for position in ["B1", "B3"] {
        game.players[1]
            .cities
            .push(City::new(1, Position::from_offset(position)));
    }
    game.historical_actions = true;
    game.battle_objectives_from = Some(usize::MAX);
    game.players[0].units = (0..4)
        .map(|id| Unit::new(0, Position::from_offset("C2"), UnitType::Infantry, id))
        .collect();
    game.players[0].next_unit_id = 4;
    game.dice_roll_outcomes = vec![11; 8];
    let game = game_api::execute(
        game,
        Action::Movement(MovementAction::Move(MoveUnits::new(
            vec![0, 1, 2, 3],
            Position::from_offset("C1"),
            None,
            ResourcePile::empty(),
        ))),
        0,
    );
    assert!(matches!(
        &game.events[0].event_type,
        PersistentEventType::CombatEnd(stats) if !stats.objectives_before_settler
    ));
    assert_eq!(game.current_event_handler().unwrap().priority, 102);
    let mut game = reload(game);
    assert!(!game.historical_actions);
    assert!(matches!(
        &game.events[0].event_type,
        PersistentEventType::CombatEnd(stats) if !stats.objectives_before_settler
    ));
    assert_eq!(game.current_event_handler().unwrap().priority, 102);
    assert_settler_prompt(&game);
    game = place_replacement_settler(game);
    assert_objective_choice(&game, "Great Battle", &[6]);
    game = game_api::execute(
        reload(game),
        Action::Response(EventResponse::SelectHandCards(vec![])),
        1,
    );
    assert_objective_choice(&game, "Resistance", &[27]);
    game = game_api::execute(
        reload(game),
        Action::Response(EventResponse::SelectHandCards(vec![
            HandCard::ObjectiveCard(27),
        ])),
        1,
    );
    assert!(game.events.is_empty());
    assert_eq!(settler_count(&game), 1);
    assert_eq!(game.players[1].completed_objectives.len(), 1);
    assert_eq!(game.players[1].completed_objectives[0].name, "Resistance");
    assert_eq!(reload(game).players[1].completed_objectives.len(), 1);
}
