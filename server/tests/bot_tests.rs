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
    collect_heavy.lookahead_depth = 0;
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

#[test]
fn bot_respects_leader_tactics_gate_city_mood_economy_and_scout_selection() {
    use server::action::Action;
    use server::advance::Advance;
    use server::bot::candidates::generate_candidates;
    use server::bot::ir::{analyze_game, extract_ir, score_action};
    use server::city::MoodState;
    use server::city_pieces::Building;
    use server::construct::Construct;
    use server::movement::{MoveUnits, MovementAction};
    use server::playing_actions::PlayingAction;
    use server::recruit::Recruit;
    use server::resource_pile::ResourcePile;
    use server::unit::{Unit, UnitType, Units};

    let params = BotParams::balanced();
    let mut game = server::game_setup::setup_game(
        &GameSetupBuilder::new(2)
            .seed("bot-economy-mood-leader".to_string())
            .options(GameOptions {
                civilization: CivSetupOption::ChooseCivilization,
                ..GameOptions::default()
            })
            .build(),
    );
    game =
        server::board_history::execute(game, Action::ChooseCivilization("Rome".into()), 0).unwrap();
    game = server::board_history::execute(game, Action::ChooseCivilization("Greece".into()), 1)
        .unwrap();

    let cap = game.player(0).cities[0].position;
    let leader = game.player(0).available_leaders[0];
    let mut leader_units = Units::empty();
    leader_units += &UnitType::Leader(leader);
    let recruit_leader = Action::Playing(PlayingAction::Recruit(Recruit::new(
        &leader_units,
        cap,
        ResourcePile::food(1) + ResourcePile::ore(1),
    )));

    // 1. Leader recruitment without Tactics is strongly damped compared to with Tactics.
    let no_tactics_ctx = analyze_game(&game, 0, &params);
    assert!(!no_tactics_ctx.has_tactics);
    let score_no_tactics = score_action(
        &extract_ir(&game, 0, &recruit_leader, &no_tactics_ctx, &params),
        &no_tactics_ctx,
        &params,
    );

    let mut with_tactics_game = game.clone();
    with_tactics_game.age = 2;
    with_tactics_game
        .player_mut(0)
        .advances
        .insert(Advance::Tactics);
    let with_tactics_ctx = analyze_game(&with_tactics_game, 0, &params);
    assert!(with_tactics_ctx.has_tactics);
    let score_with_tactics = score_action(
        &extract_ir(
            &with_tactics_game,
            0,
            &recruit_leader,
            &with_tactics_ctx,
            &params,
        ),
        &with_tactics_ctx,
        &params,
    );
    assert!(
        score_with_tactics > score_no_tactics + 4.0,
        "Leader recruitment should be strongly damped without Tactics ({score_no_tactics} vs {score_with_tactics})"
    );

    // 2. Second activation pushing a Neutral city to Angry is heavily penalized vs 1st Happy activation.
    let construct_action = Action::Playing(PlayingAction::Construct(Construct::new(
        cap,
        Building::Academy,
        ResourcePile::wood(2) + ResourcePile::ore(1),
    )));
    let mut happy_fresh = game.clone();
    happy_fresh.player_mut(0).cities[0].mood_state = MoodState::Happy;
    happy_fresh.player_mut(0).cities[0].activations = 0;
    let happy_ctx = analyze_game(&happy_fresh, 0, &params);
    let happy_score = score_action(
        &extract_ir(&happy_fresh, 0, &construct_action, &happy_ctx, &params),
        &happy_ctx,
        &params,
    );

    let mut neutral_second = game.clone();
    neutral_second.player_mut(0).cities[0].mood_state = MoodState::Neutral;
    neutral_second.player_mut(0).cities[0].activations = 1;
    let neutral_ctx = analyze_game(&neutral_second, 0, &params);
    let neutral_angry_score = score_action(
        &extract_ir(&neutral_second, 0, &construct_action, &neutral_ctx, &params),
        &neutral_ctx,
        &params,
    );
    assert!(
        happy_score > neutral_angry_score + 8.0,
        "2nd activation pushing Neutral -> Angry must be heavily penalized ({happy_score} vs {neutral_angry_score})"
    );

    // 3. Mixed [Leader, Infantry] stack picks Infantry (never solo Leader) as the single-unit scout,
    //    and moving a solo Leader scores below moving a solo Infantry to the same tile.
    let mut scout_game = with_tactics_game;
    let dest = cap.neighbors()[0];
    scout_game
        .map
        .tiles
        .insert(dest, server::map::Terrain::Unexplored);
    scout_game.player_mut(0).units.clear();
    scout_game
        .player_mut(0)
        .units
        .push(Unit::new(0, cap, UnitType::Leader(leader), 10));
    scout_game
        .player_mut(0)
        .units
        .push(Unit::new(0, cap, UnitType::Infantry, 11));
    scout_game.player_mut(0).next_unit_id = 12;
    let scout_ctx = analyze_game(&scout_game, 0, &params);

    let cands = generate_candidates(&scout_game, 0, &scout_ctx, &params);
    let has_solo_leader_move = cands
        .iter()
        .any(|a| matches!(a, Action::Movement(MovementAction::Move(m)) if m.units == vec![10]));
    let has_solo_infantry_move = cands
        .iter()
        .any(|a| matches!(a, Action::Movement(MovementAction::Move(m)) if m.units == vec![11]));
    assert!(
        !has_solo_leader_move && has_solo_infantry_move,
        "mixed [Leader, Infantry] stack should generate Infantry solo scout, never solo Leader"
    );

    let solo_leader_move = Action::Movement(MovementAction::Move(MoveUnits::new(
        vec![10],
        dest,
        None,
        ResourcePile::empty(),
    )));
    let solo_infantry_move = Action::Movement(MovementAction::Move(MoveUnits::new(
        vec![11],
        dest,
        None,
        ResourcePile::empty(),
    )));
    let leader_move_score = score_action(
        &extract_ir(&scout_game, 0, &solo_leader_move, &scout_ctx, &params),
        &scout_ctx,
        &params,
    );
    let infantry_move_score = score_action(
        &extract_ir(&scout_game, 0, &solo_infantry_move, &scout_ctx, &params),
        &scout_ctx,
        &params,
    );
    assert!(
        infantry_move_score > leader_move_score + 4.0,
        "Infantry should outscore solo Leader for scouting ({infantry_move_score} vs {leader_move_score})"
    );
}

#[test]
fn lookahead_exploration_is_fair_and_deduces_free_actions_and_sanitation_settler_synergy() {
    use server::action::Action;
    use server::advance::{Advance, AdvanceAction};
    use server::bot::search::rank_with_lookahead;
    use server::map::{Block, Terrain};
    use server::playing_actions::PlayingAction;
    use server::resource_pile::ResourcePile;

    let params = BotParams::balanced();
    assert!(params.lookahead_depth >= 3);

    // 1. Fairness proof: changing hidden `unexplored_blocks` terrain MUST NOT change
    //    lookahead scores or chosen actions (bot averages public terrain archetypes only).
    let mut game_fertile_hidden = server::game_setup::setup_game(
        &GameSetupBuilder::new(2)
            .seed("bot-fair-explore".to_string())
            .options(GameOptions {
                civilization: CivSetupOption::ChooseCivilization,
                ..GameOptions::default()
            })
            .build(),
    );
    game_fertile_hidden = server::board_history::execute(
        game_fertile_hidden,
        Action::ChooseCivilization("Rome".into()),
        0,
    )
    .unwrap();
    game_fertile_hidden = server::board_history::execute(
        game_fertile_hidden,
        Action::ChooseCivilization("Greece".into()),
        1,
    )
    .unwrap();

    let mut game_barren_hidden = game_fertile_hidden.clone();
    for b in &mut game_fertile_hidden.map.unexplored_blocks {
        b.block = Block::new([
            Terrain::Fertile,
            Terrain::Fertile,
            Terrain::Fertile,
            Terrain::Fertile,
        ]);
    }
    for b in &mut game_barren_hidden.map.unexplored_blocks {
        b.block = Block::new([
            Terrain::Barren,
            Terrain::Barren,
            Terrain::Barren,
            Terrain::Barren,
        ]);
    }

    let choice_a = choose_action(&game_fertile_hidden, 0, &params).unwrap();
    let choice_b = choose_action(&game_barren_hidden, 0, &params).unwrap();
    assert_eq!(
        choice_a, choice_b,
        "lookahead exploration must never peek at hidden unexplored_blocks"
    );

    // 2. Lookahead deduces Sanitation -> +1 mood -> 1-mood Settler / Aqueduct free action!
    let mut sanitation_game = game_fertile_hidden;
    sanitation_game.player_mut(0).resources = ResourcePile::food(2) + ResourcePile::wood(2);
    sanitation_game.actions_left = 3;

    let base = evaluate_candidates(&sanitation_game, 0, &params);
    let searched = rank_with_lookahead(&sanitation_game, 0, base, &params);

    // Rome's Aqueduct (free Sanitation!) or Sanitation itself should be evaluated by lookahead
    // with a higher score than ending turn or wasting a plain single move.
    let end_turn_score = searched
        .iter()
        .find(|e| matches!(e.action, Action::Playing(PlayingAction::EndTurn)))
        .map_or(f64::NEG_INFINITY, |e| e.score);

    let sanitation_or_aqueduct_score = searched
        .iter()
        .filter(|e| {
            matches!(
                &e.action,
                Action::Playing(PlayingAction::Advance(AdvanceAction {
                    advance: Advance::Sanitation,
                    ..
                }))
            ) || matches!(
                &e.action,
                Action::Playing(PlayingAction::Custom(c))
                    if c.action == server::content::custom_actions::CustomActionType::Aqueduct
            )
        })
        .map(|e| e.score)
        .fold(f64::NEG_INFINITY, f64::max);

    assert!(
        sanitation_or_aqueduct_score > end_turn_score + 10.0,
        "lookahead should strongly value Aqueduct/Sanitation opening ({sanitation_or_aqueduct_score} vs EndTurn {end_turn_score})"
    );
}

#[test]
fn bot_uses_capital_free_first_activation_on_opening_turn_and_avoids_triple_settler_explore() {
    let mut game = server::game_setup::setup_game(
        &GameSetupBuilder::new(2)
            .seed("bot-turn1-activation".to_string())
            .options(GameOptions {
                civilization: CivSetupOption::ChooseCivilization,
                ..GameOptions::default()
            })
            .build(),
    );
    game = server::board_history::execute(
        game,
        server::action::Action::ChooseCivilization("Phoenicia".into()),
        0,
    )
    .unwrap();
    game = server::board_history::execute(
        game,
        server::action::Action::ChooseCivilization("Vikings".into()),
        1,
    )
    .unwrap();

    let params = BotParams::balanced();
    let capital = game.player(0).cities[0].position;
    let mut capital_activated = false;
    let mut steps_per_unit: std::collections::HashMap<u32, usize> =
        std::collections::HashMap::new();

    // Play Phoenicia's entire Turn 1 until control passes to seat 1.
    while game.active_player() == 0 && !matches!(game.state, GameState::Finished) {
        let action = choose_action(&game, 0, &params).unwrap();
        if let server::action::Action::Movement(server::movement::MovementAction::Move(mv)) =
            &action
        {
            for &uid in &mv.units {
                *steps_per_unit.entry(uid).or_default() += 1;
            }
        }
        game = server::board_history::execute(game, action, 0).unwrap();
        if game
            .player(0)
            .try_get_city(capital)
            .is_some_and(|c| c.activations >= 1)
        {
            capital_activated = true;
        }
    }

    let max_single_unit_steps = steps_per_unit.values().copied().max().unwrap_or(0);
    assert!(
        capital_activated,
        "bot should use its capital's free mood-preserving 1st activation on Turn 1"
    );
    assert!(
        max_single_unit_steps <= 2,
        "no single opening settler should burn 3 consecutive steps exploring far from home (max {max_single_unit_steps})"
    );
}

#[test]
fn bot_does_not_rush_warships_without_ports_or_ships_even_for_phoenicia_biremes() {
    use server::action::Action;
    use server::advance::{Advance, AdvanceAction};
    use server::bot::ir::{analyze_game, extract_ir, score_action};
    use server::playing_actions::PlayingAction;
    use server::resource_pile::ResourcePile;

    let params = BotParams::balanced();
    let mut game = server::game_setup::setup_game(
        &GameSetupBuilder::new(2)
            .seed("bot-phoenicia-warships".to_string())
            .options(GameOptions {
                civilization: CivSetupOption::ChooseCivilization,
                ..GameOptions::default()
            })
            .build(),
    );
    game = server::board_history::execute(game, Action::ChooseCivilization("Phoenicia".into()), 0)
        .unwrap();
    game =
        server::board_history::execute(game, Action::ChooseCivilization("Rome".into()), 1).unwrap();

    // Give Phoenicia Fishing (prereq for WarShips) and resources, with 0 Ports and 0 Ships.
    game.player_mut(0).advances.insert(Advance::Fishing);
    game.player_mut(0).resources = ResourcePile::food(3) + ResourcePile::wood(3);

    let warships = Action::Playing(PlayingAction::Advance(AdvanceAction::new(
        Advance::WarShips,
        ResourcePile::food(2),
    )));
    let writing = Action::Playing(PlayingAction::Advance(AdvanceAction::new(
        Advance::Writing,
        ResourcePile::food(2),
    )));

    let no_port_ctx = analyze_game(&game, 0, &params);
    assert_eq!(no_port_ctx.ports_count, 0);
    assert_eq!(no_port_ctx.ships_count, 0);
    let warships_no_port = score_action(
        &extract_ir(&game, 0, &warships, &no_port_ctx, &params),
        &no_port_ctx,
        &params,
    );
    let writing_no_port = score_action(
        &extract_ir(&game, 0, &writing, &no_port_ctx, &params),
        &no_port_ctx,
        &params,
    );
    assert!(
        writing_no_port > warships_no_port + 5.0,
        "Phoenicia with 0 Ports/Ships must prefer economy tech over dead WarShips ({writing_no_port} vs {warships_no_port})"
    );

    // Once Phoenicia actually builds a Port, WarShips becomes much more valuable!
    let mut with_port = game;
    with_port.player_mut(0).cities[0].pieces.port = Some(0);
    let with_port_ctx = analyze_game(&with_port, 0, &params);
    assert_eq!(with_port_ctx.ports_count, 1);
    let warships_with_port = score_action(
        &extract_ir(&with_port, 0, &warships, &with_port_ctx, &params),
        &with_port_ctx,
        &params,
    );
    assert!(
        warships_with_port > warships_no_port + 6.0,
        "WarShips value should jump sharply once Phoenicia owns a Port ({warships_with_port} vs {warships_no_port})"
    );
}

