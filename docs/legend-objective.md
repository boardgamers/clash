# Legend (Objective O18)

## Printed rule

The English Monumental Edition Objective deck scan, identified by
`english-objective-deck` in `card-text-audit.json`, shows O18 **Culture / Legend**
in column 7, row 1 of its 8-column, 5-row texture:

https://cdn.steamusercontent.com/ugc/1781731512046605829/43DEFEAC6C24E28AFBE67BD5DB2E44AA9B5BD073/

The Legend half reads (Wonder icon transcribed):

> Immediately: After a battle (regardless of outcome) against either a size 5
> city or a city with a Wonder.
> You must have attacked with an Army of 3+ units.

The engine retains the identifier `Legendary Battle`; the viewer displays the
printed name **Legend**.

## Eligibility

- The claimant must be the attacker, with at least three Army units at the
  start of the battle. Settlers and ships are not Army units.
- The attacked city must be size five **or** contain a Wonder; both are not
  required. Mood does not change the city's actual size for this objective.
- Winning or capturing the city is **not** required: a loss, draw, or retreat
  after fighting does not invalidate the objective.
- An undefended city still counts as a battle under the rulebook's glossary.
- The printed card does not restrict the opposing city to a human player.

The old implementation incorrectly combined the size and Wonder requirements
with AND. It did not require a win, but its description failed to explicitly say
"regardless of outcome." It also looked up the city after capture, which could
miss eligibility after razing or loss of city pieces. Eligibility must use the
attacked city's pre-capture properties rather than its later state.

Combat records now retain the qualifying city properties. Active older combats
can recover them from the original defender's city before capture or at battle
end; they are never inferred from a new owner's changed city. Retreats use a
Legend-only check after the decision (including Solar Eclipse's forced end),
without triggering unrelated combat-end or victory rewards.

The corrected description is translated in all 17 viewer locales. Legacy text
keys remain for older histories; new card descriptions use the corrected text.
