use crate::game::Game;
use crate::player::Player;
use crate::position::Position;
use crate::utils::{Rng, Shuffle};
use hex2d::Angle;
use itertools::Itertools;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt::Display;

mod community;
mod six_player;

/// Immutable map geometry versions. Missing saved options always mean Standard.
/// Seating compatibility is independently controlled by `HomeLayout`.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MapPreset {
    #[default]
    Standard,
    CommunityV1,
}

impl MapPreset {
    #[must_use]
    pub fn is_default(&self) -> bool {
        *self == Self::Standard
    }
}

#[derive(Clone)]
pub struct Map {
    pub tiles: HashMap<Position, Terrain>,
    pub unexplored_blocks: Vec<UnexploredBlock>,
}

impl Map {
    #[must_use]
    pub fn new(tiles: HashMap<Position, Terrain>) -> Self {
        Self {
            tiles,
            unexplored_blocks: vec![],
        }
    }

    #[must_use]
    pub fn is_sea(&self, pos: Position) -> bool {
        self.get(pos).is_some_and(Terrain::is_water)
    }

    #[must_use]
    pub fn is_unexplored(&self, pos: Position) -> bool {
        self.get(pos).is_some_and(Terrain::is_unexplored)
    }

    #[must_use]
    pub fn is_land(&self, pos: Position) -> bool {
        self.get(pos).is_some_and(Terrain::is_land)
    }

    #[must_use]
    pub fn is_outside(&self, pos: Position) -> bool {
        !self.tiles.contains_key(&pos)
    }

    #[must_use]
    pub fn is_inside(&self, pos: Position) -> bool {
        self.tiles.contains_key(&pos)
    }

    #[must_use]
    pub fn get(&self, pos: Position) -> Option<&Terrain> {
        self.tiles.get(&pos)
    }

    /// Count spaces through revealed land or sea, never through unexplored regions
    /// or outside the board. Pieces and ownership do not block this distance.
    #[must_use]
    pub fn revealed_distance(&self, from: Position, to: Position) -> Option<u32> {
        let revealed = |p| self.get(p).is_some_and(|terrain| !terrain.is_unexplored());
        if !revealed(from) || !revealed(to) {
            return None;
        }
        pathfinding::prelude::astar(
            &from,
            |p| {
                p.neighbors()
                    .into_iter()
                    .filter(|p| revealed(*p))
                    .map(|p| (p, 1_u32))
            },
            |p| p.distance(to),
            |p| *p == to,
        )
        .map(|(_, distance)| distance)
    }

    #[must_use]
    pub fn within_revealed_distance(&self, from: Position, to: Position, range: u32) -> bool {
        from.distance(to) <= range
            && self
                .revealed_distance(from, to)
                .is_some_and(|distance| distance <= range)
    }

    pub fn add_unexplored_blocks(&mut self, blocks: Vec<UnexploredBlock>) {
        self.unexplored_blocks.extend(blocks);
        self.unexplored_blocks
            .sort_by(|a, b| a.position.top_tile.cmp(&b.position.top_tile));
    }

    #[must_use]
    pub fn random_map(rng: &mut Rng, setup: &MapSetup) -> Self {
        // Six players need 24 hidden regions. Preserve the exact old shuffle and
        // RNG consumption for every 2–4-player setup.
        let blocks = &mut region_block_supply(setup).shuffled(rng);
        let unexplored_blocks = setup
            .free_positions
            .iter()
            .enumerate()
            .map(|(i, p)| UnexploredBlock {
                position: p.clone(),
                block: blocks[i].clone(),
            })
            .collect_vec();

        let mut map = Map::new(HashMap::new());
        for b in &unexplored_blocks {
            map.add_block_tiles(&b.position, &UNEXPLORED_BLOCK, b.position.rotation);
        }
        map.add_unexplored_blocks(unexplored_blocks);
        for &position in &setup.revealed_seas {
            map.tiles.insert(position, Terrain::Water);
        }
        map
    }

