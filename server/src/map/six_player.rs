//! Fixed six-player board transcribed from the A/B/C fan diagram (POST9).
//! See docs/six-player-map.md. Region order is fixed for deterministic deals.
use super::{BlockPosition, MapHomePosition, MapSetup, STARTING_BLOCKS};
use crate::position::Position;

// Clockwise from the north home: A, B, C, A, B, C. Each home uses
// `STARTING_BLOCKS[0]` rotated 60° clockwise around G7 so the Fertile capital
// points inward toward G7, Barren sits on the outer rim, and Mountain/Forest
// match the photographed A/B/C layout.
const HOMES: [(&str, usize, usize); 6] = [
    ("G1", 3, 0),
    ("L4", 2, 0),
    ("L9", 1, 0),
    ("G12", 0, 0),
    ("A10", 5, 0),
    ("A4", 4, 0),
];

// Four photographed silhouettes, with six clockwise rotations per orbit around G7.
const SYMMETRIC_UNEXPLORED: [(&str, usize); 24] = [
    // D2 E2 E3 F2 and its rotations (outer northwest of A).
    ("E2", 0),
    ("J3", 2),
    ("L7", 1),
    ("I11", 0),
    ("C11", 2),
    ("A6", 4),
    // G3 H2 H3 I3 (outer northeast of A).
    ("H2", 0),
    ("K6", 2),
    ("J9", 1),
    ("F10", 0),
    ("B8", 2),
    ("C4", 1),
    // E4 F3 F4 G4 (middle northwest of A).
    ("F3", 0),
    ("I5", 2),
    ("J7", 1),
    ("H9", 0),
    ("D9", 2),
    ("C6", 1),
    // G5 G6 H4 H5 (inner northeast of A).
    ("G5", 1),
    ("I6", 0),
    ("H8", 2),
    ("F8", 1),
    ("E7", 0),
    ("E6", 2),
];

pub(super) fn map_setup() -> MapSetup {
    let mut setup = MapSetup::new(
        HOMES
            .iter()
            .map(|&(anchor, rotation, face)| {
                MapHomePosition::new(
                    Position::from_offset(anchor),
                    rotation,
                    STARTING_BLOCKS[face].clone(),
                )
            })
            .collect(),
        SYMMETRIC_UNEXPLORED
            .iter()
            .map(|&(anchor, rotation)| BlockPosition::new(Position::from_offset(anchor), rotation))
            .collect(),
    );
    setup.revealed_seas.push(Position::from_offset("G7"));
    setup
}

#[cfg(test)]
mod tests;
