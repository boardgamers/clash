use crate::action::Action;
use crate::cache::Cache;
use crate::card::HandCard;
use crate::content::persistent_events::{
    EventResponse, PersistentEventRequest, PersistentEventType,
};
use crate::game::{Game, GameContext};
use crate::game_api::execute;
use crate::game_data::GameData;
use crate::game_setup::{GameSetupBuilder, setup_game};
use crate::map::{Map, Terrain};
use crate::movement::{MoveUnits, MovementAction};
use crate::position::Position;
use crate::resource_pile::ResourcePile;
use crate::unit::{Unit, UnitType};

const CARDS: [u8; 2] = [6, 19];

fn origin() -> Position {
    Position::from_offset("C2")
}

fn target() -> Position {
    Position::from_offset("C1")
}

fn game(card: u8) -> Game {
    let mut game = setup_game(
        &GameSetupBuilder::new(2)
            .seed("great-battle-retreat-replay-1".into())
            .assigned_civilizations(vec!["Rome".into(), "Greece".into()])
            .build(),
    );
    game.map = Map::new([(origin(), Terrain::Fertile), (target(), Terrain::Fertile)].into());
    let attacker = game.starting_player_index;
    for (index, player) in game.players.iter_mut().enumerate() {
        player.cities.clear();
        player.units = (0..3)
            .map(|id| {
                Unit::new(
                    index,
                    if index == attacker {
                        origin()
                    } else {
                        target()
                    },
                    UnitType::Infantry,
                    id,
                )
            })
            .collect();
        player.next_unit_id = 3;
        player.cities = if index != attacker {
            vec![crate::city::City::new(index, target())]
        } else {
            vec![]
        };
        player.objective_cards = vec![card];
        player.action_cards.clear();
        player.advances = [
            crate::advance::Advance::Farming,
            crate::advance::Advance::Mining,
            crate::advance::Advance::Tactics,
        ]
        .into();
    }
    assert_eq!(attacker, 0, "fixture seed must start with seat 0");
    assert_eq!(game.current_player_index, attacker);
    reload(game)
}

fn reload(game: Game) -> Game {
    let data = serde_json::from_str(&serde_json::to_string(&game.cloned_data()).unwrap()).unwrap();
    Game::from_data(data, game.cache.clone(), GameContext::Play)
}

fn attacker(game: &Game) -> usize {
    game.starting_player_index
}

fn defender(game: &Game) -> usize {
    1 - attacker(game)
}

fn attack(mut game: Game) -> Game {
    // Rolls pop from the end. Sixes on both sides leave one survivor each.
    game.dice_roll_outcomes = vec![6; 6];
    let attacker = attacker(&game);
    execute(
        game,
        Action::Movement(MovementAction::Move(MoveUnits::new(
            vec![0, 1, 2],
            target(),
            None,
            ResourcePile::empty(),
        ))),
        attacker,
    )
}

fn offered(game: &Game, player: usize) -> bool {
    game.events.iter().any(|event| {
        event.player.index == player
            && matches!(&event.event_type, PersistentEventType::SelectObjectives(info)
                if info.shown_objective.as_deref() == Some("Great Battle"))
    })
}

fn assert_objective_choice(game: &Game, player: usize, card: u8) {
    assert_eq!(game.active_player(), player);
    assert!(offered(game, player));
    assert!(matches!(
        &game.current_event_handler().unwrap().request,
        PersistentEventRequest::SelectHandCards(request)
            if request.choices == vec![HandCard::ObjectiveCard(card)]
    ));
}

fn respond(game: Game, player: usize, cards: Vec<HandCard>) -> Game {
    execute(
        reload(game),
        Action::Response(EventResponse::SelectHandCards(cards)),
        player,
    )
}

#[test]
fn attacker_can_claim_and_defender_can_skip_after_reload() {
    for card in CARDS {
        let game = attack(game(card));
        let attacker = attacker(&game);
        let defender = defender(&game);
        let game = execute(game, Action::Response(EventResponse::Bool(true)), attacker);
        let game = respond(game, attacker, vec![HandCard::ObjectiveCard(card)]);
        assert_objective_choice(&game, defender, card);
        assert_eq!(game.player(attacker).completed_objectives.len(), 1);
        assert_eq!(game.player(attacker).completed_objectives[0].card, card);
        let game = respond(game, defender, vec![]);
        assert!(game.events.is_empty());
        assert!(game.player(defender).completed_objectives.is_empty());
        assert!(game.player(defender).objective_cards.contains(&card));
    }
}

#[test]
fn declining_retreat_does_not_offer_great_battle_early() {
    let mut game = game(6);
    game.dice_roll_outcomes = vec![0; 6];
    let attacker = attacker(&game);
    let game = execute(
        game,
        Action::Movement(MovementAction::Move(MoveUnits::new(
            vec![0, 1, 2],
            target(),
            None,
            ResourcePile::empty(),
        ))),
        attacker,
    );
    assert!(matches!(
        &game.current_event_handler().unwrap().request,
        PersistentEventRequest::BoolRequest(text) if text == "Do you want to retreat?"
    ));
    assert!(!offered(&game, 0) && !offered(&game, 1));

    // Misses preserve both stacks, so declining continues to another round.
    let mut game = game;
    game.dice_roll_outcomes = vec![0; 6];
    let game = execute(game, Action::Response(EventResponse::Bool(false)), attacker);
    assert!(matches!(
        &game.current_event_handler().unwrap().request,
        PersistentEventRequest::BoolRequest(text) if text == "Do you want to retreat?"
    ));
    assert!(!offered(&game, 0) && !offered(&game, 1));
    let game = execute(game, Action::Response(EventResponse::Bool(true)), attacker);
    assert_objective_choice(&game, attacker, 6);
}

#[test]
fn great_battle_and_legend_can_share_a_hand_without_listener_collisions() {
    let mut data: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/test_games/tactics_cards/heavy_resistance.json"
    ))
    .unwrap();
    data["players"][0]["objective_cards"] = serde_json::json!([6, 18]);
    let data: GameData = serde_json::from_value(data).unwrap();
    let cache = Cache::new(&data.options);
    let game = Game::from_data(data, cache, GameContext::Play);
    assert_eq!(game.player(0).objective_cards, vec![6, 18]);
}

#[test]
fn non_army_units_do_not_count_toward_the_six_unit_threshold() {
    let mut game = game(6);
    let attacker = attacker(&game);
    let defender = defender(&game);
    game.player_mut(attacker).units.push(crate::unit::Unit::new(
        attacker,
        origin(),
        UnitType::Settler,
        3,
    ));
    game.player_mut(attacker).next_unit_id = 4;
    game.player_mut(defender).units.pop();
    game.dice_roll_outcomes = vec![0; 5];
    let game = execute(
        game,
        Action::Movement(MovementAction::Move(MoveUnits::new(
            vec![0, 1, 2],
            target(),
            None,
            ResourcePile::empty(),
        ))),
        attacker,
    );
    assert!(matches!(
        &game.current_event_handler().unwrap().request,
        PersistentEventRequest::BoolRequest(text) if text == "Do you want to retreat?"
    ));
    let game = execute(game, Action::Response(EventResponse::Bool(true)), attacker);
    assert!(game.events.is_empty());
    assert!(
        game.players
            .iter()
            .all(|player| player.objective_opportunities.is_empty())
    );
}
