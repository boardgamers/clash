use crate::collect::{CollectInfo, PositionCollection};
use crate::resource_pile::ResourcePile;
use itertools::Itertools;
use std::collections::BTreeMap;

type PileKey = (u8, u8, u8, u8, u8, u8, u8, u8);

fn pile_key(p: &ResourcePile) -> PileKey {
    (
        p.food,
        p.wood,
        p.ore,
        p.ideas,
        p.gold,
        p.mood_tokens,
        p.culture_tokens,
        p.captives,
    )
}

/// Enumerate one canonical tile selection for every achievable distinct `ResourcePile` total
/// when collecting `take` tiles at `info.city` (respecting `info.max_range2_tiles`).
///
/// Uses exact dynamic programming keyed by `(picked, range2_used, total_pile)` instead of
/// enumerating `C(tiles, take) * 2^take`, which otherwise explodes on large Husbandry cities.
pub(crate) fn possible_collections(info: &CollectInfo) -> Vec<Vec<PositionCollection>> {
    let mut list = info
        .choices
        .iter()
        .filter(|(_, v)| !v.is_empty())
        .collect_vec();
    let tiles = list.len(); // production focus is not considered
    let mut max_tiles = tiles;

    // Sort range-1 tiles first (avoids unnecessary Husbandry range-2 picks when tied).
    list.sort_by_key(|(pos, _)| (pos.distance(info.city), **pos));
    let max_r2 = info.max_range2_tiles as usize;
    if max_r2 > 0 {
        let range2_tiles = list
            .iter()
            .filter(|(pos, _)| pos.distance(info.city) > 1)
            .count();
        max_tiles -= range2_tiles.saturating_sub(max_r2);
    }
    let take = (info.max_selection as usize).min(max_tiles);
    if take == 0 {
        return Vec::new();
    }

    let ordered: Vec<_> = list
        .into_iter()
        .map(|(&pos, piles)| {
            let mut opts: Vec<ResourcePile> = piles.iter().cloned().collect();
            opts.sort_by_key(|p| {
                (
                    p.food,
                    p.wood,
                    p.ore,
                    p.ideas,
                    p.gold,
                    p.mood_tokens,
                    p.culture_tokens,
                    p.captives,
                )
            });
            let is_r2 = max_r2 > 0 && pos.distance(info.city) > 1;
            (pos, is_r2, opts)
        })
        .collect();

    let mut states: BTreeMap<(usize, usize, PileKey), (ResourcePile, Vec<PositionCollection>)> =
        BTreeMap::new();
    states.insert(
        (0, 0, pile_key(&ResourcePile::empty())),
        (ResourcePile::empty(), Vec::new()),
    );

    for (idx, (pos, is_r2, opts)) in ordered.iter().enumerate() {
        let rem_after = ordered.len() - idx - 1;
        let mut next: BTreeMap<(usize, usize, PileKey), (ResourcePile, Vec<PositionCollection>)> =
            BTreeMap::new();

        // Process higher `picked` counts first so earlier tile selections (like C5 before D5)
        // win ties identically to the lexicographical combination order.
        for ((picked, r2, total_key), (total, path)) in states.into_iter().rev() {
            if picked + rem_after >= take {
                next.entry((picked, r2, total_key))
                    .or_insert_with(|| (total.clone(), path.clone()));
            }
            if picked < take && (!*is_r2 || r2 < max_r2) {
                let next_r2 = r2 + usize::from(*is_r2);
                for pile in opts {
                    let next_total = total.clone() + pile.clone();
                    let next_key = pile_key(&next_total);
                    next.entry((picked + 1, next_r2, next_key))
                        .or_insert_with(|| {
                            let mut extended = path.clone();
                            extended.push(PositionCollection::new(*pos, pile.clone()));
                            (next_total, extended)
                        });
                }
            }
        }
        states = next;
    }

    // Prefer range-1 tiles and earliest lexicographical position order (matches `ordered`).
    let path_rank = |path: &[PositionCollection]| -> Vec<(u32, crate::position::Position)> {
        path.iter()
            .map(|c| (c.position.distance(info.city), c.position))
            .collect()
    };
    let mut best_by_total: BTreeMap<
        PileKey,
        (
            usize,
            Vec<(u32, crate::position::Position)>,
            Vec<PositionCollection>,
        ),
    > = BTreeMap::new();
    for ((picked, r2, key), (total, path)) in states {
        if picked != take || total.amount() == 0 {
            continue;
        }
        let rank = path_rank(&path);
        match best_by_total.get(&key) {
            Some((prev_r2, prev_rank, _)) if (*prev_r2, prev_rank) <= (r2, &rank) => {}
            _ => {
                best_by_total.insert(key, (r2, rank, path));
            }
        }
    }

    // Order returned collections by earliest tile selection (same deterministic order as before).
    let mut out: Vec<_> = best_by_total.into_values().collect();
    out.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    out.into_iter().map(|(_, _, path)| path).collect()
}

pub(crate) fn total_collect(r: &Vec<PositionCollection>) -> ResourcePile {
    let mut total = ResourcePile::empty();
    for c in r {
        total += c.total();
    }
    total
}