#[test]
fn lookahead_deduces_recruit_settler_before_move_to_batch_move_two_settlers() {
    use server::action::Action;
    use server::advance::Advance;
    use server::playing_actions::PlayingAction;
    use server::resource_pile::ResourcePile;

    let params = BotParams::balanced();
    let mut game = server::game_setup::setup_game(
        &GameSetupBuilder::new(2)
            .seed("bot-batch-settlers".to_string())
            .options(GameOptions {
                civilization: CivSetupOption::ChooseCivilization,
                ..GameOptions::default()
            })
            .build(),
    );
    game = server::board_history::execute(game, Action::ChooseCivilization("Phoenicia".into()), 0)
        .unwrap();
    game = server::board_history::execute(game, Action::ChooseCivilization("Vikings".into()), 1)
        .unwrap();

    // Exact post-Sanitation Turn 1 position via real engine execution:
    // Research Sanitation (+1 mood token + Sanitation recruit_cost listener), 2 actions left!
    // Optimal order: Recruit(Settler via Sanitation) FIRST, THEN Move BOTH Settlers in 1 action!
    game.player_mut(0).resources = ResourcePile::food(2);
    game = server::board_history::execute(
        game,
        Action::Playing(PlayingAction::Advance(server::advance::AdvanceAction::new(
            Advance::Sanitation,
            ResourcePile::food(2),
        ))),
        0,
    )
    .unwrap();
    assert_eq!(game.actions_left, 2);
    assert_eq!(game.player(0).resources.mood_tokens, 1);

    let first_action = choose_action(&game, 0, &params).unwrap();
    assert!(
        matches!(
            &first_action,
            Action::Playing(PlayingAction::Recruit(r)) if r.units.settlers > 0
        ),
        "with Sanitation + 1 mood + 2 actions left, lookahead should Recruit 2nd Settler BEFORE Moving so both Settlers move in one action, got {first_action:?}"
    );
}

#[test]
fn bot_founds_city_on_good_site_instead_of_wasting_second_move_and_prefers_sanitation_opener() {
    use server::action::Action;
    use server::advance::{Advance, AdvanceAction};
    use server::bot::search::rank_with_lookahead;
    use server::map::Terrain;
    use server::playing_actions::PlayingAction;
    use server::resource_pile::ResourcePile;

    let params = BotParams::balanced();
    let mut game = server::game_setup::setup_game(
        &GameSetupBuilder::new(2)
            .seed("bot-found-vs-second-move".to_string())
            .options(GameOptions {
                civilization: CivSetupOption::ChooseCivilization,
                ..GameOptions::default()
            })
            .build(),
    );
    let first = game.active_player();
    let second = 1 - first;
    game =
        server::board_history::execute(game, Action::ChooseCivilization("Phoenicia".into()), first)
            .unwrap();
    game =
        server::board_history::execute(game, Action::ChooseCivilization("Vikings".into()), second)
            .unwrap();
    let seat = game.active_player();

    // 1. Turn 1 with 2 Food & 3 actions left: lookahead sees `Sanitation -> Recruit(1-mood Settler)
    //    -> Move(S1 + S2)` beats spending 2 Food directly on `Recruit(Settler)`!
    let mut opener = game.clone();
    opener.player_mut(seat).resources = ResourcePile::food(2);
    opener.actions_left = 3;
    let base = evaluate_candidates(&opener, seat, &params);
    let searched = rank_with_lookahead(&opener, seat, base, &params);
    let sanitation_score = searched
        .iter()
        .find(|e| {
            matches!(
                &e.action,
                Action::Playing(PlayingAction::Advance(AdvanceAction {
                    advance: Advance::Sanitation,
                    ..
                }))
            )
        })
        .expect("Sanitation should be in root beam")
        .score;
    let direct_recruit_score = searched
        .iter()
        .find(|e| matches!(&e.action, Action::Playing(PlayingAction::Recruit(r)) if r.units.settlers > 0))
        .expect("Recruit(Settler) should be in root beam")
        .score;
    assert!(
        sanitation_score > direct_recruit_score,
        "lookahead should prefer Sanitation (+1 mood -> 1-mood Settler -> Move both) over direct 2-food Recruit ({sanitation_score:.2} vs {direct_recruit_score:.2})"
    );

    // 2. Settler already standing on a strong Fertile founding site with 1 action left, 0 resources,
    //    and capital already activated: must choose FoundCity, NEVER a wasted 2nd Move!
    let mut found_state = game;
    let cap = found_state.player(seat).cities[0].position;
    let site = cap.neighbors()[0].neighbors()[0];
    found_state.map.tiles.insert(site, Terrain::Fertile);
    for n in site.neighbors() {
        if matches!(found_state.map.get(n), None | Some(Terrain::Barren)) {
            found_state.map.tiles.insert(n, Terrain::Forest);
        }
    }
    found_state.player_mut(seat).cities[0].activations = 1;
    found_state.player_mut(seat).resources = ResourcePile::empty();
    found_state.player_mut(seat).units[0].position = site;
    found_state.actions_left = 1;

    let action = choose_action(&found_state, seat, &params).unwrap();
    assert!(
        matches!(action, Action::Playing(PlayingAction::FoundCity { .. })),
        "Settler on a strong founding site with 1 action left must FoundCity instead of wandering, got {action:?}"
    );
}

#[test]
fn bot_keeps_useful_action_card_instead_of_idle_bartering_but_barters_when_needed() {
    use server::action::Action;
    use server::advance::{Advance, AdvanceAction};
    use server::content::custom_actions::CustomActionType;
    use server::playing_actions::PlayingAction;
    use server::resource_pile::ResourcePile;

    let params = BotParams::balanced();
    let mut game = server::game_setup::setup_game(
        &GameSetupBuilder::new(2)
            .seed("bot-bartering-militia".to_string())
            .options(GameOptions {
                civilization: CivSetupOption::ChooseCivilization,
                ..GameOptions::default()
            })
            .build(),
    );
    let first = game.active_player();
    let second = 1 - first;
    game =
        server::board_history::execute(game, Action::ChooseCivilization("Phoenicia".into()), first)
            .unwrap();
    game =
        server::board_history::execute(game, Action::ChooseCivilization("Vikings".into()), second)
            .unwrap();
    let seat = game.active_player();

    // Research Bartering through the real engine so its custom action listener is installed.
    game.player_mut(seat).resources = ResourcePile::food(2);
    game = server::board_history::execute(
        game,
        Action::Playing(PlayingAction::Advance(AdvanceAction::new(
            Advance::Bartering,
            ResourcePile::food(2),
        ))),
        seat,
    )
    .unwrap();

    // Find the real card ID of "Militia" from the cache.
    let militia_id = game
        .cache
        .get_action_cards()
        .iter()
        .find(|c| c.civil_card.name == "Militia")
        .expect("Militia card in cache")
        .id;

    // Case 1: 0 actions left, holding only Militia + 1 objective card — DO NOT barter Militia away
    // at end of turn just to bank an unspent Gold/Culture token!
    let mut idle = game.clone();
    idle.player_mut(seat).action_cards = vec![militia_id];
    idle.player_mut(seat).objective_cards.truncate(1);
    idle.player_mut(seat).resources = ResourcePile::empty();
    idle.actions_left = 0;

    let idle_choice = choose_action(&idle, seat, &params).unwrap();
    assert!(
        !matches!(
            &idle_choice,
            Action::Playing(PlayingAction::Custom(c)) if c.action == CustomActionType::Bartering
        ),
        "bot should NOT discard Militia via Bartering when the token isn't needed right now, got {idle_choice:?}"
    );

    // Case 2: 1 action left, capital already activated, 1 Food (1 resource short of researching
    // an Advance!) + a less-critical Action Card: lookahead DOES use Bartering -> Advance!
    let mut needed = game;
    let generic_card = needed
        .cache
        .get_action_cards()
        .iter()
        .find(|c| c.id < 100 && c.civil_card.name != "Militia" && c.civil_card.name != "Advance")
        .expect("ordinary action card")
        .id;
    needed.player_mut(seat).cities[0].activations = 1;
    needed.player_mut(seat).action_cards = vec![generic_card];
    needed.player_mut(seat).objective_cards.clear();
    needed.player_mut(seat).wonder_cards.clear();
    needed.player_mut(seat).units.clear();
    needed.player_mut(seat).resources = ResourcePile::food(1);
    needed.actions_left = 1;

    let needed_choice = choose_action(&needed, seat, &params).unwrap();
    assert!(
        matches!(
            &needed_choice,
            Action::Playing(PlayingAction::Custom(c)) if c.action == CustomActionType::Bartering
        ),
        "bot SHOULD use Bartering right before spending the Gold to unlock an Advance this turn, got {needed_choice:?}"
    );

    // Case 3: Exact default preview seed (`clash-preview-20260927`): verify Turn 1 never
    // fires Bartering once `actions_left == 0` (no end-of-turn idle card discarding!).
    let mut preview = server::game_setup::setup_game(
        &GameSetupBuilder::new(2)
            .seed("clash-preview-20260927".to_string())
            .options(GameOptions {
                civilization: CivSetupOption::Random,
                ..GameOptions::default()
            })
            .build(),
    );
    let p0 = preview.active_player();
    while preview.active_player() == p0 && !matches!(preview.state, GameState::Finished) {
        let act = choose_action(&preview, p0, &params).unwrap();
        if preview.actions_left == 0 {
            assert!(
                !matches!(
                    &act,
                    Action::Playing(PlayingAction::Custom(c)) if c.action == CustomActionType::Bartering
                ),
                "default preview seed must not barter away a card at actions_left == 0, got {act:?}"
            );
        }
        preview = server::board_history::execute(preview, act, p0).unwrap();
    }
}

#[test]
fn bot_spaces_cities_avoids_port_spam_values_academy_synergy_and_event_barbarian_risk() {
    use server::action::Action;
    use server::advance::{Advance, AdvanceAction};
    use server::bot::eval::evaluate_state;
    use server::bot::ir::{analyze_game, extract_ir, score_action};
    use server::city::City;
    use server::city_pieces::Building;
    use server::construct::Construct;
    use server::map::Terrain;
    use server::playing_actions::PlayingAction;
    use server::resource_pile::ResourcePile;
    use server::unit::{Unit, UnitType};

    let params = BotParams::balanced();
    let mut game = server::game_setup::setup_game(
        &GameSetupBuilder::new(2)
            .seed("bot-spacing-buildings-events".to_string())
            .options(GameOptions {
                civilization: CivSetupOption::ChooseCivilization,
                ..GameOptions::default()
            })
            .build(),
    );
    let first = game.active_player();
    let second = 1 - first;
    game =
        server::board_history::execute(game, Action::ChooseCivilization("Phoenicia".into()), first)
            .unwrap();
    game =
        server::board_history::execute(game, Action::ChooseCivilization("Vikings".into()), second)
            .unwrap();
    let seat = game.active_player();
    let cap = game.player(seat).cities[0].position;

    // 1. Two cities spaced at distance 2 beat two cities crammed adjacent (distance 1).
    let adj_pos = cap.neighbors()[0];
    let spaced_pos = cap.neighbors()[0].neighbors()[0];
    for p in [adj_pos, spaced_pos] {
        game.map.tiles.insert(p, Terrain::Fertile);
        for n in p.neighbors() {
            if matches!(
                game.map.get(n),
                None | Some(Terrain::Unexplored | Terrain::Barren)
            ) {
                game.map.tiles.insert(n, Terrain::Forest);
            }
        }
    }
    let mut adj_game = game.clone();
    adj_game
        .player_mut(seat)
        .cities
        .push(City::new(seat, adj_pos));
    let mut spaced_game = game.clone();
    spaced_game
        .player_mut(seat)
        .cities
        .push(City::new(seat, spaced_pos));
    let adj_val = evaluate_state(&adj_game, seat, &params);
    let spaced_val = evaluate_state(&spaced_game, seat, &params);
    assert!(
        spaced_val > adj_val + 8.0,
        "cities spaced at distance 2 must outscore adjacent overlapping cities ({spaced_val:.2} vs {adj_val:.2})"
    );

    // 2. Building an Academy beats spamming a 2nd Port, and owning an Academy boosts PublicEducation!
    let mut port_game = spaced_game;
    port_game.player_mut(seat).cities[0].pieces.port = Some(seat);
    let port_ctx = analyze_game(&port_game, seat, &params);
    let second_port = Action::Playing(PlayingAction::Construct(Construct::new(
        spaced_pos,
        Building::Port,
        ResourcePile::wood(2),
    )));
    let first_academy = Action::Playing(PlayingAction::Construct(Construct::new(
        cap,
        Building::Academy,
        ResourcePile::wood(2),
    )));
    let second_port_score = score_action(
        &extract_ir(&port_game, seat, &second_port, &port_ctx, &params),
        &port_ctx,
        &params,
    );
    let academy_score = score_action(
        &extract_ir(&port_game, seat, &first_academy, &port_ctx, &params),
        &port_ctx,
        &params,
    );
    assert!(
        academy_score > second_port_score + 2.5,
        "building an Academy should beat spamming a 2nd Port ({academy_score:.2} vs {second_port_score:.2})"
    );

    let pub_ed = Action::Playing(PlayingAction::Advance(AdvanceAction::new(
        Advance::PublicEducation,
        ResourcePile::food(2),
    )));
    let pub_ed_no_acad = score_action(
        &extract_ir(&port_game, seat, &pub_ed, &port_ctx, &params),
        &port_ctx,
        &params,
    );
    port_game.player_mut(seat).cities[0].pieces.academy = Some(seat);
    let acad_ctx = analyze_game(&port_game, seat, &params);
    let pub_ed_with_acad = score_action(
        &extract_ir(&port_game, seat, &pub_ed, &acad_ctx, &params),
        &acad_ctx,
        &params,
    );
    assert!(
        pub_ed_with_acad > pub_ed_no_acad + 2.5,
        "owning an Academy should boost PublicEducation ({pub_ed_with_acad:.2} vs {pub_ed_no_acad:.2})"
    );

    // 3. Event-trigger caution: incident_tokens == 1 with an undefended adjacent Barbarian army
    //    penalizes triggering an Event via Advance compared to when the city is defended.
    let mut barb_risk = game;
    let barb_idx = barb_risk
        .players
        .iter()
        .position(|p| p.civilization.is_barbarian())
        .expect("barbarian seat");
    barb_risk.player_mut(seat).units.clear();
    barb_risk.player_mut(seat).incident_tokens = 1;
    let barb_id = barb_risk.players[barb_idx].next_unit_id;
    barb_risk.players[barb_idx].units.push(Unit::new(
        barb_idx,
        adj_pos,
        UnitType::Infantry,
        barb_id,
    ));
    barb_risk.players[barb_idx].next_unit_id += 1;

    let adv_action = Action::Playing(PlayingAction::Advance(AdvanceAction::new(
        Advance::Writing,
        ResourcePile::food(2),
    )));
    let risky_ctx = analyze_game(&barb_risk, seat, &params);
    assert!(risky_ctx.next_advance_triggers_event && risky_ctx.undefended_adjacent_barbarians);
    let risky_adv = score_action(
        &extract_ir(&barb_risk, seat, &adv_action, &risky_ctx, &params),
        &risky_ctx,
        &params,
    );

    // Defend the city with 2 Infantry -> event trigger is now safe!
    let mut barb_safe = barb_risk;
    for i in 0..2 {
        let uid = barb_safe.player(seat).next_unit_id + i;
        barb_safe
            .player_mut(seat)
            .units
            .push(Unit::new(seat, cap, UnitType::Infantry, uid));
    }
    let safe_ctx = analyze_game(&barb_safe, seat, &params);
    assert!(!safe_ctx.undefended_adjacent_barbarians);
    let safe_adv = score_action(
        &extract_ir(&barb_safe, seat, &adv_action, &safe_ctx, &params),
        &safe_ctx,
        &params,
    );
    assert!(
        safe_adv > risky_adv + 4.0,
        "defending against adjacent Barbarian should remove the risky event-trigger penalty ({safe_adv:.2} vs {risky_adv:.2})"
    );
}

