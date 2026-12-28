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
    let mut total_buildings = 0usize;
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
        total_buildings += buildings;
        assert!(
            buildings >= 1,
            "seat {seat} should construct buildings, got {buildings}"
        );
        assert!(
            p.victory_points(&game) >= 6.0,
            "seat {seat} should score meaningful VPs, got {}",
            p.victory_points(&game)
        );
    }
    assert!(
        total_buildings >= 3,
        "expected combined building construction across both seats, got {total_buildings}"
    );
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

#[test]
fn bot_adapts_advances_to_civilization_specials_coastal_terrain_threats_and_tactics() {
    use server::action::Action;
    use server::advance::Advance;
    use server::bot::ir::{analyze_game, extract_ir, score_action};
    use server::city::City;
    use server::city_pieces::Building;
    use server::construct::Construct;
    use server::map::Terrain;
    use server::playing_actions::PlayingAction;
    use server::resource_pile::ResourcePile;
    use server::unit::UnitType;

    let params = BotParams::balanced();

    // 1. Civilization-specific advance pull: Vikings (ShipConstruction -> Fishing) vs Egypt (FloodPlains -> Irrigation).
    let mut game = server::game_setup::setup_game(
        &GameSetupBuilder::new(2)
            .seed("bot-civ-specials".to_string())
            .options(GameOptions {
                civilization: CivSetupOption::ChooseCivilization,
                ..GameOptions::default()
            })
            .build(),
    );
    game = server::board_history::execute(game, Action::ChooseCivilization("Vikings".into()), 0)
        .unwrap();
    game = server::board_history::execute(game, Action::ChooseCivilization("Egypt".into()), 1)
        .unwrap();

    // Make seat 0 (Vikings) capital coastal so coastal Fishing synergy fires too.
    let v_cap = game.player(0).cities[0].position;
    let water_tile = v_cap.neighbors()[0];
    game.map.tiles.insert(water_tile, Terrain::Water);
    game.player_mut(0).resources =
        ResourcePile::food(4) + ResourcePile::wood(4) + ResourcePile::ideas(4);
    game.player_mut(1).resources =
        ResourcePile::food(4) + ResourcePile::wood(4) + ResourcePile::ideas(4);

    let vikings_ctx = analyze_game(&game, 0, &params);
    assert!(vikings_ctx.civ_special_unlocks.contains(&Advance::Fishing));
    assert!(vikings_ctx.coastal_cities >= 1);

    let egypt_ctx = analyze_game(&game, 1, &params);
    assert!(egypt_ctx.civ_special_unlocks.contains(&Advance::Irrigation));
    // Players start with Farming, so check Myths (prereq of Rituals -> Embalming).
    assert!(egypt_ctx.civ_special_prereqs.contains(&Advance::Myths));

    let fishing_action = Action::Playing(PlayingAction::Advance(
        server::advance::AdvanceAction::new(Advance::Fishing, ResourcePile::food(2)),
    ));
    let irrigation_action = Action::Playing(PlayingAction::Advance(
        server::advance::AdvanceAction::new(Advance::Irrigation, ResourcePile::food(2)),
    ));
    let vikings_fishing = score_action(
        &extract_ir(&game, 0, &fishing_action, &vikings_ctx, &params),
        &vikings_ctx,
        &params,
    );
    let egypt_fishing = score_action(
        &extract_ir(&game, 1, &fishing_action, &egypt_ctx, &params),
        &egypt_ctx,
        &params,
    );
    assert!(
        vikings_fishing > egypt_fishing + 5.0,
        "Vikings (coastal + ShipConstruction) should value Fishing far above Egypt ({vikings_fishing} vs {egypt_fishing})"
    );

    let egypt_irrigation = score_action(
        &extract_ir(&game, 1, &irrigation_action, &egypt_ctx, &params),
        &egypt_ctx,
        &params,
    );
    let vikings_irrigation = score_action(
        &extract_ir(&game, 0, &irrigation_action, &vikings_ctx, &params),
        &vikings_ctx,
        &params,
    );
    assert!(
        egypt_irrigation > vikings_irrigation + 4.0,
        "Egypt (FloodPlains -> Irrigation) should value Irrigation far above Vikings ({egypt_irrigation} vs {vikings_irrigation})"
    );

    // 2. Nearby Barbarian city threat + Tactics urgency + threatened-city Fortress bonus.
    let mut safe_game = game.clone();
    safe_game
        .player_mut(0)
        .units
        .retain(|u| !u.unit_type.is_army_unit());
    let safe_ctx = analyze_game(&safe_game, 0, &params);
    assert!(safe_ctx.threatened_cities.is_empty());

    let tactics_action = Action::Playing(PlayingAction::Advance(
        server::advance::AdvanceAction::new(Advance::Tactics, ResourcePile::food(2)),
    ));
    let fortress_action = Action::Playing(PlayingAction::Construct(Construct::new(
        v_cap,
        Building::Fortress,
        ResourcePile::wood(2) + ResourcePile::ore(1),
    )));
    let safe_tactics = score_action(
        &extract_ir(&safe_game, 0, &tactics_action, &safe_ctx, &params),
        &safe_ctx,
        &params,
    );
    let safe_fortress = score_action(
        &extract_ir(&safe_game, 0, &fortress_action, &safe_ctx, &params),
        &safe_ctx,
        &params,
    );

    // Place a Barbarian city within distance 2 (even with 0 units!) and add stranded own army units.
    let mut threat_game = safe_game;
    let barb_index = threat_game
        .players
        .iter()
        .position(|p| p.civilization.is_barbarian())
        .expect("barbarian player");
    let barb_pos = v_cap.neighbors()[1].neighbors()[1];
    threat_game.players[barb_index]
        .cities
        .push(City::new(barb_index, barb_pos));
    let next_id = threat_game.player(0).next_unit_id;
    threat_game
        .player_mut(0)
        .units
        .push(server::unit::Unit::new(
            0,
            v_cap,
            UnitType::Infantry,
            next_id,
        ));
    threat_game.player_mut(0).next_unit_id += 1;

    let threat_ctx = analyze_game(&threat_game, 0, &params);
    assert!(
        threat_ctx.threatened_cities.contains(&v_cap),
        "nearby Barbarian city should mark capital as threatened"
    );
    let threat_tactics = score_action(
        &extract_ir(&threat_game, 0, &tactics_action, &threat_ctx, &params),
        &threat_ctx,
        &params,
    );
    let threat_fortress = score_action(
        &extract_ir(&threat_game, 0, &fortress_action, &threat_ctx, &params),
        &threat_ctx,
        &params,
    );
    assert!(
        threat_tactics > safe_tactics + 4.0,
        "Barbarian city threat + stranded army should strongly boost Tactics ({threat_tactics} vs {safe_tactics})"
    );
    assert!(
        threat_fortress > safe_fortress + 4.0,
        "Barbarian city threat should strongly boost Fortress in capital ({threat_fortress} vs {safe_fortress})"
    );

    // 3. Storage cap pressure dynamically boosts Advance::Storage.
    let storage_action = Action::Playing(PlayingAction::Advance(
        server::advance::AdvanceAction::new(Advance::Storage, ResourcePile::food(2)),
    ));
    let mut low_res_game = threat_game.clone();
    low_res_game.player_mut(0).resources = ResourcePile::empty();
    let low_ctx = analyze_game(&low_res_game, 0, &params);
    assert!(!low_ctx.near_resource_cap);
    let low_storage = score_action(
        &extract_ir(&low_res_game, 0, &storage_action, &low_ctx, &params),
        &low_ctx,
        &params,
    );
    let mut capped_game = threat_game;
    let food_cap = capped_game.player(0).resource_limit.food;
    let wood_cap = capped_game.player(0).resource_limit.wood;
    capped_game.player_mut(0).resources =
        ResourcePile::food(food_cap) + ResourcePile::wood(wood_cap);
    let cap_ctx = analyze_game(&capped_game, 0, &params);
    assert!(cap_ctx.near_resource_cap);
    let cap_storage = score_action(
        &extract_ir(&capped_game, 0, &storage_action, &cap_ctx, &params),
        &cap_ctx,
        &params,
    );
    assert!(
        cap_storage > low_storage + 3.0,
        "near resource cap should boost Storage ({cap_storage} vs {low_storage})"
    );
}
