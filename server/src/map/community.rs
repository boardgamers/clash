//! POST7 (November 2021 fan layouts), not the different POST6/8/9 maps.
//! Immutable V1 anchors/orientations: changing these would change seed replays.
//! See docs/community-map-layouts.md for the image-to-axial derivation.
use super::{BlockPosition, MapHomePosition, MapSetup, STARTING_BLOCKS};
use crate::position::Position;

type HomePlacement = (&'static str, usize, usize);
type RegionPlacement = (&'static str, usize);

pub(super) fn map_setup_v1(players: usize) -> MapSetup {
    // Homes are in Legacy seat order; get_map_setup applies HomeLayout separately.
    let (homes, free): (&[HomePlacement], &[RegionPlacement]) = match players {
        2 => (
            &[("C1", 3, 0), ("D6", 0, 0)],
            &[
                ("A3", 2),
                ("A5", 2),
                ("A7", 2),
                ("C3", 1),
                ("C5", 1),
                ("E2", 2),
                ("E4", 2),
                ("E6", 2),
            ],
        ),
        3 => (
            &[("F1", 3, 1), ("B6", 5, 1), ("H6", 1, 1)],
            &[
                ("B1", 0),
                ("B3", 1),
                ("D3", 2),
                ("F3", 1),
                ("H3", 2),
                ("J3", 1),
                ("D4", 0),
                ("H4", 0),
                ("D6", 1),
                ("F6", 2),
                ("F7", 0),
                ("D9", 2),
            ],
        ),
        4 => (
            &[("D1", 3, 1), ("I4", 2, 1), ("A7", 5, 1), ("G8", 0, 1)],
            &[
                ("A3", 1),
                ("C4", 2),
                ("E3", 1),
                ("G2", 1),
                ("G4", 1),
                ("B4", 0),
                ("E5", 1),
                ("I5", 0),
                ("C6", 1),
                ("G7", 2),
                ("I7", 1),
                ("E7", 1),
                ("C8", 1),
            ],
        ),
        _ => panic!("No community setup for this player count"),
    };
    MapSetup::new(
        homes
            .iter()
            .map(|&(anchor, rotation, block)| {
                MapHomePosition::new(
                    Position::from_offset(anchor),
                    rotation,
                    STARTING_BLOCKS[block].clone(),
                )
            })
            .collect(),
        free.iter()
            .map(|&(anchor, rotation)| BlockPosition::new(Position::from_offset(anchor), rotation))
            .collect(),
    )
}

#[cfg(test)]
mod tests;
