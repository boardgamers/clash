//! Multi-threaded `.cocdata` dataset generator (self-play & BGS human replay) +
//! PyTorch <-> Rust `COCVN` numerical parity verifier.
//!
//! Record layout (headerless flat stream of little-endian IEEE-754 `f32`):
//! `RECORD_FLOATS = FEATURE_DIM (192) + 5 = 197` floats (788 bytes/sample):
//! `[x[0..192], win_share, vp_margin_norm, own_vp_norm, game_id, sample_weight]`
//!
//! Examples:
//!   cargo run --release --example gen_nn_dataset -- --selfplay --games 200 --out /tmp/sp.cocdata
//!   cargo run --release --example gen_nn_dataset -- --selfplay --games 500 --nn model.cocvn --nn-blend 0.65 --out /tmp/sp2.cocdata
//!   cargo run --release --example gen_nn_dataset -- --verify-parity model.cocvn parity.json

use server::action::Action;
use server::board_history;
use server::bot::features::{FEATURE_DIM, extract_features};
use server::bot::nn::ClashValueNet;
use server::bot::{BotParams, choose_action_with_nn_temp};
use server::cache::Cache;
use server::consts::NON_HUMAN_PLAYERS;
use server::game::{CivSetupOption, Game, GameContext, GameOptions, GameState};
use server::game_data::GameData;
use server::game_setup::{GameSetupBuilder, setup_game};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

const RECORD_FLOATS: usize = FEATURE_DIM + 5;

struct Sample {
    x: [f32; FEATURE_DIM],
    seat: usize,
    weight: f32,
}

fn params_for_seat(game_idx: usize, seat: usize, strong_search: bool) -> (BotParams, f64) {
    // 6-way diverse playstyle league: 3/6 adaptive balanced + 3 distinct specialists
    // (economic engine rush, aggressive military press, maritime/naval dominance) so the NN
    // learns sharp high-VP play while staying battle-tested against every human archetype!
    let mut p = match (game_idx + seat * 2) % 6 {
        0 | 1 | 2 => BotParams::balanced(),
        3 => BotParams::economic(),
        4 => BotParams::military(),
        _ => BotParams::naval(),
    };
    if strong_search {
        p = p.with_strong_search();
    }
    p.tie_break_jitter = if (game_idx + seat).is_multiple_of(3) {
        0.35
    } else {
        0.20
    };
    let blend_mult = match (game_idx + seat) % 3 {
        0 => 0.75,
        1 => 1.0,
        _ => 1.15,
    };
    (p, blend_mult)
}

fn run_selfplay_game(
    game_id: usize,
    players: usize,
    net: Option<&ClashValueNet>,
    nn_blend: f64,
    strong_search: bool,
    base_temp: f64,
) -> Vec<[f32; RECORD_FLOATS]> {
    let seed = format!("coc-nn-sp-{players}p-{game_id}");
    let mut game = setup_game(
        &GameSetupBuilder::new(players)
            .seed(seed)
            .options(GameOptions {
                civilization: CivSetupOption::Random,
                ..GameOptions::default()
            })
            .build(),
    );

    let seat_configs: Vec<(BotParams, f64)> = (0..players)
        .map(|s| params_for_seat(game_id, s, strong_search))
        .collect();
    let mut pending: Vec<Sample> = Vec::with_capacity(96);

    for step in 0..1600 {
        if matches!(game.state, GameState::Finished) {
            break;
        }
        let seat = game.active_player();
        // Record clean playing-state & movement-start decision snapshots for human seats.
        if seat < players
            && game.events.is_empty()
            && matches!(game.state, GameState::Playing | GameState::Movement(_))
            && (matches!(game.state, GameState::Playing) || step % 2 == 0)
        {
            pending.push(Sample {
                x: extract_features(&game, seat),
                seat,
                weight: 1.0,
            });
        }
        let seat_blend = (nn_blend * seat_configs[seat].1).clamp(0.0, 0.95);
        // Age-decayed Boltzmann exploration (explores diverse tech/payment/military lines in
        // Ages 1-4, then plays crisp greedy endgames in Ages 5-6!).
        let age_temp = match game.age {
            0..=3 => base_temp,
            4 => base_temp * 0.45,
            _ => 0.0,
        };
        let Ok(action) = choose_action_with_nn_temp(
            &game,
            seat,
            &seat_configs[seat].0,
            net,
            seat_blend,
            age_temp,
        ) else {
            break;
        };
        let Ok(next) = board_history::execute(game, action, seat) else {
            return Vec::new();
        };
        game = next;
    }

    if !matches!(game.state, GameState::Finished) {
        return Vec::new();
    }

    let scores: Vec<f32> = (0..players)
        .map(|s| game.player(s).victory_points(&game))
        .collect();
    let max_score = scores.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let winners = scores
        .iter()
        .filter(|&&sc| (sc - max_score).abs() < 1e-4)
        .count()
        .max(1) as f32;

    let mut rows = Vec::with_capacity(pending.len());
    for s in pending {
        let own = scores[s.seat];
        let best_other = scores
            .iter()
            .enumerate()
            .filter(|&(i, _)| i != s.seat)
            .map(|(_, &sc)| sc)
            .fold(0.0_f32, f32::max);
        let win_share = if (own - max_score).abs() < 1e-4 {
            1.0 / winners
        } else {
            0.0
        };
        let vp_margin_norm = ((own - best_other) / 30.0).clamp(-2.0, 2.0);
        let own_vp_norm = (own / 50.0).clamp(0.0, 2.5);

        let mut rec = [0.0_f32; RECORD_FLOATS];
        rec[..FEATURE_DIM].copy_from_slice(&s.x);
        rec[FEATURE_DIM] = win_share;
        rec[FEATURE_DIM + 1] = vp_margin_norm;
        rec[FEATURE_DIM + 2] = own_vp_norm;
        rec[FEATURE_DIM + 3] = game_id as f32;
        rec[FEATURE_DIM + 4] = s.weight;
        rows.push(rec);
    }
    rows
}

