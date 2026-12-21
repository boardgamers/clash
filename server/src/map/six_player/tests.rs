use super::*;
use crate::map::{Block, HomeLayout, Map, MapPreset, Terrain, get_map_setup};
use crate::utils::Rng;
use std::collections::{HashMap, HashSet, VecDeque};

fn positions(block: &Block, at: &BlockPosition) -> Vec<Position> {
    block
        .tiles(at, at.rotation)
        .into_iter()
        .map(|(p, _)| p)
        .collect()
}

#[test]
fn photograph_geometry_is_121_cells_with_six_homes_24_regions_and_one_sea() {
    let center = Position::from_offset("G7");
    let setup = map_setup();
    assert_eq!(setup.home_positions.len(), 6);
    assert_eq!(setup.free_positions.len(), 24);
    assert_eq!(setup.revealed_seas, vec![center]);
    // The photographed A/B/C homes are identical terrain blocks turned one
    // sixth of a circle at a time (clockwise on the web screen), with the
    // Fertile capital pointing inward (distance 5 from G7) and Barren on the
    // outer rim (distance 6 from G7).
    let first = setup.home_positions[0].block.tiles(
        &setup.home_positions[0].position,
        setup.home_positions[0].position.rotation,
    );
    assert_eq!(
        first,
        vec![
            (Position::from_offset("G2"), Terrain::Fertile),
            (Position::from_offset("H1"), Terrain::Forest),
            (Position::from_offset("F1"), Terrain::Mountain),
            (Position::from_offset("G1"), Terrain::Barren),
        ]
    );
    for (turn, home) in setup.home_positions.iter().enumerate() {
        let actual = home.block.tiles(&home.position, home.position.rotation);
        assert_eq!(
            actual[0].0.distance(center),
            5,
            "home {turn} capital inward"
        );
        assert_eq!(
            actual[3].0.distance(center),
            6,
            "home {turn} barren outward"
        );
        for (original, current) in first.iter().zip(actual.iter()) {
            let mut point = original.0.coordinate();
            for _ in 0..turn {
                point = point.rotate_around(center.coordinate(), hex2d::Angle::Left);
            }
            assert_eq!(current.0.coordinate(), point, "home {turn} cell geometry");
            assert_eq!(current.1, original.1, "home {turn} colored terrain");
        }
    }
    let missing: HashSet<_> = [(6, -4), (4, 2), (-2, 6), (-6, 4), (-4, -2), (2, -6)]
        .into_iter()
        .map(|(q, r)| Position::new(center.q + q, center.r + r))
        .collect();
    let expected: HashSet<_> = (-6_i32..=6)
        .flat_map(|q| {
            (-6_i32..=6).filter_map(move |r| {
                (q.abs().max(r.abs()).max((q + r).abs()) <= 6)
                    .then_some(Position::new(center.q + q, center.r + r))
            })
        })
        .filter(|p| !missing.contains(p))
        .collect();
    assert_eq!(expected.len(), 121);
    let mut seen = HashSet::new();
    for (id, home) in setup.home_positions.iter().enumerate() {
        let cells = positions(&home.block, &home.position);
        assert_eq!(cells.len(), 4, "home {id}");
        for p in cells {
            assert!(seen.insert(p), "overlapping home at {p}");
        }
    }
    for (id, block) in setup.free_positions.iter().enumerate() {
        let cells = positions(&super::super::UNEXPLORED_BLOCK, block);
        assert_eq!(cells.len(), 4, "ordinary region {id}");
        for p in cells {
            assert!(seen.insert(p), "overlapping region {id} at {p}");
        }
    }
    assert!(
        seen.insert(center),
        "the sea is not part of a four-cell block"
    );
    assert_eq!(seen, expected, "all photographed cells and perimeter gaps");
    let mut queue = VecDeque::from([center]);
    let mut visited = HashSet::from([center]);
    while let Some(p) = queue.pop_front() {
        for n in p.neighbors() {
            if seen.contains(&n) && visited.insert(n) {
                queue.push_back(n);
            }
        }
    }
    assert_eq!(visited, seen, "the board is connected");
}

// Four independently read silhouettes from the reference, one from each
// orbit. These are cell lists, not anchors: a mistaken anchor or rotation
// cannot silently change the expected photograph geometry.
const PHOTOGRAPH_REGIONS: [[&str; 4]; 4] = [
    ["D2", "E2", "E3", "F2"], // outer, northwest of A
    ["G3", "H2", "H3", "I3"], // outer, northeast of A
    ["E4", "F3", "F4", "G4"], // middle, northwest of A
    ["G5", "G6", "H4", "H5"], // inner, northeast of A
];

