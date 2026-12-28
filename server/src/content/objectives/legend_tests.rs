use crate::action::Action;
use crate::cache::Cache;
use crate::card::HandCard;
use crate::city_pieces::Building;
use crate::combat_listeners::{CombatResult, on_end_combat};
use crate::combat_stats::{Battleground, CombatPlayerStats, CombatStats, new_combat_stats};
use crate::content::effects::PermanentEffect;
use crate::content::persistent_events::{
    EventResponse, PersistentEventRequest, PersistentEventType,
};
use crate::game::{Game, GameContext};
use crate::game_api::execute;
use crate::game_data::GameData;
use crate::log::{ActionLogAction, current_turn_log_mut};
use crate::movement::{MoveUnits, MovementAction};
use crate::playing_actions::PlayingAction;
use crate::position::Position;
use crate::resource_pile::ResourcePile;
use crate::unit::Units;
use crate::wonder::Wonder;

const BUILDINGS: [Building; 4] = [
    Building::Academy,
    Building::Market,
    Building::Observatory,
    Building::Temple,
];

fn target() -> Position {
    Position::from_offset("C1")
}

fn origin() -> Position {
    Position::from_offset("C2")
}

// Three homogeneous Army units on each side avoid casualty-choice prompts.
// Install pieces before loading so Wonder ownership/listeners are consistent.
fn game(size_five: bool, wonder: bool) -> Game {
    let mut data: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/test_games/tactics_cards/heavy_resistance.json"
    ))
    .unwrap();
    for (index, p) in data["players"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .enumerate()
    {
        p["objective_cards"] = serde_json::json!([]);
        p["action_cards"] = serde_json::json!([]);
        p["advances"] = serde_json::json!(["Farming", "Mining", "Tactics"]);
        p["units"] = serde_json::json!(
            (0..3)
                .map(|id| serde_json::json!({
                    "id": id,
                    "position": if index == 0 { "C2" } else { "C1" },
                    "unit_type": "Infantry"
                }))
                .collect::<Vec<_>>()
        );
        p["next_unit_id"] = serde_json::json!(3);
    }
    data["players"][0]["objective_cards"] = serde_json::json!([18]);
    let mut pieces = serde_json::json!({});
    if size_five {
        pieces = serde_json::json!({"academy": 1, "market": 1, "observatory": 1, "temple": 1});
    }
    if wonder {
        pieces["wonders"] = serde_json::json!(["GreatWall"]);
    }
    data["players"][1]["cities"][0]["city_pieces"] = pieces;
    let data: GameData = serde_json::from_value(data).unwrap();
    let cache = Cache::new(&data.options);
    Game::from_data(data, cache, GameContext::Play)
}

fn infantry(n: u8) -> Units {
    Units {
        infantry: n,
        ..Units::empty()
    }
}

fn stats(result: CombatResult) -> CombatStats {
    CombatStats::new(
        Battleground::City,
        false,
        CombatPlayerStats::new(0, infantry(3), origin()),
        CombatPlayerStats::new(1, infantry(3), target()),
        Some(result),
        None,
    )
}

fn offered(game: &Game) -> bool {
    game.events.iter().any(|event| matches!(&event.event_type,
        PersistentEventType::SelectObjectives(info) if info.shown_objective.as_deref() == Some("Legendary Battle")))
}

fn qualifies(stats: CombatStats) -> bool {
    let mut game = game(false, false);
    current_turn_log_mut(&mut game)
        .actions
        .push(ActionLogAction::new(
            Action::Playing(PlayingAction::EndTurn),
            0,
            None,
            0,
        ));
    game.log_index = 1;
    on_end_combat(&mut game, stats);
    offered(&game)
}

fn attack(mut game: Game, attacker_die: u8, defender_die: u8) -> Game {
    // next_dice_roll pops from the end: the attacker rolls first.
    game.dice_roll_outcomes = vec![defender_die; game.player(1).units.len()];
    game.dice_roll_outcomes.extend([attacker_die; 3]);
    execute(
        game,
        Action::Movement(MovementAction::Move(MoveUnits::new(
            vec![0, 1, 2],
            target(),
            None,
            ResourcePile::empty(),
        ))),
        0,
    )
}