    pub(crate) fn strip_secret(&mut self) {
        for b in &mut self.unexplored_blocks {
            b.block = UNEXPLORED_BLOCK.clone();
        }
    }

    pub(crate) fn add_block_tiles(
        &mut self,
        pos: &BlockPosition,
        block: &Block,
        rotation: Rotation,
    ) {
        block
            .tiles(pos, rotation)
            .into_iter()
            .for_each(|(position, tile)| {
                self.tiles.insert(position, tile);
            });
    }

    #[must_use]
    pub fn data(self) -> MapData {
        MapData {
            tiles: self
                .tiles
                .into_iter()
                .sorted_by_key(|(position, _)| *position)
                .collect(),
            unexplored_blocks: self.unexplored_blocks,
        }
    }

    #[must_use]
    pub fn cloned_data(&self) -> MapData {
        MapData {
            tiles: self
                .tiles
                .clone()
                .into_iter()
                .sorted_by_key(|(position, _)| *position)
                .collect(),
            unexplored_blocks: self.unexplored_blocks.clone(),
        }
    }

    #[must_use]
    pub fn from_data(data: MapData) -> Self {
        Self {
            tiles: data.tiles.into_iter().collect(),
            unexplored_blocks: data.unexplored_blocks,
        }
    }
}

#[derive(Serialize, Deserialize, PartialEq)]
pub struct MapData {
    pub tiles: Vec<(Position, Terrain)>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unexplored_blocks: Vec<UnexploredBlock>,
}

#[derive(Serialize, Deserialize, Hash, PartialEq, Eq, Clone, PartialOrd, Ord, Debug)]
pub enum Terrain {
    Barren,
    Mountain,
    Fertile,
    Forest,
    Exhausted(Box<Terrain>),
    Water,
    Unexplored,
}

impl Terrain {
    /// Terrain identity for movement rules only. Exhaustion still prevents resource
    /// collection and founding; callers of those rules must keep the wrapper.
    #[must_use]
    pub fn movement_terrain(&self) -> &Self {
        match self {
            Self::Exhausted(terrain) => terrain.movement_terrain(),
            terrain => terrain,
        }
    }

    #[must_use]
    pub fn is_water(&self) -> bool {
        matches!(self, Terrain::Water)
    }
    #[must_use]
    pub fn is_unexplored(&self) -> bool {
        matches!(self, Terrain::Unexplored)
    }
    #[must_use]
    pub fn is_land(&self) -> bool {
        !self.is_water() && !self.is_unexplored()
    }
}

impl Display for Terrain {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Terrain::Barren => write!(f, "Barren"),
            Terrain::Mountain => write!(f, "Mountain"),
            Terrain::Fertile => write!(f, "Fertile"),
            Terrain::Forest => write!(f, "Forest"),
            Terrain::Exhausted(_) => write!(f, "Exhausted"),
            Terrain::Water => write!(f, "Water"),
            Terrain::Unexplored => write!(f, "Unexplored"),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Block {
    pub(crate) terrain: [Terrain; 4],
}

impl Block {
    #[must_use]
    pub fn new(terrain: [Terrain; 4]) -> Self {
        Self { terrain }
    }

    #[must_use]
    pub fn tiles(&self, pos: &BlockPosition, rotation: Rotation) -> Vec<(Position, Terrain)> {
        let center = pos.top_tile;
        let flip = rotation > 2; // need to move the block to keep the tile in place
        BLOCK_RELATIVE_POSITIONS
            .into_iter()
            .enumerate()
            .map(|(i, relative)| {
                let tile = self.terrain[i].clone();
                let src = center.coordinate() + relative.coordinate();
                let mut dst =
                    src.rotate_around(center.coordinate(), Angle::from_int(rotation as i32));
                if flip {
                    dst = dst.neighbors()[rotation - 3];
                }
                (Position::from_coordinate(dst), tile)
            })
            .collect()
    }

