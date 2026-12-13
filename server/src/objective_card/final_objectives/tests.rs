use super::*;
use crate::action::Action;
use crate::cache::Cache;
use crate::content::persistent_events::PersistentEventType;
use crate::game::{GameContext, GameLength, GameState, VariableEnd};
use crate::game_data::GameData;
use crate::objective_card::gain_objective_card;
use crate::playing_actions::PlayingAction;
use crate::resource_pile::ResourcePile;
use crate::unit::{Unit, UnitType};

fn setup(cards: &[u8]) -> Game {
    let data: GameData = serde_json::from_str(include_str!(
        "../../../tests/test_games/status_phase/end_game.json"
    ))
    .unwrap();
    let cache = Cache::new(&data.options);
    let mut game = Game::from_data(data, cache, GameContext::Play);
    for &card in cards {
        gain_objective_card(&mut game, 0, card);
    }
    game
}

fn finish(game: Game) -> Game {
    crate::game_api::execute(game, Action::Playing(PlayingAction::EndTurn), 0)
}

fn names(game: &Game, player: usize) -> Vec<&str> {
    game.player(player)
        .completed_objectives
        .iter()
        .map(|c| c.name.as_str())
        .collect()
}

#[test]
fn final_status_completes_every_player_without_prompts_for_every_length() {
    for length in [
        GameLength::Shorter,
        GameLength::Standard,
        GameLength::Epic,
        GameLength::RollToEnd,
        GameLength::WonderfulEnding,
    ] {
        let mut game = setup(&[13, 7]); // Fortifications/Wood Supplies; ineligible Eureka!
        game.age = length.ages();
        game.options.length = length;
        gain_objective_card(&mut game, 1, 14);
        game.player_mut(1).resources.food = 5;
        let before = [
            game.player(0).victory_points(&game),
            game.player(1).victory_points(&game),
        ];
        let game = finish(game);
        assert_eq!(game.state, GameState::Finished);
        assert!(game.events.is_empty());
        assert_eq!(names(&game, 0), ["Fortifications"]);
        assert_eq!(names(&game, 1), ["Food Supplies"]);
        assert_eq!(game.player(0).objective_cards, [7]);
        assert_eq!(game.player(0).resources.wood, 5); // free option wins the tie
        assert_eq!(game.player(1).resources.food, 3);
        for (p, score) in before.into_iter().enumerate() {
            assert_eq!(game.player(p).victory_points(&game), score + 2.0);
        }
        let restored = Game::from_data(game.cloned_data(), game.cache.clone(), GameContext::Play);
        assert_eq!(
            restored.player(0).completed_objectives,
            game.player(0).completed_objectives
        );
        assert_eq!(restored.player(1).resources, game.player(1).resources);
    }
}

