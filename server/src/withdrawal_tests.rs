use crate::content::effects::PermanentEffect;
use crate::game::{Game, GameContext, GameState};
use crate::game_setup::{GameSetupBuilder, setup_game};
use crate::resource_pile::ResourcePile;
use serde_json::json;

fn reload(game: &Game) -> Game {
    let data = serde_json::from_str(&serde_json::to_string(&game.cloned_data()).unwrap()).unwrap();
    Game::from_data(data, game.cache.clone(), GameContext::Play)
}

fn banking() -> Game {
    let mut game = setup_game(
        &GameSetupBuilder::new(4)
            .seed("withdraw-banking".into())
            .assigned_civilizations(vec![
                "Greece".into(),
                "China".into(),
                "Persia".into(),
                "Rome".into(),
            ])
            .build(),
    );
    for player in &mut game.players {
        player.objective_cards.clear();
    }
    game.starting_player_index = 0;
    game.current_player_index = 2;
    game.age = 4;
    game.round = 2;
    game.player_mut(2)
        .advances
        .insert(crate::advance::Advance::Currency);
    game.player_mut(2).resources = ResourcePile::gold(1);
    game = reload(&game);
    game.start_turn();
    assert_eq!(game.events.len(), 1);
    assert_eq!(game.active_player(), 2);
    // A real successor turn-start effect proves that start_turn is not skipped
    // or duplicated (including after serialization and a repeated notification).
    game.permanent_effects
        .push(PermanentEffect::AssassinationLoseAction(3));
    game
}

fn snapshot(game: &Game) -> String {
    serde_json::to_string(&game.cloned_data()).unwrap()
}

#[test]
fn withdrawal_banking_starts_successor_once_and_preserves_seats() {
    let mut game = banking();
    let seats = game.players.len();
    game.player_mut(2)
        .event_info
        .insert("personal".into(), "stale".into());
    let resources = game.player(2).resources.clone();
    game.drop_player(2);
    assert_eq!(game.player(2).resources, resources + ResourcePile::gold(1));
    assert!(game.player(2).event_info.is_empty());
    assert!(game.events.is_empty());
    assert_eq!(game.current_player_index, 3);
    assert_eq!(game.actions_left, 2);
    assert_eq!(game.round, 2);
    assert_eq!(game.players.len(), seats);
    let saved = snapshot(&game);
    game.drop_player(2);
    assert_eq!(snapshot(&game), saved);
    game = reload(&game);
    assert_eq!(snapshot(&game), saved);
    game.next_turn();
    assert_eq!(game.current_player_index, 0);
    assert_eq!(game.round, 3);
}

#[test]
fn withdrawal_banking_legacy_advanced_pointer_recovers_once() {
    let mut old = banking();
    old.dropped_players.push(2);
    old.current_player_index = 3;
    let mut game = reload(&old);
    assert_eq!(game.current_player_index, 3);
    assert!(game.events.is_empty());
    assert_eq!(game.actions_left, 2);
    assert_eq!(game.player(2).resources, ResourcePile::gold(2));
    let saved = snapshot(&game);
    assert_eq!(snapshot(&reload(&game)), saved);
    game.drop_player(2);
    assert_eq!(snapshot(&game), saved);
    assert_eq!(snapshot(&reload(&old)), saved);
}

#[test]
fn withdrawal_opponent_leaves_current_banking_intact() {
    let mut game = banking();
    let events = game.events.clone();
    game.drop_player(1);
    assert_eq!(game.events, events);
    assert_eq!(game.active_player(), 2);
    assert_eq!(game.current_player_index, 2);
}

#[test]
fn withdrawal_banking_round_boundary_and_first_seat() {
    for first in [2, 3] {
        let mut game = banking();
        game.starting_player_index = first;
        game.drop_player(2);
        assert_eq!(game.current_player_index, 3);
        assert_eq!(game.starting_player_index, 3);
        assert_eq!(game.round, if first == 2 { 2 } else { 3 });
        assert_eq!(game.actions_left, 2);
        assert!(game.events.is_empty());
    }
}

