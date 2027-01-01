#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."

# 1. Browser viewer bridge (.bridge): built WITHOUT `bot-nn` (0 bytes of NN weights in frontend).
CARGO_PROFILE_RELEASE_DEBUG=0 cargo build -p server --lib --locked --target wasm32-unknown-unknown --release
wasm-bindgen target/wasm32-unknown-unknown/release/server.wasm --target web --remove-name-section --remove-producers-section --out-dir web-client/.bridge

# 2. BGS Node engine (.engine): embed `cocvn_gen19.cocvn` from `boardgamers/clash-ai-v1` when
#    available (or set CLASH_BOT_NN=0 to force a heuristic-only Node engine build).
ENGINE_WASM="target/wasm32-unknown-unknown/release/server.wasm"
if [ "${CLASH_BOT_NN:-1}" != "0" ]; then
  NN_FILE="${CLASH_BOT_NN_PATH:-train-runs/ladder/v1/cocvn_gen19.cocvn}"
  if [ ! -f "$NN_FILE" ] && command -v uv >/dev/null 2>&1; then
    echo "Fetching v1/cocvn_gen19.cocvn from boardgamers/clash-ai-v1 ..."
    uv run --with huggingface_hub python3 -c '
from huggingface_hub import hf_hub_download
hf_hub_download("boardgamers/clash-ai-v1", "v1/cocvn_gen19.cocvn", repo_type="dataset", local_dir="train-runs/ladder")
' || true
  fi
  if [ -f "$NN_FILE" ]; then
    echo "Building Node engine WASM with embedded ClashValueNet ($NN_FILE) ..."
    CLASH_BOT_NN_PATH="$(realpath "$NN_FILE")" CARGO_PROFILE_RELEASE_DEBUG=0 \
      cargo build -p server --lib --locked --target wasm32-unknown-unknown --release --features bot-nn --target-dir target/engine-nn
    ENGINE_WASM="target/engine-nn/wasm32-unknown-unknown/release/server.wasm"
  else
    echo "WARN: $NN_FILE not found; building heuristic-only Node engine WASM" >&2
  fi
fi

wasm-bindgen "$ENGINE_WASM" --target nodejs --remove-name-section --remove-producers-section --out-dir web-client/.engine
printf '{"type":"commonjs"}\n' > web-client/.engine/package.json
