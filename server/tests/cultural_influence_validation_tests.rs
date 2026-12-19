use serde_json::{Value, json};
use server::action::{Action, execute_action, try_execute_action};
use server::cache::Cache;
use server::city_pieces::Building;
use server::content::persistent_events::{EventResponse, SelectedStructure};
use server::cultural_influence::{InfluenceCultureAttempt, influence_culture_boost_cost};
use server::game::{Game, GameContext};
use server::game_data::GameData;
use server::map::Terrain;
use server::playing_actions::{PlayingAction, PlayingActionType};
use server::position::Position;
use server::resource_pile::ResourcePile;
use server::structure::Structure;
use server::web_view;
use server::wonder::Wonder;

fn source() -> Position {
    Position::from_offset("C3")
}
fn target() -> Position {
    source().neighbors()[0]
}
fn selected(position: Position, structure: Structure) -> SelectedStructure {
    SelectedStructure::new(position, structure)
}
fn attempt(position: Position, structure: Structure) -> Action {
    Action::Playing(PlayingAction::InfluenceCultureAttempt(
        InfluenceCultureAttempt::new(
            selected(position, structure),
            PlayingActionType::InfluenceCultureAttempt,
        ),
    ))
}
fn cost(game: &Game, position: Position, structure: Structure, owner: usize) -> Result<(), String> {
    influence_culture_boost_cost(
        game,
        0,
        &selected(position, structure),
        &PlayingActionType::InfluenceCultureAttempt,
        false,
        false,
        owner,
    )
    .map(|_| ())
}
fn rejected(game: &Game, position: Position, structure: Structure, owner: usize, reason: &str) {
    assert_eq!(
        cost(game, position, structure.clone(), owner),
        Err(reason.into())
    );
    assert_eq!(
        try_execute_action(game.clone(), attempt(position, structure), 0)
            .err()
            .expect("the server must reject the submitted action"),
        reason
    );
}
fn offered(game: &Game, position: Position, name: &str) -> bool {
    web_view::view(game, Some(0))["influence"]
        .as_array()
        .unwrap()
        .iter()
        .any(|offer| offer["position"] == json!(position) && offer["name"] == name)
}

// A fresh synthetic board, not a recorded game or an action replay. All new
// attempts use the strict validation boundary; historical saves are tested elsewhere.
fn fixture(
    celts: bool,
    target_owner: usize,
    target_market: bool,
    own_markets: usize,
    own_cities: usize,
) -> Game {
    let mut data: Value =
        serde_json::from_str(include_str!("test_games/base/recruit.json")).unwrap();
    data["cultural_influence_validation_from"] = json!(0);
    data["round"] = json!(1);
    data["actions_left"] = json!(3);
    data["dice_roll_outcomes"] = json!([10]);
    let actor = &mut data["players"][0];
    actor["civilization"] = json!(if celts { "Celts" } else { "India" });
    actor["advances"] = if celts {
        json!(["Farming", "Mining", "Myths", "Priesthood"])
    } else {
        json!(["Farming", "Mining", "Bartering"])
    };
    actor["cities"] = json!([{"position":source(),"mood_state":"Happy",
        "city_pieces":if own_markets > 0 { json!({"market":0,"temple":0}) } else { json!({"temple":0}) }}]);
    for i in 1..own_cities {
        actor["cities"].as_array_mut().unwrap().push(json!({
            "position": format!("F{}", i), "mood_state":"Happy"
        }));
    }
    actor["units"] = json!([]);
    actor["next_unit_id"] = json!(0);
    actor["objective_cards"] = json!([]);
    actor["action_cards"] = json!([15]);
    actor["resources"] = json!({"food":2,"wood":7,"ore":7,"ideas":7,
        "gold":7,"mood_tokens":7,"culture_tokens":7});
    actor["resource_limit"] = actor["resources"].clone();
    let other = &mut data["players"][1];
    other["cities"] = json!([]);
    other["units"] = json!([]);
    other["objective_cards"] = json!([]);
    data["players"].as_array_mut().unwrap().extend([
        json!({"id":2,"civilization":"Barbarians","next_unit_id":0}),
        json!({"id":3,"civilization":"Pirates","next_unit_id":0}),
    ]);
    data["players"][target_owner]["cities"] = json!([{
        "position":target(), "mood_state":"Angry",
        "city_pieces":if target_market { json!({"market":target_owner}) } else { json!({}) }
    }]);
    // Influence-owned buildings in another player's cities still consume the
    // actor's physical pieces. The target's own Market never counts against us.
    for i in 1..own_markets {
        data["players"][1]["cities"]
            .as_array_mut()
            .unwrap()
            .push(json!({
                "position":format!("E{}", i), "mood_state":"Happy", "city_pieces":{"market":0}
            }));
    }
    let data: GameData = serde_json::from_value(data).unwrap();
    let cache = Cache::new(&data.options);
    let mut game = Game::from_data(data, cache, GameContext::Play);
    game.map.tiles.clear();
    game.map.unexplored_blocks.clear();
    for pos in std::iter::once(source()).chain(source().neighbors()) {
        game.map.tiles.insert(pos, Terrain::Fertile);
    }
    for city in game.players.iter().flat_map(|p| &p.cities) {
        game.map.tiles.insert(city.position, Terrain::Fertile);
    }
    game
}