#[test]
fn bot_does_not_recruit_surplus_settler_and_protects_exposed_settler_near_barbarians() {
    use server::action::Action;
    use server::advance::{Advance, AdvanceAction};
    use server::city::City;
    use server::map::Terrain;
    use server::playing_actions::PlayingAction;
    use server::resource_pile::ResourcePile;
    use server::unit::{Unit, UnitType};

    let params = BotParams::balanced();
    let mut game = server::game_setup::setup_game(
        &GameSetupBuilder::new(2)
            .seed("bot-exposed-settler-barbarian".to_string())
            .options(GameOptions {
                civilization: CivSetupOption::ChooseCivilization,
                ..GameOptions::default()
            })
            .build(),
    );
    let first = game.active_player();
    let second = 1 - first;
    game =
        server::board_history::execute(game, Action::ChooseCivilization("Phoenicia".into()), first)
            .unwrap();
    game =
        server::board_history::execute(game, Action::ChooseCivilization("Vikings".into()), second)
            .unwrap();
    let seat = game.active_player();

    // Install Sanitation so 1-mood Settler recruitment is available.
    game.player_mut(seat).resources = ResourcePile::food(2);
    game = server::board_history::execute(
        game,
        Action::Playing(PlayingAction::Advance(AdvanceAction::new(
            Advance::Sanitation,
            ResourcePile::food(2),
        ))),
        seat,
    )
    .unwrap();

    // Player already has 2 cities + 1 Settler (already at target_cities_early = 3!),
    // AND a Barbarian army sits directly adjacent to the unguarded Settler!
    let cap = game.player(seat).cities[0].position;
    let city2 = cap.neighbors()[0].neighbors()[0];
    let settler_pos = cap.neighbors()[2];
    let barb_pos = settler_pos
        .neighbors()
        .into_iter()
        .find(|&p| p != cap && p != city2)
        .expect("adjacent barb hex");
    for p in [city2, settler_pos, barb_pos] {
        game.map.tiles.insert(p, Terrain::Fertile);
    }
    game.player_mut(seat).cities.push(City::new(seat, city2));
    game.player_mut(seat).units[0].position = settler_pos;
    game.player_mut(seat).resources =
        ResourcePile::mood_tokens(1) + ResourcePile::food(1) + ResourcePile::ore(1);
    game.actions_left = 2;

    let barb_idx = game
        .players
        .iter()
        .position(|p| p.civilization.is_barbarian())
        .expect("barbarian seat");
    let barb_id = game.players[barb_idx].next_unit_id;
    game.players[barb_idx]
        .units
        .push(Unit::new(barb_idx, barb_pos, UnitType::Infantry, barb_id));
    game.players[barb_idx].next_unit_id += 1;

    let choice = choose_action(&game, seat, &params).unwrap();
    assert!(
        !matches!(
            &choice,
            Action::Playing(PlayingAction::Recruit(r)) if r.units.settlers > 0
        ),
        "with 2 cities + 1 Settler already on board and a Barbarian adjacent to the Settler, bot must NOT recruit a surplus Settler, got {choice:?}"
    );

    // Also verify Barbarian immediacy scales with `min_incident_tokens`:
    // with 3 tokens left on every player, Barbarian threat is much lower urgency than at 1 token!
    let mut calm = game.clone();
    for p in &mut calm.players {
        p.incident_tokens = 3;
    }
    let mut imminent = game;
    imminent.player_mut(seat).incident_tokens = 1;
    let calm_val = server::bot::eval::evaluate_state(&calm, seat, &params);
    let imminent_val = server::bot::eval::evaluate_state(&imminent, seat, &params);
    assert!(
        calm_val > imminent_val + 4.0,
        "Barbarian threat should be much less urgent when 3 event tokens remain vs 1 token ({calm_val:.2} vs {imminent_val:.2})"
    );
}

#[test]
fn bot_places_barbarian_city_far_on_mountain_instead_of_adjacent_fertile_tile() {
    use server::action::Action;
    use server::bot::ir::{analyze_game, extract_ir, score_action};
    use server::content::persistent_events::EventResponse;
    use server::game::GameContext;
    use server::game_data::GameData;
    use server::map::Terrain;

    // Trigger the real Barbarian spawn incident from the repository fixture.
    let raw: GameData =
        serde_json::from_str(include_str!("test_games/incidents/barbarians_spawn.json")).unwrap();
    let cache = server::cache::Cache::new(&raw.options);
    let game = server::game::Game::from_data(raw, cache, GameContext::Play);
    let mut game = server::board_history::execute(
        game,
        Action::Response(EventResponse::SelectAdvance(
            server::advance::Advance::Storage,
        )),
        0,
    )
    .unwrap();

    let seat = game.active_player();
    let cap = game.player(seat).cities[0].position;
    let close_fertile = cap.neighbors()[0];
    let far_mountain = cap.neighbors()[0].neighbors()[0];
    game.map.tiles.insert(close_fertile, Terrain::Fertile);
    game.map.tiles.insert(far_mountain, Terrain::Mountain);

    let params = BotParams::balanced();
    let ctx = analyze_game(&game, seat, &params);
    let pick_close = Action::Response(EventResponse::SelectPositions(vec![close_fertile]));
    let pick_far = Action::Response(EventResponse::SelectPositions(vec![far_mountain]));
    let close_score = score_action(
        &extract_ir(&game, seat, &pick_close, &ctx, &params),
        &ctx,
        &params,
    );
    let far_score = score_action(
        &extract_ir(&game, seat, &pick_far, &ctx, &params),
        &ctx,
        &params,
    );
    assert!(
        far_score > close_score + 10.0,
        "bot must place Barbarian city on distant Mountain instead of adjacent Fertile tile ({far_score:.2} vs {close_score:.2})"
    );
}

#[test]
fn bot_chains_writing_into_advance_action_card_when_holding_advance_card() {
    use server::action::Action;
    use server::advance::Advance;
    use server::playing_actions::PlayingAction;
    use server::resource_pile::ResourcePile;

    let params = BotParams::balanced();
    let mut game = server::game_setup::setup_game(
        &GameSetupBuilder::new(2)
            .seed("bot-writing-advance-card".to_string())
            .options(GameOptions {
                civilization: CivSetupOption::ChooseCivilization,
                ..GameOptions::default()
            })
            .build(),
    );
    let first = game.active_player();
    let second = 1 - first;
    game =
        server::board_history::execute(game, Action::ChooseCivilization("Phoenicia".into()), first)
            .unwrap();
    game =
        server::board_history::execute(game, Action::ChooseCivilization("Vikings".into()), second)
            .unwrap();
    let seat = game.active_player();

    let advance_card_id = game
        .cache
        .get_action_cards()
        .iter()
        .find(|c| c.civil_card.name == "Quick Advance")
        .expect("Quick Advance action card in cache")
        .id;

    game.player_mut(seat).action_cards = vec![advance_card_id];
    game.player_mut(seat).resources = ResourcePile::food(2);
    game.actions_left = 3;

    let move1 = choose_action(&game, seat, &params).unwrap();
    assert!(
        matches!(
            &move1,
            Action::Playing(PlayingAction::Advance(a)) if a.advance == Advance::Writing
        ),
        "holding Advance card with 0 culture and 2 food, Phoenicia should research Writing first to unlock Advance card + cards, got {move1:?}"
    );

    let after_writing = server::board_history::execute(game, move1, seat).unwrap();
    assert_eq!(after_writing.player(seat).resources.culture_tokens, 1);

    // Play the rest of Turn 1 and verify Quick Advance is played during this turn!
    let mut turn_game = after_writing;
    let mut played_quick_advance = false;
    while turn_game.active_player() == seat && !matches!(turn_game.state, GameState::Finished) {
        let act = choose_action(&turn_game, seat, &params).unwrap();
        if matches!(&act, Action::Playing(PlayingAction::ActionCard(id)) if *id == advance_card_id)
        {
            played_quick_advance = true;
        }
        turn_game = server::board_history::execute(turn_game, act, seat).unwrap();
    }
    assert!(
        played_quick_advance,
        "bot should play its Quick Advance card during Turn 1 after gaining Culture from Writing"
    );
}

#[test]
fn bot_prefers_constructing_in_happy_city_over_neutral_city() {
    use server::action::Action;
    use server::advance::Advance;
    use server::bot::eval::evaluate_state;
    use server::city::{City, MoodState};
    use server::map::Terrain;

    let params = BotParams::balanced();
    let mut game = server::game_setup::setup_game(
        &GameSetupBuilder::new(2)
            .seed("bot-happy-construct".to_string())
            .options(GameOptions {
                civilization: CivSetupOption::ChooseCivilization,
                ..GameOptions::default()
            })
            .build(),
    );
    let first = game.active_player();
    let second = 1 - first;
    game =
        server::board_history::execute(game, Action::ChooseCivilization("Phoenicia".into()), first)
            .unwrap();
    game =
        server::board_history::execute(game, Action::ChooseCivilization("Vikings".into()), second)
            .unwrap();
    let seat = game.active_player();
    game.player_mut(seat).advances.insert(Advance::Writing);

    let cap = game.player(seat).cities[0].position;
    let city2_pos = cap.neighbors()[0].neighbors()[0];
    game.map.tiles.insert(city2_pos, Terrain::Fertile);
    game.player_mut(seat).cities[0].mood_state = MoodState::Happy;
    let mut c2 = City::new(seat, city2_pos);
    c2.mood_state = MoodState::Neutral;
    game.player_mut(seat).cities.push(c2);

    // Compare building the Academy in the Happy capital vs the Neutral 2nd city.
    let mut built_happy = game.clone();
    built_happy.player_mut(seat).cities[0].pieces.academy = Some(seat);
    let mut built_neutral = game;
    built_neutral.player_mut(seat).cities[1].pieces.academy = Some(seat);

    let happy_val = evaluate_state(&built_happy, seat, &params);
    let neutral_val = evaluate_state(&built_neutral, seat, &params);
    assert!(
        happy_val > neutral_val + 3.0,
        "constructing in Happy city must beat constructing in Neutral city to avoid raising future happiness cost ({happy_val:.2} vs {neutral_val:.2})"
    );
}

