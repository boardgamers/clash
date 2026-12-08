# Replay performance and slow-engine warnings

The admin engine-hangs list reported three Clash `SlowEngineCall` incidents on
December 7–8, 2026. Recorded replay durations were 3,696 ms, 6,204 ms and 4,720 ms.
These are slow-call warnings, not hard-timeout records. The platform source's
current defaults are a 2-second warning and a 10-second execution timeout; the
incident-time deployment configuration was not independently verified.

## Cause and change

Replay uses the ordinary action executor so that its returned position remains
playable, including Undo and Redo. Before this change, every action cloned the
entire accumulated history twice, serialized and parsed both copies, and diffed
them to generate an undo patch. History changes were then discarded by
`clean_patch`. Repeating this over growing history introduced an avoidable
quadratic cost.

Undo-diff snapshots now omit history **before cloning**. Ordinary saves, game
clones and undo patch application still contain the full history. The second
snapshot/diff is skipped when an information reveal or player change means no
undo patch can be retained. No replay rules, cursors, migration boundaries,
timeout settings or undo eligibility rules changed.

The JSON string roundtrip is deliberately retained: direct `serde_json::to_value`
can represent persisted `f32` values differently. All other snapshot fields,
including `log_index`, Calendar state and board history, remain unchanged.

## Measurements

Local Node/WASM benchmarks against the published **0.4.198** engine, replaying
copies of the current saves to the end. Values below are medians of three warm
runs after a separate initial run, not measurements on the production server.
The captured incident did not record its target cursor, and the games may have
advanced since then.

| Game | Retained actions | Published engine | Optimized | Speedup |
| --- | ---: | ---: | ---: | ---: |
| Minute-topaz-6712 | 451 | 1,474 ms | 213 ms | 6.9× |
| Sneaky-rodeo-5875 | 714 | 3,335 ms | 368 ms | 9.1× |
| Open-clash-d7e995e4 | 614 | 2,458 ms | 239 ms | 10.3× |

Full reconstructed JSON states were deeply equal to the published engine,
including undo patches. An additional comparison of nine cursors per game
matched full/partial replay results or rejection errors and subsequent Undo/Redo
behavior. Eight of these cursor samples supported Undo. Existing rejected cursors
were not repaired by this performance-only change.

Production saves contain game secrets: they were used only as local diagnostic
inputs outside the repository. No live games were replayed or modified, and no
incidents were cleared.

## Reproduce

Build the Node/WASM engine, then supply a local raw save or an admin `{ data }`
response. The benchmark never contacts BGS or writes reconstructed states:

```sh
bash web-client/scripts/build-bridge.sh
node scripts/benchmark-replay.cjs web-client/.engine/server.js /path/to/save.json

# Optional semantic comparison against a separately extracted engine package:
CLASH_BASELINE_ENGINE=/path/to/old/package/server.js \
  node scripts/benchmark-replay.cjs web-client/.engine/server.js /path/to/save.json

# Optional partial replay:
CLASH_REPLAY_TO=100 \
  node scripts/benchmark-replay.cjs web-client/.engine/server.js /path/to/save.json
```

The benchmark reports the initial call and warm median separately, checks
repeatability, and compares parsed states when a baseline is supplied. Timing
thresholds are intentionally not CI assertions.

## Regression coverage

- Unit test: undo-diff snapshots omit only history, do not grow when history is
  extended, and retain legacy patch values.
- `undo_snapshot_tests`: exact legacy full-diff patch equivalence, consecutive
  undos, redo tails, branching, save/reload, full/partial playable replay, player
  changes and same-player information reveals.
- Existing server tests cover Calendar knowledge/undo floors, timing credits,
  historical rule boundaries and other game behavior.
