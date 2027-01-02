#!/usr/bin/env python3
# /// script
# requires-python = ">=3.11"
# dependencies = ["huggingface_hub"]
# ///
"""
Parallel Clash of Cultures v2 NN orchestrator on Hugging Face Jobs (same pattern as powergrid):

  Stage 1 (`selfplay`):
    Bundles `Cargo.toml`, `Cargo.lock`, `server/`, `scripts/train_bot_nn.py` to private HF
    dataset repo `coyotte508/clash-ai-v1`, then launches N concurrent `cpu-performance`
    (32-vCPU) workers compiling `gen_nn_dataset` and uploading `.cocdata` shards.

  Stage 2 (`gpu-train`):
    Launches an NVIDIA GPU (`l4x1`) job on `pytorch/pytorch:2.5.1-cuda12.4-cudnn9-runtime`
    to train `ClashValueNet` on all specified shards and upload `.cocvn`, `.pt`, and
    `_parity.json` back to `boardgamers/clash-ai-v1`.

  Stage 3 (`eval`):
    Launches a 32-vCPU `cpu-performance` job on HF to run parity verification (`gen_nn_dataset`)
    and paired-mirror `bot_ab` benchmarks (2p / 3p / optional 4p) with ZERO local CPU usage,
    uploading a structured JSON summary back to `boardgamers/clash-ai-v1`.

Usage:
  python3 scripts/launch_hf_bot_train.py selfplay --gen 1 --workers 2 --games-per-worker 1500
  python3 scripts/launch_hf_bot_train.py gpu-train --gen 1 --shards v1/sp_gen1_w0.cocdata v1/sp_gen1_w1.cocdata
  python3 scripts/launch_hf_bot_train.py eval --cand v1/cocvn_gnn_gen12.cocvn --base v1/cocvn_gen28.cocvn --out v1/eval_gnn12_vs_28.json
"""
import argparse
import json
import tarfile
import tempfile
from pathlib import Path

from huggingface_hub import HfApi, get_token

REPO_ID = "boardgamers/clash-ai-v1"
ROOT = Path(__file__).resolve().parents[1]


def make_source_bundle(out_tar: Path):
    with tarfile.open(out_tar, "w:gz") as tf:
        for rel in [
            "Cargo.toml",
            "Cargo.lock",
            "server",
            "scripts/train_bot_nn.py",
            "scripts/train_bot_gnn.py",
        ]:
            p = ROOT / rel
            if p.exists():
                tf.add(p, arcname=f"clash/{rel}")


SELFPLAY_WORKER = r"""
import os, subprocess, tarfile, time
from pathlib import Path
from huggingface_hub import HfApi, hf_hub_download

REPO_ID = os.environ["HF_REPO_ID"]
N_GAMES = int(os.environ["N_GAMES"])
SEED_OFFSET = int(os.environ["SEED_OFFSET"])
PLAYERS = os.environ.get("PLAYERS", "2")
SEED_MODEL = os.environ.get("SEED_MODEL", "")
NN_BLEND = os.environ.get("NN_BLEND", "0.65")
TEMP = os.environ.get("TEMP", "0.55")
STRONG_SEARCH = os.environ.get("STRONG_SEARCH", "0") == "1"
GRAPH_MODE = os.environ.get("GRAPH_MODE", "0") == "1"
REMOTE_OUT = os.environ["REMOTE_OUT"]

WORK = Path("/tmp/coc_sp")
WORK.mkdir(parents=True, exist_ok=True)
ENV = os.environ.copy()
ENV["PATH"] = f"/usr/local/cargo/bin:{ENV.get('PATH', '')}"

bundle = hf_hub_download(repo_id=REPO_ID, repo_type="dataset", filename="v1/source-bundle.tar.gz")
with tarfile.open(bundle, "r:gz") as tf:
    tf.extractall(WORK)
src_dir = WORK / "clash"

subprocess.run(
    ["cargo", "build", "--release", "--package", "server", "--example", "gen_nn_dataset"],
    cwd=src_dir,
    env=ENV,
    check=True,
)
out_file = WORK / "shard.cocdata"
cmd = [
    str(src_dir / "target/release/examples/gen_nn_dataset"),
    "--selfplay",
    "--games", str(N_GAMES),
    "--players", str(PLAYERS),
    "--seed-offset", str(SEED_OFFSET),
    "--temp", str(TEMP),
    "--out", str(out_file),
]
if STRONG_SEARCH:
    cmd += ["--strong-search"]
if GRAPH_MODE:
    cmd += ["--graph"]
if SEED_MODEL:
    model_path = hf_hub_download(repo_id=REPO_ID, repo_type="dataset", filename=SEED_MODEL)
    cmd += ["--nn", model_path, "--nn-blend", NN_BLEND]

t0 = time.time()
subprocess.run(cmd, env=ENV, check=True)
print(f"Generated {out_file} ({out_file.stat().st_size/(1024*1024):.1f} MiB) in {(time.time()-t0)/60:.1f} min", flush=True)
HfApi().upload_file(path_or_fileobj=str(out_file), path_in_repo=REMOTE_OUT, repo_id=REPO_ID, repo_type="dataset")
print(f"Uploaded {REMOTE_OUT}", flush=True)
"""

