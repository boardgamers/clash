# Draft objective payment attribution

The Draft objective requires two Recruit actions using Draft in the same player
turn. Two units in one Recruit action do not count as two uses. Mercenaries still
replaces only one unit's resource cost per action.

The old objective predicate recognized only Infantry paid with enough mood tokens.
It missed Carthage's Ship/gold substitutions and Sparta's culture substitution,
and could incorrectly count mood spent on a leader or Sanitation.

Recruit execution now records whether its validated payment uses Draft or
Mercenaries, using the existing consistent ability attribution that also drives
recruitment journal entries. Japan's Shogunate card purchase explicitly uses
Draft. Ambiguous payments retain that existing attribution policy: an ability is
not attributed when the chosen payment remains legal without it. In particular,
paying two gold for an Infantry with Civil Liberties is also a normal resource
payment; it does not by itself identify a Draft use.

The server overwrites incoming `used_draft` values; clients cannot claim the
objective by supplying this field. The computed value is stored in the pending
Recruit event, so nested choices and save/load do not lose the attribution.
Older already-pending events without the field retain the previous predicate.
The existing per-turn `Used Draft` marker and objective offer/claim flow remain
unchanged.

An independent `draft_objective_from` history boundary preserves old recorded
objective choices during explicit replay/redo. Live play uses corrected
attribution; new games start at boundary zero. This does not retroactively grant
objectives for previously completed actions.

`server/tests/draft_objective_tests.rs` covers Carthage Ship/Infantry and
mood/gold/mixed payments, Sparta, Shogunate, successful objective claims, the
single-action and same-turn limits, unrelated mood costs, forged input, nested
recruitment save/load, old pending events, and the historical rule boundary.