fn claim(game: Game) -> Game {
    assert!(
        offered(&game),
        "events: {:?}",
        game.events
            .iter()
            .map(|e| &e.event_type)
            .collect::<Vec<_>>()
    );
    let game = execute(
        game,
        Action::Response(EventResponse::SelectHandCards(vec![
            HandCard::ObjectiveCard(18),
        ])),
        0,
    );
    assert!(game.player(0).objective_cards.is_empty());
    assert!(
        game.player(0)
            .completed_objectives
            .iter()
            .any(|o| o.card == 18 && o.name == "Legendary Battle")
    );
    assert!(
        game.events.is_empty(),
        "the objective must be offered only once"
    );
    game
}

fn assert_retreat_prompt(game: &Game) {
    assert!(!offered(game), "the battle has not ended yet");
    assert!(matches!(
        &game.current_event_handler().unwrap().request,
        PersistentEventRequest::BoolRequest(text) if text == "Do you want to retreat?"
    ));
}

#[test]
fn legend_accepts_size_five_or_wonder_and_any_outcome() {
    for result in [
        CombatResult::AttackerWins,
        CombatResult::DefenderWins,
        CombatResult::Draw,
    ] {
        for (size_five, wonder) in [(true, false), (false, true), (true, true)] {
            let mut stats = stats(result.clone());
            stats.city_size_at_least_five = size_five;
            stats.city_had_wonder = wonder;
            // Qualification depends on the initial Army, not its survivors.
            stats.attacker.losses = infantry(3);
            assert!(
                qualifies(stats),
                "{result:?}, size five {size_five}, wonder {wonder}"
            );
        }
    }
}

#[test]
fn legend_rejects_small_cities_small_armies_defenders_and_non_city_battles() {
    assert!(!qualifies(stats(CombatResult::AttackerWins)));
    for army in [
        infantry(1),
        infantry(2),
        Units {
            infantry: 2,
            settlers: 1,
            ..Units::empty()
        },
    ] {
        let mut stats = stats(CombatResult::AttackerWins);
        stats.attacker.present = army;
        stats.city_had_wonder = true;
        assert!(!qualifies(stats));
    }
    let mut defending = stats(CombatResult::DefenderWins);
    defending.attacker.player = 1;
    defending.defender.player = 0;
    defending.city_had_wonder = true;
    assert!(!qualifies(defending));
    for battleground in [Battleground::Land, Battleground::Sea] {
        let mut stats = stats(CombatResult::AttackerWins);
        stats.battleground = battleground;
        stats.city_size_at_least_five = true;
        stats.city_had_wonder = true;
        assert!(!qualifies(stats));
    }
}

#[test]
fn city_facts_are_recorded_at_battle_start_and_survive_serialization() {
    for (size_five, wonder) in [(false, false), (true, false), (false, true)] {
        let game = game(size_five, wonder);
        let stats = new_combat_stats(&game, 1, target(), 0, &[0, 1, 2], None);
        assert_eq!(stats.city_size_at_least_five, size_five);
        assert_eq!(stats.city_had_wonder, wonder);
        let restored: CombatStats =
            serde_json::from_value(serde_json::to_value(&stats).unwrap()).unwrap();
        assert_eq!(restored, stats);
    }
}

#[test]
fn real_captures_reject_size_four_without_a_wonder_and_non_army_third_units() {
    let mut small_city = game(true, false);
    small_city
        .player_mut(1)
        .get_city_mut(target())
        .pieces
        .temple = None;
    assert_eq!(small_city.player(1).get_city(target()).size(), 4);
    small_city.player_mut(1).units.clear();
    let captured = attack(small_city, 0, 0);
    assert!(captured.player(0).try_get_city(target()).is_some());
    assert!(!offered(&captured));

    let mut small_army = game(false, true);
    small_army.player_mut(0).units[2].unit_type = crate::unit::UnitType::Settler;
    small_army.player_mut(1).units.clear();
    let captured = attack(small_army, 0, 0);
    assert!(captured.player(0).try_get_city(target()).is_some());
    assert!(!offered(&captured));
}