#[test]
fn withdrawal_invalid_handler_fails_without_discarding_state() {
    let mut game = banking();
    game.events.last_mut().unwrap().player.handler = None;
    let before = snapshot(&game);
    assert!(crate::withdrawal::response(&game).is_err());
    assert_eq!(snapshot(&game), before);
}

#[test]
fn withdrawal_last_survivor_still_finishes_pending_banking() {
    let mut game = banking();
    game.drop_player(0);
    game.drop_player(1);
    game.drop_player(2);
    assert!(matches!(game.state, GameState::Finished));
    assert!(game.events.is_empty());
    assert_eq!(game.current_player_index, 3);
}

#[test]
fn withdrawal_legacy_does_not_restart_an_already_started_successor() {
    let mut old = banking();
    old.dropped_players.push(2);
    old.current_player_index = 3;
    crate::log::add_turn_log(&mut old, crate::log::TurnType::Player(3));
    let restored = reload(&old);
    assert_eq!(restored.events, old.events);
    assert_eq!(snapshot(&restored), snapshot(&old));
}

#[test]
fn withdrawal_replay_records_age_one_cancellation_boundary() {
    for offset in [0, 1] {
        replay_withdrawal(offset);
    }
}

fn replay_withdrawal(offset: usize) {
    let mut game = setup_game(
        &GameSetupBuilder::new(4)
            .seed("withdraw-replay".into())
            .assigned_civilizations(vec![
                "Greece".into(),
                "China".into(),
                "Persia".into(),
                "Rome".into(),
            ])
            .build(),
    );
    let dropped = (game.current_player_index + offset) % 4;
    game.drop_player(dropped);
    assert!(game.cancelled);
    assert_eq!(game.state, GameState::Finished);
    let replay_data =
        serde_json::from_value(serde_json::to_value(game.cloned_data()).unwrap()).unwrap();
    let replayed = crate::replay::replay(replay_data, None).unwrap();
    assert!(replayed.cancelled);
    assert_eq!(replayed.state, GameState::Finished);
    assert_eq!(replayed.dropped_players, game.dropped_players);
    assert_eq!(replayed.withdrawals, game.withdrawals);
    assert_eq!(replayed.rng.seed, game.rng.seed);
}

fn age_one_game() -> Game {
    setup_game(
        &GameSetupBuilder::new(4)
            .seed("withdraw-age-one-cancellation".into())
            .assigned_civilizations(vec![
                "Greece".into(),
                "China".into(),
                "Persia".into(),
                "Rome".into(),
            ])
            .build(),
    )
}

#[test]
fn age_one_drop_cancels_without_a_winner_and_preserves_the_board() {
    let mut game = age_one_game();
    assert_eq!(game.age, 1);
    assert!(!game.cancelled);
    let pieces = |game: &Game| {
        let data = serde_json::to_value(game.cloned_data()).unwrap();
        data["players"]
            .as_array()
            .unwrap()
            .iter()
            .map(|player| json!({"units": player["units"], "cities": player["cities"]}))
            .collect::<Vec<_>>()
    };
    let pieces_before = pieces(&game);
    let dropped = game.active_player();
    let cursor = crate::game_api::log_length(&game);
    game.drop_player(dropped);

    assert!(game.cancelled);
    assert!(crate::game_api::cancelled(&game));
    assert!(crate::game_api::ended(&game));
    assert_eq!(game.dropped_players, vec![dropped]);
    assert_eq!(game.withdrawals, vec![(cursor, dropped)]);
    assert_eq!(game.state, GameState::Finished);
    assert!(game.events.is_empty());
    assert_eq!(pieces(&game), pieces_before);
    assert!(
        !game
            .messages
            .iter()
            .any(|message| format!("{message:?}").contains("wins"))
    );
    assert!(crate::achievements::achievements(&game).is_empty());

    let saved = snapshot(&game);
    game.drop_player((dropped + 1) % 4);
    assert_eq!(
        snapshot(&game),
        saved,
        "repeat drops are idempotent after cancellation"
    );
    assert_eq!(snapshot(&reload(&game)), saved);
}

