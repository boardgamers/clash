//! Multi-threaded paired mirror A/B benchmark for `BotParams` configurations.
//!
//! Run with:
//! `cargo run --release --example bot_ab`

use server::board_history;
use server::bot::nn::ClashValueNet;
use server::bot::{BotParams, choose_action, choose_action_with_nn};
use server::game::{CivSetupOption, GameOptions, GameState};
use server::game_setup::{GameSetupBuilder, setup_game};
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

struct GameOutcome {
    cand_score: f32,
    base_score: f32,
    cand_cities: usize,
    base_cities: usize,
    cand_bld: usize,
    base_bld: usize,
    cand_adv: usize,
    base_adv: usize,
    cand_obj: usize,
    base_obj: usize,
}

fn play_game(
    seed: &str,
    players: usize,
    cand_seat: usize,
    cand: &BotParams,
    base: &BotParams,
    cand_net: Option<&ClashValueNet>,
    nn_blend: f64,
) -> GameOutcome {
    let mut game = setup_game(
        &GameSetupBuilder::new(players)
            .seed(seed.to_string())
            .options(GameOptions {
                civilization: CivSetupOption::Random,
                ..GameOptions::default()
            })
            .build(),
    );

    let trace = std::env::var_os("BOT_AB_TRACE").is_some();
    for step in 0..(900 * players) {
        if matches!(game.state, GameState::Finished) {
            break;
        }
        let seat = game.active_player();
        let t0 = Instant::now();
        let action = if seat == cand_seat {
            if let Some(net) = cand_net {
                choose_action_with_nn(&game, seat, cand, Some(net), nn_blend).expect("nn bot")
            } else {
                choose_action(&game, seat, cand).expect("cand bot")
            }
        } else {
            choose_action(&game, seat, base).expect("base bot")
        };
        let dt_ms = t0.elapsed().as_millis();
        if trace && (dt_ms > 1500 || (step > 300 && step % 100 == 0)) {
            eprintln!(
                "[trace] seed={seed} cand={cand_seat} seat={seat} step={step} age={} dt={dt_ms}ms action={action:?}",
                game.age
            );
        }
        game = board_history::execute(game, action, seat).expect("execute bot action");
    }

    let cp = game.player(cand_seat);
    let bld = |p: &server::player::Player| -> usize {
        p.cities
            .iter()
            .map(|c| c.pieces.buildings(None).len())
            .sum()
    };
    let best_opp = (0..players)
        .filter(|&i| i != cand_seat)
        .max_by(|&a, &b| {
            game.player(a)
                .victory_points(&game)
                .total_cmp(&game.player(b).victory_points(&game))
        })
        .expect("opponent");
    let bp = game.player(best_opp);
    GameOutcome {
        cand_score: cp.victory_points(&game),
        base_score: bp.victory_points(&game),
        cand_cities: cp.cities.len(),
        base_cities: bp.cities.len(),
        cand_bld: bld(cp),
        base_bld: bld(bp),
        cand_adv: cp.advances.len(),
        base_adv: bp.advances.len(),
        cand_obj: cp.completed_objectives.len(),
        base_obj: bp.completed_objectives.len(),
    }
}

fn eval_config(
    name: &str,
    players: usize,
    cand: BotParams,
    base: &BotParams,
    cand_net: Option<Arc<ClashValueNet>>,
    nn_blend: f64,
    seeds: &[String],
) {
    let start = Instant::now();
    let jobs: Vec<(String, usize)> = seeds
        .iter()
        .flat_map(|s| (0..players).map(move |seat| (s.clone(), seat)))
        .collect();

    let outcomes: Vec<GameOutcome> = std::thread::scope(|s| {
        let handles: Vec<_> = jobs
            .into_iter()
            .map(|(seed, seat)| {
                let c = cand.clone();
                let net_ref = cand_net.clone();
                s.spawn(move || {
                    play_game(&seed, players, seat, &c, base, net_ref.as_deref(), nn_blend)
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });

    let n = outcomes.len() as f64;
    let mut w = 0usize;
    let mut l = 0usize;
    let mut d = 0usize;
    let (mut cs, mut bs) = (0.0, 0.0);
    let (mut cc, mut bc) = (0.0, 0.0);
    let (mut cb, mut bb) = (0.0, 0.0);
    let (mut ca, mut ba) = (0.0, 0.0);
    let (mut co, mut bo) = (0.0, 0.0);
    for o in &outcomes {
        if o.cand_score > o.base_score {
            w += 1;
        } else if o.base_score > o.cand_score {
            l += 1;
        } else {
            d += 1;
        }
        cs += f64::from(o.cand_score);
        bs += f64::from(o.base_score);
        cc += o.cand_cities as f64;
        bc += o.base_cities as f64;
        cb += o.cand_bld as f64;
        bb += o.base_bld as f64;
        ca += o.cand_adv as f64;
        ba += o.base_adv as f64;
        co += o.cand_obj as f64;
        bo += o.base_obj as f64;
    }
    let delta = (cs - bs) / n;
    println!(
        "{name:<28} | {w:>2}W-{l:>2}L-{d:>1}D | VP {:>4.1} vs {:>4.1} ({delta:>+5.2}) | C {:>3.1}/{:>3.1} B {:>4.1}/{:>4.1} A {:>4.1}/{:>4.1} O {:>3.1}/{:>3.1} | {:.1}s",
        cs / n,
        bs / n,
        cc / n,
        bc / n,
        cb / n,
        bb / n,
        ca / n,
        ba / n,
        co / n,
        bo / n,
        start.elapsed().as_secs_f64()
    );
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let get_arg = |flag: &str| -> Option<String> {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1).cloned())
    };
    let players: usize = get_arg("--players")
        .and_then(|v| v.parse().ok())
        .unwrap_or(2);
    let n_seeds: usize = get_arg("--seeds")
        .and_then(|v| v.parse().ok())
        .unwrap_or(16);
    let seeds: Vec<String> = (1..=n_seeds)
        .map(|i| format!("ab-{players}p-{i:02}"))
        .collect();
    let base = BotParams::balanced();

    if let Some(nn_path) = get_arg("--nn") {
        let net = Arc::new(ClashValueNet::load_file(Path::new(&nn_path)).expect("load .cocvn"));
        let blends: Vec<f64> = get_arg("--blends")
            .unwrap_or_else(|| "0.25,0.45,0.65,0.85,1.0".into())
            .split(',')
            .filter_map(|s| s.trim().parse().ok())
            .collect();
        println!(
            "Evaluating ClashValueNet ({nn_path}) vs 2.0.6 balanced() across {} paired {players}p games ({n_seeds} seeds x {players} seats)...\n",
            n_seeds * players
        );
        for blend in blends {
            let label = format!("NN_blend_{blend:.2}_{players}p");
            eval_config(
                &label,
                players,
                base.clone(),
                &base,
                Some(net.clone()),
                blend,
                &seeds,
            );
        }
        return;
    }

    println!(
        "Running {} paired mirror games ({n_seeds} seeds x {players} seats) per config against current balanced()...\n",
        n_seeds * players
    );
    eval_config(
        "balanced_self_mirror",
        players,
        base.clone(),
        &base,
        None,
        0.0,
        &seeds,
    );
}
