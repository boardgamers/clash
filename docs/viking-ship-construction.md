# Viking Ship Construction choices

An eligible Viking ship moving onto land may become a **Settler or Infantry**.
The engine does not track the ship's former land-unit type and does not require
it to return to that type. Ships that were already ships have the same choices.

The conversion must still respect available pieces and the destination's army
stack limit, counting army passengers and units already there. If only one
allocation is legal, the engine can resolve it automatically. Landing cannot use
Ship Construction to enter an enemy-occupied space. Cargo is unloaded when its
ship converts; cargo units keep their own types.

For one ship, the viewer presents explicit **Convert · Infantry** and
**Convert · Settler** buttons. For several ships, selected ships become Settlers
and unselected ships become Infantry; the outcome counts are shown beside the
**Convert** confirmation. Converting all ships to Infantry is not a skipped
conversion and is no longer labelled “Skip”.

The explicit choice buttons are a presentation change only; `SelectUnits`
continues to identify which ships become Settlers.

## Landing terrain and movement

Ship Construction applies arrival restrictions after the final land-unit types
are known, including passengers unloaded by the conversion:

- Forest (including exhausted Forest) prevents armies from attacking later that
  turn. Settlers do not gain this army restriction. A peaceful move is still
  possible during a later Move action.
- Mountain (including exhausted Mountain) stops ordinary further movement that
  turn, subject to the normal rules' exceptions. Longships does not exempt land
  units from terrain restrictions.
- Unloaded passengers count as moved in the current Move action. They cannot
  immediately move again as a separate group within that action.
- Ordinary sea travel leaves passengers aboard and does not consume their later
  explicit disembark movement. The correction is specific to conversion landings.

Both manual and automatic conversions apply these effects. In particular, when
no Settler pieces are available, the zero-selection allocation still converts
the ships to Infantry and unloads their cargo; it must not skip the conversion.

The `ship_conversion_movement_from` action boundary preserves old recorded
movement and conversion effects during replay and Redo. New live responses to
saved pending conversions use the corrected landing effects. Undo restores the
pending ships and their cargo; it does not erase the history boundary. Completed
old landings are not retroactively rewritten.

Tests: `server/tests/viking_landing_tests.rs`,
`server/src/ship_conversion_history_tests.rs`,
`web-client/src/viking-landing.test.ts`,
`web-client/src/viking-conversion.test.ts`, and `scripts/viking-cargo.test.cjs`.
The desktop/mobile browser checks are in
`web-client/scripts/viking-cargo-smoke.mjs`.
