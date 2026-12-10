use super::*;
use crate::map::{HomeLayout, MapPreset, Terrain, UNEXPLORED_BLOCK, block_tiles, get_map_setup};
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashSet};

fn preview_geometry() -> Value {
    let mut layouts = vec![];
    for preset in [MapPreset::Standard, MapPreset::CommunityV1] {
        for players in 2..=4 {
            let setup = get_map_setup(players, HomeLayout::ClockwiseV1, preset);
            let mut regions = vec![];
            for (seat, home) in setup.home_positions.iter().enumerate() {
                let mut region = preview_region(&home.position, &home.block);
                region["index"] = json!(regions.len() + 1);
                region["type"] = json!("home");
                region["seat"] = json!(seat);
                region["hexes"][0]["startingCity"] = json!(true);
                regions.push(region);
            }
            for position in &setup.free_positions {
                let mut region = preview_region(position, &UNEXPLORED_BLOCK);
                region["index"] = json!(regions.len() + 1);
                region["type"] = json!("unexplored");
                regions.push(region);
            }
            layouts.push(json!({
                "map":preset, "players":players, "homeLayout":"ClockwiseV1", "regions":regions,
            }));
        }
    }
    json!({"schemaVersion":1, "coordinateSystem":"axial-flat-top", "layouts":layouts})
}

fn preview_region(position: &BlockPosition, block: &crate::map::Block) -> Value {
    json!({
        "anchor":{"q":position.top_tile.q,"r":position.top_tile.r},
        "rotation":position.rotation,
        "hexes":block.tiles(position, position.rotation).iter().map(|(p, terrain)| {
            json!({"q":p.q,"r":p.r,"terrain":terrain})
        }).collect::<Vec<_>>(),
    })
}

#[test]
fn canonical_preview_matches_engine() {
    let preview: Value = serde_json::from_str(
        &std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../docs/community-map-layouts.json"
        ))
        .expect("checked-in preview exists"),
    )
    .expect("preview is valid JSON");
    assert_eq!(preview, preview_geometry());
}

#[test]
#[ignore = "explicit regeneration of the machine-readable guide geometry"]
fn write_preview_geometry() {
    std::fs::write(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../docs/community-map-layouts.json"
        ),
        format!(
            "{}\n",
            serde_json::to_string_pretty(&preview_geometry()).expect("serializable preview")
        ),
    )
    .expect("write preview geometry");
}

fn diagram_cell(q: i32, h: i32) -> Position {
    assert_eq!((h - q) % 2, 0);
    Position::new(q, (h - q) / 2)
}

// Independently transcribed POST7 four-hex outlines, in diagram column / half-row
// coordinates (h = 2*r + q). D is a vertical diamond, S a two-column slant.
fn diamond(q: i32, h: i32) -> Vec<Position> {
    [(q, h), (q - 1, h + 1), (q + 1, h + 1), (q, h + 2)]
        .map(|(q, h)| diagram_cell(q, h))
        .to_vec()
}
fn slant(q: i32, a: i32, b: i32) -> Vec<Position> {
    [(q, a), (q, a + 2), (q + 1, b), (q + 1, b + 2)]
        .map(|(q, h)| diagram_cell(q, h))
        .to_vec()
}
fn diagram_regions(players: usize) -> Vec<Vec<Position>> {
    match players {
        2 => vec![
            slant(0, 2, 3),
            slant(0, 6, 7),
            slant(0, 10, 11),
            slant(2, 4, 3),
            slant(2, 8, 7),
            slant(4, 0, 1),
            slant(4, 4, 5),
            slant(4, 8, 9),
        ],
        3 => vec![
            diamond(1, 1),
            slant(1, 5, 4),
            slant(3, 3, 4),
            slant(5, 5, 4),
            slant(7, 3, 4),
            slant(9, 5, 4),
            diamond(3, 7),
            diamond(7, 7),
            slant(3, 11, 10),
            slant(5, 9, 10),
            diamond(5, 13),
            slant(3, 15, 16),
        ],
        4 => vec![
            slant(0, 4, 3),
            slant(2, 4, 5),
            slant(4, 4, 3),
            slant(6, 2, 1),
            slant(6, 6, 5),
            diamond(1, 7),
            slant(4, 8, 7),
            diamond(8, 8),
            slant(2, 10, 9),
            slant(6, 10, 11),
            slant(8, 12, 11),
            slant(4, 12, 11),
            slant(2, 14, 13),
        ],
        _ => unreachable!(),
    }
}

// Cells ordered Fertile (capital), Forest, Mountain, Barren; Legacy home order.
fn diagram_homes(players: usize) -> Vec<[(i32, i32); 4]> {
    match players {
        2 => vec![
            [(2, 2), (3, 1), (1, 1), (2, 0)],
            [(3, 11), (2, 12), (4, 12), (3, 13)],
        ],
        3 => vec![
            [(5, 3), (4, 2), (6, 2), (5, 1)],
            [(2, 10), (2, 12), (1, 9), (1, 11)],
            [(7, 11), (8, 10), (7, 13), (8, 12)],
        ],
        4 => vec![
            [(3, 3), (2, 2), (4, 2), (3, 1)],
            [(8, 6), (8, 4), (9, 7), (9, 5)],
            [(1, 11), (1, 13), (0, 10), (0, 12)],
            [(6, 14), (7, 15), (5, 15), (6, 16)],
        ],
        _ => unreachable!(),
    }
}