#[test]
fn bot_treats_pirates_as_port_hunting_targets_not_fortress_threats_and_balances_buildings_vs_advances()
 {
    use server::action::Action;
    use server::advance::Advance;
    use server::bot::eval::evaluate_state;
    use server::bot::ir::{analyze_game, extract_ir, score_action};
    use server::city_pieces::Building;
    use server::construct::Construct;
    use server::map::Terrain;
    use server::playing_actions::PlayingAction;
    use server::resource_pile::ResourcePile;
    use server::unit::{Unit, UnitType};

    let params = BotParams::balanced();
    let mut game = server::game_setup::setup_game(
        &GameSetupBuilder::new(2)
            .seed("bot-pirates-and-infra".to_string())
            .options(GameOptions {
                civilization: CivSetupOption::ChooseCivilization,
                ..GameOptions::default()
            })
            .build(),
    );
    let first = game.active_player();
    let second = 1 - first;
    game =
        server::board_history::execute(game, Action::ChooseCivilization("Phoenicia".into()), first)
            .unwrap();
    game =
        server::board_history::execute(game, Action::ChooseCivilization("Vikings".into()), second)
            .unwrap();
    let seat = game.active_player();
    let cap = game.player(seat).cities[0].position;
    let sea_hex = cap.neighbors()[0];
    game.map.tiles.insert(sea_hex, Terrain::Water);
    game.player_mut(seat).units.clear();

    // 1. Place a Pirate Ship right next to the coastal capital: NOT a land threat (no Fortress panic!),
    //    and DOES boost building a 1st Port!
    let pirate_idx = game
        .players
        .iter()
        .position(|p| p.civilization.is_pirates())
        .expect("pirate seat");
    let pid = game.players[pirate_idx].next_unit_id;
    game.players[pirate_idx]
        .units
        .push(Unit::new(pirate_idx, sea_hex, UnitType::Ship, pid));
    game.players[pirate_idx].next_unit_id += 1;

    let ctx = analyze_game(&game, seat, &params);
    assert!(
        ctx.threatened_cities.is_empty(),
        "a Pirate Ship cannot capture a land city and must not mark capital as land-threatened"
    );
    assert_eq!(ctx.nearby_pirate_ships, 1);

    let port_act = Action::Playing(PlayingAction::Construct(Construct::new(
        cap,
        Building::Port,
        ResourcePile::wood(2),
    )));
    let fortress_act = Action::Playing(PlayingAction::Construct(Construct::new(
        cap,
        Building::Fortress,
        ResourcePile::wood(2) + ResourcePile::ore(1),
    )));
    let port_score = score_action(
        &extract_ir(&game, seat, &port_act, &ctx, &params),
        &ctx,
        &params,
    );
    let fortress_score = score_action(
        &extract_ir(&game, seat, &fortress_act, &ctx, &params),
        &ctx,
        &params,
    );
    assert!(
        port_score > fortress_score + 3.0,
        "against a nearby Pirate Ship, 1st Port must strongly outscore Fortress ({port_score:.2} vs {fortress_score:.2})"
    );

    // 2. When advances are far ahead of buildings (6 advances, 0 buildings), constructing a
    //    building in the Happy capital outscores taking a 7th Advance!
    let mut infra = game;
    for adv in [
        Advance::Writing,
        Advance::Fishing,
        Advance::Storage,
        Advance::Bartering,
    ] {
        infra.player_mut(seat).advances.insert(adv);
    }
    let mut with_building = infra.clone();
    with_building.player_mut(seat).cities[0].pieces.academy = Some(seat);
    let mut with_extra_adv = infra;
    with_extra_adv
        .player_mut(seat)
        .advances
        .insert(Advance::Irrigation);

    let b_val = evaluate_state(&with_building, seat, &params);
    let a_val = evaluate_state(&with_extra_adv, seat, &params);
    assert!(
        b_val > a_val + 5.0,
        "with 6 advances and 0 buildings, constructing an Academy must decisively beat a 7th Advance ({b_val:.2} vs {a_val:.2})"
    );
}

#[test]
fn bot_prefers_batch_multi_unit_recruit_and_refuses_solo_leader_1v1_in_favor_of_dice_advantage() {
    use server::action::Action;
    use server::advance::Advance;
    use server::bot::ir::{analyze_game, extract_ir, score_action};
    use server::city::MoodState;
    use server::map::Terrain;
    use server::movement::{MoveUnits, MovementAction};
    use server::playing_actions::PlayingAction;
    use server::recruit::Recruit;
    use server::resource_pile::ResourcePile;
    use server::unit::{Unit, UnitType, Units};

    let params = BotParams::balanced();
    let mut game = server::game_setup::setup_game(
        &GameSetupBuilder::new(2)
            .seed("bot-batch-recruit-and-dice".to_string())
            .options(GameOptions {
                civilization: CivSetupOption::ChooseCivilization,
                ..GameOptions::default()
            })
            .build(),
    );
    let first = game.active_player();
    let second = 1 - first;
    game = server::board_history::execute(game, Action::ChooseCivilization("Rome".into()), first)
        .unwrap();
    game =
        server::board_history::execute(game, Action::ChooseCivilization("Greece".into()), second)
            .unwrap();
    let seat = game.active_player();
    let opp = 1 - seat;
    let cap = game.player(seat).cities[0].position;

    // 1. Multi-unit batch recruitment beats 1-unit recruit when a Happy city can recruit 2 Infantry!
    game.player_mut(seat).advances.insert(Advance::Tactics);
    game.player_mut(seat).cities[0].mood_state = MoodState::Happy;
    game.player_mut(seat).resources = ResourcePile::food(4) + ResourcePile::ore(4);
    let ctx = analyze_game(&game, seat, &params);

    let mut one_inf = Units::empty();
    one_inf += &UnitType::Infantry;
    let mut two_inf = Units::empty();
    two_inf += &UnitType::Infantry;
    two_inf += &UnitType::Infantry;

    let recruit_one = Action::Playing(PlayingAction::Recruit(Recruit::new(
        &one_inf,
        cap,
        ResourcePile::food(1) + ResourcePile::ore(1),
    )));
    let recruit_two = Action::Playing(PlayingAction::Recruit(Recruit::new(
        &two_inf,
        cap,
        ResourcePile::food(2) + ResourcePile::ore(2),
    )));
    let one_score = score_action(
        &extract_ir(&game, seat, &recruit_one, &ctx, &params),
        &ctx,
        &params,
    );
    let two_score = score_action(
        &extract_ir(&game, seat, &recruit_two, &ctx, &params),
        &ctx,
        &params,
    );
    assert!(
        two_score > one_score + 3.0,
        "batch recruiting 2 Infantry in one action must outscore 1 Infantry ({two_score:.2} vs {one_score:.2})"
    );

    // 2. Solo Leader 1v1 against 1 enemy Infantry is strongly penalized (especially vs human +2 VP!),
    //    whereas Leader + 2 Infantry (3 dice vs 1 die!) is strongly favored!
    let target = cap.neighbors()[0];
    game.map.tiles.insert(target, Terrain::Fertile);
    let leader = game.player(seat).available_leaders[0];
    game.player_mut(seat).units = vec![
        Unit::new(seat, cap, UnitType::Leader(leader), 10),
        Unit::new(seat, cap, UnitType::Infantry, 11),
        Unit::new(seat, cap, UnitType::Infantry, 12),
    ];
    game.player_mut(seat).next_unit_id = 13;
    game.player_mut(opp)
        .units
        .push(Unit::new(opp, target, UnitType::Infantry, 99));

    let atk_ctx = analyze_game(&game, seat, &params);
    let solo_leader_atk = Action::Movement(MovementAction::Move(MoveUnits::new(
        vec![10],
        target,
        None,
        ResourcePile::empty(),
    )));
    let stack_atk = Action::Movement(MovementAction::Move(MoveUnits::new(
        vec![10, 11, 12],
        target,
        None,
        ResourcePile::empty(),
    )));
    let solo_score = score_action(
        &extract_ir(&game, seat, &solo_leader_atk, &atk_ctx, &params),
        &atk_ctx,
        &params,
    );
    let stack_score = score_action(
        &extract_ir(&game, seat, &stack_atk, &atk_ctx, &params),
        &atk_ctx,
        &params,
    );
    assert!(
        solo_score < -10.0 && stack_score > 15.0,
        "solo Leader 1v1 vs human must be heavily rejected ({solo_score:.2}) while 3v1 stack with dice advantage is favored ({stack_score:.2})"
    );
}

#[test]
fn bot_skips_irrigation_without_barren_tiles_and_prefers_two_ships_over_redundant_settler() {
    use server::action::Action;
    use server::advance::{Advance, AdvanceAction};
    use server::bot::ir::{analyze_game, extract_ir, score_action};
    use server::city::MoodState;
    use server::map::Terrain;
    use server::playing_actions::PlayingAction;
    use server::recruit::Recruit;
    use server::resource_pile::ResourcePile;
    use server::unit::{Unit, UnitType, Units};

    let params = BotParams::balanced();
    let mut game = server::game_setup::setup_game(
        &GameSetupBuilder::new(2)
            .seed("bot-irrigation-and-pirate-ships".to_string())
            .options(GameOptions {
                civilization: CivSetupOption::ChooseCivilization,
                ..GameOptions::default()
            })
            .build(),
    );
    let first = game.active_player();
    let second = 1 - first;
    game =
        server::board_history::execute(game, Action::ChooseCivilization("Vikings".into()), first)
            .unwrap();
    game = server::board_history::execute(
        game,
        Action::ChooseCivilization("Phoenicia".into()),
        second,
    )
    .unwrap();
    let seat = game.active_player();
    let cap = game.player(seat).cities[0].position;

    // 1. Surround capital with Fertile + Water + Forest (0 Barren tiles!).
    let neighbors = cap.neighbors();
    game.map.tiles.insert(cap, Terrain::Fertile);
    game.map.tiles.insert(neighbors[0], Terrain::Water);
    for &n in &neighbors[1..] {
        game.map.tiles.insert(n, Terrain::Fertile);
    }
    game.player_mut(seat).advances.insert(Advance::Farming);
    game.player_mut(seat).resources = ResourcePile::food(4) + ResourcePile::wood(4);

    let no_barren_ctx = analyze_game(&game, seat, &params);
    assert_eq!(no_barren_ctx.barren_adjacent, 0);
    let irr_action = Action::Playing(PlayingAction::Advance(AdvanceAction::new(
        Advance::Irrigation,
        ResourcePile::food(2),
    )));
    let storage_action = Action::Playing(PlayingAction::Advance(AdvanceAction::new(
        Advance::Storage,
        ResourcePile::food(2),
    )));
    let irr_zero = score_action(
        &extract_ir(&game, seat, &irr_action, &no_barren_ctx, &params),
        &no_barren_ctx,
        &params,
    );
    let storage_score = score_action(
        &extract_ir(&game, seat, &storage_action, &no_barren_ctx, &params),
        &no_barren_ctx,
        &params,
    );
    assert!(
        storage_score > irr_zero + 5.0,
        "Vikings with 0 Barren tiles must prefer useful Mood advance Storage ({storage_score:.2}) over dead Irrigation ({irr_zero:.2})"
    );

    // Once 2 Barren tiles border the city, Irrigation becomes genuinely attractive!
    let mut with_barren = game.clone();
    with_barren.map.tiles.insert(neighbors[1], Terrain::Barren);
    with_barren.map.tiles.insert(neighbors[2], Terrain::Barren);
    let barren_ctx = analyze_game(&with_barren, seat, &params);
    assert_eq!(barren_ctx.barren_adjacent, 2);
    let irr_barren = score_action(
        &extract_ir(&with_barren, seat, &irr_action, &barren_ctx, &params),
        &barren_ctx,
        &params,
    );
    assert!(
        irr_barren > irr_zero + 6.0,
        "Irrigation value should jump sharply when adjacent to Barren tiles ({irr_barren:.2} vs {irr_zero:.2})"
    );

    // 2. With 1 active Settler already on the board and a Pirate blocking our Port,
    //    recruiting 2 Ships beats BOTH a 2nd lone Settler AND throwing 1 lone Ship at the Pirate!
    game.player_mut(seat).cities[0].mood_state = MoodState::Happy;
    game.player_mut(seat).cities[0].pieces.port = Some(seat);
    game.player_mut(seat).cities[0].port_position = Some(neighbors[0]);
    game.player_mut(seat).units = vec![Unit::new(seat, neighbors[1], UnitType::Settler, 1)];
    if let Some(pirates) = game
        .players
        .iter_mut()
        .find(|p| p.civilization.is_pirates())
    {
        let pid = pirates.index;
        pirates
            .units
            .push(Unit::new(pid, neighbors[0], UnitType::Ship, 77));
    }
    let pirate_ctx = analyze_game(&game, seat, &params);
    let mut lone_settler = Units::empty();
    lone_settler += &UnitType::Settler;
    let mut one_ship = Units::empty();
    one_ship += &UnitType::Ship;
    let mut two_ships = Units::empty();
    two_ships += &UnitType::Ship;
    two_ships += &UnitType::Ship;

    let r_settler = Action::Playing(PlayingAction::Recruit(Recruit::new(
        &lone_settler,
        cap,
        ResourcePile::food(2),
    )));
    let r_one_ship = Action::Playing(PlayingAction::Recruit(Recruit::new(
        &one_ship,
        cap,
        ResourcePile::wood(2),
    )));
    let r_two_ships = Action::Playing(PlayingAction::Recruit(Recruit::new(
        &two_ships,
        cap,
        ResourcePile::wood(4),
    )));
    let s_settler = score_action(
        &extract_ir(&game, seat, &r_settler, &pirate_ctx, &params),
        &pirate_ctx,
        &params,
    );
    let s_one_ship = score_action(
        &extract_ir(&game, seat, &r_one_ship, &pirate_ctx, &params),
        &pirate_ctx,
        &params,
    );
    let s_two_ships = score_action(
        &extract_ir(&game, seat, &r_two_ships, &pirate_ctx, &params),
        &pirate_ctx,
        &params,
    );
    assert!(
        s_two_ships > s_settler + 5.0 && s_two_ships > s_one_ship + 8.0,
        "2 Ships onto a Pirate-blocked Port ({s_two_ships:.2}) must decisively beat a redundant 2nd lone Settler ({s_settler:.2}) and 1 lone Ship ({s_one_ship:.2})"
    );
}

