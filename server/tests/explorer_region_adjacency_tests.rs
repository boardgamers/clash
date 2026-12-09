//! Printed A21/A22 and E18 (Great Discoverer, called Great Explorer in the engine)
//! all say adjacent to a REGION containing your city, not adjacent to the city hex.
//! Exercise the real card requests and response validation, not just a geometry helper.
use common::JsonTest;
use server::action::{Action, try_execute_action};
use server::action_card::ActionCardInfo;
use server::city::City;
use server::content::persistent_events::{EventResponse, PersistentEventRequest};
use server::game::Game;
use server::game_setup::{GameSetupBuilder, setup_game};
use server::map::{Block, BlockPosition, HomeLayout, Terrain};
use server::playing_actions::PlayingAction;
use server::position::Position;
use server::resource_pile::ResourcePile;
use server::unit::{Unit, UnitType};
use std::collections::BTreeSet;
use std::panic::{AssertUnwindSafe, catch_unwind};

mod common;

const CARDS: [u8; 3] = [21, 22, 118]; // E18 is stored as action card 118.

fn pos(value: &str) -> Position {
    Position::from_offset(value)
}

fn region(top: &str) -> Vec<Position> {
    Block::new([
        Terrain::Fertile,
        Terrain::Fertile,
        Terrain::Fertile,
        Terrain::Fertile,
    ])
    .tiles(&BlockPosition::new(pos(top), 0), 0)
    .into_iter()
    .map(|(position, _)| position)
    .collect()
}

fn adjacent(a: &[Position], b: &[Position]) -> bool {
    a.iter().any(|a| b.iter().any(|b| a.is_neighbor(*b)))
}

fn setup(id: u8) -> Game {
    let mut game = JsonTest::new("action_cards").load_game("explorer");
    let player = game.player_mut(1);
    player.action_cards = vec![id];
    // Exhaust the Settler supply: A21/A22 must be playable for exploration alone.
    player.units = (0..4)
        .map(|id| Unit::new(1, pos("D7"), UnitType::Settler, id))
        .collect();
    player.next_unit_id = 4;
    game
}

fn respond(game: Game, response: EventResponse) -> Game {
    try_execute_action(game, Action::Response(response), 1).unwrap()
}

fn assert_rejected(game: &Game, choice: &str, id: u8) {
    // Position-response validation currently panics rather than returning an error.
    let result = catch_unwind(AssertUnwindSafe(|| {
        try_execute_action(
            game.clone(),
            Action::Response(EventResponse::SelectPositions(vec![pos(choice)])),
            1,
        )
    }));
    assert!(
        matches!(result, Err(_) | Ok(Err(_))),
        "card {id} must reject {choice}"
    );
}

fn offer(game: Game, id: u8) -> Game {
    let card = game.cache.get_action_card(id);
    assert!(
        (card.civil_card.can_play)(&game, game.player(1), &ActionCardInfo::new(id, None, None)),
        "card {id} must be playable"
    );
    let mut game =
        try_execute_action(game, Action::Playing(PlayingAction::ActionCard(id)), 1).unwrap();
    if id != 118 {
        game = respond(
            game,
            EventResponse::Payment(vec![ResourcePile::culture_tokens(1)]),
        );
    }
    // E18's free Fishing advance is automatically resolved when it is the only choice.
    assert_eq!(request(&game).description, "Choose a region to explore");
    game
}

fn request(game: &Game) -> &server::content::persistent_events::PositionRequest {
    let PersistentEventRequest::SelectPositions(request) = &game
        .current_event_handler()
        .expect("card must offer exploration")
        .request
    else {
        panic!("expected exploration position request");
    };
    request
}

fn assert_choices(game: &Game, expected: &[&str]) {
    let choices = &request(game).choices;
    let unique: BTreeSet<_> = choices.iter().copied().collect();
    assert_eq!(choices.len(), unique.len(), "one representative per region");
    assert_eq!(unique, expected.iter().map(|p| pos(p)).collect());
    for choice in choices {
        assert!(
            game.map
                .unexplored_blocks
                .iter()
                .any(|b| b.position.top_tile == *choice)
        );
    }
    let view = server::web_view::view(game, Some(1));
    let visible: Vec<_> = view["decision"]["options"]
        .as_array()
        .unwrap()
        .iter()
        .map(|option| pos(option["position"].as_str().unwrap()))
        .collect();
    assert_eq!(
        &visible, choices,
        "public card offer matches engine choices"
    );
}