GPU_TRAIN_WORKER = r"""
import json, os, subprocess, tarfile
from pathlib import Path
from huggingface_hub import HfApi, hf_hub_download

REPO_ID = os.environ["HF_REPO_ID"]
SHARDS = json.loads(os.environ["DATA_SHARDS"])
OUT_PREFIX = os.environ["OUT_PREFIX"]
EPOCHS = os.environ.get("EPOCHS", "20")
HIDDEN = os.environ.get("HIDDEN", "128")
MID = os.environ.get("MID", "64")
RES_BLOCKS = os.environ.get("RES_BLOCKS", "1")
DROPOUT = os.environ.get("DROPOUT", "0.28")
WEIGHT_DECAY = os.environ.get("WEIGHT_DECAY", "8e-3")
SUBSAMPLE_FRAC = os.environ.get("SUBSAMPLE_FRAC", "0.18")
LR = os.environ.get("LR", "5e-4")
GRAPH_MODE = os.environ.get("GRAPH_MODE", "0") == "1"
GNN_DIM = os.environ.get("GNN_DIM", "32")
GNN_LAYERS = os.environ.get("GNN_LAYERS", "3")
INIT_PT = os.environ.get("INIT_PT", "")

WORK = Path("/tmp/coc_train")
WORK.mkdir(parents=True, exist_ok=True)
bundle = hf_hub_download(repo_id=REPO_ID, repo_type="dataset", filename="v1/source-bundle.tar.gz")
with tarfile.open(bundle, "r:gz") as tf:
    tf.extractall(WORK)

local_shards = [hf_hub_download(repo_id=REPO_ID, repo_type="dataset", filename=s) for s in SHARDS]
out_bin = WORK / "model.cocvn"
out_pt = WORK / "model.pt"
out_par = WORK / "parity.json"

train_script = "train_bot_gnn.py" if GRAPH_MODE else "train_bot_nn.py"
cmd = [
    "python3", "-u", str(WORK / f"clash/scripts/{train_script}"),
    "--data", *local_shards,
    "--out", str(out_bin),
    "--save-pt", str(out_pt),
    "--parity-json", str(out_par),
    "--epochs", EPOCHS,
    "--hidden", HIDDEN,
    "--mid", MID,
    "--res-blocks", RES_BLOCKS,
    "--dropout", DROPOUT,
    "--weight-decay", WEIGHT_DECAY,
    "--subsample-frac", SUBSAMPLE_FRAC,
    "--lr", LR,
    "--batch-size", "512" if GRAPH_MODE else "2048",
]
if GRAPH_MODE:
    cmd += ["--gnn-dim", GNN_DIM, "--gnn-layers", GNN_LAYERS]
if INIT_PT:
    cmd += ["--init-pt", hf_hub_download(repo_id=REPO_ID, repo_type="dataset", filename=INIT_PT)]

subprocess.run(cmd, check=True)
api = HfApi()
for local, suffix in [(out_bin, ".cocvn"), (out_pt, ".pt"), (out_par, "_parity.json")]:
    remote = f"{OUT_PREFIX}{suffix}"
    api.upload_file(path_or_fileobj=str(local), path_in_repo=remote, repo_id=REPO_ID, repo_type="dataset")
    print(f"Uploaded {remote}", flush=True)
"""


