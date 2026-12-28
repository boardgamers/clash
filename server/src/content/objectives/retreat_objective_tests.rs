use crate::action::Action;
use crate::cache::Cache;
use crate::card::HandCard;
use crate::content::persistent_events::{
    EventResponse, PersistentEventRequest, PersistentEventType,
};
use crate::game::{Game, GameContext};
use crate::game_api::execute;
use crate::game_data::GameData;
use crate::movement::{MoveUnits, MovementAction};
use crate::position::Position;
use crate::resource_pile::ResourcePile;

const CARDS: [(&str, &[u8]); 3] = [
    ("General", &[5, 22]),
    ("Aggressor", &[23, 25]),
    ("Resistance", &[27, 28]),
];

fn game(cards: &[u8], defender_cards: &[u8]) -> Game {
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
    data["players"][0]["objective_cards"] = serde_json::json!(cards);
    data["players"][1]["objective_cards"] = serde_json::json!(defender_cards);
    data["dice_roll_outcomes"] = serde_json::json!(vec![6; 8]);
    let data: GameData = serde_json::from_value(data).unwrap();
    let cache = Cache::new(&data.options);
    Game::from_data(data, cache, GameContext::Play)
}

fn reload(game: Game) -> Game {
    load(save(&game))
}

fn load(value: serde_json::Value) -> Game {
    let data: GameData = serde_json::from_value(value).unwrap();
    let cache = Cache::new(&data.options);
    Game::from_data(data, cache, GameContext::Play)
}