#[test]
fn all_three_cards_offer_and_reveal_a_region_that_does_not_touch_the_city_hex() {
    for id in CARDS {
        let game = setup(id);
        assert_eq!(game.player(1).cities[0].position, pos("D8"));
        assert!(adjacent(&region("D5"), &region("D7")));
        assert!(!adjacent(&region("D5"), &[pos("D8")]));
        assert!(!adjacent(&region("B4"), &region("D7")));
        assert!(!adjacent(&region("B2"), &region("D7")));
        let game = offer(game, id);
        assert_choices(&game, &["B6", "D5", "F6"]);

        // B4 is truly nonadjacent; B2 borders only the opponent's home region.
        // C6 belongs to the qualifying D5 region but is not its representative.
        for invalid in ["B4", "B2", "C6"] {
            assert_rejected(&game, invalid, id);
        }
        let hidden = game.map.unexplored_blocks.len();
        let mut game = respond(game, EventResponse::SelectPositions(vec![pos("D5")]));
        if game
            .current_event_handler()
            .is_some_and(|h| matches!(h.request, PersistentEventRequest::ExploreResolution))
        {
            game = respond(game, EventResponse::ExploreResolution(0));
        }
        assert_eq!(game.map.unexplored_blocks.len(), hidden - 1);
        for tile in region("D5") {
            assert!(
                !game.map.get(tile).unwrap().is_unexplored(),
                "card {id}: {tile}"
            );
        }
        assert!(game.map.get(pos("B4")).unwrap().is_unexplored());
        assert!(game.map.get(pos("B2")).unwrap().is_unexplored());
    }
}

#[test]
fn only_the_card_players_cities_qualify_not_opponent_cities_or_own_units() {
    for id in CARDS {
        let mut game = setup(id);
        game.player_mut(0).cities = vec![City::new(0, pos("D8"))];
        game.player_mut(1).cities = vec![City::new(1, pos("D1"))];
        // Own Settlers remain in D7, alongside the opponent's D8 city.
        assert!(game.player(1).units.iter().all(|u| u.position == pos("D7")));
        let game = offer(game, id);
        assert_choices(&game, &["B2", "D3", "F2"]);
        assert_rejected(&game, "D5", id);
    }
}

#[test]
fn multiple_cities_and_multiple_adjacent_city_regions_still_offer_each_region_once() {
    for id in CARDS {
        let mut game = setup(id);
        // Colonize another revealed region, with D5 adjacent to both B4 and D7.
        game.map
            .unexplored_blocks
            .retain(|b| b.position.top_tile != pos("B4"));
        for tile in region("B4") {
            game.map.tiles.insert(tile, Terrain::Fertile);
        }
        game.player_mut(1).cities.push(City::new(1, pos("B4")));
        game.player_mut(1).cities.push(City::new(1, pos("D7")));
        assert!(adjacent(&region("D5"), &region("B4")));
        assert!(adjacent(&region("D5"), &region("D7")));
        let game = offer(game, id);
        assert_choices(&game, &["B2", "D3", "D5", "B6", "F6"]);
        assert!(
            !request(&game).choices.contains(&pos("B4")),
            "revealed regions are excluded"
        );
    }
}

#[test]
fn withdrawals_preserve_four_player_exploration_regions_for_all_three_cards() {
    for id in CARDS {
        let mut game = setup_game(
            &GameSetupBuilder::new(4)
                .seed("explorer-withdrawal-regression".into())
                .home_layout(HomeLayout::ClockwiseV1)
                .assigned_civilizations(vec![
                    "Greece".into(),
                    "China".into(),
                    "Rome".into(),
                    "Egypt".into(),
                ])
                .build(),
        );
        while game.active_player() != 1 {
            let active = game.active_player();
            game =
                try_execute_action(game, Action::Playing(PlayingAction::EndTurn), active).unwrap();
        }
        // Reported board: China has its I2 home city and has settled J3.
        assert_eq!(game.player(1).cities[0].position, pos("I2"));
        game.map
            .unexplored_blocks
            .retain(|b| b.position.top_tile != pos("J3"));
        for tile in region("J3") {
            game.map.tiles.insert(tile, Terrain::Fertile);
        }
        let player = game.player_mut(1);
        player.cities.push(City::new(1, pos("J3")));
        player.action_cards = vec![id];
        player.resources = ResourcePile::culture_tokens(2);
        // Skip the optional Settler placement on A21/A22.
        player.units = (0..4)
            .map(|id| Unit::new(1, pos("I2"), UnitType::Settler, id))
            .collect();
        player.next_unit_id = 4;
        assert!(game.map.get(pos("H4")).unwrap().is_unexplored());
        assert!(adjacent(&region("H4"), &region("J3")));

        let before = offer(game.clone(), id);
        assert_choices(&before, &["F1", "H2", "H4", "J5"]);
        // A withdrawal changes turn participation, never the original board geometry.
        // Also cover a second withdrawal and the NPC seats added during setup.
        for dropped in [vec![3], vec![0, 3]] {
            let mut withdrawn = game.clone();
            withdrawn.dropped_players = dropped;
            let mut offered = offer(withdrawn, id);
            assert_choices(&offered, &["F1", "H2", "H4", "J5"]);
            let hidden = offered.map.unexplored_blocks.len();
            offered = respond(offered, EventResponse::SelectPositions(vec![pos("H4")]));
            if offered
                .current_event_handler()
                .is_some_and(|h| matches!(h.request, PersistentEventRequest::ExploreResolution))
            {
                offered = respond(offered, EventResponse::ExploreResolution(0));
            }
            assert_eq!(offered.map.unexplored_blocks.len(), hidden - 1);
            for tile in region("H4") {
                assert!(
                    !offered.map.get(tile).unwrap().is_unexplored(),
                    "card {id}: {tile} must be revealed after withdrawal"
                );
            }
        }
    }
}