    #[must_use]
    pub(crate) fn opposite(&self, i: usize) -> Terrain {
        let j = match i {
            0 => 3,
            1 => 2,
            2 => 1,
            3 => 0,
            _ => panic!("Invalid index {i}"),
        };
        self.terrain[j].clone()
    }
}

//     ┌──┐
//     │  │
// ┌───┐0 ┌───┐
// │1  │──│ 2 │
// └───┘  └───┘
//     │3 │
//     └──┘
const BLOCK_RELATIVE_POSITIONS: [Position; 4] = [
    Position { q: 0, r: 0 },
    Position { q: -1, r: 1 },
    Position { q: 1, r: 0 },
    Position { q: 0, r: 1 },
];

pub(crate) const UNEXPLORED_BLOCK: Block = Block {
    terrain: [
        Terrain::Unexplored,
        Terrain::Unexplored,
        Terrain::Unexplored,
        Terrain::Unexplored,
    ],
};

// by amount of water, descending
/// Region block deck for a map setup: one copy of `BLOCKS` for 2–4 players,
/// two copies for the 24-region six-player board.
pub(crate) fn region_block_supply(setup: &MapSetup) -> Vec<Block> {
    let mut supply = BLOCKS.to_vec();
    if setup.free_positions.len() > BLOCKS.len() {
        supply.extend_from_slice(&BLOCKS);
    }
    supply
}

pub(crate) const BLOCKS: [Block; 16] = [
    // 2 water tiles
    Block {
        terrain: [
            Terrain::Water,
            Terrain::Water,
            Terrain::Forest,
            Terrain::Forest,
        ],
    },
    Block {
        terrain: [
            Terrain::Water,
            Terrain::Mountain,
            Terrain::Water,
            Terrain::Mountain,
        ],
    },
    Block {
        terrain: [
            Terrain::Water,
            Terrain::Water,
            Terrain::Mountain,
            Terrain::Fertile,
        ],
    },
    Block {
        terrain: [
            Terrain::Water,
            Terrain::Forest,
            Terrain::Water,
            Terrain::Fertile,
        ],
    },
    // 1 water tile
    Block {
        terrain: [
            Terrain::Water,
            Terrain::Fertile,
            Terrain::Fertile,
            Terrain::Barren,
        ],
    },
    Block {
        terrain: [
            Terrain::Water,
            Terrain::Barren,
            Terrain::Forest,
            Terrain::Fertile,
        ],
    },
    Block {
        terrain: [
            Terrain::Water,
            Terrain::Mountain,
            Terrain::Mountain,
            Terrain::Forest,
        ],
    },
    Block {
        terrain: [
            Terrain::Water,
            Terrain::Fertile,
            Terrain::Forest,
            Terrain::Mountain,
        ],
    },
    // water on left side
    Block {
        terrain: [
            Terrain::Forest,
            Terrain::Water,
            Terrain::Fertile,
            Terrain::Forest,
        ],
    },
    Block {
        terrain: [
            Terrain::Fertile,
            Terrain::Water,
            Terrain::Fertile,
            Terrain::Barren,
        ],
    },
    Block {
        terrain: [
            Terrain::Mountain,
            Terrain::Water,
            Terrain::Fertile,
            Terrain::Mountain,
        ],
    },
    Block {
        terrain: [
            Terrain::Fertile,
            Terrain::Water,
            Terrain::Barren,
            Terrain::Mountain,
        ],
    },
    //land only
    Block {
        terrain: [
            Terrain::Forest,
            Terrain::Mountain,
            Terrain::Fertile,
            Terrain::Mountain,
        ],
    },
    Block {
        terrain: [
            Terrain::Fertile,
            Terrain::Fertile,
            Terrain::Fertile,
            Terrain::Forest,
        ],
    },
    Block {
        terrain: [
            Terrain::Fertile,
            Terrain::Mountain,
            Terrain::Forest,
            Terrain::Fertile,
        ],
    },
    Block {
        terrain: [
            Terrain::Mountain,
            Terrain::Forest,
            Terrain::Mountain,
            Terrain::Barren,
        ],
    },
];

// start city is at top
const STARTING_BLOCKS: [Block; 2] = [
    Block {
        terrain: [
            Terrain::Fertile,
            Terrain::Forest,
            Terrain::Mountain,
            Terrain::Barren,
        ],
    },
    Block {
        terrain: [
            Terrain::Fertile,
            Terrain::Mountain,
            Terrain::Forest,
            Terrain::Barren,
        ],
    },
];

// 0 if top
// 1 if top right
// 2 if bottom right
// 3 if bottom
// 4 if bottom left
// 5 if top left
pub type Rotation = usize;

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct BlockPosition {
    pub top_tile: Position,
    pub rotation: Rotation,
}

impl BlockPosition {
    #[must_use]
    pub fn new(top_tile: Position, rotation: Rotation) -> Self {
        Self { top_tile, rotation }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct UnexploredBlock {
    pub position: BlockPosition,
    pub block: Block,
}

pub struct MapHomePosition {
    pub position: BlockPosition,
    pub block: Block,
}

impl MapHomePosition {
    #[must_use]
    pub fn new(top_tile: Position, rotation: Rotation, block: Block) -> Self {
        Self {
            position: BlockPosition::new(top_tile, rotation),
            block,
        }
    }
}

pub struct MapSetup {
    pub home_positions: Vec<MapHomePosition>,
    pub free_positions: Vec<BlockPosition>,
    /// Revealed one-hex sea regions, separate from the four-hex block deck.
    pub revealed_seas: Vec<Position>,
}

impl MapSetup {
    #[must_use]
    pub fn new(home_positions: Vec<MapHomePosition>, free_positions: Vec<BlockPosition>) -> Self {
        Self {
            home_positions,
            free_positions,
            revealed_seas: vec![],
        }
    }
}

/// Home assignment format, independent of turn order and schema migrations.
/// Missing persisted values must always retain the pre-clockwise assignment.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HomeLayout {
    #[default]
    Legacy,
    ClockwiseV1,
}

impl HomeLayout {
    #[must_use]
    pub fn is_legacy(&self) -> bool {
        *self == Self::Legacy
    }
}

/// Six-player region partition. Missing values retain the first published map;
/// only newly initialized six-player games opt into the symmetric partition.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SixPlayerLayout {
    #[default]
    Legacy,
    SymmetricV1,
}

impl SixPlayerLayout {
    #[must_use]
    pub fn is_legacy(&self) -> bool {
        *self == Self::Legacy
    }
}

/// All runtime geometry consumers must use the original human seats, including
/// withdrawals. NPC seats and current turn participation never change the map.
pub(crate) fn game_map_setup(game: &Game) -> MapSetup {
    get_map_setup_for_options(
        game.total_human_players(),
        game.home_layout,
        game.six_player_layout,
        &game.options,
    )
}

/// Returns the map setup with `home_positions` indexed by BGS seat (`0..player_count`),
/// Opposite mode assigns clockwise map slots along `turn_order_ring_for`.
/// Adjacent mode leaves the original neighboring lobby seats in their map slots;
/// both modes retain the same alternating turn ring.
#[must_use]
pub(crate) fn get_map_setup_for_options(
    player_count: usize,
    layout: HomeLayout,
    six_player_layout: SixPlayerLayout,
    options: &crate::game::GameOptions,
) -> MapSetup {
    let mut setup = if player_count == 6 && six_player_layout == SixPlayerLayout::SymmetricV1 {
        six_player::symmetric_map_setup()
    } else {
        get_map_setup(player_count, layout, options.map)
    };
    // Keep the exact legacy `teams: true` permutation for Opposite saves.
    // In particular, do not normalize Legacy homes to ClockwiseV1 here:
    // doing so would move saved capitals and break historical replay.
    // Natural slots put Adjacent teammates on neighboring corners in both layouts.
    if options.teams != crate::game::TeamMode::Opposite {
        return setup;
    }
    let ring = crate::game::turn_order_ring_for(player_count, options.teams);
    if ring.len() == setup.home_positions.len()
        && ring.iter().enumerate().any(|(slot, &seat)| slot != seat)
    {
        let mut by_seat: Vec<Option<MapHomePosition>> = (0..ring.len()).map(|_| None).collect();
        for (home, &seat) in setup.home_positions.into_iter().zip(&ring) {
            by_seat[seat] = Some(home);
        }
        setup.home_positions = by_seat
            .into_iter()
            .map(|home| home.expect("every seat should have a home position"))
            .collect();
    }
    setup
}

#[must_use]
pub(crate) fn get_map_setup(
    player_count: usize,
    layout: HomeLayout,
    preset: MapPreset,
) -> MapSetup {
    // The six-player option has exactly one fixed board, independently of the
    // historical 2–4-player map selector.
    let mut setup = if player_count == 6 {
        six_player::map_setup()
    } else {
        match preset {
            MapPreset::Standard => standard_map_setup(player_count),
            MapPreset::CommunityV1 => community::map_setup_v1(player_count),
        }
    };
    if layout == HomeLayout::ClockwiseV1 {
        match player_count {
            3 => setup.home_positions.swap(1, 2),
            4 => setup.home_positions.swap(2, 3),
            _ => {}
        }
    }
    setup
}

fn standard_map_setup(player_count: usize) -> MapSetup {
    let setup = vec![
        // 2 players
        MapSetup::new(
            vec![
                MapHomePosition::new(Position::from_offset("D1"), 3, STARTING_BLOCKS[1].clone()),
                MapHomePosition::new(Position::from_offset("D7"), 0, STARTING_BLOCKS[1].clone()),
            ],
            vec![
                BlockPosition::new(Position::from_offset("B2"), 0),
                BlockPosition::new(Position::from_offset("F2"), 0),
                BlockPosition::new(Position::from_offset("D3"), 0),
                BlockPosition::new(Position::from_offset("B4"), 0),
                BlockPosition::new(Position::from_offset("F4"), 0),
                BlockPosition::new(Position::from_offset("D5"), 0),
                BlockPosition::new(Position::from_offset("B6"), 0),
                BlockPosition::new(Position::from_offset("F6"), 0),
            ],
        ),
        // 3 players
        MapSetup::new(
            vec![
                MapHomePosition::new(Position::from_offset("E3"), 3, STARTING_BLOCKS[1].clone()),
                MapHomePosition::new(Position::from_offset("A8"), 5, STARTING_BLOCKS[1].clone()),
                MapHomePosition::new(Position::from_offset("G8"), 1, STARTING_BLOCKS[1].clone()),
            ],
            vec![
                BlockPosition::new(Position::from_offset("C2"), 0),
                BlockPosition::new(Position::from_offset("A5"), 4),
                BlockPosition::new(Position::from_offset("C5"), 5),
                BlockPosition::new(Position::from_offset("E5"), 4),
                BlockPosition::new(Position::from_offset("G5"), 5),
                BlockPosition::new(Position::from_offset("C6"), 0),
                BlockPosition::new(Position::from_offset("G6"), 0),
                BlockPosition::new(Position::from_offset("I7"), 4),
                BlockPosition::new(Position::from_offset("C8"), 4),
                BlockPosition::new(Position::from_offset("E8"), 5),
                BlockPosition::new(Position::from_offset("A10"), 5),
                BlockPosition::new(Position::from_offset("E9"), 0),
            ],
        ),
        // 4 players
        MapSetup::new(
            vec![
                MapHomePosition::new(Position::from_offset("C1"), 3, STARTING_BLOCKS[1].clone()),
                MapHomePosition::new(Position::from_offset("I1"), 3, STARTING_BLOCKS[0].clone()),
                MapHomePosition::new(Position::from_offset("C8"), 0, STARTING_BLOCKS[0].clone()),
                MapHomePosition::new(Position::from_offset("I8"), 0, STARTING_BLOCKS[1].clone()),
            ],
            vec![
                BlockPosition::new(Position::from_offset("B3"), 0),
                BlockPosition::new(Position::from_offset("B5"), 0),
                BlockPosition::new(Position::from_offset("D2"), 0),
                BlockPosition::new(Position::from_offset("D4"), 0),
                BlockPosition::new(Position::from_offset("D6"), 0),
                BlockPosition::new(Position::from_offset("F1"), 0),
                BlockPosition::new(Position::from_offset("F3"), 0),
                BlockPosition::new(Position::from_offset("F5"), 0),
                BlockPosition::new(Position::from_offset("F7"), 0),
                BlockPosition::new(Position::from_offset("H2"), 0),
                BlockPosition::new(Position::from_offset("H4"), 0),
                BlockPosition::new(Position::from_offset("H6"), 0),
                BlockPosition::new(Position::from_offset("J3"), 0),
                BlockPosition::new(Position::from_offset("J5"), 0),
            ],
        ),
    ];
    setup
        .into_iter()
        .find(|s| s.home_positions.len() == player_count)
        .expect("No setup for this player count")
}

pub(crate) fn capital_city_position(game: &Game, player: &Player) -> Position {
    let setup = game_map_setup(game);
    let h = &setup.home_positions[player.index];
    h.block.tiles(&h.position, h.position.rotation)[0].0
}

pub(crate) fn block_tiles(p1: &BlockPosition) -> Vec<Position> {
    UNEXPLORED_BLOCK
        .tiles(p1, p1.rotation)
        .into_iter()
        .map(|(p, _)| p)
        .collect_vec()
}

pub(crate) fn block_has_player_city(game: &Game, p: &BlockPosition, player: usize) -> bool {
    block_tiles(p)
        .iter()
        .any(|p| game.player(player).try_get_city(*p).is_some())
}

///
/// Finds the block position for a given position.
///
/// # Panics
///
/// Panics if the position is not found in the map setup.
#[must_use]
pub fn block_for_position(game: &Game, position: Position) -> (u8, BlockPosition) {
    let setup = game_map_setup(game);
    let home = setup.home_positions.len();
    if setup.revealed_seas.contains(&position) {
        // Existing callers use the numeric region id; the placeholder anchor is
        // only a compatibility value. For its actual one-hex extent use
        // `region_tiles_for_position` instead of `block_tiles`.
        return (
            (home + setup.free_positions.len() + 1) as u8,
            BlockPosition::new(position, 0),
        );
    }
    for (i, p) in setup.free_positions.iter().enumerate() {
        if block_tiles(p).contains(&position) {
            return ((i + home + 1) as u8, p.clone());
        }
    }
    setup
        .home_positions
        .iter()
        .enumerate()
        .find_map(|(i, h)| {
            (block_tiles(&h.position).contains(&position))
                .then_some(((i + 1) as u8, h.position.clone()))
        })
        .unwrap_or_else(
            || (1, setup.free_positions[0].clone()), // for tests
        )
}

/// Region extent, including the singleton sea in the six-player board.
#[must_use]
pub fn region_tiles_for_position(game: &Game, position: Position) -> Vec<Position> {
    if game_map_setup(game).revealed_seas.contains(&position) {
        vec![position]
    } else {
        block_tiles(&block_for_position(game, position).1)
    }
}

#[cfg(test)]
mod revealed_distance_tests {
    use super::*;

