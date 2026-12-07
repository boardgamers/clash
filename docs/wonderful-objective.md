# Wonderful: ongoing instant eligibility

Printed Monumental Edition objective O32 (internal `Magnificent Culture`) reads:

> Immediately: On your turn if you are the only player to have Constructed a
> Wonder this game.
>
> OR Status Phase: You were the only one to Construct a Wonder this Age.

Source: [English objective deck scan](https://cdn.steamusercontent.com/ugc/1781731512046605829/43DEFEAC6C24E28AFBE67BD5DB2E44AA9B5BD073/), recorded in `card-text-audit.json`.

The instant condition is not limited to the construction event or to holding the
card before construction. Great Statue can draw Wonderful as its construction
reward; an eligible player can also obtain the card later. Event listeners are
snapshotted before the Statue's draw, so relying only on `play_wonder_card` misses
that case and misrepresents the printed rule.

## Behavior

- Evaluate the ongoing condition after an action/event chain finishes and at the
  beginning of the owner's turn. Use active construction history, not current
  Wonder ownership, and exclude the undone redo tail.
- Offer the normal optional claim/skip prompt. Do not automatically award points.
- A skip suppresses repeated offers for that turn, including across reloads. The
  next own turn may offer it again; Status Phase eligibility is independent.
- An eligible full live save is also checked on load, so a player whose turn is
  still open when the engine updates can claim immediately without another move.
  Unrelated pending choices finish first. Completed moves and awards are not
  rewritten.
- Already-filtered snapshots do not generate prompts. The per-turn offer marker
  is private and is removed from opponent/spectator projections.

## History compatibility

`wonderful_instant_from` is independent of the existing
`wonderful_eligibility_from` Age/sole-builder correction. Older reconstruction
keeps the previous construction-only behavior; new history and Redo reproduce the
current-condition prompt. A load-generated prompt is recreated before its first
recorded response. Undo retains the rule boundary while undoing the claim/skip
normally. A migration-created prompt retires an incompatible redo continuation.

Regression coverage lives in `wonderful_current_condition_tests.rs`,
`wonder_objective_tests.rs`, `scripts/wonderful-objective.test.cjs`, and the viewer's
objective-timing and undo-prediction tests. The viewer and native client describe
both timing windows; all 17 localization catalogs include the corrected rule.