EVAL_WORKER = r"""
import json, os, re, subprocess, tarfile, time
from pathlib import Path
from huggingface_hub import HfApi, hf_hub_download

REPO_ID = os.environ["HF_REPO_ID"]
CAND_MODEL = os.environ["CAND_MODEL"]
BASE_MODEL = os.environ.get("BASE_MODEL", "")
PARITY_JSON = os.environ.get("PARITY_JSON", "")
GRAPH_MODE = os.environ.get("GRAPH_MODE", "0") == "1"
EVAL_BLEND = os.environ.get("EVAL_BLEND", "0.75")
BASE_BLEND = os.environ.get("BASE_BLEND", EVAL_BLEND)
GAMES_2P = int(os.environ.get("GAMES_2P", "32"))
GAMES_3P = int(os.environ.get("GAMES_3P", "16"))
GAMES_4P = int(os.environ.get("GAMES_4P", "0"))
REMOTE_OUT = os.environ["REMOTE_OUT"]

WORK = Path("/tmp/coc_eval")
WORK.mkdir(parents=True, exist_ok=True)
ENV = os.environ.copy()
ENV["PATH"] = f"/usr/local/cargo/bin:{ENV.get('PATH', '')}"

bundle = hf_hub_download(repo_id=REPO_ID, repo_type="dataset", filename="v1/source-bundle.tar.gz")
with tarfile.open(bundle, "r:gz") as tf:
    tf.extractall(WORK)
src_dir = WORK / "clash"

bins = ["--example", "bot_ab"]
if PARITY_JSON:
    bins += ["--example", "gen_nn_dataset"]
subprocess.run(
    ["cargo", "build", "--release", "--package", "server", *bins],
    cwd=src_dir,
    env=ENV,
    check=True,
)

cand_local = hf_hub_download(repo_id=REPO_ID, repo_type="dataset", filename=CAND_MODEL)
base_local = hf_hub_download(repo_id=REPO_ID, repo_type="dataset", filename=BASE_MODEL) if BASE_MODEL else ""

if PARITY_JSON:
    par_local = hf_hub_download(repo_id=REPO_ID, repo_type="dataset", filename=PARITY_JSON)
    flag = "--verify-parity-v2" if GRAPH_MODE else "--verify-parity"
    subprocess.run(
        [str(src_dir / "target/release/examples/gen_nn_dataset"), flag, cand_local, par_local],
        env=ENV,
        check=True,
    )

def parse_bot_ab(output: str) -> dict:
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

def run_ab(players: int, games: int) -> dict:
    cmd = [
        str(src_dir / "target/release/examples/bot_ab"),
        "--games", str(games),
        "--players", str(players),
        "--nn", cand_local,
        "--blends", EVAL_BLEND,
        "--threads", str(os.cpu_count() or 32),
    ]
    if base_local:
        cmd += ["--base-nn", base_local, "--base-blend", BASE_BLEND]
    res = subprocess.run(cmd, env=ENV, capture_output=True, text=True, check=True)
    out = res.stdout + "\n" + res.stderr
    print(out, flush=True)
    parsed = parse_bot_ab(out)
    parsed["raw"] = out.strip()
    return parsed

t0 = time.time()
summary = {
    "cand": CAND_MODEL,
    "base": BASE_MODEL or "heuristic",
    "eval_blend": float(EVAL_BLEND),
    "base_blend": float(BASE_BLEND) if base_local else 0.0,
}
if GAMES_2P > 0:
    summary["2p"] = run_ab(2, GAMES_2P)
if GAMES_3P > 0:
    summary["3p"] = run_ab(3, GAMES_3P)
if GAMES_4P > 0:
    summary["4p"] = run_ab(4, GAMES_4P)
summary["minutes"] = round((time.time() - t0) / 60.0, 2)

out_json = WORK / "eval.json"
out_json.write_text(json.dumps(summary, indent=2) + "\n")
HfApi().upload_file(path_or_fileobj=str(out_json), path_in_repo=REMOTE_OUT, repo_id=REPO_ID, repo_type="dataset")
print(f"Uploaded {REMOTE_OUT}", flush=True)
"""


