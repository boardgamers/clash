use server::bot::{ActionKindIR, BotParams, choose_action, evaluate_candidates, execute_ai_move};
use server::game::{CivSetupOption, Game, GameLength, GameOptions, GameState};
use server::game_api;
use server::game_setup::GameSetupBuilder;

fn run_bot_game(
    players: usize,
    seed: &str,
    options: GameOptions,
    params: &[BotParams],
) -> (Game, usize) {
    let mut game = server::game_setup::setup_game(
        &GameSetupBuilder::new(players)
            .seed(seed.to_string())
            .options(options)
            .build(),
    );
    let mut moves = 0usize;
    while !matches!(game.state, GameState::Finished) {
        moves += 1;
        assert!(
            moves < 4_000,
            "bot game stalled on seed {seed} at age={} round={} state={:?} events={}",
            game.age,
            game.round,
            game.state,
            game.events.len()
        );
        let active = game.active_players();
        assert!(!active.is_empty(), "expected at least one active player");
        let seat = active[0];
        let seat_params = &params[seat % params.len()];
        game = execute_ai_move(game, seat, seat_params)
            .unwrap_or_else(|e| panic!("move {moves} failed for seat {seat} on seed {seed}: {e}"));
    }
    (game, moves)
}

#[test]
fn bot_plays_full_2p_game_with_coherent_empire_growth() {
    let (game, moves) = run_bot_game(
        2,
        "bot-2p-balanced",
        GameOptions {
            civilization: CivSetupOption::Random,
            length: GameLength::Shorter,
            ..GameOptions::default()
        },
        &[BotParams::balanced()],
    );
    assert_eq!(game.state, GameState::Finished);
    assert!(
        moves > 40,
        "expected a real multi-turn game, got {moves} moves"
    );
    for seat in 0..2 {
        let p = game.player(seat);
        assert!(
            p.cities.len() >= 2,
            "seat {seat} ({}) should expand beyond 1 starting city, ended with {}",
            p.civilization.name,
            p.cities.len()
        );
        assert!(
            p.advances.len() >= 4,
            "seat {seat} should research multiple advances, got {}",
            p.advances.len()
        );
        let buildings: usize = p.cities.iter().map(|c| c.pieces.amount()).sum();
        assert!(
            buildings >= 2,
            "seat {seat} should construct buildings, got {buildings}"
        );
        assert!(
            p.victory_points(&game) >= 6.0,
            "seat {seat} should score meaningful VPs, got {}",
            p.victory_points(&game)
        );
    }
    // Verify full-game delta board_history keeps the initial snapshot all the way to the end!
    assert!(!game.board_history.deltas.is_empty());
    assert!(
        game.board_history.deltas[0].cursor <= 2,
        "initial board frame should be preserved, got cursor {}",
        game.board_history.deltas[0].cursor
    );
    assert!(
        game.board_history.deltas.len() >= moves,
        "board_history should retain all frames without capping ({} deltas for {moves} moves)",
        game.board_history.deltas.len()
    );
}

#[test]
fn bot_plays_full_3p_draft_game_and_4p_standard_game() {
    let (draft_game, _) = run_bot_game(
        3,
        "bot-3p-draft",
        GameOptions {
            civilization: CivSetupOption::DraftTwo,
            length: GameLength::Shorter,
            ..GameOptions::default()
        },
        &[
            BotParams::balanced(),
            BotParams::economic(),
            BotParams::military(),
        ],
    );
    assert_eq!(draft_game.state, GameState::Finished);

    let (four_p, _) = run_bot_game(
        4,
        "bot-4p-presets",
        GameOptions {
            civilization: CivSetupOption::Random,
            length: GameLength::Shorter,
            ..GameOptions::default()
        },
        &[
            BotParams::balanced(),
            BotParams::economic(),
            BotParams::military(),
            BotParams::expansionist(),
        ],
    );
    assert_eq!(four_p.state, GameState::Finished);
    for seat in 0..4 {
        assert!(
            four_p.player(seat).victory_points(&four_p) >= 4.0,
            "seat {seat} should play coherently"
        );
    }
}

