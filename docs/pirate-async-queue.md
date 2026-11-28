# Pirate raid: private async queue (viewer 0.1.247 / engine 0.4.178)

During a normal playing round, after pirates are placed, the raid can ask several
players in turn to pay a mandatory bribe. The raid owner can now queue their
remaining moves and choose **Wait for choice** while another player pays. The
owner's queued actions and Wait flag are private; no bribe is chosen on anyone's
behalf. The key stays stable across other payers and a save/reload, and the engine
revalidates each action after the last bribe, retaining a private failed suffix
when the board changed.

Eligibility is intentionally narrow: one incident event, the owning active
player, the Pirates Spawn and Raid base effect, completed placement, no pending
owner mood reduction, and precisely the mandatory incident-origin bribe at
priority 102. Own bribes, nested/status-phase events, unrelated payments and
mood decisions cannot offer speculative actions. The native regression triggers
incident 54 through ordinary research and plays through actual placement and
bribes. Further native and real Node/WASM tests cover privacy, reload, multiple
payers, stale keys, exclusions, failure and replay. The desktop/mobile browser
smoke exercises the production controller's queue row and Wait button against
real engine state using a synthetic local transport; it never sends a production
game move.

Release targets are viewer **0.1.247** and engine **0.4.178**. Before release,
run pinned Rust formatting, full workspace tests (including random actions) and
Clippy; rebuild the WASM bridge; run frontend check, test, localization and build;
run `node web-client/scripts/pirate-queue-smoke.mjs` from the web-client folder
and the publisher's `--dry-run --version=1 --engine=<frozen tarball>` after
building. Publish only the exact frozen viewer and engine after matching main
CI. Preserve achievement catalog revision 8 / 46 definitions, artwork revision
4 / 60 hosted assets, gallery, options, preferences and unrelated metadata.
No migration, live-game repair, backfill or production writes are needed.