    #[test]
    fn counts_revealed_detours_and_never_crosses_hidden_or_missing_spaces() {
        let a = Position::new(0, 0);
        let middle = Position::new(1, 0);
        let b = Position::new(2, 0);
        let mut map = Map::new(HashMap::from([
            (a, Terrain::Fertile),
            (middle, Terrain::Unexplored),
            (b, Terrain::Forest),
        ]));
        assert_eq!(map.revealed_distance(a, b), None);
        assert!(!map.within_revealed_distance(a, b, 2));
        map.tiles.extend([
            (Position::new(0, 1), Terrain::Water),
            (Position::new(1, 1), Terrain::Mountain),
        ]);
        assert_eq!(map.revealed_distance(a, b), Some(3));
        assert!(!map.within_revealed_distance(a, b, 2));
        assert!(map.within_revealed_distance(a, b, 3));
        map.tiles.insert(middle, Terrain::Water);
        assert_eq!(map.revealed_distance(a, b), Some(2));
        map.tiles.remove(&middle);
        assert_eq!(map.revealed_distance(a, b), Some(3));
        assert_eq!(map.revealed_distance(a, a), Some(0));
        assert_eq!(map.revealed_distance(a, Position::new(10, 10)), None);
    }
}

#[cfg(test)]
mod home_layout_tests {
    use super::*;