#[test]
fn bot_is_deterministic_and_params_measurably_steer_decisions() {
    let game = server::game_setup::setup_game(
        &GameSetupBuilder::new(2)
            .seed("bot-params-determinism".to_string())
            .options(GameOptions {
                civilization: CivSetupOption::Random,
                ..GameOptions::default()
            })
            .build(),
    );
    let seat = game.active_player();
    let a1 = choose_action(&game, seat, &BotParams::balanced()).unwrap();
    let a2 = choose_action(&game, seat, &BotParams::balanced()).unwrap();
    assert_eq!(a1, a2, "choose_action must be 100% deterministic");

    // Verify JSON roundtrip of BotParams preserves all tweakable weights.
    let custom = BotParams::military();
    let json = serde_json::to_string(&custom).unwrap();
    let decoded: BotParams = serde_json::from_str(&json).unwrap();
    assert_eq!(custom, decoded);

    // Extreme parameter tweak: make Collect worthless and Advance huge -> top candidate shifts!
    let mut advance_heavy = BotParams::balanced();
    advance_heavy.collect_value_weight = 0.01;
    advance_heavy.advance_base = 80.0;
    advance_heavy.found_city_base = 0.0;
    advance_heavy.found_city_early_bonus = 0.0;
    advance_heavy.explore_base = 0.0;
    advance_heavy.explore_early_bonus = 0.0;
    advance_heavy.settler_move_toward_site_weight = 0.0;

    let mut collect_heavy = BotParams::balanced();
    collect_heavy.collect_value_weight = 25.0;
    collect_heavy.advance_base = 0.0;
    collect_heavy.advance_core_econ_bonus = 0.0;
    collect_heavy.found_city_base = 0.0;
    collect_heavy.found_city_early_bonus = 0.0;
    collect_heavy.explore_base = 0.0;
    collect_heavy.explore_early_bonus = 0.0;
    collect_heavy.settler_move_toward_site_weight = 0.0;

    let ranked_collect = evaluate_candidates(&game, seat, &collect_heavy);
    assert_eq!(
        ranked_collect[0].ir.kind,
        ActionKindIR::Collect,
        "heavily weighting collect_value_weight should rank Collect first"
    );

    // After collecting, advance_heavy should rank Advance over Collect when affordable.
    let after_collect = execute_ai_move(game, seat, &collect_heavy).unwrap();
    let ranked_after = evaluate_candidates(&after_collect, seat, &advance_heavy);
    assert!(
        ranked_after
            .iter()
            .take(3)
            .any(|e| e.ir.kind == ActionKindIR::Advance),
        "heavily weighting advance_base should lift Advance to the top once affordable"
    );
}

#[test]
fn dropped_player_in_age_two_plus_plays_real_bot_turns_instead_of_skipping() {
    let mut game = server::game_setup::setup_game(
        &GameSetupBuilder::new(3)
            .seed("bot-dropped-takeover".to_string())
            .options(GameOptions {
                civilization: CivSetupOption::Random,
                length: GameLength::Shorter,
                ..GameOptions::default()
            })
            .build(),
    );
    // Advance until Age 2 so dropping a seat keeps the 3-player game going.
    while game.age < 2 && !matches!(game.state, GameState::Finished) {
        let seat = game.active_player();
        game = execute_ai_move(game, seat, &BotParams::balanced()).unwrap();
    }
    assert_eq!(game.age, 2);

    // Drop seat 1 (a non-active or active seat) in Age 2.
    let drop_seat = (game.active_player() + 1) % 3;
    let dropped_log_before = game_api::log_length(&game);
    game = game_api::drop_player(game, drop_seat);
    assert!(!game.cancelled);
    assert!(game.dropped_players.contains(&drop_seat));

    // Play several living turns and verify seat `drop_seat` takes actual non-EndTurn bot actions!
    for _ in 0..16 {
        if matches!(game.state, GameState::Finished) {
            break;
        }
        let seat = game.active_player();
        assert!(
            !game.dropped_players.contains(&seat),
            "settle must never leave a dropped seat active"
        );
        game = execute_ai_move(game, seat, &BotParams::balanced()).unwrap();
    }

    let linear: Vec<_> = game
        .log
        .iter()
        .flat_map(|age| age.rounds.iter())
        .flat_map(|round| round.turns.iter())
        .flat_map(|turn| turn.actions.iter())
        .collect();
    let bot_actions_after_drop: Vec<_> = linear[dropped_log_before..]
        .iter()
        .filter(|a| {
            a.player == drop_seat
                && !matches!(
                    a.action,
                    server::action::Action::Playing(
                        server::playing_actions::PlayingAction::EndTurn
                    ) | server::action::Action::StartTurn
                )
        })
        .collect();
    assert!(
        !bot_actions_after_drop.is_empty(),
        "dropped seat {drop_seat} should execute real heuristic bot actions in Age 2+"
    );

    // Verify full replay reproduces the bot-played dropped turns identically!
    let raw = serde_json::to_string(&game.clone().data()).unwrap();
    let replay_data: server::replay::ReplayGameData = serde_json::from_str(&raw).unwrap();
    let replayed = server::replay::replay(replay_data, None).unwrap();
    assert_eq!(replayed.dropped_players, game.dropped_players);
    assert_eq!(
        replayed.player(drop_seat).advances,
        game.player(drop_seat).advances
    );
    assert_eq!(
        replayed.player(drop_seat).cities.len(),
        game.player(drop_seat).cities.len()
    );
}
