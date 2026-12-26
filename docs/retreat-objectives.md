# Retreat-ended combat objectives

## Source of the bug

A voluntary or forced retreat ends `combat_round_end` without calling `end_combat`: `server/src/combat_listeners.rs` returns `None` after moving retreating attackers. Consequently no `CombatEnd` persistent event and no action-log `combat_stats` record are produced. Objectives that only listened to `combat_end` could miss conditions already satisfied during the battle.

Retreat must **not** be represented as `AttackerWins`, `DefenderWins`, or `Draw`. Those values drive captures, winner rewards, replacement Settlers, objective ordering, combat estimates, and replay/history consumers. Adding a new `CombatResult` plus firing `CombatEnd` would require auditing all of those consumers and a save/replay compatibility boundary; that is a separate source-level refactor, not a safe objective-only fix.

## Scoped correction

`is_final_retreat` in `combat_listeners.rs` identifies the actual final `Retreat` phase: no final combat result and `CombatRetreatState::EndAfterCurrentRound`. This includes voluntary retreats and forced retreats such as Solar Eclipse and Dido, while excluding earlier rounds and battles that continue after a declined invitation.

Outcome-independent checks reuse their existing combat-end predicate from a `combat_retreat` listener. They do not call `on_end_combat`, set a result, or fire victory/capture/reward consumers. Listener priorities are unique because the event registry rejects different origins at the same priority.

A dynamic filter attached only to `combat_retreat` runs immediately before each listener callback. The mandatory Retreat decision always runs. Later listeners see the updated round, including a voluntary retreat chosen during dispatch. Disabled listeners are skipped before they can advance `last_priority_used`, grant rewards, or open prompts. Combat estimates suppress these post-battle effects.

Covered conditions:

- **Great Battle** (cards 6 and 19): participation in a land battle with at least six starting Army units combined. Retreating still counts as participation; a win is not required. Both participants receive their normal opportunity in sequence. Its existing `great_battle_retreat_from` boundary is preserved.
- **Legend / Legendary Battle** (card 18): existing retreat handling remains historically compatible and is excluded from combat previews.
- **General**: at least three opposing Army casualties in one land battle.
- **Aggressor**: the corrected attacker/human/two-Army-casualty predicate; its historical eligibility boundary is unchanged. A retreat has no winner, so only the corrected printed predicate applies.
- **Resistance** (printed Defiance, cards 27 and 28): defender-only condition when the attacker lost at least two Army units.
- Egypt **Embalming**: after-battle culture reward when the participant has at most four culture tokens.
- Vikings **Rune Stones**: optional Obelisk conversion after at least two fighter losses; the choice and reward still occur only after the player responds.
- Japan Jimmu **Mythical**: optional recovery of a used discarded tactics card when Jimmu survived; payment and recovery still occur only after the player responds.

The new listeners share the persisted `retreat_objectives_from` rule boundary. New games enable them from action zero. Missing markers in old saves default beyond recorded history during replay; a playable branch clamps the boundary to its next action. Undo and viewer prediction treat it as independent rule-version metadata.

Win/capture/loss-result objectives and effects intentionally remain on `combat_end`: Conqueror, Defiance/Against All Odds, Naval Assault, Bold, Barbarian Conquest/Assimilator, Great Commander, Brutus/King Slayer, Trample, Sea Cleansing, Captivi, Provinces, Proconsul, Captives, Fast War, Fanaticism, Teach Us, replacement Settlers, and capture-based leader effects. A retreat has no winner or captured city, so they must not be offered.

**Scavenger is not changed by this scoped release.** Its existing predicate approximates lost-unit identity, position, and Trade Routes eligibility from aggregate `CombatStats`; defender losses and Ship losses need a separate data/predicate correction before adding a retreat path.

**Warmonger is not fixed by this scoped change.** Its two-battle participation count reads action-log `combat_stats`, and retreat-ended battles currently write no such record. Correcting that requires the separate source-level combat-history/replay design. The existing limitation remains documented in `warmonger-objective.md`.

The Pirates battle reward also remains for a separate audit because it is outcome-independent but currently listens only to `combat_end`.

## Compatibility and verification

The change does not rewrite old combat records, completed objectives, scores, or pending responses. New retreat opportunities use the ordinary objective/claim flow and survive serialization like other pending choices. Full and partial replay preserve recorded response sequences; new live branches can use the corrected behavior at the boundary.

Focused native coverage includes real attack/retreat flows, attacker and defender claim/skip handoff after reload, declining retreat, forced retreat without a voluntary response, listener-priority combinations, complete serialized legacy-state comparisons, missing-marker full/partial replay, and combat-preview side-effect checks. Civilization coverage includes Embalming culture limits, Rune Stones accept/decline, and Jimmu playing a tactics card before Mythical recovery/decline.

The downloaded reported 4v4 save was also checked locally without modifying the source game: its old history did not invent Great Battle, a new retreat branch offered card 19, claiming completed the objective, and the completed state replayed. Private save data is not committed.