#[test]
fn exact_building_supply_counts_all_cities_and_last_piece_is_legal() {
    let market = Structure::Building(Building::Market);
    let last = fixture(false, 1, true, 4, 1);
    assert_eq!(last.player(0).building_piece_limit(Building::Market), 5);
    assert!(cost(&last, target(), market.clone(), 1).is_ok());
    assert!(offered(&last, target(), "Market"));
    let success = execute_action(last, attempt(target(), market.clone()), 0);
    assert_eq!(
        success
            .get_any_city(target())
            .pieces
            .building_owner(Building::Market),
        Some(0)
    );

    let exhausted = fixture(false, 1, true, 5, 1);
    assert!(!offered(&exhausted, target(), "Market"));
    rejected(
        &exhausted,
        target(),
        market.clone(),
        1,
        "Structure is not available",
    );
    // Other building types have independent inventories, even though all
    // five of our Markets are already on the board.
    let mut other_type = exhausted.clone();
    other_type.player_mut(1).cities[0].pieces.temple = Some(1);
    assert!(
        cost(
            &other_type,
            target(),
            Structure::Building(Building::Temple),
            1
        )
        .is_ok()
    );
    assert!(offered(&other_type, target(), "Temple"));
    let mut second = fixture(false, 1, true, 0, 1);
    second.player_mut(1).cities[0].pieces.temple = Some(1);
    let used = execute_action(
        second,
        attempt(target(), Structure::Building(Building::Temple)),
        0,
    );
    assert!(used.successful_cultural_influence);
    rejected(
        &used,
        target(),
        Structure::Building(Building::Market),
        1,
        "Cultural influence already used",
    );

    let mut destroyed = fixture(false, 1, true, 4, 1);
    destroyed
        .player_mut(0)
        .destroyed_structures
        .add_building(Building::Market);
    assert_eq!(
        destroyed.player(0).building_piece_limit(Building::Market),
        4
    );
    assert!(!offered(&destroyed, target(), "Market"));
    rejected(
        &destroyed,
        target(),
        market,
        1,
        "Structure is not available",
    );
}

