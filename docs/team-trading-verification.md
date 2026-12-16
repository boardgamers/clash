# Team seating and trading — local release review

Release candidate: **engine 0.4.215 / viewer 0.1.296**. Prepared on
`moon/team-seating-and-trading`; publication and remote pushes are intentionally
withheld pending the coordinator's independent review.

## Compatibility and transaction boundaries

- Lobby teams remain A/A/B/B. Both enabled modes use turn ring `0, 2, 1, 3`.
- `teams: true` reads as `opposite`; `false` and omission read as the omitted
  default. New lobby/serialized values are lowercase `none`, `opposite`, `adjacent`.
- Opposite preserves the exact old home permutation, including Legacy saves.
  Legacy home indexes were not clockwise: normalizing those saved homes would
  change existing games. Tests separately prove physical adjacency for Adjacent
  on both home layouts and map presets, and diagonal placement for new
  ClockwiseV1 Opposite games.
- Ask now keeps the turn owner unchanged while the protocol/view exposes the
  teammate as the responding player. The proposal and response are logged;
  ordinary game actions are blocked until the proposal is resolved.
- Leave-open offers, cancellations/declines, and card marks are private live
  metadata. They do not consume history cursors, board frames, or clock credits.
  Accepted offers and instant swaps record a self-contained transaction; replay
  never depends on unlogged negotiation or permission state.
- Recorded `Begin`, `Commit`, and `SwapCommit` payloads are **not** accepted as
  player-submitted moves. They are executable only by retained-history replay.
- Card transfers are hand-to-hand, not discards. Objective listeners move with
  the cards; stale opportunities and saved objective choices are reconciled.
- Resource totals and token totals balance separately. Ordinary storage waste is
  logged; widened arithmetic prevents overflow. Tokens have no rules storage
  cap but serialized `u8` overflow is rejected. Captives are never tradeable.
- Cross-seat changes seal undo. Trade metadata is excluded from undo patches.
  Mark edits advance a private revision even when toggled back; logged trades
  independently block platform undo even if repeated swaps restore the same hand.
  Full replay restores current private metadata only at the live tip; historical
  partial replay does not inherit future offers or marks.
- Offers and marks are filtered in both full-state `stripSecret` and standalone
  `webView`. Public history uses the existing hand-card redaction rules. `logSlice` also
  redacts Trade action payloads when called directly on authoritative state,
  including BGS spectator requests with `player: -1`. Redaction placeholders
  remain exactly representable through a JavaScript JSON parse/stringify cycle.
  Observation-based analysis clears live offers, marks and revisions before
  hidden-hand redealing, and refuses an unresolved Ask now private choice.

## Reproducible verification

Run from the worktree root with the repository's Rust 1.94.1 toolchain:

```sh
cargo +1.94.1 fmt --all -- --check
cargo +1.94.1 test --workspace --locked
RUSTFLAGS='' cargo +1.94.1 clippy --workspace --locked
RUSTUP_TOOLCHAIN=1.94.1 npm run build:bridge --prefix web-client
npm run check --prefix web-client
npm run test:vitest --prefix web-client
npm test --prefix web-client
npm run build --prefix web-client
node web-client/scripts/team-trading-smoke.mjs
CLASH_SCREENSHOT_PREFIX=/tmp/moon-17504876-team-polish node web-client/scripts/team-polish-smoke.mjs
node --test web-client/scripts/publish-team-variant-guide.test.mjs
node web-client/scripts/release-engine-check.mjs
node web-client/scripts/package-engine.mjs
```

Rust regressions live in `server/tests/team_variant_tests.rs` and
`server/tests/team_trading_tests.rs`; real protocol/WASM regressions are in
`scripts/team-trading.test.cjs` and included in `npm test`. The Vitest helper
suite has a separate configuration so it does not collect the existing
`node:test` suites. The new browser regression is included in viewer CI.

The repository's ordinary Clippy check succeeds with baseline warnings. The
stricter exploratory `--all-targets -- -D warnings` check is not clean: existing
warnings include test `unwrap()` calls, long functions, and undocumented errors.
No unrelated mass lint cleanup is included in this feature branch.

## Local artifacts and browser evidence

Generated artifacts remain gitignored, not committed or uploaded:

- Engine bridge: `web-client/.engine/server.js` and `server_bg.wasm`.
- Packaged engine: `web-client/.engine/releases/boardgamers-clash-server-0.4.215.tgz`.
- Viewer bundle and browser WASM: `web-client/dist/`.
- Achievement receipt: `web-client/.engine/achievement-assets/receipt.json`;
  the source manifest checksum was refreshed for the version/Vitest lockfile update.

The Playwright smoke uses actual authoritative WASM moves and filtered state
updates on desktop (1440×1080) and touch mobile (390×844). It exercises Ask now,
off-turn Leave open and incoming badges, and all three hand dialogs' off-turn
Tradable marks followed by a single submitted instant swap. Screenshots use:

`/tmp/moon-17504876-team-trading-{desktop,mobile}-{adjacent-seating,trade-builder,ask-now,incoming-badge,leave-open,action-tradable-swap,objective-tradable-swap,wonder-tradable-swap}.png`

The smoke dismisses the normal unseen-action recap when switching test seats;
real users each keep their own viewer session. No public game was changed.

## Final local verification receipt

- Rust workspace: **967 passed, 2 ignored, 0 failed** (77 result groups), including
  **23 trading** and **21 team-mode** integration tests.
- Frontend `npm test`: **1,598 passed, 2 skipped, 0 failed** (1,600 tests), including
  **11 real WASM trading protocol tests**.
- Vitest: **7 passed**. Guide metadata/publication-helper tests: **2 passed**;
  these use fixtures and do not publish anything.
- Svelte check: **0 errors, 0 warnings**. Rust formatting and diff checks passed.
- CI-style Clippy passed with **180 existing warnings**; the stricter warning-as-error
  exploratory run is not claimed clean.
- Localization source/parity checks passed for all **17 locale files**.
- Trading Playwright smoke: **10 authoritative submissions per viewport**, desktop
  and mobile, with **16 screenshots**. Incoming Ask now opens automatically.
- Existing team-polish smoke passed, including unclipped score pills at widths
  **320 and 390** and all three teammate hand dialogs.
- Engine diagnostics, deterministic replay, seat/spectator analysis, 100 bounded
  setting revisions and 100 collect/undo cycles passed.
- Both WASM targets, production viewer, and engine tarball rebuilt successfully.

SHA-256 of the prepared local artifacts:

| Artifact | SHA-256 |
| --- | --- |
| `boardgamers-clash-server-0.4.215.tgz` | `29d229012d11e15bfd5cef0887a67c1dbc6b0b4d368dbe99c954ef77c5e4506f` |
| `dist/viewer.js` | `6020bf7265dd3fa91aa850d9a8054afa91454c5fae4f76784fe290a21ceaab7a` |
| `dist/server_bg.wasm` | `113e0b9d766ac3d84afc67052a4fdb1d83755a3335bac2900afdcbd71deddee7` |

These are local review artifacts, not a publication receipt. Origin, coyogit and
BGS remain unchanged by this task.