#[test]
fn hand_order_does_not_change_choices_or_public_completion_logs() {
    let first = finish(setup(&[13, 10, 7]));
    let second = finish(setup(&[7, 10, 13]));
    assert_eq!(
        first.player(0).completed_objectives,
        second.player(0).completed_objectives
    );
    assert_eq!(first.player(0).resources, second.player(0).resources);
    let logged: Vec<_> = crate::log::current_turn_log(&first)
        .actions
        .iter()
        .flat_map(|action| &action.items)
        .filter_map(|item| match &item.entry {
            crate::log::ActionLogEntry::HandCard {
                to: crate::card::HandCardLocation::CompleteObjective(name),
                ..
            } => Some(name.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(logged, names(&first, 0));
    assert!(!first.can_undo());
}

#[test]
fn earlier_status_stays_manual() {
    let mut game = setup(&[13]);
    game.age = 5;
    let game = finish(game);
    assert!(matches!(
        game.current_event().event_type,
        PersistentEventType::SelectObjectives(_)
    ));
    assert!(names(&game, 0).is_empty());
    assert_ne!(game.state, GameState::Finished);
}

#[test]
fn variable_and_no_city_endings_also_complete_objectives() {
    for ending in [
        Some(VariableEnd::RollToEnd),
        Some(VariableEnd::WonderfulEnding),
        None,
    ] {
        let mut game = setup(&[13]);
        game.age = 2;
        game.variable_end = ending;
        if game.variable_end.is_none() {
            game.player_mut(1).cities.clear();
        }
        let game = finish(game);
        assert_eq!(game.state, GameState::Finished);
        assert_eq!(names(&game, 0), ["Fortifications"]);
        assert!(game.events.is_empty());
    }
}

#[test]
fn free_conditions_are_completed_before_all_five_distinct_resource_payments() {
    let mut game = setup(&[7, 10, 11, 12, 13, 14]);
    let p = game.player_mut(0);
    p.units.clear();
    for city in &mut p.cities {
        city.pieces.fortress = None;
    }
    p.resources = ResourcePile::new(5, 5, 5, 5, 5, 0, 0);
    let game = finish(game);
    assert_eq!(game.state, GameState::Finished);
    assert_eq!(
        names(&game, 0),
        [
            "Optimized Storage",
            "Eureka!",
            "Food Supplies",
            "Ore Supplies",
            "Wealth",
            "Wood Supplies",
        ]
    );
    assert_eq!(
        game.player(0).resources,
        ResourcePile::new(3, 3, 3, 3, 3, 0, 0)
    );
    assert!(game.player(0).objective_cards.is_empty());
}

#[test]
fn duplicate_government_is_completed_only_once_per_status_not_once_per_game() {
    let mut game = setup(&[24, 25]);
    let group = game.cache.get_governments()[0].advance_group;
    let advances: Vec<_> = game
        .cache
        .get_advance_group(group)
        .advances
        .iter()
        .map(|a| a.advance)
        .collect();
    game.player_mut(0).advances.extend(advances);
    let mut previous_age = game.clone();
    crate::objective_card::deinit_objective_card(&mut previous_age, 0, 24);
    previous_age
        .player_mut(0)
        .objective_cards
        .retain(|id| *id != 24);
    previous_age.player_mut(0).completed_objectives.push(
        crate::objective_card::CompletedObjective {
            card: 24,
            name: "Government".into(),
        },
    );
    let game = finish(game);
    assert_eq!(names(&game, 0), ["Government"]);
    assert_eq!(game.player(0).objective_cards, [25]);
    let previous_age = finish(previous_age);
    assert_eq!(names(&previous_age, 0), ["Government", "Government"]);
    assert!(previous_age.player(0).objective_cards.is_empty());
}

#[test]
fn choosing_food_supplies_does_not_inherit_the_other_halfs_military_conflict() {
    let mut game = setup(&[14, 26]);
    let cities: Vec<_> = game.player(0).cities.iter().map(|c| c.position).collect();
    game.player_mut(0).units = (0..12)
        .map(|id| Unit::new(0, cities[id as usize % 4], UnitType::Infantry, id))
        .collect();
    assert!(status_phase_completable(&game, game.player(0), 14).contains(&"Standing Army".into()));
    assert!(status_phase_completable(&game, game.player(0), 26).contains(&"Military Might".into()));
    let game = finish(game);
    assert_eq!(names(&game, 0), ["Military Might", "Food Supplies"]);
    assert_eq!(game.player(0).resources.food, 5);
}

fn choice(card: u8, name: &str, contradicts: Option<&str>, pays: bool) -> Completion {
    Completion {
        card,
        name: name.into(),
        contradicts: contradicts.map(str::to_string),
        pays,
    }
}

fn optimal(cards: &[Vec<Completion>]) -> Vec<Completion> {
    let mut best = Vec::new();
    let mut best_payments = usize::MAX;
    search(cards, &mut Vec::new(), 0, &mut best, &mut best_payments);
    best
}

#[test]
fn searches_card_assignments_instead_of_greedily_consuming_shared_cards() {
    let cards = vec![
        vec![choice(1, "A", None, false), choice(1, "B", None, true)],
        vec![choice(2, "A", None, false)],
    ];
    assert_eq!(optimal(&cards), [cards[0][1].clone(), cards[1][0].clone()]);
}

#[test]
fn respects_both_exclusion_pairs_but_can_use_an_alternative_half() {
    for (a, b) in [
        ("Standing Army", "Military Might"),
        ("Trade Power", "Shipping Routes"),
    ] {
        let mut cards = vec![
            vec![choice(1, a, Some(b), false)],
            vec![choice(2, b, Some(a), false)],
        ];
        assert_eq!(optimal(&cards).len(), 1);
        cards[0].push(choice(1, "Alternative", None, true));
        assert_eq!(optimal(&cards), [cards[0][1].clone(), cards[1][0].clone()]);
    }
}

#[test]
fn equal_scores_minimize_payments_across_the_whole_combination() {
    let cards = vec![
        vec![choice(1, "A", None, false), choice(1, "B", None, false)],
        vec![choice(2, "A", None, false), choice(2, "Paid", None, true)],
    ];
    assert_eq!(optimal(&cards), [cards[0][1].clone(), cards[1][0].clone()]);
}

#[test]
fn no_ten_prompt_limit_and_large_independent_hands_are_pruned() {
    let cards: Vec<_> = (1..=38)
        .map(|id| {
            vec![
                choice(id, &format!("Free {id}"), None, false),
                choice(id, &format!("Other {id}"), None, false),
            ]
        })
        .collect();
    assert_eq!(optimal(&cards).len(), 38);
    assert!(optimal(&[]).is_empty());
}