#[test]
fn age_one_drop_upgrades_a_legacy_dropped_seat() {
    let mut legacy = age_one_game();
    let dropped = legacy.active_player();
    legacy.dropped_players.push(dropped);
    legacy.drop_player(dropped);
    assert!(legacy.cancelled);
    assert_eq!(legacy.dropped_players, vec![dropped]);
    assert!(legacy.withdrawals.is_empty());
    assert_eq!(legacy.state, GameState::Finished);
    let replay_data =
        serde_json::from_value(serde_json::to_value(legacy.cloned_data()).unwrap()).unwrap();
    let replayed = crate::replay::replay(replay_data, None).unwrap();
    assert!(replayed.cancelled);
    assert!(crate::game_api::ended(&replayed));
    assert_eq!(replayed.state, GameState::Finished);
    assert!(crate::achievements::achievements(&replayed).is_empty());
}

#[test]
fn age_one_cancellation_replays_only_at_its_recorded_boundary() {
    let mut game = age_one_game();
    let actor = game.active_player();
    game = crate::board_history::execute(
        game,
        crate::action::Action::Playing(crate::playing_actions::PlayingAction::EndTurn),
        actor,
    )
    .unwrap();
    let before_drop = crate::game_api::log_length(&game);
    let dropped = game.active_player();
    game.drop_player(dropped);
    let raw = serde_json::to_value(game.cloned_data()).unwrap();

    let replay =
        |to| crate::replay::replay(serde_json::from_value(raw.clone()).unwrap(), Some(to)).unwrap();
    let before = replay(before_drop - 1);
    assert!(!before.cancelled);
    assert!(!before.dropped_players.contains(&dropped));
    assert_ne!(before.state, GameState::Finished);

    let at = replay(before_drop);
    assert!(at.cancelled);
    assert!(at.dropped_players.contains(&dropped));
    assert_eq!(at.state, GameState::Finished);
    assert!(at.events.is_empty());
    assert!(crate::achievements::achievements(&at).is_empty());

    let history: crate::replay::ReplayGameData = serde_json::from_value(raw.clone()).unwrap();
    let replay_json = serde_json::to_value(&history).unwrap();
    assert_eq!(replay_json["cancelled"], true);
    let full = crate::replay::replay(serde_json::from_value(raw).unwrap(), None).unwrap();
    assert!(full.cancelled);
    assert_eq!(full.state, GameState::Finished);
}

fn assert_early_cancellation(game: &Game, dropped: usize, cursor: usize) {
    assert_eq!(game.age, 0);
    assert!(game.cancelled);
    assert!(crate::game_api::cancelled(game));
    assert!(crate::game_api::ended(game));
    assert_eq!(game.state, GameState::Finished);
    assert_eq!(game.dropped_players, vec![dropped]);
    assert_eq!(game.withdrawals, vec![(cursor, dropped)]);
    assert!(game.civilization_draft.is_none());
    assert!(game.events.is_empty());
    assert!(crate::achievements::achievements(game).is_empty());
    assert!(!crate::analysis::can_create(game));
    assert!(crate::analysis::create(game.clone(), Some(0), "cancelled-setup").is_err());
    assert!(
        !game
            .messages
            .iter()
            .any(|message| format!("{message:?}").contains("wins"))
    );
}