    #[test]
    fn clockwise_homes_follow_screen_angles_and_keep_complete_blocks() {
        for count in 2..=4 {
            let old = get_map_setup(count, HomeLayout::Legacy, MapPreset::Standard);
            let new = get_map_setup(count, HomeLayout::ClockwiseV1, MapPreset::Standard);
            let legacy_anchors: &[&str] = match count {
                2 => &["D1", "D7"],
                3 => &["E3", "A8", "G8"],
                _ => &["C1", "I1", "C8", "I8"],
            };
            assert_eq!(
                old.home_positions
                    .iter()
                    .map(|h| h.position.top_tile.to_string())
                    .collect::<Vec<_>>(),
                legacy_anchors,
            );
            let permutation: &[usize] = match count {
                2 => &[0, 1],
                3 => &[0, 2, 1],
                _ => &[0, 1, 3, 2],
            };
            assert_eq!(new.free_positions, old.free_positions);
            for (home, &index) in new.home_positions.iter().zip(permutation) {
                assert_eq!(home.position, old.home_positions[index].position);
                assert_eq!(home.block, old.home_positions[index].block);
            }
            // Native hex_ui::center flips hex2d's y; the web positionXY uses
            // x=1.5*q, screen-y=sqrt(3)*(r+q/2). Verify both independently.
            let points: Vec<_> = new
                .home_positions
                .iter()
                .map(|h| {
                    let p = h.block.tiles(&h.position, h.position.rotation)[0].0;
                    let (x, y) = p.coordinate().to_pixel(hex2d::Spacing::FlatTop(1.0_f64));
                    let web = (
                        1.5 * f64::from(p.q),
                        3.0_f64.sqrt() * (f64::from(p.r) + f64::from(p.q) / 2.0),
                    );
                    assert!((x - web.0).abs() < 1e-9);
                    assert!((-y - web.1).abs() < 1e-9);
                    web
                })
                .collect();
            if count > 2 {
                let center = points.iter().fold((0.0, 0.0), |(x, y), p| {
                    (x + p.0 / count as f64, y + p.1 / count as f64)
                });
                let angles: Vec<_> = points
                    .iter()
                    .map(|p| (p.1 - center.1).atan2(p.0 - center.0))
                    .collect();
                let turns: f64 = (0..count)
                    .map(|i| {
                        (angles[(i + 1) % count] - angles[i]).rem_euclid(std::f64::consts::TAU)
                    })
                    .sum();
                assert!(
                    (turns - std::f64::consts::TAU).abs() < 1e-9,
                    "one clockwise circuit"
                );
            }
        }
    }
}
