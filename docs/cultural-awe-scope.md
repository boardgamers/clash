# Cultural Awe: pending action ownership

Cultural Awe is the printed name of internal `Cultural Takeover`, action cards
15 and 16. The English action-deck scan recorded in `card-text-audit.json` reads:

> After declaring an Influence Culture action, play this card to target a size 1
> Barbarian city rather than a player (all other rules apply).
>
> If successful, replace the Settlement piece with yours. If there are any
> Barbarian units, you may convert one into a Settler or Infantry and remove the
> rest.
>
> This is not regarded as a battle and does not trigger any capture rules.

Source (Barbarian icons transcribed):
https://cdn.steamusercontent.com/ugc/1781731512046582765/54C4F5AA6E9F0654E9E9379CD3D4BEECF8F7293C/

## Reported defect

The card itself was already discarded when played. Its separate bare
`CulturalTakeover` effect, however, was global and had no owner or lifetime.
A faulty base/modifier action comparison also allowed the player to end the
turn without using it. Another player could then use the marker to take a
Barbarian settlement; the effect survived save/reload and could even persist
into later rounds. The effects panel incorrectly attributed it to whichever
player was currently answering an event.

The defect was reproduced with both card IDs, including an opponent playing
Egypt, using the existing Cultural Takeover fixture. The civilization is not
part of the cause.

## Implemented behavior

The viewer's two-step interaction (play the card, then choose influence) now
represents one owner-scoped pending action, not a reusable or shared bonus:

- Only the owner may use or consume the modifier within its permitted scope.
- Resolve it once on the associated influence attempt, whether it succeeds or
  fails; explicitly forfeiting the continuation must not leave the effect behind.
- Ending the owner's turn must never transfer or retain the unused modifier.
- Playing the other copy must not stack duplicate pending effects.
- Old bare markers remain readable, but ambiguous or stale ownership must not
  be assigned to the current player. Only trustworthy, in-scope structured
  history can preserve a legitimate old pending effect.
- The influence selector opens after the owner's card successfully resolves,
  without automatically selecting, paying, or submitting the action. Cancellation
  by Subterfuge, another player's update, and replay must not trigger it.

This correction does not change completed takeovers or rewrite existing game
history. Historically recorded actions must remain replayable with their original
outcomes, while new actions and new branches enforce the corrected ownership and
lifetime. It does not retrieve the already-discarded card on abandonment.