#[test]
fn setup_draft_drop_cancels_without_advancing_setup_or_rng() {
    for locked in [false, true] {
        let mut game = crate::game_api::init(
            4,
            "setup-draft-cancellation".into(),
            crate::game::GameOptions {
                civilization: crate::game::CivSetupOption::DraftThree,
                ..crate::game::GameOptions::default()
            },
        );
        assert_eq!(game.age, 0);
        assert!(game.civilization_draft.is_some());
        if locked {
            let choice = game.civilization_draft.as_ref().unwrap().offers[0][0].clone();
            game = crate::action::try_execute_action(
                game,
                crate::action::Action::ChooseCivilization(choice),
                0,
            )
            .unwrap();
        }
        let before = serde_json::to_value(game.cloned_data()).unwrap();
        let rng = game.rng.seed;
        let cursor = crate::game_api::log_length(&game);
        assert_eq!(cursor, 0);
        game.drop_player(1);
        assert_early_cancellation(&game, 1, cursor);

        let after = serde_json::to_value(game.cloned_data()).unwrap();
        for key in ["players", "map", "rng", "age", "round", "log", "log_index"] {
            assert_eq!(after[key], before[key], "setup changed at {key}");
        }
        assert_eq!(game.rng.seed, rng);
        assert_ne!(before, after);

        let saved = snapshot(&game);
        game.drop_player(1);
        game.drop_player(2);
        assert_eq!(snapshot(&game), saved, "repeat drops are idempotent");
        assert_eq!(snapshot(&reload(&game)), saved);

        let replayed = crate::replay::replay(
            serde_json::from_value(serde_json::to_value(game.cloned_data()).unwrap()).unwrap(),
            None,
        )
        .unwrap();
        assert_early_cancellation(&replayed, 1, cursor);
        let mut expected = after;
        expected["messages"] = json!([]);
        assert_eq!(
            serde_json::to_value(replayed.cloned_data()).unwrap(),
            expected,
            "replay differs only by its intentional message cleanup"
        );
        let at = crate::replay::replay(
            serde_json::from_value(serde_json::to_value(game.cloned_data()).unwrap()).unwrap(),
            Some(0),
        )
        .unwrap();
        assert_early_cancellation(&at, 1, cursor);

        let mut legacy = serde_json::to_value(game.cloned_data()).unwrap();
        legacy.as_object_mut().unwrap().remove("cancelled");
        assert!(
            crate::replay::replay(serde_json::from_value(legacy).unwrap(), None).is_err(),
            "legacy empty draft history keeps its historical rejection"
        );
    }
}

#[test]
fn sequential_setup_drop_cancels_only_at_its_replay_boundary() {
    for chosen in [false, true] {
        sequential_setup_drop(chosen);
    }
}

fn sequential_setup_drop(chosen: bool) {
    let mut game = crate::game_api::init(
        3,
        "sequential-setup-cancellation".into(),
        crate::game::GameOptions {
            civilization: crate::game::CivSetupOption::ChooseCivilization,
            ..crate::game::GameOptions::default()
        },
    );
    assert_eq!(game.age, 0);
    assert_eq!(game.state, GameState::ChooseCivilization);
    if chosen {
        let actor = game.active_player();
        game = crate::board_history::execute(
            game,
            crate::action::Action::ChooseCivilization("Rome".into()),
            actor,
        )
        .unwrap();
    }
    let dropped = game.active_player();
    let cursor = crate::game_api::log_length(&game);
    assert!(cursor > 0);
    assert_eq!(cursor > 3, chosen);
    let before = snapshot(&game);
    game.drop_player(dropped);
    assert!(game.cancelled);
    assert!(crate::game_api::ended(&game));
    assert_eq!(game.state, GameState::Finished);
    assert_eq!(game.dropped_players, vec![dropped]);
    assert_eq!(game.withdrawals, vec![(cursor, dropped)]);
    assert!(crate::achievements::achievements(&game).is_empty());
    assert!(crate::analysis::create(game.clone(), Some(0), "cancelled-setup").is_err());
    assert_ne!(snapshot(&game), before);

    let raw = serde_json::to_value(game.cloned_data()).unwrap();
    let replay =
        |to| crate::replay::replay(serde_json::from_value(raw.clone()).unwrap(), Some(to)).unwrap();
    if chosen {
        let earlier = replay(cursor - 1);
        assert_eq!(earlier.age, 0);
        assert!(!earlier.cancelled);
        assert!(!earlier.dropped_players.contains(&dropped));
        assert_ne!(earlier.state, GameState::Finished);
    }
    let at = replay(cursor);
    assert!(at.cancelled);
    assert!(at.dropped_players.contains(&dropped));
    assert_eq!(at.state, GameState::Finished);
    assert!(crate::achievements::achievements(&at).is_empty());
    let full = crate::replay::replay(serde_json::from_value(raw).unwrap(), None).unwrap();
    assert!(full.cancelled);
    assert_eq!(full.state, GameState::Finished);
    assert_eq!(full.dropped_players, vec![dropped]);
    assert_eq!(full.withdrawals, vec![(cursor, dropped)]);

    let saved = snapshot(&game);
    game.drop_player((dropped + 1) % 3);
    assert_eq!(snapshot(&game), saved);
}
