# Routing after casualties

## Rule and defect

The printed A21 Routing tactic in the [English action-deck scan](https://cdn.steamusercontent.com/ugc/1781731512046582765/54C4F5AA6E9F0654E9E9379CD3D4BEECF8F7293C/)
(column 5, row 3 of the eight-column, six-row texture) says:

> After removing casualties: If you eliminated at least as many units as your
> enemy, roll a die. If you roll 5 or 6, eliminate one more unit. This “hit” cannot
> be cancelled.

Routing is named `Encircled` internally. Previously its round-end tactics
listener examined provisional losses before paid cancellation abilities such as
Pygmalion's Protector. One hit against a sole defending leader therefore skipped
Routing as redundant, even if Protector subsequently canceled that hit. The final
0–0 ordinary casualties satisfy Routing's condition and require its roll if an
enemy fighter remains.

## Corrected ordering

New battles use:

1. Existing early round-end tactics, excluding Routing.
2. Both players' hit modifiers, including Protector.
3. Ordinary hit reports and casualty choices/removal.
4. Routing rolls for both players, comparing ordinary casualties only.
5. Separate removal/selection of Routing's extra casualties and updated cumulative
   hit reports. These hits cannot be canceled.
6. Result-dependent effects: Solar Eclipse's winner reward and surviving-leader
   effects such as Dido's Sacrifice.
7. Retreat, if still available.

Both Routing cards compare the same ordinary casualty counts; the first Routing
roll cannot change the second card's eligibility. Casualty owners choose their
own additional casualty. The existing casualty listener is reused, preserving
unit statistics, leader removal, and carried-unit handling. Only casualty/report
priorities (1 and 9) are reused for the additional-casualty phase, not rewards or
hit modifiers. Phase-specific listener bands are reconstructed on JSON resume.

## Compatibility

`routing_casualties_from` is an independent action-history boundary, following
`finalized_combat_from`. `Combat.routing_after_casualties` selects the pipeline for
the entire battle and defaults to false when absent. New games enable it from
zero; old live games establish the boundary at their next new battle. Historical
replay without a boundary stays legacy, while playable branches clamp it to the
next action. Undo does not erase the boundary.

Already-started battles keep their original response and dice sequence, including
subsequent combat rounds. No production save is repaired or replayed by this
change. The earlier finalized-hit pipeline remains intact for historical battles.

## Regression coverage

- `server/tests/routing_casualties_tests.rs`: synthetic fixed-die battles covering
  Protector paid/declined, Routing success/miss and both roles, ordinary versus
  extra casualty choices, JSON resume, opposing Routing cards (including a first
  successful roll), Dido, Solar Eclipse's winner reward, and unchanged legacy
  timing.
- `server/tests/routing_casualties_marker_tests.rs`: save defaults, full/partial
  replay boundaries, and undo/redo versus fresh branches.
- `web-client/src/routing-casualties.test.ts`: real rebuilt WASM calls through a
  serialized Protector decision; public views and the journal agree on cumulative
  cancellations/extra hits without fabricated rolls or duplicate unchanged reports.
- Undo prediction preserves the new boundary. Both locale catalogs include the
  corrected timing text while retaining the legacy description key.
