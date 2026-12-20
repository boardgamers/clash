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

// Four-cell silhouettes, starting at the upper-left and running through
// columns; coordinates are offset anchors / Block::tiles rotations. Unlike
// the central sea, all of these are dealt from the hidden block supply.
const UNEXPLORED: [(&str, usize); 24] = [
    ("A6", 4),
    ("B7", 4),
    ("D3", 0),
    ("C6", 2),
    ("D8", 0),
    ("C11", 2),
    ("E2", 0),
    ("E7", 0),
    ("E6", 2),
    ("E11", 2),
    ("F4", 2),
    ("F8", 4),
    ("H2", 0),
    ("H5", 0),
    ("G10", 4),
    ("I4", 0),
    ("H8", 2),
    ("I11", 0),
    ("J6", 0),
    ("J9", 0),
    ("J3", 2),
    ("K5", 0),
    ("K8", 0),
    ("L7", 2),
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
        UNEXPLORED
            .iter()
            .map(|&(anchor, rotation)| BlockPosition::new(Position::from_offset(anchor), rotation))
            .collect(),
    );
    setup.revealed_seas.push(Position::from_offset("G7"));
    setup
}

#[cfg(test)]
mod tests;