fn sorted(positions: impl IntoIterator<Item = Position>) -> BTreeSet<Position> {
    positions.into_iter().collect()
}

#[test]
fn every_region_and_home_terrain_matches_the_post7_diagram() {
    for players in 2..=4 {
        let setup = map_setup_v1(players);
        assert_eq!(setup.free_positions.len(), [8, 12, 13][players - 2]);
        for (region, expected) in setup.free_positions.iter().zip(diagram_regions(players)) {
            assert_eq!(sorted(block_tiles(region)), sorted(expected));
        }
        for (home, cells) in setup.home_positions.iter().zip(diagram_homes(players)) {
            let actual = home.block.tiles(&home.position, home.position.rotation);
            assert_eq!(actual[0].0, diagram_cell(cells[0].0, cells[0].1));
            for ((q, h), terrain) in cells.into_iter().zip([
                Terrain::Fertile,
                Terrain::Forest,
                Terrain::Mountain,
                Terrain::Barren,
            ]) {
                assert!(actual.contains(&(diagram_cell(q, h), terrain)));
            }
        }
    }
}

#[test]
fn all_presets_are_connected_disjoint_and_fit_the_original_tile_pool() {
    for preset in [MapPreset::Standard, MapPreset::CommunityV1] {
        for count in 2..=4 {
            for layout in [HomeLayout::Legacy, HomeLayout::ClockwiseV1] {
                let setup = get_map_setup(count, layout, preset);
                assert_eq!(setup.home_positions.len(), count);
                assert!(setup.free_positions.len() <= super::super::BLOCKS.len());
                let mut all = HashSet::new();
                for region in setup
                    .home_positions
                    .iter()
                    .map(|h| &h.position)
                    .chain(&setup.free_positions)
                {
                    let cells = sorted(block_tiles(region));
                    assert_eq!(cells.len(), 4);
                    // Exploration may reverse a region, never move its occupied hexes.
                    let reversed = UNEXPLORED_BLOCK.tiles(region, (region.rotation + 3) % 6);
                    assert_eq!(cells, sorted(reversed.into_iter().map(|(p, _)| p)));
                    for p in cells {
                        assert!(all.insert(p), "overlap at {p}");
                    }
                }
                let start = *all.iter().next().expect("nonempty map");
                let mut seen = HashSet::from([start]);
                let mut todo = vec![start];
                while let Some(p) = todo.pop() {
                    for next in p.neighbors() {
                        if all.contains(&next) && seen.insert(next) {
                            todo.push(next);
                        }
                    }
                }
                assert_eq!(all, seen);
            }
        }
    }
}

#[test]
fn diagram_symmetry_preserves_regions_terrain_and_equal_home_access() {
    use hex2d::Angle;
    for players in 2..=4 {
        let setup = map_setup_v1(players);
        let groups: Vec<_> = setup
            .home_positions
            .iter()
            .map(|h| &h.position)
            .chain(&setup.free_positions)
            .map(block_tiles)
            .collect();
        let all: Vec<_> = groups.iter().flatten().copied().collect();
        let angle = Angle::from_int(if players == 3 { 2 } else { 3 });
        let sum = all.iter().fold((0, 0), |(q, r), p| (q + p.q, r + p.r));
        let rotated = Position::new(sum.0, sum.1)
            .coordinate()
            .rotate_around_zero(angle);
        let n = all.len() as i32;
        assert_eq!((sum.0 - rotated.x) % n, 0);
        assert_eq!((sum.1 - rotated.y) % n, 0);
        let translation =
            Position::new((sum.0 - rotated.x) / n, (sum.1 - rotated.y) / n).coordinate();
        let rotate = |p: Position| {
            Position::from_coordinate(p.coordinate().rotate_around_zero(angle) + translation)
        };
        let partition: BTreeSet<_> = groups.iter().map(|g| sorted(g.iter().copied())).collect();
        for group in &groups {
            assert!(partition.contains(&sorted(group.iter().copied().map(rotate))));
        }
        let terrain: BTreeSet<_> = setup
            .home_positions
            .iter()
            .flat_map(|h| h.block.tiles(&h.position, h.position.rotation))
            .collect();
        for (p, t) in &terrain {
            assert!(terrain.contains(&(rotate(*p), t.clone())));
        }
        for home in &groups[..players] {
            let adjacent = groups[players..]
                .iter()
                .filter(|g| home.iter().any(|a| g.iter().any(|b| a.is_neighbor(*b))))
                .count();
            assert_eq!(adjacent, 3);
        }
    }
}
