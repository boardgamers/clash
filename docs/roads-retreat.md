# Roads battle retreats

When a two-space Roads move starts a battle, an attacker retreat ends on the
legal intermediate land space, adjacent to the battle—not at the starting space
of the entire Roads move. This applies to voluntary retreats and forced retreats
such as Solar Eclipse. Surviving units in the attacking group, including settlers,
move together; units that did not join the attack stay behind.

The intermediate is retained from the validated Roads route when the attack
starts. Where several routes reach the same destination, the engine uses the
first legal route in its existing deterministic route ordering. It does not
choose a new geometric shortcut after seeing the battle outcome. Enemy-occupied
and over-capacity intermediate spaces remain illegal.

Retreat adds no resource payment or movement action. Battle movement restrictions
remain, while the Roads move continues to ignore forest/mountain penalties.
Adjacent attacks, including adjacent paid Roads moves, still retreat to their
actual origin. Ships and their cargo still retreat the full sea route to their
original space, even if the player owns Roads. Victory and defeat resolution are
otherwise unchanged. Roman Roads' longer routes between friendly cities do not
normally initiate combat.

## Compatibility

The `roads_retreat_from` action boundary preserves historical attacks and survives
serialization, full/partial replay, native Undo and predicted Undo. New combats
persist the selected `roads_retreat_position`; loading a pending combat does not
recompute its route. Already-open legacy combats without that field keep their
original retreat destination. This change does not repair or rewrite live games.

## Checks

- `cargo test -p server --test roads_retreat_tests`
- `cargo test -p server --lib roads_retreat_history_tests`
- After rebuilding the bridge: from `web-client`,
  `node --experimental-strip-types --test src/roads-retreat.test.ts src/prediction.test.ts`

Tests cover Roads and sea movement, blocked intermediate spaces, saved prompts,
forced retreats, ordinary/adjacent attacks, victory, historical reconstruction,
and player-view prediction.