#[test]
fn bot_prioritizes_writing_over_unnecessary_fortress_spam_in_safe_cities() {
    use server::action::Action;
    use server::advance::{Advance, AdvanceAction};
    use server::bot::eval::evaluate_state;
    use server::bot::ir::{analyze_game, extract_ir, score_action};
    use server::city_pieces::Building;
    use server::construct::Construct;
    use server::playing_actions::PlayingAction;
    use server::resource_pile::ResourcePile;

    let params = BotParams::balanced();
    let mut game = server::game_setup::setup_game(
        &GameSetupBuilder::new(2)
            .seed("bot-writing-over-fortress".to_string())
            .options(GameOptions {
                civilization: CivSetupOption::ChooseCivilization,
                ..GameOptions::default()
            })
            .build(),
    );
    let first = game.active_player();
    let second = 1 - first;
    game = server::board_history::execute(game, Action::ChooseCivilization("Egypt".into()), first)
        .unwrap();
    game =
        server::board_history::execute(game, Action::ChooseCivilization("Greece".into()), second)
            .unwrap();
    let seat = game.active_player();
    let cap = game.player(seat).cities[0].position;

    // Egypt has 2 cities, Tactics (can build Fortress), NO Writing/Bartering/Myths/Fishing,
    // and enough resources to either Research(Writing) OR Construct(Fortress) in its safe capital.
    let second_pos = cap.neighbors()[0];
    game.map
        .tiles
        .insert(second_pos, server::map::Terrain::Fertile);
    game.player_mut(seat)
        .cities
        .push(server::city::City::new(seat, second_pos));
    game.player_mut(seat).advances.insert(Advance::Tactics);
    game.player_mut(seat).advances.insert(Advance::Storage);
    game.player_mut(seat).advances.insert(Advance::Irrigation);
    game.player_mut(seat).advances.insert(Advance::Husbandry);
    game.player_mut(seat).resources = ResourcePile::food(2)
        + ResourcePile::wood(2)
        + ResourcePile::ore(2)
        + ResourcePile::ideas(2);

    let ctx = analyze_game(&game, seat, &params);
    assert!(!ctx.has_econ_building_tech);
    assert!(ctx.fortress_needed_cities.is_empty());

    let research_writing = Action::Playing(PlayingAction::Advance(AdvanceAction::new(
        Advance::Writing,
        ResourcePile::ideas(2),
    )));
    let build_fortress = Action::Playing(PlayingAction::Construct(Construct::new(
        cap,
        Building::Fortress,
        ResourcePile::food(1) + ResourcePile::wood(1) + ResourcePile::ore(1),
    )));

    let ir_writing = score_action(
        &extract_ir(&game, seat, &research_writing, &ctx, &params),
        &ctx,
        &params,
    );
    let ir_fortress = score_action(
        &extract_ir(&game, seat, &build_fortress, &ctx, &params),
        &ctx,
        &params,
    );
    assert!(
        ir_writing > ir_fortress + 6.0,
        "IR must strongly prefer Writing ({ir_writing:.2}) over an unnecessary safe-city Fortress ({ir_fortress:.2})"
    );

    let after_writing =
        server::board_history::execute(game.clone(), research_writing, seat).unwrap();
    let after_fortress = server::board_history::execute(game, build_fortress, seat).unwrap();
    let v_writing = evaluate_state(&after_writing, seat, &params);
    let v_fortress = evaluate_state(&after_fortress, seat, &params);
    assert!(
        v_writing > v_fortress + 4.0,
        "state eval must decisively prefer researching Writing ({v_writing:.2}) over building a useless safe-city Fortress ({v_fortress:.2})"
    );
}

#[test]
fn bot_handles_objective_progress_safe_fortress_diminishing_returns_and_sea_embark_disembark() {
    use server::action::Action;
    use server::bot::candidates::generate_candidates;
    use server::bot::eval::evaluate_state;
    use server::bot::ir::analyze_game;
    use server::city::MoodState;
    use server::map::Terrain;
    use server::movement::MovementAction;
    use server::unit::{Unit, UnitType};

    let params = BotParams::balanced();
    let mut game = server::game_setup::setup_game(
        &GameSetupBuilder::new(2)
            .seed("bot-objectives-and-sea-transport".to_string())
            .options(GameOptions {
                civilization: CivSetupOption::ChooseCivilization,
                ..GameOptions::default()
            })
            .build(),
    );
    let first = game.active_player();
    let second = 1 - first;
    game =
        server::board_history::execute(game, Action::ChooseCivilization("Vikings".into()), first)
            .unwrap();
    game = server::board_history::execute(
        game,
        Action::ChooseCivilization("Phoenicia".into()),
        second,
    )
    .unwrap();
    let seat = game.active_player();
    let cap = game.player(seat).cities[0].position;

    // 1. Safe Fortress diminishing returns: adding a 2nd safe Fortress yields strictly less
    //    eval gain than the 1st safe Fortress!
    let second_pos = cap.neighbors()[0];
    game.map.tiles.insert(second_pos, Terrain::Fertile);
    game.player_mut(seat)
        .cities
        .push(server::city::City::new(seat, second_pos));
    let v0 = evaluate_state(&game, seat, &params);
    let mut one_fort = game.clone();
    one_fort.player_mut(seat).cities[0].pieces.fortress = Some(seat);
    let v1 = evaluate_state(&one_fort, seat, &params);
    let mut two_forts = one_fort.clone();
    two_forts.player_mut(seat).cities[1].pieces.fortress = Some(seat);
    let v2 = evaluate_state(&two_forts, seat, &params);
    let gain_1st = v1 - v0;
    let gain_2nd = v2 - v1;
    assert!(
        gain_1st > gain_2nd + 1.5,
        "2nd safe Fortress must have steep diminishing returns vs 1st ({gain_1st:.2} vs {gain_2nd:.2})"
    );

    // 2. Private Objective-card awareness: holding a status-phase Objective card that checks
    //    Happy cities / advances rewards meeting it in `evaluate_state`!
    if let Some(happy_obj_card) = (1u8..=40).find(|&id| {
        game.cache.get_objective_cards().iter().any(|c| {
            c.id == id
                && c.objectives.iter().any(|o| {
                    !matches!(o.get_type(), server::objective_card::ObjectiveType::Instant)
                        && o.description.to_lowercase().contains("happy")
                })
        })
    }) {
        let mut obj_game = game.clone();
        obj_game.player_mut(seat).objective_cards = vec![happy_obj_card];
        obj_game.player_mut(seat).cities[0].mood_state = MoodState::Neutral;
        obj_game.player_mut(seat).cities[1].mood_state = MoodState::Neutral;
        let neutral_with_card = evaluate_state(&obj_game, seat, &params);
        let mut no_card = obj_game.clone();
        no_card.player_mut(seat).objective_cards.clear();
        let neutral_no_card = evaluate_state(&no_card, seat, &params);

        obj_game.player_mut(seat).cities[0].mood_state = MoodState::Happy;
        obj_game.player_mut(seat).cities[1].mood_state = MoodState::Happy;
        no_card.player_mut(seat).cities[0].mood_state = MoodState::Happy;
        no_card.player_mut(seat).cities[1].mood_state = MoodState::Happy;
        let happy_delta_with_card = evaluate_state(&obj_game, seat, &params) - neutral_with_card;
        let happy_delta_no_card = evaluate_state(&no_card, seat, &params) - neutral_no_card;
        assert!(
            happy_delta_with_card > happy_delta_no_card + 0.8,
            "holding a Happy-city Objective card must amplify the eval gain of making cities Happy ({happy_delta_with_card:.2} vs {happy_delta_no_card:.2})"
        );
    }

    // 3. Sea transport candidates: generate BOTH Embark (coastal Settler -> adjacent Ship)
    //    AND Disembark (carried Settler aboard Ship -> adjacent island land tile)!
    let sea_hex = cap.neighbors()[1];
    let island_hex = sea_hex
        .neighbors()
        .into_iter()
        .find(|&n| n != cap && !cap.is_neighbor(n))
        .unwrap();
    game.map.tiles.insert(cap, Terrain::Fertile);
    game.map.tiles.insert(sea_hex, Terrain::Water);
    game.map.tiles.insert(island_hex, Terrain::Fertile);
    game.player_mut(seat).units = vec![
        Unit::new(seat, cap, UnitType::Settler, 10),
        Unit::new(seat, sea_hex, UnitType::Ship, 11),
    ];
    game.player_mut(seat).next_unit_id = 12;
    let ctx_embark = analyze_game(&game, seat, &params);
    let embark_cands = generate_candidates(&game, seat, &ctx_embark, &params);
    assert!(
        embark_cands.iter().any(|a| matches!(
            a,
            Action::Movement(MovementAction::Move(m))
                if m.units == vec![10] && m.destination == sea_hex && m.embark_carrier_id == Some(11)
        )),
        "bot must generate Embark candidate for coastal Settler onto adjacent friendly Ship"
    );

    // Now put Settler #10 aboard Ship #11 and verify Disembark onto island_hex is generated!
    let mut carried_settler = Unit::new(seat, sea_hex, UnitType::Settler, 10);
    carried_settler.carrier_id = Some(11);
    game.player_mut(seat).units = vec![
        carried_settler,
        Unit::new(seat, sea_hex, UnitType::Ship, 11),
    ];
    let ctx_disembark = analyze_game(&game, seat, &params);
    let disembark_cands = generate_candidates(&game, seat, &ctx_disembark, &params);
    assert!(
        disembark_cands.iter().any(|a| matches!(
            a,
            Action::Movement(MovementAction::Move(m))
                if m.units == vec![10] && m.destination == island_hex
        )),
        "bot must generate Disembark candidate for carried Settler onto adjacent island tile"
    );
}

#[test]
fn bot_avoids_walking_army_with_leader_into_stronger_adjacent_human_stack() {
    use server::action::Action;
    use server::bot::eval::evaluate_state;
    use server::map::Terrain;
    use server::unit::{Unit, UnitType};

    let params = BotParams::balanced();
    let mut game = server::game_setup::setup_game(
        &GameSetupBuilder::new(2)
            .seed("bot-no-leader-ambush".to_string())
            .options(GameOptions {
                civilization: CivSetupOption::ChooseCivilization,
                ..GameOptions::default()
            })
            .build(),
    );
    let first = game.active_player();
    let second = 1 - first;
    game =
        server::board_history::execute(game, Action::ChooseCivilization("Babylonia".into()), first)
            .unwrap();
    game =
        server::board_history::execute(game, Action::ChooseCivilization("Vikings".into()), second)
            .unwrap();
    let seat = game.active_player();
    let opp = 1 - seat;
    let cap = game.player(seat).cities[0].position;
    let open_hex = cap.neighbors()[0];
    let enemy_hex = open_hex
        .neighbors()
        .into_iter()
        .find(|&n| n != cap && !cap.is_neighbor(n))
        .unwrap();
    game.map.tiles.insert(open_hex, Terrain::Fertile);
    game.map.tiles.insert(enemy_hex, Terrain::Fertile);

    // Enemy has a 4-unit stack (2 Infantry + 2 Cavalry) adjacent to `open_hex`!
    game.player_mut(opp).units = vec![
        Unit::new(opp, enemy_hex, UnitType::Infantry, 50),
        Unit::new(opp, enemy_hex, UnitType::Infantry, 51),
        Unit::new(opp, enemy_hex, UnitType::Cavalry, 52),
        Unit::new(opp, enemy_hex, UnitType::Cavalry, 53),
    ];

    // Safe state: Babylonia keeps Leader + Infantry inside its Fortress city `cap`.
    let leader = game.player(seat).available_leaders[0];
    game.player_mut(seat).cities[0].pieces.fortress = Some(seat);
    game.player_mut(seat).units = vec![
        Unit::new(seat, cap, UnitType::Leader(leader), 10),
        Unit::new(seat, cap, UnitType::Infantry, 11),
    ];
    let safe_val = evaluate_state(&game, seat, &params);

    // Ambush trap state: Babylonia walks Leader + Infantry out into `open_hex` right next to 4 Vikings!
    let mut exposed = game.clone();
    exposed.player_mut(seat).units[0].position = open_hex;
    exposed.player_mut(seat).units[1].position = open_hex;
    let exposed_val = evaluate_state(&exposed, seat, &params);

    assert!(
        safe_val > exposed_val + 15.0,
        "bot must heavily penalize walking Leader+Infantry into an open hex adjacent to a 4-unit human stack ({safe_val:.2} vs {exposed_val:.2})"
    );
}

#[test]
fn bot_preserves_happy_city_instead_of_double_activating_for_routine_collect() {
    use server::action::Action;
    use server::bot::candidates::generate_candidates;
    use server::bot::eval::evaluate_state;
    use server::bot::ir::analyze_game;
    use server::city::MoodState;
    use server::playing_actions::PlayingAction;

    let params = BotParams::balanced();
    let mut game = server::game_setup::setup_game(
        &GameSetupBuilder::new(2)
            .seed("bot-preserve-happy-city".to_string())
            .options(GameOptions {
                civilization: CivSetupOption::ChooseCivilization,
                ..GameOptions::default()
            })
            .build(),
    );
    let first = game.active_player();
    let second = 1 - first;
    game =
        server::board_history::execute(game, Action::ChooseCivilization("Babylonia".into()), first)
            .unwrap();
    game =
        server::board_history::execute(game, Action::ChooseCivilization("Vikings".into()), second)
            .unwrap();
    let seat = game.active_player();
    let cap = game.player(seat).cities[0].position;
    game.player_mut(seat).cities[0].mood_state = MoodState::Happy;
    game.player_mut(seat).cities[0].activations = 1; // Already activated once this turn!
    game.actions_left = 1;

    let ctx = analyze_game(&game, seat, &params);
    let double_collect = generate_candidates(&game, seat, &ctx, &params)
        .into_iter()
        .find(|a| {
            matches!(
                a,
                Action::Playing(PlayingAction::Collect(c)) if c.city_position == cap
            )
        })
        .expect("legal 2nd Collect at Happy capital");

    let before_val = evaluate_state(&game, seat, &params);
    let after_double = server::board_history::execute(game, double_collect, seat).unwrap();
    assert_eq!(
        after_double.player(seat).cities[0].mood_state,
        MoodState::Neutral
    );
    let after_val = evaluate_state(&after_double, seat, &params);

    assert!(
        before_val > after_val + 2.0,
        "double-activating a Happy capital for a routine 2-resource Collect must lose eval ({before_val:.2} vs {after_val:.2})"
    );
}

