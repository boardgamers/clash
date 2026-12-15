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

This is a presentation change only. Engine rules, serialized events and
`SelectUnits` response meanings are unchanged, including pending legacy saves.

Tests: `web-client/src/viking-conversion.test.ts`,
`scripts/viking-cargo.test.cjs`, and the desktop/mobile browser checks in
`web-client/scripts/viking-cargo-smoke.mjs`.
