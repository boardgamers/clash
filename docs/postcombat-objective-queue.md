# Private planning during postcombat objective choices

The existing action queue can continue while another player chooses whether to
complete an objective after combat. The queue row uses “Choosing an objective”;
there is no separate panel. An existing plan keeps its key, actions and explicit
Wait preference across objective-choice and settler-placement handoffs.

For newly finishing city battles, all combat-end rewards and objective checks
finish before the losing defender's replacement Settler request. If that request
is eligible, accumulated objectives for both participants are offered first;
then the defender places the Settler. For example, Great Battle and Defiance
(internal `Resistance`) are offered before placement, including when a qualifying
army casualty came from Martyr. Other battles retain their completion-time offer.

Eligibility requires a normal round, an optional zero-or-one objective-card
request from the objective-selection ability, and serialized `combat_turn_owner`
provenance. A single completed-combat objective event is supported as before.
The only supported nested shape is that objective event above a new-format
`CombatEnd` paused at the defender's post-reward checkpoint, after the attacker's
listeners have finished. Own pending choices, unfinished fighting, status-phase,
mandatory requests and unrelated nested prompts remain excluded.

`battle_objectives_from` preserves the old response order in historical replay.
Each new `CombatEnd` freezes its timing in `objectives_before_settler`; resuming an
already-open legacy event never restamps it. Legacy priority-102 Settler prompts
therefore remain valid, resolve once, and retain Settler → objectives order.
There is no live-game migration or historical backfill. Missing objective
provenance still fails closed for planning.

Queue keys redact private objective identities and choices before hashing, so the
owner's stripped board agrees with the authoritative board without leaking an
opponent's cards. Plans remain private. A queued response may answer the owner's
own post-battle objective when it becomes active; subsequent ordinary actions
remain paused until every pending choice finishes and are then revalidated. **End turn is only queued:** it cannot
advance the real turn or erase a defender's objective while either objectives or
Settler placement remain pending. Projection does not claim an objective on
anyone's behalf; the owner must explicitly choose their own objective.

The native resistance regressions cover combat win/draw/loss, Martyr casualties,
objective claim/skip, reload, privacy, invalid keys, legacy prompts, and queued
End turn across both choices. Timing tests reconstruct recorded old and new
response orders and check full/partial replay of the rule boundary.
Real-WASM regressions run through `web-client`'s `npm test` and Web viewer CI,
alongside the existing status-phase tests:

```sh
cd web-client
npm run build:bridge
npm test
npm run build
node scripts/postcombat-queue-smoke.mjs
```

The focused browser smoke uses the actual production controller, viewer and WASM
with a local platform transport. It checks the objective → settler transition,
private Wait submission and replay only after the defender's explicit claim and
replacement Settler placement.

## Tributes release blocker

The AI selected its preferred collection modifier once for the entire player,
then applied it to every activatable city. With Acamapichtli in a small city,
that offered Tributes in other cities, which the authoritative executor correctly
rejected. The AI now uses the existing per-city availability filter before
choosing a variant. No leader eligibility, size limit, fee or action cost changes.

`server/tests/tributes_ai_tests.rs` constructs a small public fixture, exercises
both eligible and oversized leader cities, verifies the ordinary fallback in the
other city, and executes every offered collection (including its payment).
The regression fails against the previous generator. `scripts/tributes.test.cjs`
keeps both normal and queued WASM legality strict, rejecting wrong-city and
oversized-city Tributes while accepting the eligible city. It runs in `npm test`.

Release targets: viewer **0.1.231**, engine **0.4.163**. Use pinned Rust 1.94.1,
full workspace tests including random actions, all frontend/localization checks,
and main-commit Check and Web viewer CI before publishing. Preserve catalog
revision 8 (46 definitions), artwork revision 4, all 60 named assets, gallery,
Standard settings, preferences and unrelated metadata. No live-game actions,
rewinds, migrations, repairs or backfills.

The queue browser smoke supports `CLASH_MOBILE=1` and an optional
`CLASH_VIEWER_URL` for testing hosted viewer/WASM bytes with a synthetic local
transport; `CLASH_WASM` selects the downloaded engine. These never submit moves
to production games.
The achievement artwork input manifest's lockfile hash is refreshed only for the
viewer version bump; dependencies and every artwork source/output are unchanged.