#[test]
fn real_losses_and_draws_offer_legend_with_no_surviving_attackers() {
    for (size_five, wonder) in [(true, false), (false, true)] {
        for (attacker_die, expected_result) in
            [(0, CombatResult::DefenderWins), (11, CombatResult::Draw)]
        {
            let mut game = attack(game(size_five, wonder), attacker_die, 11);
            assert!(game.player(0).units.is_empty());
            assert!(game.player(1).try_get_city(target()).is_some());
            let stats = current_turn_log_mut(&mut game)
                .actions
                .last()
                .unwrap()
                .combat_stats
                .as_ref()
                .unwrap();
            assert_eq!(stats.result, Some(expected_result));
            assert_eq!(stats.attacker.present, infantry(3));
            assert_eq!(stats.attacker.losses, infantry(3));
            claim(game);
        }
    }
}

#[test]
fn real_captures_keep_pre_capture_facts_even_if_city_shrinks_or_is_razed() {
    for (size_five, wonder) in [(true, false), (false, true)] {
        for defended in [false, true] {
            for razed in [false, true] {
                let mut game = game(size_five, wonder);
                if !defended {
                    game.player_mut(1).units.clear();
                }
                if razed {
                    game.player_mut(0).destroyed_structures.cities = 5;
                    assert!(!game.player(0).is_city_available());
                } else if size_five {
                    // No replacement building pieces: the captured size-5 city
                    // shrinks below the threshold before combat_end is checked.
                    for building in BUILDINGS {
                        game.player_mut(0)
                            .destroyed_structures
                            .pieces
                            .set_building(building, crate::consts::CITY_PIECE_LIMIT);
                    }
                }
                let mut game = attack(game, 11, 6);
                assert_eq!(game.player(0).units.len(), if defended { 1 } else { 3 });
                assert!(game.player(1).try_get_city(target()).is_none());
                if razed {
                    assert!(game.try_get_any_city(target()).is_none());
                    if wonder {
                        assert!(game.destroyed_wonders.contains(&Wonder::GreatWall));
                    }
                } else {
                    let city = game.player(0).get_city(target());
                    assert!(city.size() < 5);
                    assert_eq!(city.pieces.wonders.contains(&Wonder::GreatWall), wonder);
                }
                let stats = current_turn_log_mut(&mut game)
                    .actions
                    .last()
                    .unwrap()
                    .combat_stats
                    .as_ref()
                    .unwrap();
                assert_eq!(stats.result, Some(CombatResult::AttackerWins));
                assert_eq!(stats.city_size_at_least_five, size_five);
                assert_eq!(stats.city_had_wonder, wonder);
                assert_eq!(stats.defender.present.amount() > 0, defended);
                claim(game);
            }
        }
    }
}

#[test]
fn voluntary_retreat_offers_legend_only_after_the_decision_even_with_one_survivor() {
    for (size_five, wonder) in [(true, false), (false, true), (false, false)] {
        // Four/Cavalry faces: 12 CV = two casualties on each side.
        let game = attack(game(size_five, wonder), 6, 6);
        assert_retreat_prompt(&game);
        assert_eq!(game.player(0).units.len(), 1);
        assert_eq!(game.player(1).units.len(), 1);
        let resources = game.player(0).resources.clone();
        let game = execute(game, Action::Response(EventResponse::Bool(true)), 0);
        assert_eq!(offered(&game), size_five || wonder);
        assert_eq!(
            game.player(0).resources,
            resources,
            "retreat must not grant victory rewards"
        );
        assert_eq!(game.player(0).units[0].position, origin());
        assert!(game.player(1).try_get_city(target()).is_some());
        if size_five || wonder {
            claim(game);
        } else {
            assert!(game.events.is_empty());
        }
    }
}

#[test]
fn declining_retreat_does_not_offer_legend_until_battle_finishes() {
    let game = attack(game(false, true), 6, 6);
    assert_retreat_prompt(&game);
    let mut game = game;
    game.dice_roll_outcomes = vec![0; 2];
    let game = execute(game, Action::Response(EventResponse::Bool(false)), 0);
    assert_retreat_prompt(&game);
    let game = execute(game, Action::Response(EventResponse::Bool(true)), 0);
    claim(game);
}

