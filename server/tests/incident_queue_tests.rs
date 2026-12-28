use server::action::Action;
use server::action_queue;
use server::advance::Advance;
use server::board_history;
use server::cache::Cache;
use server::content::persistent_events::{EventResponse, PersistentEventRequest};
use server::early_choices;
use server::game::{CivSetupOption, Game, GameContext, GameOptions};
use server::game_data::GameData;
use server::game_setup::GameSetupBuilder;
use server::map::Terrain;
use server::playing_actions::PlayingAction;
use server::resource_pile::ResourcePile;
use server::unit::{Unit, UnitType};

fn trigger_incident(mut game: Game, incident_id: u8) -> Game {
    let seat = game.active_player();
    game.incidents_left.retain(|&id| id != incident_id);
    game.incidents_left.insert(0, incident_id);
    game.player_mut(seat).incident_tokens = 1;
    game.player_mut(seat).resources += ResourcePile::food(2);
    board_history::execute(
        game,
        Action::Playing(PlayingAction::Advance(server::advance::AdvanceAction::new(
            Advance::Storage,
            ResourcePile::food(2),
        ))),
        seat,
    )
    .expect("trigger incident via Storage")
}

fn three_player_game(seed: &str) -> Game {
    server::game_setup::setup_game(
        &GameSetupBuilder::new(3)
            .seed(seed.to_string())
            .options(GameOptions {
                civilization: CivSetupOption::Random,
                ..GameOptions::default()
            })
            .build(),
    )
}

#[test]
fn waiting_player_queues_epidemics_unit_loss_and_auto_resolves_with_replay() {
    let mut game = three_player_game("queue-epidemics-3p");
    // Give every player 2+ units so Epidemics (id 2) requires each player to lose a unit.
    for seat in 0..3 {
        let cap = game.player(seat).cities[0].position;
        let next_id = game.player(seat).next_unit_id;
        game.player_mut(seat)
            .units
            .push(Unit::new(seat, cap, UnitType::Infantry, next_id));
        game.player_mut(seat).next_unit_id += 1;
        let next_id2 = game.player(seat).next_unit_id;
        game.player_mut(seat)
            .units
            .push(Unit::new(seat, cap, UnitType::Infantry, next_id2));
        game.player_mut(seat).next_unit_id += 1;
    }

    let owner = game.active_player();
    let order = game.human_players_sorted(owner);
    let p1 = order[1];
    let p2 = order[2];

    let mut game = trigger_incident(game, 2);
    assert_eq!(game.active_player(), owner);

    // Owner answers their own Epidemic loss first.
    let owner_unit = match &game.current_event_handler().unwrap().request {
        PersistentEventRequest::SelectUnits(r) => r.request.choices[0],
        other => panic!("expected owner SelectUnits, got {other:?}"),
    };
    game = board_history::execute(
        game,
        Action::Response(EventResponse::SelectUnits(vec![owner_unit])),
        owner,
    )
    .unwrap();
    assert_eq!(game.active_player(), p1);

    // Waiting player `p2` (on the far side of the map!) can now pre-queue their Epidemic unit loss!
    let p2_offers = early_choices::offers(&game, p2);
    assert_eq!(
        p2_offers.len(),
        1,
        "expected 1 Epidemic pre-choice offer for p2"
    );
    assert!(p2_offers[0].key.contains("/inc:"));
    let p2_chosen = p2_offers[0].options[0].response.clone();
    let EventResponse::SelectUnits(ref chosen_ids) = p2_chosen else {
        panic!("expected SelectUnits response");
    };
    let sacrificed_id = chosen_ids[0];

    // Save p2's private pre-choice (metadata-only live update; game stays on p1).
    game = board_history::execute(
        game,
        Action::QueueChoice {
            key: p2_offers[0].key.clone(),
            response: Some(p2_chosen.clone()),
        },
        p2,
    )
    .unwrap();
    assert_eq!(game.active_player(), p1);
    assert!(game.early_choice_update);

    // Verify privacy: other seats never see p2's queued Epidemic choice after strip_secret!
    let p1_view = server::game_api::strip_secret(game.clone(), Some(p1));
    assert!(
        p1_view.early_choices.is_empty(),
        "p1 must not see p2's private queued Epidemic choice"
    );
    let p2_view = server::game_api::strip_secret(game.clone(), Some(p2));
    assert_eq!(p2_view.early_choices.len(), 1);

    // Verify JSON save/reload preserves p2's queued Epidemic choice!
    let raw = serde_json::to_string(&game.data()).unwrap();
    let reloaded_data: GameData = serde_json::from_str(&raw).unwrap();
    let cache = Cache::new(&reloaded_data.options);
    let game = Game::from_data(reloaded_data, cache, GameContext::Play);
    assert_eq!(game.early_choices.len(), 1);

    // Now p1 resolves their Epidemic loss -> p2's queued choice auto-executes in settle
    // and control returns immediately to `owner`!
    let p1_unit = match &game.current_event_handler().unwrap().request {
        PersistentEventRequest::SelectUnits(r) => r.request.choices[0],
        other => panic!("expected p1 SelectUnits, got {other:?}"),
    };
    let game = board_history::execute(
        game,
        Action::Response(EventResponse::SelectUnits(vec![p1_unit])),
        p1,
    )
    .unwrap();

    assert!(
        game.events.is_empty(),
        "Epidemics should finish immediately once p1 responds because p2 pre-queued"
    );
    assert_eq!(game.active_player(), owner);
    assert!(
        game.player(p2).try_get_unit(sacrificed_id).is_none(),
        "p2's chosen unit should have been sacrificed"
    );
}