#[test]
fn missing_building_and_city_return_errors_without_panicking() {
    let game = fixture(false, 1, false, 0, 1);
    rejected(
        &game,
        target(),
        Structure::Building(Building::Market),
        1,
        "Target building does not exist",
    );
    let missing = Position::from_offset("D6");
    rejected(
        &game,
        missing,
        Structure::CityCenter,
        1,
        "Target city does not exist",
    );
    rejected(
        &game,
        missing,
        Structure::Building(Building::Market),
        1,
        "Target city does not exist",
    );
    assert!(!offered(&game, target(), "Market"));
    rejected(
        &game,
        source(),
        Structure::CityCenter,
        0,
        "Target is already owned",
    );
    rejected(
        &game,
        target(),
        Structure::Wonder(Wonder::Colosseum),
        1,
        "Wonder can't be influenced",
    );
}

#[test]
fn druidic_marks_with_no_city_centers_but_not_free_buildings() {
    let mut game = fixture(true, 2, false, 0, 7);
    // Priesthood grants the actual Celts Druidic advance on load.
    assert!(!game.player(0).is_city_available());
    assert!(cost(&game, target(), Structure::CityCenter, 2).is_ok());
    assert!(offered(&game, target(), "City center"));
    let marked = execute_action(game.clone(), attempt(target(), Structure::CityCenter), 0);
    assert_eq!(marked.get_any_city(target()).player_index, 2);
    assert_eq!(marked.get_any_city(target()).influence_marker, Some(0));
    assert_eq!(marked.player(0).cities.len(), 7);

    // A Market in that same *unmarked* Barbarian city is not a Druidic
    // marker. Five Markets belonging to us, including remote enemy cities,
    // exhaust our supply even though the target's Market belongs to Barbarians.
    game.player_mut(2).cities[0].pieces.market = Some(2);
    game.player_mut(0).cities[0].pieces.market = Some(0);
    for i in 1..5 {
        let pos = Position::from_offset(&format!("E{i}"));
        game.player_mut(1)
            .cities
            .push(server::city::City::new(1, pos));
        game.player_mut(1).cities.last_mut().unwrap().pieces.market = Some(0);
        game.map.tiles.insert(pos, Terrain::Fertile);
    }
    assert!(!offered(&game, target(), "Market"));
    rejected(
        &game,
        target(),
        Structure::Building(Building::Market),
        2,
        "Structure is not available",
    );
}

#[test]
fn druidic_takeover_requires_a_spare_center_then_takes_city_instead_of_marking() {
    let full = fixture(true, 2, false, 0, 7);
    // A normal Druidic marker would be legal here, but a takeover is not.
    assert!(
        PlayingActionType::ActionCard(15)
            .is_available(&full, 0)
            .is_err(),
        "the card cannot promise a takeover without a city center"
    );
    let spare = fixture(true, 2, false, 0, 6);
    let pending = execute_action(spare, Action::Playing(PlayingAction::ActionCard(15)), 0);
    let mut forced = pending.clone();
    forced
        .player_mut(0)
        .cities
        .push(server::city::City::new(0, Position::from_offset("F6")));
    rejected(
        &forced,
        target(),
        Structure::CityCenter,
        2,
        "Structure is not available",
    );
    assert!(cost(&pending, target(), Structure::CityCenter, 2).is_ok());
    let taken = execute_action(pending, attempt(target(), Structure::CityCenter), 0);
    assert_eq!(taken.get_any_city(target()).player_index, 0);
    assert_eq!(taken.player(0).cities.len(), 7);
    assert_eq!(taken.get_any_city(target()).influence_marker, None);
}

fn reload(value: Value, context: GameContext) -> Game {
    let data: GameData = serde_json::from_value(value).unwrap();
    let cache = Cache::new(&data.options);
    Game::from_data(data, cache, context)
}

fn with_boundary(game: Game, boundary: Option<usize>, context: GameContext) -> Game {
    let mut value = serde_json::to_value(game.cloned_data()).unwrap();
    match boundary {
        Some(at) => value["cultural_influence_validation_from"] = json!(at),
        None => {
            value
                .as_object_mut()
                .unwrap()
                .remove("cultural_influence_validation_from");
        }
    }
    reload(value, context)
}