#[test]
fn solar_eclipse_forced_retreat_offers_legend_without_changing_incident_rewards() {
    for (size_five, wonder) in [(true, false), (false, true)] {
        let mut game = game(size_five, wonder);
        game.permanent_effects.push(PermanentEffect::SolarEclipse);
        let resources = game.player(0).resources.clone();
        let game = attack(game, 6, 6);
        assert!(
            !game
                .permanent_effects
                .contains(&PermanentEffect::SolarEclipse)
        );
        assert_eq!(game.player(0).units.len(), 1);
        assert_eq!(game.player(1).units.len(), 1);
        assert_eq!(game.player(0).units[0].position, origin());
        assert!(game.player(1).try_get_city(target()).is_some());
        assert_eq!(game.player(0).resources, resources);
        assert!(game.player(0).special_victory_points.is_empty());
        assert_eq!(
            game.player(1)
                .special_victory_points
                .iter()
                .map(|p| p.points)
                .sum::<f32>(),
            1.0
        );
        claim(game);
    }
}

fn without_city_metadata(game: Game) -> Game {
    fn remove(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Object(object) => {
                object.remove("city_size_at_least_five");
                object.remove("city_had_wonder");
                for value in object.values_mut() {
                    remove(value);
                }
            }
            serde_json::Value::Array(array) => {
                for value in array {
                    remove(value);
                }
            }
            _ => {}
        }
    }
    let mut value = serde_json::to_value(game.cloned_data()).unwrap();
    remove(&mut value);
    let data: GameData = serde_json::from_value(value).unwrap();
    let cache = Cache::new(&data.options);
    Game::from_data(data, cache, GameContext::Play)
}

#[test]
fn legacy_active_battles_recover_known_city_facts_before_retreat_loss_draw_or_razing() {
    for (size_five, wonder) in [(true, false), (false, true)] {
        for outcome in [
            CombatResult::Retreat,
            CombatResult::AttackerWins,
            CombatResult::DefenderWins,
            CombatResult::Draw,
        ] {
            let mut game = game(size_five, wonder);
            game.player_mut(0).destroyed_structures.cities = 5;
            let game = attack(game, 6, 6);
            assert_retreat_prompt(&game);
            let mut game = without_city_metadata(game);
            let PersistentEventType::CombatRoundEnd(round) = &game.current_event().event_type
            else {
                panic!("expected round end")
            };
            assert!(!round.combat.stats.city_size_at_least_five);
            assert!(!round.combat.stats.city_had_wonder);
            // One survivor each: sixes kill the opponent, ones miss.
            game.dice_roll_outcomes = match outcome {
                CombatResult::AttackerWins => vec![0, 11],
                CombatResult::DefenderWins => vec![11, 0],
                CombatResult::Draw => vec![11, 11],
                CombatResult::Retreat => vec![],
            };
            let game = execute(
                game,
                Action::Response(EventResponse::Bool(outcome == CombatResult::Retreat)),
                0,
            );
            if outcome == CombatResult::AttackerWins {
                assert!(game.try_get_any_city(target()).is_none());
            }
            claim(game);
        }
    }
}

#[test]
fn legacy_finished_records_deserialize_but_do_not_invent_missing_city_facts() {
    let value = serde_json::json!({
        "round": 1,
        "battleground": "City",
        "attacker": { "player": 0, "position": "C2", "present": { "infantry": 3 } },
        "defender": { "player": 1, "position": "C1", "present": { "infantry": 1 } }
    });
    let mut stats: CombatStats = serde_json::from_value(value).unwrap();
    assert!(!stats.city_size_at_least_five);
    assert!(!stats.city_had_wonder);
    let mut game = game(false, false);
    game.player_mut(1).cities.clear();
    // A new owner's city at the same position is not evidence about the battle.
    let mut city = crate::city::City::new(0, target());
    city.pieces.wonders.push(Wonder::GreatWall);
    game.player_mut(0).cities.push(city);
    stats.record_defender_city(&game);
    assert!(!stats.city_size_at_least_five);
    assert!(!stats.city_had_wonder);
}