#[test]
fn bot_marches_out_to_conquer_barbarian_cities_generates_3_unit_recruits_and_values_influence() {
    use server::action::Action;
    use server::advance::Advance;
    use server::bot::candidates::generate_candidates;
    use server::bot::eval::evaluate_state;
    use server::bot::ir::{analyze_game, extract_ir, score_action};
    use server::city::MoodState;
    use server::map::Terrain;
    use server::movement::{MoveUnits, MovementAction};
    use server::playing_actions::PlayingAction;
    use server::resource_pile::ResourcePile;
    use server::unit::{Unit, UnitType};

    let params = BotParams::balanced();
    let mut game = server::game_setup::setup_game(
        &GameSetupBuilder::new(2)
            .seed("bot-barb-march-3recruit-influence".to_string())
            .options(GameOptions {
                civilization: CivSetupOption::ChooseCivilization,
                ..GameOptions::default()
            })
            .build(),
    );
    let first = game.active_player();
    let second = 1 - first;
    game = server::board_history::execute(game, Action::ChooseCivilization("Rome".into()), first)
        .unwrap();
    game =
        server::board_history::execute(game, Action::ChooseCivilization("Greece".into()), second)
            .unwrap();
    let seat = game.active_player();
    let opp = 1 - seat;
    let cap = game.player(seat).cities[0].position;

    // 1. Place a Barbarian city 2 hexes away -> capital is in `threatened_cities`, yet marching
    //    a 2-Infantry stack OUT toward the Barbarian city must be rewarded (NOT trapped by -6.4)!
    let mid = cap.neighbors()[0];
    let barb_pos = mid
        .neighbors()
        .into_iter()
        .find(|&n| n != cap && !cap.is_neighbor(n))
        .unwrap();
    game.map.tiles.insert(mid, Terrain::Fertile);
    game.map.tiles.insert(barb_pos, Terrain::Fertile);
    game.player_mut(seat).advances.insert(Advance::Tactics);
    game.player_mut(seat).units = vec![
        Unit::new(seat, cap, UnitType::Infantry, 10),
        Unit::new(seat, cap, UnitType::Infantry, 11),
    ];
    game.player_mut(seat).next_unit_id = 12;
    let barb_idx = game
        .players
        .iter()
        .find(|p| p.civilization.is_barbarian())
        .unwrap()
        .index;
    game.player_mut(barb_idx)
        .cities
        .push(server::city::City::new(barb_idx, barb_pos));
    game.player_mut(barb_idx)
        .units
        .push(Unit::new(barb_idx, barb_pos, UnitType::Infantry, 88));

    let ctx = analyze_game(&game, seat, &params);
    assert_eq!(ctx.human_opponents_count, 1);
    let march = Action::Movement(MovementAction::Move(MoveUnits::new(
        vec![10, 11],
        mid,
        None,
        ResourcePile::empty(),
    )));
    let march_score = score_action(
        &extract_ir(&game, seat, &march, &ctx, &params),
        &ctx,
        &params,
    );
    assert!(
        march_score > 1.0,
        "2-Infantry stack marching out toward Barbarian city must be positively scored, not trapped ({march_score:.2})"
    );

    // 2. Size-3 effective capacity city generates 3-unit batch recruit candidates!
    let mut rec_game = game.clone();
    rec_game.player_mut(seat).cities[0].mood_state = MoodState::Happy;
    rec_game.player_mut(seat).cities[0].pieces.academy = Some(seat);
    rec_game.player_mut(seat).resources = ResourcePile::food(4) + ResourcePile::ore(4);
    let rec_ctx = analyze_game(&rec_game, seat, &params);
    let cands = generate_candidates(&rec_game, seat, &rec_ctx, &params);
    assert!(
        cands.iter().any(|a| matches!(
            a,
            Action::Playing(PlayingAction::Recruit(r)) if r.units.amount() == 3
        )),
        "Happy size-2 city (capacity 3) must generate 3-unit batch recruit candidates"
    );

    // 3. Owning an influenced foreign building inside opponent's city adds strong eval value!
    let before_inf = evaluate_state(&game, seat, &params);
    let mut after_inf = game.clone();
    after_inf.player_mut(opp).cities[0].pieces.academy = Some(seat);
    let after_inf_val = evaluate_state(&after_inf, seat, &params);
    assert!(
        after_inf_val > before_inf + 4.5,
        "owning an influenced building in opponent's city must strongly boost eval ({after_inf_val:.2} vs {before_inf:.2})"
    );
}

#[test]
fn bot_smart_payment_spends_ideas_over_food_for_advances_and_spends_capped_gold_during_recruit() {
    use server::action::Action;
    use server::advance::Advance;
    use server::bot::candidates::generate_candidates;
    use server::bot::ir::analyze_game;
    use server::playing_actions::PlayingAction;
    use server::resource_pile::ResourcePile;

    let params = BotParams::balanced();
    let mut game = server::game_setup::setup_game(
        &GameSetupBuilder::new(2)
            .seed("bot-smart-payment".to_string())
            .options(GameOptions {
                civilization: CivSetupOption::ChooseCivilization,
                ..GameOptions::default()
            })
            .build(),
    );
    let first = game.active_player();
    let second = 1 - first;
    game = server::board_history::execute(game, Action::ChooseCivilization("Rome".into()), first)
        .unwrap();
    game =
        server::board_history::execute(game, Action::ChooseCivilization("Greece".into()), second)
            .unwrap();
    let seat = game.active_player();

    // 1. With Storage (limit 7), holding 2 Food + 2 Ideas:
    //    Researching Writing should spend narrow-purpose 2 Ideas (NOT multi-use 2 Food as
    //    `first_valid_payment` does!).
    game.player_mut(seat).resource_limit.food = 7;
    game.player_mut(seat).resources = ResourcePile::food(2) + ResourcePile::ideas(2);
    let ctx1 = analyze_game(&game, seat, &params);
    let cands1 = generate_candidates(&game, seat, &ctx1, &params);
    let writing = cands1
        .into_iter()
        .find_map(|a| match a {
            Action::Playing(PlayingAction::Advance(adv)) if adv.advance == Advance::Writing => {
                Some(adv)
            }
            _ => None,
        })
        .expect("Writing candidate");
    assert_eq!(
        writing.payment,
        ResourcePile::ideas(2),
        "smart_payment must spend 2 Ideas instead of 2 Food on Advance (got {:?})",
        writing.payment
    );

    // 2. Sitting at capped 7/7 Gold (resource_limit.gold == 7) with only 1 Food + 1 Ore:
    //    Recruiting 1 Infantry (1 Food + 1 Ore) should spend capped Gold instead of hoarding 7/7 Gold!
    game.player_mut(seat).resource_limit.gold = 7;
    game.player_mut(seat).resources =
        ResourcePile::food(1) + ResourcePile::ore(1) + ResourcePile::gold(7);
    let ctx2 = analyze_game(&game, seat, &params);
    let cands2 = generate_candidates(&game, seat, &ctx2, &params);
    let recruit_inf = cands2
        .into_iter()
        .find_map(|a| match a {
            Action::Playing(PlayingAction::Recruit(r))
                if r.units.infantry == 1 && r.units.amount() == 1 =>
            {
                Some(r)
            }
            _ => None,
        })
        .expect("1 Infantry recruit candidate");
    assert!(
        recruit_inf.payment.gold >= 1,
        "at capped 7/7 Gold with scarce 1 Food + 1 Ore, smart_payment must spend capped Gold during Recruit (got {:?})",
        recruit_inf.payment
    );
}

#[test]
fn bot_generates_ship_to_ship_relay_multi_payments_and_valid_nn_features_and_cocvn_roundtrip() {
    use server::action::Action;
    use server::advance::Advance;
    use server::bot::candidates::generate_candidates;
    use server::bot::features::{FEATURE_DIM, extract_features};
    use server::bot::ir::analyze_game;
    use server::bot::nn::ClashValueNet;
    use server::map::Terrain;
    use server::movement::MovementAction;
    use server::playing_actions::PlayingAction;
    use server::resource_pile::ResourcePile;
    use server::unit::{Unit, UnitType};

    let params = BotParams::balanced();
    let mut game = server::game_setup::setup_game(
        &GameSetupBuilder::new(2)
            .seed("bot-sea-relay-and-nn".to_string())
            .options(GameOptions {
                civilization: CivSetupOption::ChooseCivilization,
                ..GameOptions::default()
            })
            .build(),
    );
    let first = game.active_player();
    let second = 1 - first;
    game =
        server::board_history::execute(game, Action::ChooseCivilization("Vikings".into()), first)
            .unwrap();
    game = server::board_history::execute(
        game,
        Action::ChooseCivilization("Phoenicia".into()),
        second,
    )
    .unwrap();
    let seat = game.active_player();
    let cap = game.player(seat).cities[0].position;

    // 1. Multi-payment agency: with 2 Food + 2 Ideas (limit 7), Writing emits BOTH 2 Ideas AND
    //    at least one distinct alternative payment so lookahead & NN can choose!
    game.player_mut(seat).resource_limit.food = 7;
    game.player_mut(seat).resources = ResourcePile::food(2) + ResourcePile::ideas(2);
    let ctx_pay = analyze_game(&game, seat, &params);
    let writing_payments: Vec<ResourcePile> = generate_candidates(&game, seat, &ctx_pay, &params)
        .into_iter()
        .filter_map(|a| match a {
            Action::Playing(PlayingAction::Advance(adv)) if adv.advance == Advance::Writing => {
                Some(adv.payment)
            }
            _ => None,
        })
        .collect();
    assert!(
        writing_payments.len() >= 2,
        "expected >=2 distinct payment variants for Writing (got {writing_payments:?})"
    );
    assert_eq!(writing_payments[0], ResourcePile::ideas(2));

    // 2. Ship-to-ship relay: Ship #10 carries Infantry #12 on `sea1`, Ship #11 is an empty
    //    unmoved ship on `sea1` -> candidates must include Ship #11 sailing to `sea2` with
    //    `transport_units: Some(vec![12])`!
    let sea1 = cap.neighbors()[0];
    let sea2 = sea1
        .neighbors()
        .into_iter()
        .find(|&n| n != cap && !cap.is_neighbor(n))
        .unwrap();
    game.map.tiles.insert(sea1, Terrain::Water);
    game.map.tiles.insert(sea2, Terrain::Water);
    game.player_mut(seat).advances.insert(Advance::Tactics);
    let mut inf = Unit::new(seat, sea1, UnitType::Infantry, 12);
    inf.carrier_id = Some(10);
    game.player_mut(seat).units = vec![
        Unit::new(seat, sea1, UnitType::Ship, 10),
        Unit::new(seat, sea1, UnitType::Ship, 11),
        inf,
    ];
    game.player_mut(seat).next_unit_id = 13;
    let ctx_relay = analyze_game(&game, seat, &params);
    let relay_cands = generate_candidates(&game, seat, &ctx_relay, &params);
    assert!(
        relay_cands.iter().any(|a| matches!(
            a,
            Action::Movement(MovementAction::Move(m))
                if m.units == vec![11]
                    && m.destination == sea2
                    && m.transport_units.as_deref() == Some(&[12][..])
        )),
        "bot must generate ship-to-ship relay move (`transport_units: Some([12])`) for Ship #11"
    );

    // 3. Feature extraction: 192 finite features, invariant to secret stripping!
    let f_full = extract_features(&game, seat);
    let visible = server::game_api::strip_secret(game.clone(), Some(seat));
    let f_vis = extract_features(&visible, seat);
    assert_eq!(f_full.len(), FEATURE_DIM);
    assert!(f_full.iter().all(|v| v.is_finite()));
    assert_eq!(
        f_full, f_vis,
        "NN features must never inspect hidden secrets"
    );

    // 4. Synthetic COCVN v1 binary roundtrip & inference check!
    let (h, m, rb) = (16usize, 8usize, 1usize);
    let mut buf: Vec<u8> = Vec::new();
    buf.extend_from_slice(b"COCVN");
    for v in [1u32, FEATURE_DIM as u32, h as u32, m as u32, rb as u32] {
        buf.extend_from_slice(&v.to_le_bytes());
    }
    let push_zeros = |b: &mut Vec<u8>, n: usize, val: f32| {
        for _ in 0..n {
            b.extend_from_slice(&val.to_le_bytes());
        }
    };
    push_zeros(&mut buf, FEATURE_DIM, 0.0); // mean
    push_zeros(&mut buf, FEATURE_DIM, 1.0); // inv_std
    push_zeros(&mut buf, h * FEATURE_DIM + h, 0.01); // fc_in
    push_zeros(&mut buf, h * h + h, 0.01); // rb.a
    push_zeros(&mut buf, h * h + h, 0.01); // rb.b
    push_zeros(&mut buf, m * h + m, 0.01); // fc_mid
    push_zeros(&mut buf, 3 * m + 3, 0.01); // head

    let net = ClashValueNet::from_bytes(&buf).expect("parse synthetic COCVN v1");
    let out = net.predict(&f_full);
    assert!(out.iter().all(|v| v.is_finite()));
    assert!(net.score_state(&game, seat).is_finite());
    assert!(ClashValueNet::from_bytes(&buf[..10]).is_err());
}

