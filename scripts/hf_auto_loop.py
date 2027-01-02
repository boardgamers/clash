#!/usr/bin/env python3
# /// script
# requires-python = ">=3.11"
# dependencies = ["huggingface_hub"]
# ///
"""
Autonomous AlphaZero / B3-style multi-iteration Clash of Cultures NN ladder loop on HF Jobs:

For each generation `gen` in `[start_gen .. start_gen + iterations)`:
  1. Launch `workers` concurrent 32-vCPU HF Jobs self-play workers playing `games_per_worker`
     mixed 2p/3p/4p games using the current champion `.cocvn` with un-leashed NN root screening,
     Gold-advance payments, 1-ply opponent reply, and Boltzmann temperature exploration (`--temp`).
  2. Wait for all workers to upload `v1/sp_gen{gen}_w{0..W-1}.cocdata`.
  3. Launch an NVIDIA `l4x1` GPU training job on a sliding replay window of the latest
     `window_gens` generations + `v1/human_v2_256.cocdata` -> `v1/cocvn_gen{gen}.cocvn`.
  4. Download the new candidate `.cocvn`, verify PyTorch <-> Rust numerical parity (`< 1e-4`),
     and run a paired-mirror ladder gate (`bot_ab` 2p + 3p) against the current champion.
  5. Promote the new model as the active champion whenever it beats the current champion
     (by win rate >= 51% or VP margin > +0.35), logging a running ladder table + JSON state!

Resumable via `--state-file` (`train-runs/ladder_state.json`).
"""
import argparse
import json
import re
import subprocess
import time
from pathlib import Path

from huggingface_hub import HfApi, get_token, hf_hub_download

REPO_ID = "boardgamers/clash-ai-v1"
ROOT = Path(__file__).resolve().parents[1]
BOT_AB = ROOT / "target/release/examples/bot_ab"
GEN_DS = ROOT / "target/release/examples/gen_nn_dataset"


def log(msg: str):
    ts = time.strftime("%H:%M:%S")
    print(f"[{ts}] {msg}", flush=True)


def wait_for_jobs(api: HfApi, job_ids: list[str], poll_s: int = 25, label: str = "jobs"):
    t0 = time.time()
    while True:
        try:
            statuses = []
            done = True
            failed = []
            for jid in job_ids:
                info = api.inspect_job(job_id=jid)
                st = str(info.status.stage)
                statuses.append(f"{jid[-4:]}:{st}")
                if st not in ("COMPLETED", "ERROR", "CANCELED"):
                    done = False
                if st in ("ERROR", "CANCELED"):
                    failed.append((jid, st))
            log(f"{label} [{(time.time()-t0)/60:.1f}m] " + " ".join(statuses))
            if done:
                if failed:
                    raise RuntimeError(f"{label} failed: {failed}")
                return
        except RuntimeError:
            raise
        except Exception as e:
            log(f"{label} transient poll error (retrying in {poll_s}s): {e}")
        time.sleep(poll_s)


def run_cmd(cmd: list[str]) -> str:
    res = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True, check=True)
    return res.stdout + "\n" + res.stderr


def parse_job_ids(output: str) -> list[str]:
    return re.findall(r"https://huggingface\.co/jobs/[^/]+/([a-f0-9]+)", output)


def parse_bot_ab(output: str) -> dict:
    # Example:
    # NN_blend_0.70_2p | 20W-12L-0D | VP 36.6/33.5 (+3.05) | C 5.0/4.6 B 10.2/9.8 W 0.00/0.03 A 21.4/21.3 O 2.8/2.4 ...
    m = re.search(
        r"(\d+)W-\s*(\d+)L-(\d+)D\s*\|\s*VP\s+([\d.]+)/([\d.]+)\s*\(([+-]?[\d.]+)\)",
        output,
    )
    if not m:
        return {"w": 0, "l": 0, "d": 0, "wr": 0.0, "vp": 0.0, "opp_vp": 0.0, "vp_diff": 0.0}
    w, l, d = int(m.group(1)), int(m.group(2)), int(m.group(3))
    n = max(1, w + l + d)
    return {
        "w": w,
        "l": l,
        "d": d,
        "wr": (w + 0.5 * d) / n,
        "vp": float(m.group(4)),
        "opp_vp": float(m.group(5)),
        "vp_diff": float(m.group(6)),
    }


