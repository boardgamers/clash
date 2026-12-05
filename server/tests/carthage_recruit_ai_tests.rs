//! AI recruitment must use the live fleet limit, not just colored Ship supply.
use serde_json::{Value, json};
use server::{
    action::{Action, try_execute_action},
    ai_actions::AiActions,
    cache::Cache,
    game::{Game, GameContext},
    game_data::GameData,
    player::CostTrigger,
    playing_actions::PlayingAction,
    position::Position,
    recruit::{Recruit, recruit_cost},
    resource_pile::ResourcePile,
    unit::Units,
};

fn fixture(owned: u8, allied: u8, neutral: u8, pirate_allies: bool) -> Game {
    let mut data: Value = serde_json::from_str(include_str!(
        "test_games/civilizations/greece/sparta_draft.json"
    ))
    .unwrap();
    let p = &mut data["players"][0];
    p["civilization"] = json!("Carthage");
    p["advances"] = json!(["Farming", "Mining", "Fishing"]);
    if pirate_allies {
        p["advances"]
            .as_array_mut()
            .unwrap()
            .push(json!("Navigation"));
    }
    p["resources"] = json!({"food":2,"wood":3,"ore":4,"gold":1});
    // Both size-two cities recruit into the same sea space.
    p["cities"] = json!([
        {"position":"C2","mood_state":"Neutral","city_pieces":{"port":0},"port_position":"C3"},
        {"position":"B3","mood_state":"Neutral","city_pieces":{"port":0},"port_position":"C3"}
    ]);
    p["units"] = (0..owned + allied)
        .map(|id| json!({"id":id,"position":"C3","unit_type":"Ship","pirate":id >= owned}))
        .collect();
    p["next_unit_id"] = json!(owned + allied);
    let pirates = &mut data["players"][3];
    pirates["units"] = (0..neutral)
        .map(|id| json!({"id":id,"position":"C3","unit_type":"Ship"}))
        .collect();
    pirates["next_unit_id"] = json!(neutral);
    pirates["held_units"] = json!({"ships":allied});
    let data: GameData = serde_json::from_value(data).unwrap();
    let cache = Cache::new(&data.options);
    let game = Game::from_data(data, cache, GameContext::AI);
    assert_eq!(
        game.player(0)
            .has_special_advance(serde_json::from_value(json!("PirateAllies")).unwrap()),
        pirate_allies
    );
    game
}

fn offers(game: &Game) -> Vec<Recruit> {
    AiActions::new()
        .get_available_actions(game)
        .into_iter()
        .flat_map(|(_, actions)| actions)
        .filter_map(|action| match action {
            Action::Playing(PlayingAction::Recruit(recruit)) => Some(recruit),
            _ => None,
        })
        .collect()
}

fn execute(game: &Game, recruit: Recruit) -> Result<Game, String> {
    try_execute_action(
        game.clone(),
        Action::Playing(PlayingAction::Recruit(recruit)),
        0,
    )
}

#[test]
fn ai_recruit_reduces_two_ships_to_one_when_allied_pirates_fill_the_port() {
    let game = fixture(1, 2, 0, true);
    let city = Position::from_offset("C2");
    let units = Units::new(0, 0, 2, 0, 0, None);
    // The failing CI action fits city capacity, colored supply and its payment,
    // but would create a five-Ship stack once the allied pirates are counted.
    assert_eq!(game.player(0).available_units().ships, 3);
    let payment = ResourcePile::wood(3) + ResourcePile::gold(1);
    assert!(
        recruit_cost(
            &game,
            game.player(0),
            &units,
            city,
            &[],
            CostTrigger::NoModifiers
        )
        .unwrap()
        .cost
        .is_valid_payment(&payment)
    );
    assert_eq!(
        execute(&game, Recruit::new(&units, city, payment))
            .err()
            .unwrap(),
        "Carthage may have at most 4 Ships in one space"
    );
    let recruits = offers(&game);
    let ships = recruits
        .iter()
        .filter(|r| r.units.ships > 0)
        .collect::<Vec<_>>();
    assert_eq!(
        ships.len(),
        2,
        "each port city must retain its legal recruit"
    );
    for recruit in ships {
        assert_eq!(recruit.units.ships, 1);
        assert!(execute(&game, recruit.clone()).is_ok());
    }
}

#[test]
fn ai_recruit_counts_owned_allied_and_unclaimed_pirates_at_the_port() {
    for (owned, allied, neutral, expected) in [
        (0, 0, 0, 2),
        (1, 1, 0, 2),
        (1, 2, 0, 1),
        (1, 3, 0, 0),
        (0, 0, 3, 1),
        (0, 0, 4, 0),
    ] {
        let game = fixture(owned, allied, neutral, true);
        let recruits = offers(&game);
        for city in ["C2", "B3"] {
            let local = recruits
                .iter()
                .filter(|r| r.city_position.to_string() == city)
                .collect::<Vec<_>>();
            assert!(
                local.iter().any(|r| r.units.ships == 0),
                "land recruits remain available"
            );
            assert_eq!(
                local
                    .iter()
                    .filter(|r| r.units.ships > 0)
                    .map(|r| r.units.ships)
                    .collect::<Vec<_>>(),
                if expected == 0 {
                    vec![]
                } else {
                    vec![expected]
                },
                "{city}: owned={owned}, allied={allied}, neutral={neutral}"
            );
        }
        for recruit in recruits {
            let result = execute(&game, recruit.clone())
                .unwrap_or_else(|error| panic!("offered {recruit:?}: {error}"));
            if recruit.units.ships > 0 {
                assert!(
                    result.events.is_empty(),
                    "Pirate Allies recruitment is peaceful"
                );
                assert_eq!(
                    result
                        .player(0)
                        .get_units(Position::from_offset("C3"))
                        .iter()
                        .filter(|u| u.is_ship())
                        .count(),
                    usize::from(owned + allied + neutral + expected)
                );
            }
        }
    }
}

#[test]
fn ai_recruit_rechecks_shared_port_after_another_city_fills_the_fleet() {
    let game = fixture(1, 2, 0, true);
    let recruit = offers(&game)
        .into_iter()
        .find(|r| r.city_position == Position::from_offset("C2") && r.units.ships == 1)
        .expect("the first city can recruit the fourth Ship");
    let game = execute(&game, recruit).unwrap();
    let recruits = offers(&game);
    assert!(recruits.iter().all(|r| r.units.ships == 0));
    assert!(
        recruits
            .iter()
            .any(|r| r.city_position == Position::from_offset("B3"))
    );
    for recruit in recruits {
        assert!(execute(&game, recruit).is_ok());
    }
}

#[test]
fn ai_recruit_keeps_ships_legal_for_other_spaces_and_hostile_pirates() {
    let mut elsewhere = fixture(1, 2, 0, true);
    for unit in &mut elsewhere.player_mut(0).units {
        unit.position = Position::from_offset("C4");
    }
    // Without Pirate Allies the pirates will be enemies, not part of our stack.
    let hostile = fixture(0, 0, 3, false);
    for game in [elsewhere, hostile] {
        let ships = offers(&game)
            .into_iter()
            .filter(|r| r.units.ships > 0)
            .collect::<Vec<_>>();
        assert_eq!(ships.len(), 2);
        for recruit in ships {
            assert_eq!(recruit.units.ships, 2);
            assert!(execute(&game, recruit).is_ok());
        }
    }
}