#[test]
fn bot_generates_four_unit_varied_dice_mixes_and_five_unit_xerxes_recruits() {
    use server::action::Action;
    use server::advance::Advance;
    use server::bot::candidates::generate_candidates;
    use server::bot::ir::analyze_game;
    use server::city::MoodState;
    use server::game_setup::setup_game;
    use server::leader::Leader;
    use server::playing_actions::PlayingAction;
    use server::resource_pile::ResourcePile;

    let mut game = setup_game(
        &GameSetupBuilder::new(2)
            .seed("xerxes-5-unit".into())
            .options(GameOptions {
                civilization: CivSetupOption::ChooseCivilization,
                ..GameOptions::default()
            })
            .build(),
    );
    let first = game.active_player();
    let second = 1 - first;
    game = server::board_history::execute(game, Action::ChooseCivilization("Persia".into()), first)
        .unwrap();
    game = server::board_history::execute(game, Action::ChooseCivilization("Rome".into()), second)
        .unwrap();

    let seat = game.active_player();
    let seat = if game.player(seat).civilization.name == "Persia" {
        seat
    } else {
        game = server::board_history::execute(game, Action::Playing(PlayingAction::EndTurn), seat)
            .unwrap();
        game.active_player()
    };
    assert_eq!(game.player(seat).civilization.name, "Persia");

    // Give Persia a Happy Size-4 city with Market (capacity 5!, unlocks Cavalry + Elephants)
    // and plenty of resources.
    let city_pos = game.player(seat).cities[0].position;
    {
        let p = game.player_mut(seat);
        p.advances.insert(Advance::Tactics);
        p.advances.insert(Advance::Bartering);
        p.units
            .retain(|u| !u.is_army_unit() || u.position != city_pos);
        let c = p.get_city_mut(city_pos);
        c.pieces.market = Some(seat);
        c.pieces.fortress = Some(seat);
        c.pieces.temple = Some(seat);
        c.mood_state = MoodState::Happy; // size 4 + Happy = capacity 5!
        p.resources = ResourcePile::new(7, 7, 7, 7, 7, 4, 4);
    }

    let params = BotParams::balanced();
    let ctx = analyze_game(&game, seat, &params);
    let cands = generate_candidates(&game, seat, &ctx, &params);

    // 1. Varied 4-unit dice-effect mix (e.g. 2 Inf + 1 Cav + 1 Ele = 4 units!).
    assert!(
        cands.iter().any(|a| matches!(
            a,
            Action::Playing(PlayingAction::Recruit(r))
                if r.city_position == city_pos
                    && r.units.amount() == 4
                    && r.units.infantry >= 1
                    && r.units.cavalry >= 1
                    && r.units.elephants >= 1
        )),
        "bot must generate 4-unit varied-dice mixes (Infantry + Cavalry + Elephant)"
    );

    // 2. 5-unit Xerxes stack in one Recruit action (Xerxes + 4 army units = 5!).
    assert!(
        cands.iter().any(|a| matches!(
            a,
            Action::Playing(PlayingAction::Recruit(r))
                if r.city_position == city_pos
                    && r.units.leader == Some(Leader::Xerxes)
                    && r.units.amount() == 5
        )),
        "bot must generate 5-unit Xerxes batch recruit (Xerxes + 4 army units)"
    );

    // 3. Multiple distinct available leaders offered (not just `available_leaders.first()`).
    let leaders_seen: std::collections::HashSet<Leader> = cands
        .iter()
        .filter_map(|a| match a {
            Action::Playing(PlayingAction::Recruit(r)) => r.units.leader,
            _ => None,
        })
        .collect();
    assert!(
        leaders_seen.len() >= 2,
        "bot must consider all available leaders, saw only: {leaders_seen:?}"
    );
}

#[test]
fn bot_presses_elite_armies_guards_coastal_cities_values_action_engines_and_times_cards() {
    use server::action::Action;
    use server::advance::Advance;
    use server::bot::eval::evaluate_state;
    use server::bot::ir::{analyze_game, extract_ir, score_action};
    use server::bot::params::BotParams;
    use server::city::{City, MoodState};
    use server::map::Terrain;
    use server::playing_actions::{PlayingAction, PlayingActionType};
    use server::resource_pile::ResourcePile;
    use server::unit::{Unit, UnitType};

    let params = BotParams::balanced();
    let mut game = server::game_setup::setup_game(
        &GameSetupBuilder::new(2)
            .seed("bot-groovy-study".to_string())
            .options(GameOptions {
                civilization: CivSetupOption::Random,
                ..Default::default()
            })
            .build(),
    );
    // Advance past setup if needed so both seats have capitals & regular playing state.
    while !matches!(game.state, server::game::GameState::Playing) {
        let p = game.current_player_index;
        game = server::bot::execute_ai_move(game, p, &params).unwrap();
    }
    game.age = 4;
    game.round = 1;
    game.current_player_index = 0;
    game.actions_left = 3;

    // 1. Forward army pressure: Xerxes + 2 Elephants + 1 Cavalry moving from rear capital
    //    closer to a defended enemy city must gain clear positive state evaluation!
    let rear = game.player(0).cities[0].position;
    let enemy_city = game.player(1).cities[0].position;
    let step_toward = rear
        .neighbors()
        .into_iter()
        .min_by_key(|&n| n.distance(enemy_city))
        .expect("neighbor toward enemy");
    game.map.tiles.insert(step_toward, Terrain::Fertile);
    assert!(step_toward.distance(enemy_city) < rear.distance(enemy_city));
    game.player_mut(0).advances.insert(Advance::Tactics);
    game.player_mut(0).units.clear();
    let mut base_id = 500u32;
    let own_leader = game.player(0).civilization.leaders[0].leader;
    for ut in [
        UnitType::Leader(own_leader),
        UnitType::Elephant,
        UnitType::Elephant,
        UnitType::Cavalry,
    ] {
        game.player_mut(0)
            .units
            .push(Unit::new(0, rear, ut, base_id));
        base_id += 1;
    }
    game.player_mut(0).next_unit_id = base_id + 10;
    // Give enemy 3 Infantry + Fortress at enemy_city (`def_s ≈ 4.5` — previously caused 0 pressure!).
    game.player_mut(1).units.clear();
    for i in 0..3u32 {
        game.player_mut(1)
            .units
            .push(Unit::new(1, enemy_city, UnitType::Infantry, 600 + i));
    }
    game.player_mut(1).cities[0].pieces.fortress = Some(1);

    let rear_val = evaluate_state(&game, 0, &params);
    let mut moved = game.clone();
    for u in &mut moved.player_mut(0).units {
        u.position = step_toward;
    }
    let forward_val = evaluate_state(&moved, 0, &params);
    assert!(
        forward_val > rear_val + 2.0,
        "Xerxes + 2 Elephants + Cavalry moving toward defended enemy city must gain pressure value ({forward_val:.2} vs {rear_val:.2})"
    );

    // 2. Amphibious coastal city threat: rival human with 2 Ships + Navigation + coastal Infantry
    //    must threaten our empty size-4 coastal city and heavily penalize leaving it empty!
    let mut coastal_game = game.clone();
    let coast_pos = rear;
    let sea_adj = coast_pos.neighbors()[0];
    coastal_game.map.tiles.insert(sea_adj, Terrain::Water);
    coastal_game.player_mut(0).cities[0].pieces.port = Some(0);
    coastal_game.player_mut(0).cities[0].pieces.academy = Some(0);
    coastal_game.player_mut(0).cities[0].pieces.market = Some(0);
    coastal_game.player_mut(0).units.clear();

    let enemy_sea = enemy_city.neighbors()[0];
    coastal_game.map.tiles.insert(enemy_sea, Terrain::Water);
    coastal_game
        .player_mut(1)
        .advances
        .insert(Advance::Navigation);
    coastal_game
        .player_mut(1)
        .advances
        .insert(Advance::WarShips);
    coastal_game
        .player_mut(1)
        .units
        .push(Unit::new(1, enemy_sea, UnitType::Ship, 700));
    coastal_game
        .player_mut(1)
        .units
        .push(Unit::new(1, enemy_sea, UnitType::Ship, 701));
    let sea_ctx = analyze_game(&coastal_game, 0, &params);
    assert!(
        sea_ctx
            .coastal_sea_threats
            .get(&coast_pos)
            .copied()
            .unwrap_or(0.0)
            > 0.5,
        "rival Ships + Navigation + Infantry must register coastal_sea_threats"
    );
    assert!(
        sea_ctx.threatened_cities.contains(&coast_pos),
        "undefended coastal city under rival fleet must be in threatened_cities"
    );
    let empty_coast_val = evaluate_state(&coastal_game, 0, &params);
    let mut garrisoned_coast = coastal_game.clone();
    garrisoned_coast
        .player_mut(0)
        .units
        .push(Unit::new(0, coast_pos, UnitType::Infantry, 800));
    let garrisoned_val = evaluate_state(&garrisoned_coast, 0, &params);
    assert!(
        garrisoned_val > empty_coast_val + 8.0,
        "leaving a size-4 coastal city empty under an enemy fleet must be heavily penalized ({empty_coast_val:.2} vs {garrisoned_val:.2})"
    );

    // 3. Action-economy engines (`Absolute Power`, `Free Economy`, `Arts` <-> `Theaters`)
    //    and preferring `Arts` over paid main-action Cultural Influence without `Arts`!
    let mut eng_game = game.clone();
    eng_game
        .player_mut(0)
        .advances
        .insert(Advance::Totalitarianism);
    eng_game.player_mut(0).advances.insert(Advance::Arts);
    eng_game.player_mut(0).resources = ResourcePile::new(3, 3, 3, 3, 2, 2, 2);
    let eng_ctx = analyze_game(&eng_game, 0, &params);
    let abs_score = score_action(
        &extract_ir(
            &eng_game,
            0,
            &Action::Playing(PlayingAction::Advance(server::advance::AdvanceAction::new(
                Advance::AbsolutePower,
                ResourcePile::ideas(2),
            ))),
            &eng_ctx,
            &params,
        ),
        &eng_ctx,
        &params,
    );
    let plain_score = score_action(
        &extract_ir(
            &eng_game,
            0,
            &Action::Playing(PlayingAction::Advance(server::advance::AdvanceAction::new(
                Advance::Medicine,
                ResourcePile::ideas(2),
            ))),
            &eng_ctx,
            &params,
        ),
        &eng_ctx,
        &params,
    );
    assert!(
        abs_score > plain_score + 4.0,
        "Absolute Power must strongly outscore an ordinary advance ({abs_score:.2} vs {plain_score:.2})"
    );
    // With `Absolute Power`, `Theaters` gets the Mood-fuel flywheel boost!
    let theaters_before = score_action(
        &extract_ir(
            &eng_game,
            0,
            &Action::Playing(PlayingAction::Advance(server::advance::AdvanceAction::new(
                Advance::Theaters,
                ResourcePile::ideas(2),
            ))),
            &eng_ctx,
            &params,
        ),
        &eng_ctx,
        &params,
    );
    eng_game
        .player_mut(0)
        .advances
        .insert(Advance::AbsolutePower);
    let eng_ctx2 = analyze_game(&eng_game, 0, &params);
    let theaters_after = score_action(
        &extract_ir(
            &eng_game,
            0,
            &Action::Playing(PlayingAction::Advance(server::advance::AdvanceAction::new(
                Advance::Theaters,
                ResourcePile::ideas(2),
            ))),
            &eng_ctx2,
            &params,
        ),
        &eng_ctx2,
        &params,
    );
    assert!(
        theaters_after > theaters_before + 1.5,
        "Theaters should gain extra Mood-fuel synergy once Absolute Power is owned ({theaters_after:.2} vs {theaters_before:.2})"
    );

    // 4. Multi-city IncreaseHappiness batching outscores single-city per action.
    let mut hap_game = game.clone();
    let c2 = rear
        .neighbors()
        .into_iter()
        .find(|&n| game.map.is_land(n) && n != step_toward)
        .unwrap();
    hap_game.player_mut(0).cities[0].mood_state = MoodState::Neutral;
    let mut city2 = City::new(0, c2);
    city2.mood_state = MoodState::Neutral;
    hap_game.player_mut(0).cities.push(city2);
    hap_game.player_mut(0).resources = ResourcePile::mood_tokens(4);
    let hap_ctx = analyze_game(&hap_game, 0, &params);
    let one_city = score_action(
        &extract_ir(
            &hap_game,
            0,
            &Action::Playing(PlayingAction::IncreaseHappiness(
                server::happiness::IncreaseHappiness::new(
                    vec![(rear, 1)],
                    ResourcePile::mood_tokens(1),
                    PlayingActionType::IncreaseHappiness,
                ),
            )),
            &hap_ctx,
            &params,
        ),
        &hap_ctx,
        &params,
    );
    let two_cities = score_action(
        &extract_ir(
            &hap_game,
            0,
            &Action::Playing(PlayingAction::IncreaseHappiness(
                server::happiness::IncreaseHappiness::new(
                    vec![(rear, 1), (c2, 1)],
                    ResourcePile::mood_tokens(2),
                    PlayingActionType::IncreaseHappiness,
                ),
            )),
            &hap_ctx,
            &params,
        ),
        &hap_ctx,
        &params,
    );
    assert!(
        two_cities > one_city + 4.0,
        "batching 2 Neutral cities in one IncreaseHappiness action must beat boosting 1 ({two_cities:.2} vs {one_city:.2})"
    );
}