#[cfg(test)]
mod tests {
    use crate::ai_collect::{possible_collections, total_collect};
    use crate::collect::{CollectInfo, PositionCollection};
    use crate::events::check_event_origin;
    use crate::player_events::ActionInfo;
    use crate::position::Position;
    use crate::resource_pile::ResourcePile;
    use itertools::Itertools;
    use rustc_hash::FxBuildHasher;
    use std::collections::{HashMap, HashSet};

    fn info(max: u8, choices: HashMap<Position, HashSet<ResourcePile>>) -> CollectInfo {
        CollectInfo {
            captive_cities: Vec::new(),
            total: ResourcePile::empty(),
            city: Position::from_offset("D3"),
            modifiers: Vec::new(),
            choices,
            max_selection: max,
            max_per_tile: 0,
            max_range2_tiles: 0,
            info: ActionInfo {
                player: 0,
                info: HashMap::new(),
                log: Vec::new(),
                origin: check_event_origin(),
            },
        }
    }

    fn assert_total(result: &[Vec<PositionCollection>], expected: &[ResourcePile]) {
        let got = result.iter().map(total_collect).collect::<Vec<_>>();
        let want: HashSet<&ResourcePile, FxBuildHasher> =
            expected.iter().collect::<HashSet<_, _>>();
        let got: HashSet<&ResourcePile, FxBuildHasher> = got.iter().collect::<HashSet<_, _>>();
        assert_eq!(got, want, "Total mismatch");
    }

    #[test]
    fn test_possible_collections() {
        let mut info = info(
            1,
            HashMap::from([
                (
                    Position::from_offset("D2"),
                    HashSet::from([ResourcePile::food(1)]),
                ),
                (
                    Position::from_offset("E2"),
                    HashSet::from([ResourcePile::wood(1)]),
                ),
                (
                    Position::from_offset("E3"),
                    HashSet::from([ResourcePile::ore(1)]),
                ),
                (
                    Position::from_offset("D4"),
                    HashSet::from([ResourcePile::ore(1)]),
                ),
            ]),
        );
        assert_total(
            &possible_collections(&info),
            &[
                ResourcePile::ore(1),
                ResourcePile::food(1),
                ResourcePile::wood(1),
            ],
        );

        info.max_selection = 2;
        assert_total(
            &possible_collections(&info),
            &[
                ResourcePile::ore(2),
                ResourcePile::food(1) + ResourcePile::wood(1),
                ResourcePile::food(1) + ResourcePile::ore(1),
                ResourcePile::wood(1) + ResourcePile::ore(1),
            ],
        );
    }

    // todo test port

    #[test]
    fn test_husbandry() {
        let mut info = info(
            1,
            HashMap::from([
                (
                    Position::from_offset("D4"), // prefer this
                    HashSet::from([ResourcePile::food(1)]),
                ),
                (
                    Position::from_offset("D1"), // over the further away food
                    HashSet::from([ResourcePile::food(1)]),
                ),
                (
                    Position::from_offset("C5"),
                    HashSet::from([ResourcePile::gold(1)]),
                ),
                (
                    Position::from_offset("D5"),
                    HashSet::from([ResourcePile::gold(1)]),
                ),
            ]),
        );
        info.max_range2_tiles = 1;
        let collections = possible_collections(&info);

        assert_total(
            &collections,
            &[ResourcePile::gold(1), ResourcePile::food(1)],
        );

        let positions = collections
            .iter()
            .map(|c| c.iter().map(|p| p.position).collect_vec())
            .collect_vec();

        assert_eq!(
            positions,
            vec![
                vec![Position::from_offset("D4")], // don't take the further away food
                vec![Position::from_offset("C5")],
            ]
        );

        info.max_range2_tiles = 2;
        info.max_selection = 3;
        assert_total(
            &possible_collections(&info),
            &[
                ResourcePile::gold(2) + ResourcePile::food(1),
                ResourcePile::gold(1) + ResourcePile::food(2),
            ],
        );
    }

    #[test]
    fn test_husbandry_not_enough_tiles() {
        let mut info = info(
            2,
            HashMap::from([
                (
                    Position::from_offset("C5"),
                    HashSet::from([ResourcePile::gold(1)]),
                ),
                (
                    Position::from_offset("D5"),
                    HashSet::from([ResourcePile::gold(1)]),
                ),
            ]),
        );
        info.max_range2_tiles = 1;

        assert_total(&possible_collections(&info), &[ResourcePile::gold(1)]);
    }

    #[test]
    fn test_port() {
        let info = info(
            2,
            HashMap::from([
                (
                    Position::from_offset("D3"),
                    HashSet::from([ResourcePile::gold(1), ResourcePile::mood_tokens(1)]),
                ),
                (
                    Position::from_offset("D4"),
                    HashSet::from([ResourcePile::gold(1)]),
                ),
            ]),
        );
        assert_total(
            &possible_collections(&info),
            &[
                ResourcePile::gold(2),
                ResourcePile::gold(1) + ResourcePile::mood_tokens(1),
            ],
        );
    }
}