/// Replay a finished BGS `clash/2` JSON save linearly in one pass, extracting labeled
/// `197 x f32` records from every Playing/Movement decision with `sample_weight`.
fn replay_bgs_file(
    path: &Path,
    game_id: usize,
    sample_weight: f32,
) -> Result<Vec<[f32; RECORD_FLOATS]>, String> {
    let raw = std::fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let val: serde_json::Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    let data_str = if let Some(s) = val.get("data").and_then(|v| v.as_str()) {
        s.to_owned()
    } else if let Some(d) = val.get("data") {
        d.to_string()
    } else {
        raw
    };
    let gd: GameData =
        serde_json::from_str(&data_str).map_err(|e| format!("parse {}: {e}", path.display()))?;
    let cache = Cache::new(&gd.options);
    let loaded = Game::from_data(gd, cache, GameContext::Play);
    let players = loaded.players.len().saturating_sub(NON_HUMAN_PLAYERS);
    if !(2..=6).contains(&players) || !matches!(loaded.state, GameState::Finished) {
        return Ok(Vec::new());
    }

    let mut game: Game = setup_game(
        &GameSetupBuilder::new(players)
            .seed(loaded.seed.clone())
            .options(loaded.options.clone())
            .build(),
    );

    let mut pending: Vec<Sample> = Vec::with_capacity(128);
    let mut step = 0usize;
    for age in &loaded.log {
        for round in &age.rounds {
            for turn in &round.turns {
                for entry in &turn.actions {
                    if matches!(entry.action, Action::StartTurn) {
                        continue;
                    }
                    let seat = entry.player;
                    if seat < players
                        && game.events.is_empty()
                        && matches!(game.state, GameState::Playing | GameState::Movement(_))
                        && (matches!(game.state, GameState::Playing) || step % 2 == 0)
                    {
                        pending.push(Sample {
                            x: extract_features(&game, seat),
                            seat,
                            weight: sample_weight,
                        });
                    }
                    step += 1;
                    let Ok(next) = board_history::execute(game, entry.action.clone(), seat) else {
                        return Ok(Vec::new());
                    };
                    game = next;
                }
            }
        }
    }

    if !matches!(game.state, GameState::Finished) {
        return Ok(Vec::new());
    }
    let scores: Vec<f32> = (0..players)
        .map(|s| game.player(s).victory_points(&game))
        .collect();
    let max_score = scores.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let winners = scores
        .iter()
        .filter(|&&sc| (sc - max_score).abs() < 1e-4)
        .count()
        .max(1) as f32;

    let mut rows = Vec::with_capacity(pending.len());
    for s in pending {
        let own = scores[s.seat];
        let best_other = scores
            .iter()
            .enumerate()
            .filter(|&(i, _)| i != s.seat)
            .map(|(_, &sc)| sc)
            .fold(0.0_f32, f32::max);
        let win_share = if (own - max_score).abs() < 1e-4 {
            1.0 / winners
        } else {
            0.0
        };
        let mut rec = [0.0_f32; RECORD_FLOATS];
        rec[..FEATURE_DIM].copy_from_slice(&s.x);
        rec[FEATURE_DIM] = win_share;
        rec[FEATURE_DIM + 1] = ((own - best_other) / 30.0).clamp(-2.0, 2.0);
        rec[FEATURE_DIM + 2] = (own / 50.0).clamp(0.0, 2.5);
        rec[FEATURE_DIM + 3] = game_id as f32;
        rec[FEATURE_DIM + 4] = s.weight;
        rows.push(rec);
    }
    Ok(rows)
}

