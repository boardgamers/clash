# Warmonger (Objectives O3 and O4)

## Printed rule

The English Monumental Edition objective-deck scan recorded in
`card-text-audit.json` gives the same Warmonger requirement on O3
(Coastal Culture / Warmonger) and O4 (Advanced / Warmonger):

> Immediately: After having fought two battles on your turn against two
> different Armies or cities (including Barbarians) and winning/capturing
> at least one.

Source (Barbarian icon transcribed):
https://cdn.steamusercontent.com/ugc/1781731512046605829/43DEFEAC6C24E28AFBE67BD5DB2E44AA9B5BD073/

## Reported defect

The old listener scanned the current turn's entire land-combat history without
checking the card owner's turn or participation. The winner helper assumed its
argument was a combatant, interpreting any non-attacker as the defender. This
allowed an unrelated defender's victory to satisfy the claimant's required win.

The actual claim and two-point award were reproduced when Rome attacked Greece
and then Japan on Rome's turn. Japan could score Warmonger after participating
in only one battle, and could even borrow Greece's victory when losing its own
battle. The defect is not specific to Japan or to either copy of the objective.

## Eligibility and saved prompts

- The enclosing player turn must belong to the claimant. The player answering a
  combat response is not necessarily the turn owner.
- Both counted battles must involve the claimant and eligible land Army/city
  targets; unrelated battles, sea combat, and lone-Settler captures do not count.
- Count, distinct targets, and the required victory/capture use the same eligible
  set of completed combat records, excluding undone actions.
- The targets need not belong to different players. Two different targets of
  one opponent are valid, and winning both battles is not required.
- The printed card does not say attacker-only: fighting Barbarians during the
  claimant's own turn must not be excluded just because the claimant defended.
- Revalidate already-saved pending opportunities and claim prompts, without
  blocking the remaining event queue or removing other valid objectives.
- Do not retract already-completed objectives or modify historical scores.
  Reconstructing recorded legacy history preserves its historical outcomes;
  new branches and new claims use corrected eligibility. If undo restores an
  invalid pending choice that live-load repair removes, its incompatible redo
  continuation must be retired too, rather than leaving Redo enabled for a
  missing response handler.

This correction retains the existing distinct-battle-position approximation;
it does not introduce persistent army identity tracking. It also does not change
the separate pre-existing retreat-history limitation: retreat-ended combats do
not currently store the completed combat records consumed by this objective.
Thus this is an attribution and saved-claim correction, not a complete overhaul
of Warmonger's combat-history accounting. The corrected card
text explicitly says **on your turn**, and is translated in all 17 viewer
locales while retaining the legacy description key for old histories.