#[test]
fn waiting_player_queues_pandemics_resource_or_card_loss_and_auto_resolves() {
    let mut game = three_player_game("queue-pandemics-3p");
    // Give each player 2 cities (floor(2/2) = 1 loss!) and 2 wood + 0 extra units on cities
    // so Pandemics (id 49) asks each player for unit/card/resource loss.
    for seat in 0..3 {
        let cap = game.player(seat).cities[0].position;
        let second = cap.neighbors()[0];
        game.map.tiles.insert(second, Terrain::Fertile);
        game.player_mut(seat)
            .cities
            .push(server::city::City::new(seat, second));
        game.player_mut(seat).units.clear();
        game.player_mut(seat).action_cards.clear();
        game.player_mut(seat).objective_cards.clear();
        game.player_mut(seat).resources = ResourcePile::wood(2) + ResourcePile::gold(1);
    }

    let owner = game.active_player();
    let order = game.human_players_sorted(owner);
    let p1 = order[1];
    let p2 = order[2];

    let mut game = trigger_incident(game, 49);
    // Owner pays 1 wood for Pandemics.
    game = board_history::execute(
        game,
        Action::Response(EventResponse::Payment(vec![ResourcePile::wood(1)])),
        owner,
    )
    .unwrap();
    assert_eq!(game.active_player(), p1);

    // Waiting player `p2` can immediately pre-queue their Pandemics resource payment!
    let p2_offers = early_choices::offers(&game, p2);
    assert_eq!(p2_offers.len(), 1);
    let pay_wood = EventResponse::Payment(vec![ResourcePile::wood(1)]);
    assert!(p2_offers[0].options.iter().any(|o| o.response == pay_wood));

    game = board_history::execute(
        game,
        Action::QueueChoice {
            key: p2_offers[0].key.clone(),
            response: Some(pay_wood),
        },
        p2,
    )
    .unwrap();

    // When p1 pays 1 wood, p2's queued payment auto-executes and returns straight to owner!
    game = board_history::execute(
        game,
        Action::Response(EventResponse::Payment(vec![ResourcePile::wood(1)])),
        p1,
    )
    .unwrap();
    assert!(game.events.is_empty());
    assert_eq!(game.active_player(), owner);
    assert_eq!(game.player(p2).resources.wood, 1);
    assert_eq!(game.player(p2).resources.gold, 1);
}