def main():
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="stage", required=True)

    sp = sub.add_parser("selfplay")
    sp.add_argument("--repo", default=REPO_ID)
    sp.add_argument("--gen", type=int, required=True)
    sp.add_argument("--workers", type=int, default=2)
    sp.add_argument("--games-per-worker", type=int, default=1500)
    sp.add_argument("--players", default="mix", help="mix (2/2/3/4) or comma-separated e.g. 2,3,4")
    sp.add_argument("--seed-model", default="")
    sp.add_argument("--nn-blend", type=float, default=0.65)
    sp.add_argument("--temp", type=float, default=0.55)
    sp.add_argument("--strong-search", action="store_true")
    sp.add_argument("--graph", action="store_true")
    sp.add_argument("--flavor", default="cpu-performance")
    sp.add_argument("--timeout", default="3h")
    sp.add_argument("--dry-run", action="store_true")

    gt = sub.add_parser("gpu-train")
    gt.add_argument("--repo", default=REPO_ID)
    gt.add_argument("--gen", type=int, required=True)
    gt.add_argument("--shards", nargs="+", required=True)
    gt.add_argument("--init-pt", default="")
    gt.add_argument("--epochs", type=int, default=20)
    gt.add_argument("--hidden", type=int, default=128)
    gt.add_argument("--mid", type=int, default=64)
    gt.add_argument("--res-blocks", type=int, default=1)
    gt.add_argument("--dropout", type=float, default=0.28)
    gt.add_argument("--weight-decay", type=float, default=8e-3)
    gt.add_argument("--subsample-frac", type=float, default=0.18)
    gt.add_argument("--lr", type=float, default=5e-4)
    gt.add_argument("--graph", action="store_true")
    gt.add_argument("--gnn-dim", type=int, default=32)
    gt.add_argument("--gnn-layers", type=int, default=3)
    gt.add_argument("--out-tag", default="")
    gt.add_argument("--gpu-flavor", default="l4x1")
    gt.add_argument("--timeout", default="2h")
    gt.add_argument("--dry-run", action="store_true")

    ev = sub.add_parser("eval")
    ev.add_argument("--repo", default=REPO_ID)
    ev.add_argument("--cand", required=True, help="Candidate remote .cocvn path in HF dataset")
    ev.add_argument("--base", default="", help="Optional baseline remote .cocvn path (empty = pure heuristic)")
    ev.add_argument("--parity-json", default="", help="Optional remote _parity.json to verify before bot_ab")
    ev.add_argument("--graph", action="store_true")
    ev.add_argument("--eval-blend", type=float, default=0.75)
    ev.add_argument("--base-blend", type=float, default=0.75)
    ev.add_argument("--games-2p", type=int, default=32)
    ev.add_argument("--games-3p", type=int, default=16)
    ev.add_argument("--games-4p", type=int, default=0)
    ev.add_argument("--out", required=True, help="Remote JSON path in HF dataset (e.g. v1/eval_gen13.json)")
    ev.add_argument("--flavor", default="cpu-performance")
    ev.add_argument("--timeout", default="1h")
    ev.add_argument("--dry-run", action="store_true")

    args = ap.parse_args()
    token = get_token()
    if not token and not args.dry_run:
        raise SystemExit("Missing Hugging Face token (run `hf auth login` or set HF_TOKEN)")
    api = HfApi(token=token)

    with tempfile.TemporaryDirectory() as td:
        bundle = Path(td) / "source-bundle.tar.gz"
        make_source_bundle(bundle)
        print(f"Packed source bundle ({bundle.stat().st_size / (1024*1024):.2f} MiB)")
        if not args.dry_run:
            api.create_repo(args.repo, repo_type="dataset", private=True, exist_ok=True)
            api.upload_file(
                path_or_fileobj=str(bundle),
                path_in_repo="v1/source-bundle.tar.gz",
                repo_id=args.repo,
                repo_type="dataset",
            )

    if args.stage == "selfplay":
        ext = "cocgraph" if args.graph else "cocdata"
        prefix = "gnn" if args.graph else "sp"
        for wi in range(args.workers):
            remote_out = f"v1/{prefix}_gen{args.gen}_w{wi}.{ext}"
            env = {
                "HF_REPO_ID": args.repo,
                "N_GAMES": str(args.games_per_worker),
                "SEED_OFFSET": str(args.gen * 1_000_000 + wi * args.games_per_worker),
                "PLAYERS": str(args.players),
                "SEED_MODEL": args.seed_model,
                "NN_BLEND": str(args.nn_blend),
                "TEMP": str(args.temp),
                "STRONG_SEARCH": "1" if args.strong_search else "0",
                "GRAPH_MODE": "1" if args.graph else "0",
                "REMOTE_OUT": remote_out,
            }
            if args.dry_run:
                print("[dry-run] selfplay job:", env)
                continue
            job = api.run_job(
                image="rust:1.94-bookworm",
                command=[
                    "bash",
                    "-lc",
                    "apt-get update -qq && apt-get install -y -qq python3 python3-pip >/dev/null && "
                    "pip3 install -q --break-system-packages huggingface_hub && "
                    f"python3 -u - <<'PYEOF'\n{SELFPLAY_WORKER}\nPYEOF",
                ],
                flavor=args.flavor,
                timeout=args.timeout,
                env=env,
                secrets={"HF_TOKEN": token},
            )
            print(f"Launched selfplay worker {wi}: {job.id} ({job.url}) -> {remote_out}")
    elif args.stage == "gpu-train":
        model_prefix = "cocvn_gnn_gen" if args.graph else "cocvn_gen"
        out_prefix = f"v1/{model_prefix}{args.gen}{args.out_tag}"
        env = {
            "HF_REPO_ID": args.repo,
            "DATA_SHARDS": json.dumps(args.shards),
            "OUT_PREFIX": out_prefix,
            "EPOCHS": str(args.epochs),
            "HIDDEN": str(args.hidden),
            "MID": str(args.mid),
            "RES_BLOCKS": str(args.res_blocks),
            "DROPOUT": str(args.dropout),
            "WEIGHT_DECAY": str(args.weight_decay),
            "SUBSAMPLE_FRAC": str(args.subsample_frac),
            "LR": str(args.lr),
            "GRAPH_MODE": "1" if args.graph else "0",
            "GNN_DIM": str(args.gnn_dim),
            "GNN_LAYERS": str(args.gnn_layers),
            "INIT_PT": args.init_pt,
        }
        if args.dry_run:
            print("[dry-run] gpu-train job:", env)
            return
        job = api.run_job(
            image="pytorch/pytorch:2.5.1-cuda12.4-cudnn9-runtime",
            command=[
                "bash",
                "-lc",
                "pip install -q huggingface_hub numpy && "
                f"python3 -u - <<'PYEOF'\n{GPU_TRAIN_WORKER}\nPYEOF",
            ],
            flavor=args.gpu_flavor,
            timeout=args.timeout,
            env=env,
            secrets={"HF_TOKEN": token},
        )
        print(f"Launched GPU train job: {job.id} ({job.url}) -> {out_prefix}.cocvn")
    elif args.stage == "eval":
        env = {
            "HF_REPO_ID": args.repo,
            "CAND_MODEL": args.cand,
            "BASE_MODEL": args.base,
            "PARITY_JSON": args.parity_json,
            "GRAPH_MODE": "1" if args.graph else "0",
            "EVAL_BLEND": f"{args.eval_blend:.2f}",
            "BASE_BLEND": f"{args.base_blend:.2f}",
            "GAMES_2P": str(args.games_2p),
            "GAMES_3P": str(args.games_3p),
            "GAMES_4P": str(args.games_4p),
            "REMOTE_OUT": args.out,
        }
        if args.dry_run:
            print("[dry-run] eval job:", env)
            return
        job = api.run_job(
            image="rust:1.94-bookworm",
            command=[
                "bash",
                "-lc",
                "apt-get update -qq && apt-get install -y -qq python3 python3-pip >/dev/null && "
                "pip3 install -q --break-system-packages huggingface_hub && "
                f"python3 -u - <<'PYEOF'\n{EVAL_WORKER}\nPYEOF",
            ],
            flavor=args.flavor,
            timeout=args.timeout,
            env=env,
            secrets={"HF_TOKEN": token},
        )
        print(f"Launched remote eval job: {job.id} ({job.url}) -> {args.out}")


if __name__ == "__main__":
    main()