fn save(game: &Game) -> serde_json::Value {
    serde_json::to_value(game.cloned_data()).unwrap()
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

fn retreat(game: Game) -> Game {
    assert!(matches!(
        &game.current_event_handler().unwrap().request,
        PersistentEventRequest::BoolRequest(text) if text == "Do you want to retreat?"
    ));
    execute(reload(game), Action::Response(EventResponse::Bool(true)), 0)
}

fn offered(game: &Game, name: &str, player: usize) -> bool {
    game.events.iter().any(|event| {
        event.player.index == player
            && matches!(&event.event_type, PersistentEventType::SelectObjectives(info)
                if info.shown_objective.as_deref() == Some(name))
    })
}

fn claim(game: Game, player: usize, card: u8, name: &str) -> Game {
    assert!(
        offered(&game, name, player),
        "missing {name} for player {player}"
    );
    let game = execute(
        reload(game),
        Action::Response(EventResponse::SelectHandCards(vec![
            HandCard::ObjectiveCard(card),
        ])),
        player,
    );
    assert!(
        game.player(player)
            .completed_objectives
            .iter()
            .any(|objective| { objective.card == card && objective.name == name })
    );
    game
}

#[test]
fn general_and_aggressor_are_offered_to_the_attacker_after_retreat() {
    for (name, cards) in &CARDS[..2] {
        for card in *cards {
            let game = retreat(attack(game(&[*card], &[])));
            let game = claim(game, 0, *card, name);
            assert!(game.events.is_empty());
            assert!(
                game.player(1)
                    .try_get_city(Position::from_offset("C1"))
                    .is_some()
            );
            assert!(
                game.player(0)
                    .units
                    .iter()
                    .all(|unit| { unit.position == Position::from_offset("C2") })
            );
        }
    }
}

#[test]
fn resistance_is_offered_only_to_the_defender_after_retreat() {
    for card in CARDS[2].1 {
        let game = retreat(attack(game(&[], &[*card])));
        assert!(!offered(&game, "Resistance", 0));
        let game = claim(game, 1, *card, "Resistance");
        assert!(game.events.is_empty());
        assert!(
            game.player(1)
                .try_get_city(Position::from_offset("C1"))
                .is_some()
        );
    }
}

#[test]
fn retreat_objectives_do_not_fire_before_the_final_retreat() {
    for (name, cards) in CARDS {
        let card = cards[0];
        let (attacker_cards, defender_cards) = if name == "Resistance" {
            (&[][..], &[card][..])
        } else {
            (&[card][..], &[][..])
        };
        let mut game = game(attacker_cards, defender_cards);
        game.dice_roll_outcomes = vec![6; 8];
        let game = attack(game);
        assert!(!offered(&game, name, 0) && !offered(&game, name, 1));
        let mut game = game;
        game.dice_roll_outcomes = vec![0; 8];
        let game = execute(game, Action::Response(EventResponse::Bool(false)), 0);
        assert!(!offered(&game, name, 0) && !offered(&game, name, 1));
        let game = execute(game, Action::Response(EventResponse::Bool(true)), 0);
        assert!(offered(
            &game,
            name,
            if name == "Resistance" { 1 } else { 0 }
        ));
    }
}

#[test]
fn forced_retreat_offers_eligible_objectives_without_a_retreat_response() {
    for (name, cards) in CARDS {
        let card = cards[0];
        let (attacker_cards, defender_cards) = if name == "Resistance" {
            (&[][..], &[card][..])
        } else {
            (&[card][..], &[][..])
        };
        let mut initial = game(attacker_cards, defender_cards);
        initial
            .permanent_effects
            .push(crate::content::effects::PermanentEffect::SolarEclipse);
        let game = attack(initial);
        assert!(
            !game
                .permanent_effects
                .contains(&crate::content::effects::PermanentEffect::SolarEclipse)
        );
        assert!(offered(
            &game,
            name,
            if name == "Resistance" { 1 } else { 0 }
        ));
    }
}

#[test]
fn all_retreat_objectives_can_share_a_hand_without_listener_collisions() {
    let mut initial = game(&[5, 6, 18, 22, 23, 25, 27, 28], &[27, 28]);
    initial.players[0].objective_cards = vec![5, 6, 18, 22, 23, 25, 27, 28];
    let game = reload(initial);
    assert_eq!(game.players[0].objective_cards.len(), 8);
    let game = retreat(attack(game));
    assert!(!game.events.is_empty());
}

#[test]
fn forced_retreat_preview_suppresses_all_post_battle_effects_in_the_simulation() {
    let mut initial = game(&[5, 6, 18, 23, 27], &[27]);
    initial.players[0].civilization = initial.cache.get_civilization("Egypt");
    initial.players[0]
        .advances
        .insert(crate::advance::Advance::Rituals);
    initial.players[0].resources.culture_tokens = 4;
    initial
        .permanent_effects
        .push(crate::content::effects::PermanentEffect::SolarEclipse);
    initial = reload(initial);
    let pending = initial;
    let before = save(&pending);
    let visible = crate::game_api::strip_secret(pending.clone(), Some(0));
    let samples = std::rc::Rc::new(std::cell::Cell::new(0));
    let observed = samples.clone();
    crate::web_view::combat_estimate::SAMPLE_OBSERVER.with(|observer| {
        *observer.borrow_mut() = Some(Box::new(move |sim| {
            observed.set(observed.get() + 1);
            assert!(sim.events.is_empty(), "preview events: {:?}", sim.events);
            assert!(sim.players.iter().all(|player| {
                player.objective_opportunities.is_empty()
                    && player.completed_objectives.is_empty()
                    && player
                        .special_victory_points
                        .iter()
                        .all(|point| point.origin == crate::events::EventOrigin::Incident(41))
            }));
            assert_eq!(sim.player(0).resources.culture_tokens, 4);
            assert!(sim.current_event_handler().is_none());
        }));
    });
    let result = crate::web_view::query(
        &visible,
        0,
        serde_json::json!({
            "kind": "combatEstimate",
            "action": {"Movement": {"Move": {
                "destination": "C1", "units": [0, 1, 2, 3]
            }}},
            "samples": 2,
        }),
    );
    crate::web_view::combat_estimate::SAMPLE_OBSERVER.with(|observer| {
        *observer.borrow_mut() = None;
    });
    let result = result.unwrap_or_else(|error| {
        panic!(
            "estimate failed: {error}; pending: {:?}",
            pending.current_event_handler()
        )
    });
    assert_eq!(result["samples"], 2);
    assert_eq!(samples.get(), 2);
    assert_eq!(save(&pending), before);
}

#[test]
fn combat_preview_ignores_retreat_objectives_and_rewards() {
    let mut initial = game(&[5, 6, 23, 27], &[27]);
    initial.players[0].civilization = initial.cache.get_civilization("Egypt");
    initial.players[0]
        .advances
        .insert(crate::advance::Advance::Rituals);
    initial.players[0].resources.culture_tokens = 4;
    initial = reload(initial);
    let pending = attack(initial);
    let before = save(&pending);
    let visible = crate::game_api::strip_secret(pending.clone(), Some(0));
    let query = |state: &Game| {
        crate::web_view::query(
            state,
            0,
            serde_json::json!({
                "kind": "combatEstimate",
                "action": {"Response": {"Bool": false}},
                "samples": 8,
            }),
        )
    };
    let full = query(&pending).unwrap();
    let stripped = query(&visible).unwrap();
    assert_eq!(full, stripped);
    assert_eq!(full["samples"], 8);
    assert_eq!(save(&pending), before);
    assert!(pending.players.iter().all(|player| {
        player.objective_opportunities.is_empty() && player.completed_objectives.is_empty()
    }));
    assert_eq!(pending.player(0).resources.culture_tokens, 4);
}
