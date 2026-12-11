# Great People and the Great Mausoleum discard piles

## Rules and defect

The Monumental Edition [English rulebook](https://wizkids.com/posters/repository/wizkids/Clash-of-Cultures---Rulebook---WEB---2021-02-05-compressed.pdf), p. 29, says Great Mausoleum draws from the **relevant** discard pile, still resolves an Event's icon and text, and places its owner's discards at the bottom of their relevant piles. Page 34 explicitly calls Great People held as Action Cards **Event cards** (including when discarded for Subterfuge). The printed English Event deck sources are recorded in `docs/card-text-audit.json`.

Great People are the physical Event cards, not extra Action cards. The engine already models that when purchasing one: it removes the Event from the Event discard and puts the corresponding action-form ID into the player's hand. The shared action-card discard function previously sent every hand card to the Action discard, including Great People. Great Mausoleum consequently offered a Great Person during an Action draw.

The corrected shared discard function maps registered Great Person action IDs back to their Event IDs and uses the existing discard helper. It covers play, ordinary discards, cancellation/discard costs, and public Great People such as Great Diplomat. Ordinary Action/Tactics cards still use the Action discard. The existing helper retains top insertion for ordinary players and bottom insertion for Mausoleum owners. Hand-card classification, play costs, card-transfer logs, and Event purchase effects are unchanged.

## Existing saves and history

Live authoritative loads repair misplaced Great People in the Action discard:

- Ordinary Action discards retain their order.
- Recovered Great People go **beneath the existing Event discard**, preserving their relative order. Old saves cannot establish chronology across the two previously separate piles, so the existing visible Event top is retained rather than guessing a new top.
- Existing copies in a hand/public area, Event draw pile, or Event discard take precedence. Repeated erroneous discards are not converted into duplicate physical cards.
- A persisted Mausoleum Action-choice prompt is updated to name the remaining Action top. If repairing it empties the Action discard, either response draws normally from the deck; it cannot grant the removed Great Person or panic.
- A repair seals existing Undo patches and removes incompatible Redo continuations because those address the obsolete pile layout/prompt. Subsequent actions use ordinary Undo/Redo rules. Repeated loads are idempotent. Filtered states are not repaired using potentially hidden information.

The independent `great_person_discard_from` boundary follows the existing rule-history mechanism: new games use `Some(0)`; a legacy live action records its next global action index. Explicit replay/redo before that boundary retains the old discard behavior, so already-recorded choices remain executable. Replay repairs piles on entering the corrected portion and before returning a live cursor. The boundary survives serialization and Undo and is clamped when branching. No schema-version bump is required.

## Regression coverage

`server/src/content/incidents/great_person_discard_tests.rs` covers all 13 registered Great People, play/discard destinations, ordinary Action-card behavior, Mausoleum top/bottom order, real Elder Statesman play, Action acceptance/decline and previews, Event selection and paid Great Merchant acquisition, Event replenishment excluding held Great People, duplicate-safe legacy repair, old pending Action choices with empty/nonempty repaired piles, historical behavior, corrected save/load/Undo/Redo, and replay of the retained Architect history followed by a corrected branch.

The Great Person and Mausoleum golden outcomes are updated only for the corrected discard destinations. General Event-discard recycling and other Mausoleum draw sequencing are outside this correction.
