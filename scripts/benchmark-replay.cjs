// Local only: never calls BGS or writes reconstructed games. Saves may contain
// secrets; keep downloaded inputs outside the repository.
// Usage: node scripts/benchmark-replay.cjs <engine.js> <save.json> [...]
// Optional: CLASH_BASELINE_ENGINE=<old engine.js> verifies semantic equality;
// CLASH_REPLAY_TO=<cursor> benchmarks a partial replay rather than the full save.
const { isDeepStrictEqual } = require('node:util');
const fs = require('node:fs');
const path = require('node:path');
const { performance } = require('node:perf_hooks');

const [enginePath, ...files] = process.argv.slice(2);
if (!enginePath || files.length === 0) {
  console.error('Usage: node scripts/benchmark-replay.cjs <engine.js> <save.json> [...]');
  process.exit(1);
}
const engine = require(path.resolve(enginePath));
const baseline = process.env.CLASH_BASELINE_ENGINE
  ? require(path.resolve(process.env.CLASH_BASELINE_ENGINE))
  : null;
const to = process.env.CLASH_REPLAY_TO;
if (to !== undefined && (!/^\d+$/.test(to) || !Number.isSafeInteger(Number(to)))) {
  throw new Error('CLASH_REPLAY_TO must be a nonnegative safe integer');
}
const options = to === undefined ? {} : { to: Number(to) };

function measure(engine, raw) {
  // First invocation includes WASM/JIT warmup; report it separately.
  const times = [];
  let state;
  for (let run = 0; run < 4; run++) {
    const start = performance.now();
    const output = engine.replay(raw, options);
    times.push(performance.now() - start);
    const next = JSON.parse(output);
    if (run > 0 && !isDeepStrictEqual(next, state)) {
      throw new Error('Replay must be deterministic');
    }
    state = next;
  }
  return {
    state,
    firstMs: Math.round(times[0]),
    medianMs: Math.round(times.slice(1).sort((a, b) => a - b)[1]),
  };
}

for (const file of files) {
  const input = JSON.parse(fs.readFileSync(file, 'utf8'));
  // Accept a raw save or the admin data endpoint's { data } response.
  const data = input.data ?? input;
  const raw = typeof data === 'string' ? data : JSON.stringify(data);
  const before = baseline ? measure(baseline, raw) : null;
  const after = measure(engine, raw);
  if (before) {
    // Avoid assert's diff output: these saves can contain private game state.
    if (!isDeepStrictEqual(after.state, before.state)) {
      throw new Error(`Replay differs from baseline for ${path.basename(file)}`);
    }
  }
  console.log(JSON.stringify({
    file: path.basename(file),
    to: options.to ?? 'end',
    firstMs: after.firstMs,
    medianMs: after.medianMs,
    ...(before && {
      baselineFirstMs: before.firstMs,
      baselineMedianMs: before.medianMs,
      identical: true,
    }),
  }));
}