#[test]
fn symmetric_regions_match_photograph_and_rotate_six_times_without_gaps() {
    let center = Position::from_offset("G7");
    let setup = symmetric_map_setup();
    let legacy = map_setup();
    assert_eq!(setup.home_positions.len(), 6);
    assert_eq!(setup.revealed_seas, vec![center]);
    assert_eq!(setup.free_positions.len(), 24);
    assert_eq!(
        setup
            .home_positions
            .iter()
            .map(|home| positions(&home.block, &home.position))
            .collect::<Vec<_>>(),
        legacy
            .home_positions
            .iter()
            .map(|home| positions(&home.block, &home.position))
            .collect::<Vec<_>>()
    );
    assert_ne!(setup.free_positions, legacy.free_positions);

    let region_cells = |block: &BlockPosition| -> HashSet<Position> {
        positions(&super::super::UNEXPLORED_BLOCK, block)
            .into_iter()
            .collect()
    };
    let actual: HashSet<Vec<Position>> = setup
        .free_positions
        .iter()
        .map(|block| {
            let mut cells: Vec<_> = region_cells(block).into_iter().collect();
            assert_eq!(cells.len(), 4);
            cells.sort();
            cells
        })
        .collect();
    assert_eq!(actual.len(), 24, "each four-hex region is distinct");

    let mut expected = HashSet::new();
    for seed in PHOTOGRAPH_REGIONS {
        let mut cells: Vec<_> = seed.map(Position::from_offset).to_vec();
        for turn in 0..6 {
            let mut sorted = cells.clone();
            sorted.sort();
            assert!(expected.insert(sorted), "orbit overlaps at turn {turn}");
            cells = cells
                .into_iter()
                .map(|point| {
                    Position::from_coordinate(
                        point
                            .coordinate()
                            .rotate_around(center.coordinate(), hex2d::Angle::Left),
                    )
                })
                .collect();
        }
        assert_eq!(cells, seed.map(Position::from_offset));
    }
    assert_eq!(expected.len(), 24);
    assert_eq!(
        actual, expected,
        "the photographed outlines determine every region"
    );

    let mut occupied = HashSet::from([center]);
    for home in &setup.home_positions {
        for point in positions(&home.block, &home.position) {
            assert!(occupied.insert(point), "overlapping home at {point}");
        }
    }
    for region in actual {
        for point in region {
            assert!(occupied.insert(point), "overlapping region at {point}");
        }
    }
    let mut old_footprint = HashSet::from([center]);
    for home in &legacy.home_positions {
        old_footprint.extend(positions(&home.block, &home.position));
    }
    for block in &legacy.free_positions {
        old_footprint.extend(region_cells(block));
    }
    assert_eq!(occupied.len(), 121);
    assert_eq!(
        occupied, old_footprint,
        "preserve the six notches and outline"
    );
}

#[test]
fn homes_follow_a_b_c_a_b_c_clockwise_with_unmoved_start_cities() {
    let expected = ["G2", "L4", "L9", "G12", "B9", "B4"];
    for preset in [MapPreset::Standard, MapPreset::CommunityV1] {
        for layout in [HomeLayout::Legacy, HomeLayout::ClockwiseV1] {
            let setup = get_map_setup(6, layout, preset);
            let capitals: Vec<_> = setup
                .home_positions
                .iter()
                .map(|h| positions(&h.block, &h.position)[0].to_string())
                .collect();
            assert_eq!(capitals, expected, "six seats are always clockwise");
            assert_eq!(setup.free_positions, map_setup().free_positions);
        }
    }
}

#[test]
fn six_player_deal_is_deterministic_with_singleton_revealed_sea() {
    let setup = map_setup();
    let mut rng = Rng::from_seed(654_321);
    let a = Map::random_map(&mut rng, &setup);
    let mut same_seed = Rng::from_seed(654_321);
    let b = Map::random_map(&mut same_seed, &setup);
    assert!(a.cloned_data() == b.cloned_data());
    assert_eq!(a.unexplored_blocks.len(), 24);
    assert_eq!(a.tiles.len(), 97); // 24 hidden four-hex regions and central sea
    assert_eq!(
        a.tiles.get(&Position::from_offset("G7")),
        Some(&Terrain::Water)
    );
    assert_eq!(
        a.tiles.values().filter(|t| **t == Terrain::Water).count(),
        1
    );
    let mut supply: HashMap<_, usize> = HashMap::new();
    for block in &super::super::BLOCKS {
        *supply.entry(format!("{block:?}")).or_default() += 2;
    }
    for hidden in &a.unexplored_blocks {
        let remaining = supply
            .get_mut(&format!("{:?}", hidden.block))
            .expect("original region deck");
        assert!(*remaining > 0);
        *remaining -= 1;
    }
}