#[test]
fn pestilence_multi_step_chaining_prunes_mood_step_when_switching_to_myths() {
    let mut game = three_player_game("queue-pestilence-chain");
    // Give all 3 players 2 Happy cities + Myths + 1 Culture token so Pestilence (id 1)
    // offers Myths payment (priority 10) -> then mood-loss city (priority 9) if skipped.
    for seat in 0..3 {
        let cap = game.player(seat).cities[0].position;
        let second = cap.neighbors()[0];
        game.map.tiles.insert(second, Terrain::Fertile);
        game.player_mut(seat)
            .cities
            .push(server::city::City::new(seat, second));
        game.player_mut(seat).advances.insert(Advance::Myths);
        game.player_mut(seat).resources = ResourcePile::mood_tokens(1);
    }

    let owner = game.active_player();
    let order = game.human_players_sorted(owner);
    let p1 = order[1];
    let p2 = order[2];

    let mut game = trigger_incident(game, 1);
    assert_eq!(game.active_player(), owner);
    // Owner pays Myths (1 mood token) to finish their turn of Pestilence.
    game = board_history::execute(
        game,
        Action::Response(EventResponse::Payment(vec![ResourcePile::mood_tokens(1)])),
        owner,
    )
    .unwrap();
    assert_eq!(game.active_player(), p1);

    // Waiting player `p2` sees step 1 (Myths payment).
    let step1_offers = early_choices::offers(&game, p2);
    assert_eq!(step1_offers.len(), 1);
    let myths_key = step1_offers[0].key.clone();
    let skip_myths = EventResponse::Payment(vec![ResourcePile::empty()]);
    let pay_myths = EventResponse::Payment(vec![ResourcePile::mood_tokens(1)]);

    // Queue "Skip" Myths -> step 2 (mood-loss city!) automatically chains in `offers`!
    game = board_history::execute(
        game,
        Action::QueueChoice {
            key: myths_key.clone(),
            response: Some(skip_myths),
        },
        p2,
    )
    .unwrap();
    let chained = early_choices::offers(&game, p2);
    assert_eq!(
        chained.len(),
        2,
        "skipping Myths should chain step 2 (SelectPositions mood-loss city) for p2"
    );
    let mood_key = chained[1].key.clone();
    let mood_choice = chained[1].options[0].response.clone();

    // Queue step 2 as well!
    game = board_history::execute(
        game,
        Action::QueueChoice {
            key: mood_key.clone(),
            response: Some(mood_choice),
        },
        p2,
    )
    .unwrap();
    assert_eq!(game.early_choices.len(), 2);

    // Changing step 1 to "Pay Myths" automatically prunes the now-irrelevant step 2!
    game = board_history::execute(
        game,
        Action::QueueChoice {
            key: myths_key,
            response: Some(pay_myths),
        },
        p2,
    )
    .unwrap();
    assert_eq!(
        game.early_choices.len(),
        1,
        "switching to Pay Myths should prune dependent mood-loss choice"
    );

    // When p1 pays Myths, p2's queued Pay Myths auto-executes and returns to `owner`!
    game = board_history::execute(
        game,
        Action::Response(EventResponse::Payment(vec![ResourcePile::mood_tokens(1)])),
        p1,
    )
    .unwrap();
    assert!(game.events.is_empty());
    assert_eq!(game.active_player(), owner);
    assert_eq!(game.player(p2).resources.mood_tokens, 0);
}

#[test]
fn stale_queued_incident_choice_is_discarded_safely_and_trade_incidents_open_action_queue() {
    // Load the real Pestilence off-turn fixture and verify stale queued payment falls back safely.
    let data: GameData = serde_json::from_str(include_str!(
        "test_games/incidents/famine/pestilence.outcome2.json"
    ))
    .unwrap();
    let cache = Cache::new(&data.options);
    let mut game = Game::from_data(data, cache, GameContext::Play);
    assert_eq!(game.active_player(), 1);
    assert!(action_queue::offer(&game, 0).is_some());

    // Simulate a stale saved choice for player 1 paying 5 gold they don't own.
    game.early_choices.push(early_choices::SavedChoice {
        player: 1,
        key: format!("{}:{}:0:person:1:0/inc:10", game.age, game.round),
        response: EventResponse::Payment(vec![ResourcePile::gold(5)]),
    });
    assert!(
        early_choices::take_ready(&mut game).is_none(),
        "unaffordable stale saved choice must be discarded cleanly"
    );
    assert!(
        game.early_choices.is_empty(),
        "discarded stale choice must be removed"
    );
}
