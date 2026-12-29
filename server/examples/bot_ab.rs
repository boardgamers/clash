//! Multi-threaded paired mirror A/B benchmark for `BotParams` configurations.
//!
//! Run with:
//! `cargo run --release --example bot_ab`

use server::board_history;
use server::bot::{BotParams, choose_action};
use server::game::{CivSetupOption, GameOptions, GameState};
use server::game_setup::{GameSetupBuilder, setup_game};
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

fn play_game(seed: &str, cand_seat: usize, cand: &BotParams, base: &BotParams) -> GameOutcome {
    let mut game = setup_game(
        &GameSetupBuilder::new(2)
            .seed(seed.to_string())
            .options(GameOptions {
                civilization: CivSetupOption::Random,
                ..GameOptions::default()
            })
            .build(),
    );

    for _ in 0..1400 {
        if matches!(game.state, GameState::Finished) {
            break;
        }
        let seat = game.active_player();
        let params = if seat == cand_seat { cand } else { base };
        let action = choose_action(&game, seat, params).expect("bot action");
        game = board_history::execute(game, action, seat).expect("execute bot action");
    }

    let base_seat = 1 - cand_seat;
    let cp = game.player(cand_seat);
    let bp = game.player(base_seat);
    let bld = |p: &server::player::Player| -> usize {
        p.cities
            .iter()
            .map(|c| c.pieces.buildings(None).len())
            .sum()
    };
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

fn eval_config(name: &str, cand: BotParams, base: &BotParams, seeds: &[&str]) {
    let start = Instant::now();
    let jobs: Vec<(&str, usize)> = seeds
        .iter()
        .flat_map(|&s| [(s, 0usize), (s, 1usize)])
        .collect();

    let outcomes: Vec<GameOutcome> = std::thread::scope(|s| {
        let handles: Vec<_> = jobs
            .into_iter()
            .map(|(seed, seat)| {
                let c = cand.clone();
                s.spawn(move || play_game(seed, seat, &c, base))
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
    let base = BotParams::balanced();
    let seeds = [
        "r2-01", "r2-02", "r2-03", "r2-04", "r2-05", "r2-06", "r2-07", "r2-08", "r2-09", "r2-10",
        "r2-11", "r2-12", "r2-13", "r2-14", "r2-15", "r2-16",
    ];
    println!(
        "Running 32 paired mirror games (16 seeds x 2 seats) per config against current balanced()...\n"
    );

    // E. Pure B winners WITHOUT lowering resource_spend_factor (adv 6.4, late_vp 2.6, vp 4.2, gold 6, ideas 0.68)
    let mut cfg_e = base.clone();
    cfg_e.gold_spend_threshold = 6;
    cfg_e.ideas_spend_discount = 0.68;
    cfg_e.advance_base = 6.4;
    cfg_e.late_vp_multiplier = 2.6;
    cfg_e.vp_weight = 4.2;

    // F. Higher resource_spend_factor (0.65 -> stronger Collect discipline) + E
    let mut cfg_f = cfg_e.clone();
    cfg_f.resource_spend_factor = 0.65;

    // G. Pure gold_spend_threshold=6 + ideas_spend_discount=0.68 alone
    let mut cfg_g = base.clone();
    cfg_g.gold_spend_threshold = 6;
    cfg_g.ideas_spend_discount = 0.68;

    // H. Higher advance_base (6.6) + complete_objective_bonus (15) + late_vp (2.8) + vp_weight (4.5)
    let mut cfg_h = base.clone();
    cfg_h.gold_spend_threshold = 6;
    cfg_h.ideas_spend_discount = 0.68;
    cfg_h.advance_base = 6.6;
    cfg_h.complete_objective_bonus = 15.0;
    cfg_h.late_vp_multiplier = 2.8;
    cfg_h.vp_weight = 4.5;

    for (name, cfg) in [
        ("E_adv64_vp42_late26_g6", cfg_e),
        ("F_E_plus_r065", cfg_f),
        ("G_gold6_ideas068_only", cfg_g),
        ("H_adv66_obj15_vp45_g6", cfg_h),
    ] {
        eval_config(name, cfg, &base, &seeds);
    }
}