#[test]
fn bot_adaptive_modes_naval_civ_superpowers_and_256_dim_features() {
    use server::advance::Advance;
    use server::bot::features::{FEATURE_DIM, extract_features};
    use server::bot::params::{BotMode, BotParams};
    use server::map::Terrain;
    use server::unit::{Unit, UnitType};

    assert_eq!(FEATURE_DIM, 256);

    let params = BotParams::balanced();
    assert!(
        params.adaptive,
        "balanced() enables adaptive mode switching"
    );
    assert!(
        !BotParams::military().adaptive,
        "fixed league presets stay unadapted"
    );
    assert!(
        !BotParams::naval().adaptive,
        "naval league preset stays unadapted"
    );

    let mut game = server::game_setup::setup_game(
        &GameSetupBuilder::new(2)
            .seed("bot-adaptive-modes".to_string())
            .options(GameOptions {
                civilization: CivSetupOption::Random,
                ..Default::default()
            })
            .build(),
    );
    while !matches!(game.state, GameState::Playing) {
        let p = game.current_player_index;
        game = execute_ai_move(game, p, &params).unwrap();
    }

    // 1. Peaceful early game -> Economy mode.
    game.age = 1;
    game.round = 1;
    game.player_mut(1).units.clear();
    assert_eq!(BotParams::detect_mode(&game, 0), BotMode::Economy);

    // 2. Final age when safe -> VpSprint mode.
    game.age = 6;
    assert_eq!(BotParams::detect_mode(&game, 0), BotMode::VpSprint);

    // 3. Clear military advantage in Mid game -> Press mode.
    game.age = 4;
    let cap = game.player(0).cities[0].position;
    game.player_mut(0).advances.insert(Advance::Tactics);
    for i in 0..4u32 {
        game.player_mut(0)
            .units
            .push(Unit::new(0, cap, UnitType::Elephant, 900 + i));
    }
    assert_eq!(BotParams::detect_mode(&game, 0), BotMode::Press);

    // 4. Nearby enemy army outmatching city defenders -> Defense mode.
    game.player_mut(0).units.clear();
    let adj = cap.neighbors()[0];
    game.map.tiles.insert(adj, Terrain::Fertile);
    for i in 0..3u32 {
        game.player_mut(1)
            .units
            .push(Unit::new(1, adj, UnitType::Infantry, 950 + i));
    }
    assert_eq!(BotParams::detect_mode(&game, 0), BotMode::Defense);

    // 5. All 256 extracted features must be finite.
    let feats = extract_features(&game, 0);
    assert!(
        feats.iter().all(|v| v.is_finite()),
        "all 256 NN features must be finite"
    );
    assert_eq!(
        feats[253], 1.0,
        "Defense mode flag must be set at index 253"
    );
}

#[test]
fn bot_exposes_gold_advance_payments_and_opponent_reply_ply_catches_blunders() {
    use server::action::Action;
    use server::advance::Advance;
    use server::bot::candidates::generate_candidates;
    use server::bot::choose_action_with_nn_temp;
    use server::bot::ir::analyze_game;
    use server::bot::params::BotParams;
    use server::map::Terrain;
    use server::movement::MovementAction;
    use server::playing_actions::PlayingAction;
    use server::resource_pile::ResourcePile;
    use server::unit::{Unit, UnitType};

    let params = BotParams::balanced();
    let mut game = server::game_setup::setup_game(
        &GameSetupBuilder::new(2)
            .seed("bot-gold-and-opp-ply".to_string())
            .options(GameOptions {
                civilization: CivSetupOption::Random,
                ..Default::default()
            })
            .build(),
    );
    while !matches!(game.state, GameState::Playing) {
        let p = game.current_player_index;
        game = execute_ai_move(game, p, &params).unwrap();
    }

    // 1. Even with only 2 Gold (well below gold_spend_threshold=6!), Advance candidates MUST
    //    include a direct Gold-payment variant alongside normal Food/Ideas payment so the NN
    //    can choose direct Gold-funded military rushes!
    game.current_player_index = 0;
    game.actions_left = 3;
    game.player_mut(0).resources = ResourcePile::new(2, 1, 1, 2, 2, 1, 1);
    let ctx = analyze_game(&game, 0, &params);
    let cands = generate_candidates(&game, 0, &ctx, &params);
    let has_gold_adv = cands
        .iter()
        .any(|a| matches!(a, Action::Playing(PlayingAction::Advance(adv)) if adv.payment.gold > 0));
    let has_non_gold_adv = cands.iter().any(
        |a| matches!(a, Action::Playing(PlayingAction::Advance(adv)) if adv.payment.gold == 0),
    );
    assert!(
        has_gold_adv && has_non_gold_adv,
        "Advance candidates must offer BOTH non-Gold and direct Gold-payment variants"
    );

    // 2. 1-ply opponent reply threat probe: on our final action (`actions_left == 1`),
    //    moving our sole defender OUT of our capital while an enemy Infantry stands adjacent
    //    must be rejected (leaving capital empty lets enemy walk in next turn!).
    let cap = game.player(0).cities[0].position;
    let enemy_adj = cap.neighbors()[0];
    let safe_adj = cap.neighbors()[1];
    game.map.tiles.insert(enemy_adj, Terrain::Fertile);
    game.map.tiles.insert(safe_adj, Terrain::Fertile);
    game.player_mut(0).advances.insert(Advance::Tactics);
    game.player_mut(1).advances.insert(Advance::Tactics);
    game.player_mut(0).units = vec![Unit::new(0, cap, UnitType::Infantry, 500)];
    game.player_mut(1).units = vec![
        Unit::new(1, enemy_adj, UnitType::Infantry, 600),
        Unit::new(1, enemy_adj, UnitType::Infantry, 601),
    ];
    game.player_mut(0).resources = ResourcePile::empty();
    game.actions_left = 1;
    let chosen = choose_action_with_nn_temp(&game, 0, &params, None, 0.0, 0.0).unwrap();
    let abandoned_cap = matches!(
        chosen,
        Action::Movement(MovementAction::Move(ref mv)) if mv.destination == safe_adj
    );
    assert!(
        !abandoned_cap,
        "1-ply opponent reply must not abandon capital empty next to 2 enemy Infantry (got {chosen:?})"
    );
}

#[test]
fn bot_prefers_map_edge_ports_and_ships_over_tiny_inland_puddles() {
    use server::action::Action;
    use server::bot::eval::evaluate_state;
    use server::bot::ir::{analyze_game, extract_ir, score_action};
    use server::bot::params::BotParams;
    use server::city_pieces::Building;
    use server::construct::Construct;
    use server::map::Terrain;
    use server::playing_actions::PlayingAction;
    use server::recruit::Recruit;
    use server::resource_pile::ResourcePile;
    use server::unit::{Unit, UnitType, Units};

    let params = BotParams::balanced();
    let mut game = server::game_setup::setup_game(
        &GameSetupBuilder::new(2)
            .seed("bot-sea-puddle-vs-edge".to_string())
            .options(GameOptions {
                civilization: CivSetupOption::Random,
                ..Default::default()
            })
            .build(),
    );
    while !matches!(game.state, GameState::Playing) {
        let p = game.current_player_index;
        game = execute_ai_move(game, p, &params).unwrap();
    }
    // Reveal entire map as Fertile first so we control the exact two water bodies cleanly.
    for t in game.map.tiles.values_mut() {
        *t = Terrain::Fertile;
    }

    // Find a map-edge tile and an interior tile (all neighbors inside the map) adjacent to a city.
    let cap = game.player(0).cities[0].position;
    let puddle1 = cap
        .neighbors()
        .into_iter()
        .find(|&n| {
            !game.map.is_outside(n) && n.neighbors().into_iter().all(|nn| !game.map.is_outside(nn))
        })
        .expect("interior neighbor for 2-hex puddle");
    let puddle2 = puddle1
        .neighbors()
        .into_iter()
        .find(|&n| {
            n != cap
                && !game.map.is_outside(n)
                && n.neighbors().into_iter().all(|nn| !game.map.is_outside(nn))
        })
        .expect("second interior tile for 2-hex puddle");
    game.map.tiles.insert(puddle1, Terrain::Water);
    game.map.tiles.insert(puddle2, Terrain::Water);

    let edge_sea = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|&pos| {
            pos != cap
                && pos != puddle1
                && pos != puddle2
                && pos.distance(puddle1) >= 3
                && pos.neighbors().into_iter().any(|n| game.map.is_outside(n))
        })
        .expect("map-edge tile");
    let edge_city = edge_sea
        .neighbors()
        .into_iter()
        .find(|&n| !game.map.is_outside(n) && n != cap && n.distance(puddle1) >= 3)
        .expect("city adjacent to map-edge sea");
    game.map.tiles.insert(edge_sea, Terrain::Water);
    game.map.tiles.insert(edge_city, Terrain::Fertile);
    game.player_mut(0).cities[0].mood_state = server::city::MoodState::Neutral;
    game.player_mut(0)
        .cities
        .push(server::city::City::new(0, edge_city));
    game.player_mut(0).units.clear();

    // 1. Building a Port on a map-edge sea strongly outscores a 2-hex landlocked puddle Port!
    let ctx = analyze_game(&game, 0, &params);
    let mut c_puddle = Construct::new(cap, Building::Port, ResourcePile::wood(2));
    c_puddle.port_position = Some(puddle1);
    let puddle_port = score_action(
        &extract_ir(
            &game,
            0,
            &Action::Playing(PlayingAction::Construct(c_puddle)),
            &ctx,
            &params,
        ),
        &ctx,
        &params,
    );
    let mut c_edge = Construct::new(edge_city, Building::Port, ResourcePile::wood(2));
    c_edge.port_position = Some(edge_sea);
    let edge_port = score_action(
        &extract_ir(
            &game,
            0,
            &Action::Playing(PlayingAction::Construct(c_edge)),
            &ctx,
            &params,
        ),
        &ctx,
        &params,
    );
    assert!(
        edge_port > puddle_port + 4.0,
        "map-edge Port must strongly outscore 2-hex landlocked puddle Port ({edge_port:.2} vs {puddle_port:.2})"
    );

    // 2. Recruiting 3 Ships into a 2-hex landlocked puddle must be heavily penalized vs map-edge!
    game.player_mut(0).cities[0].pieces.port = Some(0);
    game.player_mut(0).cities[0].port_position = Some(puddle1);
    game.player_mut(0).cities[1].pieces.port = Some(0);
    game.player_mut(0).cities[1].port_position = Some(edge_sea);
    let ctx2 = analyze_game(&game, 0, &params);
    let recruit_3_puddle = score_action(
        &extract_ir(
            &game,
            0,
            &Action::Playing(PlayingAction::Recruit(Recruit::new(
                &Units::new(0, 0, 3, 0, 0, None),
                cap,
                ResourcePile::wood(6),
            ))),
            &ctx2,
            &params,
        ),
        &ctx2,
        &params,
    );
    let recruit_3_edge = score_action(
        &extract_ir(
            &game,
            0,
            &Action::Playing(PlayingAction::Recruit(Recruit::new(
                &Units::new(0, 0, 3, 0, 0, None),
                edge_city,
                ResourcePile::wood(6),
            ))),
            &ctx2,
            &params,
        ),
        &ctx2,
        &params,
    );
    assert!(
        recruit_3_edge > recruit_3_puddle + 12.0,
        "recruiting 3 Ships on map-edge sea must massively outscore 3 Ships in a 2-hex puddle ({recruit_3_edge:.2} vs {recruit_3_puddle:.2})"
    );

    // 3. Evaluate state: 3 Ships on map-edge sea strongly outscore 3 Ships trapped in a 2-hex puddle.
    let mut g_puddle = game.clone();
    for i in 0..3u32 {
        g_puddle
            .player_mut(0)
            .units
            .push(Unit::new(0, puddle1, UnitType::Ship, 800 + i));
    }
    let mut g_edge = game;
    for i in 0..3u32 {
        g_edge
            .player_mut(0)
            .units
            .push(Unit::new(0, edge_sea, UnitType::Ship, 800 + i));
    }
    let val_puddle = evaluate_state(&g_puddle, 0, &params);
    let val_edge = evaluate_state(&g_edge, 0, &params);
    assert!(
        val_edge > val_puddle + 10.0,
        "3 Ships on map-edge sea must strongly outscore 3 Ships trapped in a 2-hex puddle ({val_edge:.2} vs {val_puddle:.2})"
    );
}

#[test]
fn bot_extract_hex_map_encodes_exhausted_terrain_edge_oceans_and_symmetric_adjacency() {
    use server::bot::features::{TILE_DIM, extract_hex_map};
    use server::bot::params::BotParams;
    use server::map::Terrain;

    let params = BotParams::balanced();
    let mut game = server::game_setup::setup_game(
        &GameSetupBuilder::new(2)
            .seed("bot-hex-map-test".to_string())
            .options(GameOptions {
                civilization: CivSetupOption::Random,
                ..Default::default()
            })
            .build(),
    );
    while !matches!(game.state, GameState::Playing) {
        let p = game.current_player_index;
        game = execute_ai_move(game, p, &params).unwrap();
    }
    // Insert an Exhausted Mountain on an interior tile and confirm both Mountain + Exhausted flags set!
    let cap = game.player(0).cities[0].position;
    let ex_pos = cap.neighbors()[0];
    game.map
        .tiles
        .insert(ex_pos, Terrain::Exhausted(Box::new(Terrain::Mountain)));

    let map = extract_hex_map(&game, 0);
    assert!(map.n_tiles >= 40 && map.n_tiles <= 128);
    // Find the exhausted mountain tile: Mountain (idx 2) == 1.0 AND Exhausted (idx 6) == 1.0.
    let mut found_exhausted_mtn = false;
    for i in 0..map.n_tiles {
        for k in 0..TILE_DIM {
            assert!(map.tiles[i][k].is_finite());
        }
        if map.tiles[i][2] == 1.0 && map.tiles[i][6] == 1.0 {
            found_exhausted_mtn = true;
        }
        // Adjacency must be symmetric and in bounds!
        for &nb in &map.adj[i] {
            if nb != 255 {
                let nb_i = usize::from(nb);
                assert!(nb_i < map.n_tiles);
                assert!(
                    map.adj[nb_i].contains(&(i as u8)),
                    "hex adjacency must be symmetric between {i} and {nb_i}"
                );
            }
        }
    }
    assert!(
        found_exhausted_mtn,
        "Exhausted(Mountain) tile must set both Mountain[2]=1 and Exhausted[6]=1"
    );
    assert!(
        map.own_city_mask[..map.n_tiles].iter().any(|&m| m == 1),
        "own_city_mask must mark player 0's capital"
    );
}
