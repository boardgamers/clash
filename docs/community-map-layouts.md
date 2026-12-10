# Immutable community map geometry (CommunityV1)

`GameOptions.map` is `Standard` (default; omitted from saves) or `CommunityV1`.
The latter selects one fixed layout for each supported player count, 2–4.
It does not enable six players or a map editor. The existing independent
`HomeLayout::{Legacy,ClockwiseV1}` controls seat assignment, not map selection.
Old saves without `map` retain the exact Standard geometry and RNG consumption.
Options already flow through setup, save/load, full and partial seed replay;
there is deliberately no second map selector on `Game` or `GameData`.

## Source and transcription

These are **POST7**, not the different POST6, POST8 (Japan), or POST9 (six-player)
layouts in [Maps for 6 players?](https://boardgamers.space/discussions/maps-for-6-players-awC_Mf9nYN_yeS45?p=7).
POST7 credits a BGG fan's November 2021 layouts. Source images:

- [2 players](https://boardgamers.space/api/community/images/6b00c8319cfe7a73d66ee900)
- [3 players](https://boardgamers.space/api/community/images/6b00c86a9cfe7a73d66ee914)
- [4 players](https://boardgamers.space/api/community/images/6b00c85f6eb21558d016023c)

Every outlined region was transcribed as four lattice cells, including the
colored home terrain. Two independent inspections compared every outline and
home cell with these images; no unresolved seam/cell/terrain ambiguity remained.
No source artwork is copied into the preview data.

Use flat-top axial `(q,r)` and diagram half-row `h = 2*r + q`. Screen coordinates
are `x = 1.5*q`, `y = sqrt(3)*(r + q/2)`. The leftmost occupied column is `q=0`.
The topmost center is `h=0` for 2p and `h=1` for 3p/4p. This translation preserves
the diagrams' orientation, with no scaling-dependent inference of regions.
The independent column/half-row transcription is pinned in
`server/src/map/community/tests.rs`; engine anchors are in `community.rs`.

The engine's four-cell template before rotation is `(0,0),(-1,1),(1,0),(0,1)`.
Rotations use the existing `Block::tiles` 0–5 convention, including its anchor
translation for rotations 3–5. Rotations differing by 3 occupy the same four
cells. Ordinary regions use canonical rotations 0–2; terrain still reverses
normally during exploration. Home orientations preserve the photographed
Fertile/Forest/Mountain/Barren placement. The first template cell is the starting
city; civilization-specific start blocks replace terrain in this exact same
orientation, through the existing `place_home_tiles` entrypoint.

## Frozen V1 placements

Entries below are `offset-anchor/rotation`; the order is persisted region order.
Do not reorder or modify these definitions after release: introduce a new version
instead. Home order below is **Legacy**; ClockwiseV1 swaps seats 1↔2 for 3p and
2↔3 for 4p (zero-based), just as for Standard.

| Players | Homes (Legacy order) | Ordinary regions |
|---|---|---|
| 2 | C1/3, D6/0 | A3/2, A5/2, A7/2, C3/1, C5/1, E2/2, E4/2, E6/2 |
| 3 | F1/3, B6/5, H6/1 | B1/0, B3/1, D3/2, F3/1, H3/2, J3/1, D4/0, H4/0, D6/1, F6/2, F7/0, D9/2 |
| 4 | D1/3, I4/2, A7/5, G8/0 | A3/1, C4/2, E3/1, G2/1, G4/1, B4/0, E5/1, I5/0, C6/1, G7/2, I7/1, E7/1, C8/1 |

2p homes use existing starting block 0 (Fertile, Forest, Mountain, Barren);
3p/4p homes use block 1 (Fertile, Mountain, Forest, Barren), before rotation.
Clockwise starting cities are **C2,D6** (2p), **F2,H6,C6** (3p), and
**D2,I4,G8,B6** (4p).

| Players | Ordinary / homes | Hexes | Exact rotational symmetry | Home access |
|---|---|---|---|---|
| 2 | 8 / 2 | 40 | 180° about `(q,h)=(5/2,13/2)` | 3 ordinary neighbors each; capitals 5 hex steps apart |
| 3 | 12 / 3 | 60 | 120° about `(14/3,8)` | 3 ordinary neighbors each; every capital pair 5 steps apart |
| 4 | **13 / 4** | 68 | **180°**, not fourfold, about `(9/2,17/2)` | 3 ordinary neighbors each; adjacent capitals 5 steps apart, opposite capitals 7 |

All boards and all regions are connected, with no overlapping hexes, and require
no more than the existing 16 ordinary blocks. POST7's four-player board really
has 13 ordinary regions, one of which is fixed by the 180° symmetry. Standard
continues to have 8/12/14. For 4p the minimum distances between neighboring home
*regions* are not all equal (4 versus 5 hex steps), even though adjacent capital
distances are equal. Do not describe that layout as fully symmetric or claim
competitive balance beyond these measured properties.

## Canonical preview JSON

`docs/community-map-layouts.json` is derived from the actual Rust definitions,
not a second manually maintained geometry source. It contains both Standard and
CommunityV1 at all three counts, always in ClockwiseV1 seat order:

```json
{
  "schemaVersion": 1,
  "coordinateSystem": "axial-flat-top",
  "layouts": [{
    "map": "CommunityV1",
    "players": 2,
    "homeLayout": "ClockwiseV1",
    "regions": [{
      "index": 1,
      "type": "home",
      "seat": 0,
      "anchor": {"q": 2, "r": -1},
      "rotation": 3,
      "hexes": [{"q": 2, "r": 0, "terrain": "Fertile", "startingCity": true}]
    }]
  }]
}
```

The example is abbreviated; each real region has exactly four `hexes`.
`index` is one-based engine region numbering; `seat` is zero-based and present
only for `type: "home"`. Ordinary regions have `type: "unexplored"` and all their
terrain values are `"Unexplored"`. Generic home terrain is shown, not a particular
civilization's replacement. Only each home capital has `startingCity: true`.
JSON `(q,r)` values are numeric, unlike engine save Positions, which serialize
as offset labels. Draw your own SVG boundaries from the shared region hexes.

Regenerate and check using the pinned toolchain:

```sh
cargo +1.94.1 test -p server --lib map::community::tests::write_preview_geometry -- --ignored
cargo +1.94.1 test -p server --lib map::community
cargo +1.94.1 test -p server --test community_map_tests
cargo +1.94.1 test -p server --test community_map_rules_tests
```

Runtime derived geometry goes through `game_map_setup`, which counts original
human seats (including withdrawn players), excludes NPC seats, and reads both
`home_layout` and `options.map`. This covers capitals, region membership, setup,
draft completion, Great Discoverer/Explorer, Alexander's Ruler of the World,
analysis tile reconstruction, and web-view region metadata. Withdrawals never
shrink or reinterpret the board in live play or CommunityV1 history.

### Historical Alexander compatibility

Alexander previously used the *active* human count on Standard boards. Correcting
that lookup can change an already recorded combat bonus after withdrawals. The
narrow `map_regions_from` action-history cutoff follows the repository's existing
rule-migration convention; it is **not another map selector**. New games start at
0. Old saves omit it; their first live action records the switch. Seed replay
keeps the old Standard Alexander calculation before that switch, defaults a
missing switch to after the recorded history, and clamps it to the returned
cursor when branching. Undo/Redo retain the boundary. All other geometry consumers
always use original seats, and CommunityV1 does so even in historical mode.
No format/version bump is required. Default serialized options still omit `map`.
The existing golden-fixture helper strips only its explicit current-format test
sentinel, as for the other migration cutoffs; no gameplay goldens were rewritten.

Six frozen setup fingerprints were captured by compiling pre-change commit
`270b6391` from a temporary source archive with Rust 1.94.1. Tests compare all
Standard 2/3/4-player layouts under both seating orders against those original
hashes, covering the secret map deal, players, starting player, and exact
post-setup RNG—not merely two paths through the new implementation.