#[test]
fn recorded_influence_keeps_historical_supply_and_missing_building_rules() {
    // These are pre-boundary historical actions, not legal new live actions.
    let replay = with_boundary(
        fixture(false, 1, false, 0, 1),
        Some(usize::MAX),
        GameContext::Replay,
    );
    assert!(cost(&replay, target(), Structure::Building(Building::Market), 1).is_ok());
    let result = execute_action(
        replay,
        attempt(target(), Structure::Building(Building::Market)),
        0,
    );
    assert_eq!(
        result
            .get_any_city(target())
            .pieces
            .building_owner(Building::Market),
        Some(0)
    );

    let replay = with_boundary(
        fixture(true, 2, false, 0, 7),
        Some(usize::MAX),
        GameContext::Replay,
    );
    // Historically the Druidic exemption allowed Cultural Takeover to take an
    // eighth city. Retained recorded actions must continue to resolve as saved.
    let pending = execute_action(replay, Action::Playing(PlayingAction::ActionCard(15)), 0);
    assert!(cost(&pending, target(), Structure::CityCenter, 2).is_ok());
    let result = execute_action(pending, attempt(target(), Structure::CityCenter), 0);
    assert_eq!(result.player(0).cities.len(), 8);
    assert_eq!(result.get_any_city(target()).player_index, 0);
}

#[test]
fn pending_old_influence_payment_survives_reload_without_revalidation() {
    let mut old = with_boundary(
        fixture(false, 1, false, 0, 1),
        Some(usize::MAX),
        GameContext::Replay,
    );
    old.dice_roll_outcomes = vec![0]; // Roll 1: a range-free optional roll boost of 4.
    let pending = execute_action(
        old,
        attempt(target(), Structure::Building(Building::Market)),
        0,
    );
    assert!(pending.current_event_handler().is_some());
    let mut saved = serde_json::to_value(pending.cloned_data()).unwrap();
    assert_eq!(
        saved["cultural_influence_validation_from"],
        json!(usize::MAX)
    );
    // A resumed live branch must finish its already-accepted attempt, without
    // rechecking the target at response time under the new rule.
    saved["historical_actions"] = json!(false);
    let resumed = reload(saved, GameContext::Play);
    let result = execute_action(
        resumed,
        Action::Response(EventResponse::Payment(vec![ResourcePile::culture_tokens(
            4,
        )])),
        0,
    );
    assert_eq!(
        result
            .get_any_city(target())
            .pieces
            .building_owner(Building::Market),
        Some(0)
    );
    assert!(result.current_event_handler().is_none());
}

#[test]
fn old_or_future_boundary_on_live_load_still_validates_new_actions() {
    for boundary in [None, Some(usize::MAX)] {
        let live = with_boundary(fixture(false, 1, false, 0, 1), boundary, GameContext::Play);
        rejected(
            &live,
            target(),
            Structure::Building(Building::Market),
            1,
            "Target building does not exist",
        );
        let full = with_boundary(fixture(true, 2, false, 0, 7), boundary, GameContext::Play);
        assert!(
            PlayingActionType::ActionCard(15)
                .is_available(&full, 0)
                .is_err()
        );
    }
}

#[test]
fn boundary_survives_json_and_undo_redo() {
    let game = fixture(false, 2, false, 0, 1);
    let before = serde_json::to_value(game.cloned_data()).unwrap();
    assert_eq!(before["cultural_influence_validation_from"], json!(0));
    let reloaded = reload(before, GameContext::Play);
    assert_eq!(reloaded.cultural_influence_validation_from, Some(0));
    let done = execute_action(reloaded, Action::Playing(PlayingAction::ActionCard(15)), 0);
    let undone = execute_action(done, Action::Undo, 0);
    assert_eq!(undone.cultural_influence_validation_from, Some(0));
    let redone = execute_action(undone, Action::Redo, 0);
    assert_eq!(redone.cultural_influence_validation_from, Some(0));
    assert!(redone.player(0).action_cards.is_empty());
}