def extract_best_val(api: HfApi, jid: str) -> str:
    best = None
    for line in api.fetch_job_logs(job_id=jid):
        m = re.search(r"val=([\d.]+).*?acc=([\d.]+)%", line)
        if m:
            v, a = float(m.group(1)), float(m.group(2))
            if best is None or v < best[0]:
                best = (v, a)
    return f"val={best[0]:.4f} acc={best[1]:.1f}%" if best else "val=?"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--repo", default=REPO_ID)
    ap.add_argument("--start-gen", type=int, default=9)
    ap.add_argument("--iterations", type=int, default=10)
    ap.add_argument("--workers", type=int, default=4)
    ap.add_argument("--games-per-worker", type=int, default=1000)
    ap.add_argument("--window-gens", type=int, default=4, help="Sliding replay window of recent generations")
    ap.add_argument("--seed-champion", default="v1/cocvn_gen8.cocvn")
    ap.add_argument("--eval-blend", type=float, default=0.70)
    ap.add_argument("--selfplay-blend", type=float, default=0.75)
    ap.add_argument("--temp", type=float, default=0.55)
    ap.add_argument("--strong-search", action="store_true")
    ap.add_argument("--epochs", type=int, default=35)
    ap.add_argument("--graph", action="store_true", help="Run COCVN v2 HexGNN (.cocgraph) ladder")
    ap.add_argument("--warm-start", action="store_true", help="Warm-start each GPU fit from current champion .pt")
    ap.add_argument("--gnn-dim", type=int, default=24)
    ap.add_argument("--gnn-layers", type=int, default=2)
    ap.add_argument("--hidden", type=int, default=128)
    ap.add_argument("--mid", type=int, default=64)
    ap.add_argument("--res-blocks", type=int, default=1)
    ap.add_argument("--gate-games-2p", type=int, default=32)
    ap.add_argument("--gate-games-3p", type=int, default=12, help="seeds x 3 seats = 36 games")
    ap.add_argument("--threads", type=int, default=8, help="Only used with --local-eval")
    ap.add_argument("--local-eval", action="store_true", help="Run parity + bot_ab locally instead of remotely on HF cpu-performance")
    ap.add_argument("--state-file", default="train-runs/ladder_state.json")
    args = ap.parse_args()

    token = get_token()
    if not token:
        raise SystemExit("Missing Hugging Face token")
    api = HfApi(token=token)

    if args.local_eval:
        log("Building local release binaries (gen_nn_dataset + bot_ab)...")
        subprocess.run(
            ["cargo", "build", "--release", "--package", "server", "--example", "gen_nn_dataset", "--example", "bot_ab"],
            cwd=ROOT,
            check=True,
        )

    state_path = ROOT / args.state_file
    state_path.parent.mkdir(parents=True, exist_ok=True)
    if state_path.exists():
        state = json.loads(state_path.read_text())
    else:
        init_shards = (
            {
                "1": [f"v1/gnn_gen1_w{i}.cocgraph" for i in range(6)],
                "2": [f"v1/gnn_gen2_w{i}.cocgraph" for i in range(6)],
            }
            if args.graph
            else {
                "7": [f"v1/sp_gen7_w{i}.cocdata" for i in range(6)],
                "8": [f"v1/sp_gen8_w{i}.cocdata" for i in range(6)],
            }
        )
        state = {
            "champion_remote": args.seed_champion,
            "available_gen_shards": init_shards,
            "history": [],
        }

    def save_state():
        state_path.write_text(json.dumps(state, indent=2) + "\n")

    def download_model(remote_name: str) -> Path:
        local_dir = ROOT / "train-runs/ladder"
        return Path(
            hf_hub_download(
                repo_id=args.repo,
                repo_type="dataset",
                filename=remote_name,
                local_dir=str(local_dir),
            )
        )

    champ_local = download_model(state["champion_remote"]) if args.local_eval else None
    eval_mode = "local" if args.local_eval else "remote HF cpu-performance (0% local CPU)"
    log(f"Starting autonomous ladder: gen {args.start_gen}..{args.start_gen + args.iterations - 1}, champion={state['champion_remote']}, eval={eval_mode}")

    for gen in range(args.start_gen, args.start_gen + args.iterations):
        t_gen = time.time()
        # Gradually increase self-play NN blend across generations (`0.75 -> 0.85`) while keeping exploration alive.
        sp_blend = min(0.88, args.selfplay_blend + 0.015 * (gen - args.start_gen))
        log(f"\n================ ITERATION GEN {gen} (champ={state['champion_remote']}, sp_blend={sp_blend:.2f}, temp={args.temp:.2f}) ================")

        # Stage 1: Parallel 32-vCPU self-play workers (resume cleanly if this gen's shards already exist!)
        ext = "cocgraph" if args.graph else "cocdata"
        shard_prefix = "gnn" if args.graph else "sp"
        gen_shards = [f"v1/{shard_prefix}_gen{gen}_w{i}.{ext}" for i in range(args.workers)]
        remote_files = set(api.list_repo_files(repo_id=args.repo, repo_type="dataset"))
        if all(s in remote_files for s in gen_shards):
            log(f"gen{gen}-selfplay: reusing already-uploaded remote shards {gen_shards}")
            state["available_gen_shards"][str(gen)] = gen_shards
            save_state()
        else:
            sp_cmd = [
                "uv", "run", "scripts/launch_hf_bot_train.py", "selfplay",
                "--repo", args.repo,
                "--gen", str(gen),
                "--workers", str(args.workers),
                "--games-per-worker", str(args.games_per_worker),
                "--players", "mix",
                "--seed-model", state["champion_remote"],
                "--nn-blend", f"{sp_blend:.2f}",
                "--temp", f"{args.temp:.2f}",
                "--timeout", "3h",
            ]
            if args.graph:
                sp_cmd.append("--graph")
            if args.strong_search:
                sp_cmd.append("--strong-search")
            sp_out = run_cmd(sp_cmd)
            sp_jobs = parse_job_ids(sp_out)
            if len(sp_jobs) != args.workers:
                raise RuntimeError(f"Expected {args.workers} selfplay jobs, got {sp_jobs}\n{sp_out}")
            wait_for_jobs(api, sp_jobs, poll_s=25, label=f"gen{gen}-selfplay")
            state["available_gen_shards"][str(gen)] = gen_shards
            save_state()

        # Stage 2: Sliding replay window GPU training on l4x1 (including real BGS human games!)
        recent_gens = sorted(int(k) for k in state["available_gen_shards"].keys())[-args.window_gens:]
        human_shard = "v1/human_v2.cocgraph" if args.graph else "v1/human_v2_256.cocdata"
        train_shards = [human_shard] if human_shard in remote_files else []
        for g in recent_gens:
            g_shards = state["available_gen_shards"][str(g)]
            if not args.graph and g < 9 and len(recent_gens) >= 2:
                g_shards = g_shards[:3]
            train_shards.extend(g_shards)
        log(f"gen{gen}-train: sliding window gens={recent_gens} ({len(train_shards)} shards)")

        champ_pt = state["champion_remote"].replace(".cocvn", ".pt")
        use_warm = args.warm_start and (champ_pt in remote_files)
        gt_cmd = [
            "uv", "run", "scripts/launch_hf_bot_train.py", "gpu-train",
            "--repo", args.repo,
            "--gen", str(gen),
            "--shards", *train_shards,
            "--epochs", str(args.epochs),
            "--hidden", str(args.hidden),
            "--mid", str(args.mid),
            "--res-blocks", str(args.res_blocks),
            "--dropout", "0.32" if args.graph else "0.28",
            "--weight-decay", "1.5e-2" if args.graph else "8e-3",
            "--subsample-frac", "0.18" if args.graph else "0.15",
            "--lr", "2.5e-4" if use_warm else "4e-4",
            "--gpu-flavor", "l4x1",
            "--timeout", "1h",
        ]
        if use_warm:
            gt_cmd += ["--init-pt", champ_pt]
        if args.graph:
            gt_cmd += ["--graph", "--gnn-dim", str(args.gnn_dim), "--gnn-layers", str(args.gnn_layers)]
        gt_out = run_cmd(gt_cmd)
        gt_jobs = parse_job_ids(gt_out)
        if len(gt_jobs) != 1:
            raise RuntimeError(f"Expected 1 GPU job, got {gt_jobs}\n{gt_out}")
        wait_for_jobs(api, gt_jobs, poll_s=15, label=f"gen{gen}-gpu-train")
        val_summary = extract_best_val(api, gt_jobs[0])

        # Stage 3: Verify parity + paired-mirror ladder gate vs current champion
        model_prefix = "cocvn_gnn_gen" if args.graph else "cocvn_gen"
        cand_remote = f"v1/{model_prefix}{gen}.cocvn"
        parity_remote = f"v1/{model_prefix}{gen}_parity.json"
        cand_local = None

        if args.local_eval:
            cand_local = download_model(cand_remote)
            parity_local = download_model(parity_remote)
            parity_flag = "--verify-parity-v2" if args.graph else "--verify-parity"
            run_cmd([str(GEN_DS), parity_flag, str(cand_local), str(parity_local)])

            ab_2p_out = run_cmd([
                str(BOT_AB),
                "--games", str(args.gate_games_2p),
                "--players", "2",
                "--nn", str(cand_local),
                "--base-nn", str(champ_local),
                "--base-blend", f"{args.eval_blend:.2f}",
                "--blends", f"{args.eval_blend:.2f}",
                "--threads", str(args.threads),
            ])
            r2 = parse_bot_ab(ab_2p_out)

            ab_3p_out = run_cmd([
                str(BOT_AB),
                "--games", str(args.gate_games_3p),
                "--players", "3",
                "--nn", str(cand_local),
                "--base-nn", str(champ_local),
                "--base-blend", f"{args.eval_blend:.2f}",
                "--blends", f"{args.eval_blend:.2f}",
                "--threads", str(args.threads),
            ])
            r3 = parse_bot_ab(ab_3p_out)
        else:
            eval_remote = f"v1/eval_{model_prefix}{gen}.json"
            ev_cmd = [
                "uv", "run", "scripts/launch_hf_bot_train.py", "eval",
                "--repo", args.repo,
                "--cand", cand_remote,
                "--base", state["champion_remote"],
                "--parity-json", parity_remote,
                "--eval-blend", f"{args.eval_blend:.2f}",
                "--base-blend", f"{args.eval_blend:.2f}",
                "--games-2p", str(args.gate_games_2p),
                "--games-3p", str(args.gate_games_3p),
                "--out", eval_remote,
                "--timeout", "1h",
            ]
            if args.graph:
                ev_cmd.append("--graph")
            ev_out = run_cmd(ev_cmd)
            ev_jobs = parse_job_ids(ev_out)
            if len(ev_jobs) != 1:
                raise RuntimeError(f"Expected 1 remote eval job, got {ev_jobs}\n{ev_out}")
            wait_for_jobs(api, ev_jobs, poll_s=15, label=f"gen{gen}-remote-eval")
            ev_local = Path(
                hf_hub_download(
                    repo_id=args.repo,
                    repo_type="dataset",
                    filename=eval_remote,
                    local_dir=str(ROOT / "train-runs/ladder"),
                    force_download=True,
                )
            )
            ev_data = json.loads(ev_local.read_text())
            r2 = {k: v for k, v in ev_data["2p"].items() if k != "raw"}
            r3 = {k: v for k, v in ev_data["3p"].items() if k != "raw"}

        # Strict balanced promotion gate: candidate must improve overall WITHOUT regressing 3p
        # (prevents 2p-only specialist drift like gnn_gen5!).
        edge_2p = r2["wr"] - 0.50
        edge_3p = r3["wr"] - (1.0 / 3.0)
        promoted = (
            (edge_2p >= 0.015 and edge_3p >= -0.02)
            or (edge_3p >= 0.03 and edge_2p >= -0.02)
            or (edge_2p >= 0.0 and edge_3p >= 0.0 and (r2["vp_diff"] >= 0.5 or edge_2p + edge_3p >= 0.04))
        )

        entry = {
            "gen": gen,
            "model": cand_remote,
            "vs_champ": state["champion_remote"],
            "val": val_summary,
            "2p": r2,
            "3p": r3,
            "promoted": promoted,
            "minutes": round((time.time() - t_gen) / 60.0, 1),
        }
        state["history"].append(entry)
        if promoted:
            state["champion_remote"] = cand_remote
            if args.local_eval:
                champ_local = cand_local
        save_state()

        verdict = "PROMOTED NEW CHAMPION!" if promoted else "kept previous champion"
        log(
            f"GEN {gen} RESULT ({val_summary}, {entry['minutes']}m): "
            f"2p {r2['w']}W-{r2['l']}L-{r2['d']}D ({r2['wr']*100:.1f}%, {r2['vp_diff']:+.2f} VP) | "
            f"3p {r3['w']}W-{r3['l']}L-{r3['d']}D ({r3['wr']*100:.1f}%, {r3['vp_diff']:+.2f} VP) -> {verdict}"
        )

    log(f"\n=== LADDER COMPLETE! Final champion: {state['champion_remote']} ===")


if __name__ == "__main__":
    main()