fn verify_parity(model_path: &Path, parity_json: &Path) -> Result<(), String> {
    #[derive(serde::Deserialize)]
    struct ParitySample {
        x: Vec<f32>,
        out: [f32; 3],
    }
    let net = ClashValueNet::load_file(model_path)?;
    let raw = std::fs::read_to_string(parity_json).map_err(|e| e.to_string())?;
    let samples: Vec<ParitySample> = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    let mut max_err = 0.0_f32;
    for (idx, sample) in samples.iter().enumerate() {
        let arr: [f32; FEATURE_DIM] = sample
            .x
            .as_slice()
            .try_into()
            .map_err(|_| format!("Sample {idx} wrong feature length {}", sample.x.len()))?;
        let pred = net.predict(&arr);
        for k in 0..3 {
            max_err = max_err.max((pred[k] - sample.out[k]).abs());
        }
    }
    println!(
        "COCVN parity verified on {} samples: max_abs_err = {:.2e}",
        samples.len(),
        max_err
    );
    if max_err >= 1e-4 {
        return Err(format!("Parity failed: max_abs_err {max_err} >= 1e-4"));
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let Some(pos) = args.iter().position(|a| a == "--verify-parity") {
        let model = PathBuf::from(args.get(pos + 1).expect("model path"));
        let parity = PathBuf::from(args.get(pos + 2).expect("parity json path"));
        verify_parity(&model, &parity).expect("parity check failed");
        return;
    }

    let get_arg = |flag: &str| -> Option<String> {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1).cloned())
    };

    if let Some(dir) = get_arg("--replay-dir") {
        let out_path = PathBuf::from(get_arg("--out").unwrap_or_else(|| "human.cocdata".into()));
        let weight: f32 = get_arg("--weight")
            .and_then(|v| v.parse().ok())
            .unwrap_or(2.0);
        let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
            .expect("read replay dir")
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "json"))
            .collect();
        files.sort();
        let mut total_rows = 0usize;
        let mut ok_games = 0usize;
        if let Some(parent) = out_path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).expect("create output dir");
        }
        let mut writer = BufWriter::new(File::create(&out_path).expect("create output file"));
        for (idx, path) in files.iter().enumerate() {
            match replay_bgs_file(path, 50_000_000 + idx, weight) {
                Ok(rows) if !rows.is_empty() => {
                    ok_games += 1;
                    for rec in rows {
                        for v in rec {
                            writer.write_all(&v.to_le_bytes()).expect("write f32");
                        }
                        total_rows += 1;
                    }
                }
                Ok(_) => {}
                Err(err) => eprintln!("skip {}: {err}", path.display()),
            }
        }
        writer.flush().expect("flush");
        println!(
            "Replayed {ok_games}/{} BGS games -> {total_rows} samples ({:.2} MiB) in {}",
            files.len(),
            (total_rows * RECORD_FLOATS * 4) as f64 / (1024.0 * 1024.0),
            out_path.display()
        );
        return;
    }
    let n_games: usize = get_arg("--games")
        .and_then(|v| v.parse().ok())
        .unwrap_or(64);
    let seed_offset: usize = get_arg("--seed-offset")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    // Support `--players mix` (balanced 33% 2p, 33% 3p, 33% 4p) or comma-separated list like `2,3,4`
    // so the NN learns both zero-sum 1v1 tempo AND high-VP 3p/4p multi-player dynamics!
    let players_arg = get_arg("--players").unwrap_or_else(|| "mix".into());
    let player_counts: Vec<usize> = if players_arg == "mix" {
        vec![2, 3, 4]
    } else {
        players_arg
            .split(',')
            .filter_map(|s| s.trim().parse::<usize>().ok())
            .filter(|&n| matches!(n, 2 | 3 | 4 | 6))
            .collect()
    };
    assert!(
        !player_counts.is_empty(),
        "--players must be `mix` or comma-separated values from {{2,3,4,6}}"
    );
    let nn_blend: f64 = get_arg("--nn-blend")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0.65);
    let base_temp: f64 = get_arg("--temp")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0.55);
    let strong_search = args.iter().any(|a| a == "--strong-search");
    let out_path = PathBuf::from(get_arg("--out").unwrap_or_else(|| "shard.cocdata".into()));
    let net: Option<Arc<ClashValueNet>> = get_arg("--nn")
        .map(|p| Arc::new(ClashValueNet::load_file(Path::new(&p)).expect("load COCVN model")));

    let threads = std::thread::available_parallelism()
        .map(std::num::NonZeroUsize::get)
        .unwrap_or(4);
    println!(
        "Generating {n_games} league self-play games (players={player_counts:?}, seed_offset={seed_offset}, threads={threads}, nn={}, blend={nn_blend:.2}, temp={base_temp:.2}, strong_search={strong_search}) -> {}",
        net.is_some(),
        out_path.display()
    );
    let start = Instant::now();

    let next_id = std::sync::atomic::AtomicUsize::new(0);
    let done_count = std::sync::atomic::AtomicUsize::new(0);
    let panic_count = std::sync::atomic::AtomicUsize::new(0);
    let sample_count = std::sync::atomic::AtomicUsize::new(0);
    let all_rows: Vec<Vec<[f32; RECORD_FLOATS]>> = std::thread::scope(|scope| {
        let mut handles = Vec::with_capacity(threads);
        for _ in 0..threads {
            let next_ref = &next_id;
            let done_ref = &done_count;
            let panic_ref = &panic_count;
            let sample_ref = &sample_count;
            let net_clone = net.clone();
            let counts = &player_counts;
            handles.push(scope.spawn(move || {
                let mut local = Vec::new();
                loop {
                    let i = next_ref.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if i >= n_games {
                        break;
                    }
                    let gid = seed_offset + i;
                    let players = counts[i % counts.len()];
                    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        run_selfplay_game(
                            gid,
                            players,
                            net_clone.as_deref(),
                            nn_blend,
                            strong_search,
                            base_temp,
                        )
                    }));
                    match res {
                        Ok(rows) => {
                            sample_ref.fetch_add(rows.len(), std::sync::atomic::Ordering::Relaxed);
                            local.extend(rows);
                        }
                        Err(_) => {
                            let p = panic_ref.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                            if p <= 20 {
                                eprintln!("WARN: skipped panicked selfplay game gid={gid} ({players}p)");
                            }
                        }
                    }
                    let d = done_ref.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                    if d.is_multiple_of(100) || d == n_games {
                        let el = start.elapsed().as_secs_f64().max(0.01);
                        let sc = sample_ref.load(std::sync::atomic::Ordering::Relaxed);
                        let pc = panic_ref.load(std::sync::atomic::Ordering::Relaxed);
                        println!(
                            "[progress] {d}/{n_games} games (panics={pc}) | {sc} samples | {:.1} games/min",
                            (d as f64) * 60.0 / el
                        );
                    }
                }
                local
            }));
        }
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });

    if let Some(parent) = out_path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).expect("create output dir");
    }
    let file = File::create(&out_path).expect("create output file");
    let mut writer = BufWriter::new(file);
    let mut total_rows = 0usize;
    for chunk in all_rows {
        for rec in chunk {
            for v in rec {
                writer.write_all(&v.to_le_bytes()).expect("write f32");
            }
            total_rows += 1;
        }
    }
    writer.flush().expect("flush");
    let elapsed = start.elapsed().as_secs_f64();
    println!(
        "Wrote {total_rows} samples ({:.2} MiB) from {n_games} games in {elapsed:.1}s ({:.1} games/min)",
        (total_rows * RECORD_FLOATS * 4) as f64 / (1024.0 * 1024.0),
        (n_games as f64) * 60.0 / elapsed.max(0.01)
    );
}
