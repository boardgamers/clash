# Cultural influence: target existence and replacement supply

Ordinary influence already required a spare building of the selected type in the
influencer's color. `Player::is_building_available` counts that color across all
players' cities and subtracts permanently destroyed pieces from its limit.

This correction closes three holes at the shared offer/action validation boundary:

- A selected building must actually exist in the selected city. A submitted action
  can no longer create a missing building by calling it an influence target.
  Missing cities and wonders return validation errors rather than panicking.
- Druidic Influence waives replacement supply only when resolution will place a
  culture marker on a Barbarian city center. Influencing an existing building in
  that city still requires a matching spare building.
- Cultural Takeover, including its pre-card eligibility preview, requires a spare
  city center even with Druidic Influence. A marker needs no center; a takeover
  does. Legality and resolution share the marker predicate so these outcomes do
  not drift apart.

## Existing games and history

`cultural_influence_validation_from` is an independent action-history boundary.
New games start at zero. New declarations from old live saves use the corrected
rules immediately, regardless of whether the saved boundary is absent or later
than the current cursor. Their first new logged action records the boundary.
Historical replay/redo before that boundary retains the old target/supply rules;
replay branches clamp the boundary to their next action. Serialization, undo
patch filtering, and predicted viewer undo preserve the boundary.

An influence attempt already waiting for range payment, a reroll, or roll-boost
payment has already been declared. Its saved attempt resolves normally; this
change does not retroactively invalidate or rewrite pending/completed outcomes.
No live production saves are migrated or edited by publication.

## Coverage and release

`server/tests/cultural_influence_validation_tests.rs` exercises physical supply
across owned and foreign cities, destroyed pieces, missing targets, Druidic marker
and takeover outcomes, historical validation, pending responses, and undo/redo.
`web-client/src/cultural-influence-validation.test.ts` exercises authoritative
Node/WASM rejection and viewer offers, including old live saves without the new
boundary. Viewer prediction tests cover retaining the boundary through undo.
The four WASM regressions were also run against the byte-verified published
0.4.228 package: the ordinary supply test passes, while each of the three bug
regressions fails. All four pass against the extracted 0.4.229 release package.

Publish viewer **0.1.318** together with engine **0.4.229**, so the local browser
bridge and authoritative BGS engine enforce the same checks.
