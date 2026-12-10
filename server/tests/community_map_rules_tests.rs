//! Rules regressions on the POST7 community boards, not a synthetic standard map.
use serde_json::Value;
use server::{
    action::{Action, try_execute_action},
    action_card::ActionCardInfo,
    analysis,
    cache::Cache,
    content::persistent_events::{
        EventResponse, PersistentEventRequest, PersistentEventType, PositionRequest,
    },
    game::{Game, GameContext, GameOptions},
    game_data::GameData,
    game_setup::{GameSetupBuilder, setup_game},
    map::{Block, HomeLayout, MapPreset, Terrain},
    playing_actions::PlayingAction,
    position::Position,
    resource_pile::ResourcePile,
    unit::{Unit, UnitType},
};
use std::{
    collections::BTreeSet,
    panic::{AssertUnwindSafe, catch_unwind},
};

const CARDS: [u8; 3] = [21, 22, 118]; // A21/A22 and E18, stored as action card 118.
const LAYOUTS: [HomeLayout; 2] = [HomeLayout::Legacy, HomeLayout::ClockwiseV1];

// Frozen ordinary tile catalogue, intentionally independent of the private
// engine constant. Removing public blocks must leave only these unused deals.
fn catalogue() -> Vec<Block> {
    use Terrain::{Barren, Fertile, Forest, Mountain, Water};
    [
        [Water, Water, Forest, Forest],
        [Water, Mountain, Water, Mountain],
        [Water, Water, Mountain, Fertile],
        [Water, Forest, Water, Fertile],
        [Water, Fertile, Fertile, Barren],
        [Water, Barren, Forest, Fertile],
        [Water, Mountain, Mountain, Forest],
        [Water, Fertile, Forest, Mountain],
        [Forest, Water, Fertile, Forest],
        [Fertile, Water, Fertile, Barren],
        [Mountain, Water, Fertile, Mountain],
        [Fertile, Water, Barren, Mountain],
        [Forest, Mountain, Fertile, Mountain],
        [Fertile, Fertile, Fertile, Forest],
        [Fertile, Mountain, Forest, Fertile],
        [Mountain, Forest, Mountain, Barren],
    ]
    .into_iter()
    .map(Block::new)
    .collect()
}

fn setup(count: usize, layout: HomeLayout, map: MapPreset) -> Game {
    setup_game(
        &GameSetupBuilder::new(count)
            .seed("community-map-rules".into())
            .home_layout(layout)
            .assigned_civilizations(
                ["Greece", "China", "Rome", "Egypt"][..count]
                    .iter()
                    .map(|name| (*name).into())
                    .collect(),
            )
            .options(GameOptions {
                map,
                ..GameOptions::default()
            })
            .build(),
    )
}

fn saved(game: &Game) -> Value {
    serde_json::to_value(game.cloned_data()).unwrap()
}

fn reload(game: &Game) -> Game {
    let data: GameData = serde_json::from_value(saved(game)).unwrap();
    let cache = Cache::new(&data.options);
    Game::from_data(data, cache, GameContext::Play)
}

fn regions(game: &Game) -> Vec<Vec<Position>> {
    server::web_view::view(game, None)["regions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|region| serde_json::from_value(region["tiles"].clone()).unwrap())
        .collect()
}

fn tile_sets(regions: &[Vec<Position>]) -> BTreeSet<BTreeSet<Position>> {
    regions
        .iter()
        .map(|tiles| tiles.iter().copied().collect())
        .collect()
}

// The checked-in preview is an independent geometry oracle. Legacy changes seat
// ordering, not region membership, so both layouts must cover these same hexes.
fn preview_layout(count: usize, map: MapPreset) -> Value {
    let preview: Value =
        serde_json::from_str(include_str!("../../docs/community-map-layouts.json")).unwrap();
    let name = match map {
        MapPreset::Standard => "Standard",
        MapPreset::CommunityV1 => "CommunityV1",
    };
    preview["layouts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|layout| layout["players"] == count && layout["map"] == name)
        .unwrap()
        .clone()
}

fn axial(hex: &Value) -> Position {
    Position::new(
        hex["q"].as_i64().unwrap() as i32,
        hex["r"].as_i64().unwrap() as i32,
    )
}

fn preview_regions(count: usize, map: MapPreset) -> Vec<Vec<Position>> {
    preview_layout(count, map)["regions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|region| {
            region["hexes"]
                .as_array()
                .unwrap()
                .iter()
                .map(axial)
                .collect()
        })
        .collect()
}

// Deliberately do not use block_for_position, game_map_setup, or the engine's
// distance/neighbor helpers to compute the expected card eligibility.
fn adjacent(a: &[Position], b: &[Position]) -> bool {
    a.iter().any(|a| {
        b.iter().any(|b| {
            matches!(
                (a.q - b.q, a.r - b.r),
                (1, 0) | (0, 1) | (-1, 1) | (-1, 0) | (0, -1) | (1, -1)
            )
        })
    })
}

fn request(game: &Game) -> &PositionRequest {
    let PersistentEventRequest::SelectPositions(request) = &game
        .current_event_handler()
        .expect("exploration request")
        .request
    else {
        panic!("expected a position request");
    };
    assert_eq!(request.description, "Choose a region to explore");
    request
}

fn respond(game: Game, player: usize, response: EventResponse) -> Game {
    try_execute_action(game, Action::Response(response), player).unwrap()
}

fn offer(mut game: Game, player: usize, card: u8) -> Game {
    let city = game.player(player).cities[0].position;
    let owner = game.player_mut(player);
    owner.action_cards = vec![card];
    owner.resources = ResourcePile::culture_tokens(2);
    // Exhaust the Settler supply to isolate the A21/A22 exploration option.
    // No food also suppresses E18's optional paid city after exploration.
    owner.units = (0..4)
        .map(|id| Unit::new(player, city, UnitType::Settler, id))
        .collect();
    owner.next_unit_id = 4;
    assert!((game.cache.get_action_card(card).civil_card.can_play)(
        &game,
        game.player(player),
        &ActionCardInfo::new(card, None, None)
    ));
    game = try_execute_action(
        game,
        Action::Playing(PlayingAction::ActionCard(card)),
        player,
    )
    .unwrap();
    if card != 118 {
        game = respond(
            game,
            player,
            EventResponse::Payment(vec![ResourcePile::culture_tokens(1)]),
        );
    }
    // Fishing is E18's sole available Seafaring advance and resolves automatically.
    request(&game);
    game
}

fn reject(game: &Game, player: usize, position: Position) {
    // The existing position-response validator may panic instead of returning Err.
    let result = catch_unwind(AssertUnwindSafe(|| {
        try_execute_action(
            game.clone(),
            Action::Response(EventResponse::SelectPositions(vec![position])),
            player,
        )
    }));
    assert!(
        matches!(result, Err(_) | Ok(Err(_))),
        "invalid representative {position} accepted"
    );
}

#[test]
fn explorers_offer_exact_region_neighbors_and_reveal_rotated_community_regions_after_withdrawals() {
    let mut home_rotations = BTreeSet::new();
    let mut target_rotations = BTreeSet::new();
    for count in 2..=4 {
        for layout in LAYOUTS {
            let initial = setup(count, layout, MapPreset::CommunityV1);
            let public_regions = regions(&initial);
            assert_eq!(
                tile_sets(&public_regions),
                tile_sets(&preview_regions(count, MapPreset::CommunityV1))
            );
            // Every home is exercised, including rotated non-anchor capitals.
            for player in 0..count {
                let mut source = initial.clone();
                while source.active_player() != player {
                    let active = source.active_player();
                    source =
                        try_execute_action(source, Action::Playing(PlayingAction::EndTurn), active)
                            .unwrap();
                }
                let city = source.player(player).cities[0].position;
                let home = public_regions
                    .iter()
                    .find(|region| region.contains(&city))
                    .unwrap();
                // Track home rotation coverage without the engine's setup lookup.
                let preview = preview_layout(count, MapPreset::CommunityV1);
                let preview_home = preview["regions"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|region| {
                        region["type"] == "home"
                            && region["hexes"]
                                .as_array()
                                .unwrap()
                                .iter()
                                .any(|hex| axial(hex) == city)
                    })
                    .unwrap();
                home_rotations.insert(preview_home["rotation"].as_u64().unwrap());
                let expected: BTreeSet<_> = source
                    .map
                    .unexplored_blocks
                    .iter()
                    .filter(|block| {
                        let tiles = public_regions
                            .iter()
                            .find(|region| region.contains(&block.position.top_tile))
                            .unwrap();
                        adjacent(home, tiles)
                    })
                    .map(|block| block.position.top_tile)
                    .collect();
                let target = source
                    .map
                    .unexplored_blocks
                    .iter()
                    .find(|block| {
                        let tiles = public_regions
                            .iter()
                            .find(|region| region.contains(&block.position.top_tile))
                            .unwrap();
                        expected.contains(&block.position.top_tile) && !adjacent(&[city], tiles)
                    })
                    .expect("fixture must distinguish region adjacency from city-hex adjacency")
                    .clone();
                let target_tiles = public_regions
                    .iter()
                    .find(|region| region.contains(&target.position.top_tile))
                    .unwrap();
                target_rotations.insert(target.position.rotation);
                let nonrepresentative = *target_tiles
                    .iter()
                    .find(|tile| **tile != target.position.top_tile)
                    .unwrap();
                let distant = source
                    .map
                    .unexplored_blocks
                    .iter()
                    .find(|block| !expected.contains(&block.position.top_tile))
                    .unwrap()
                    .position
                    .top_tile;
                for card in CARDS {
                    // Removing other turn participants must never shrink the board's
                    // human-seat count. Even the two-player board retains its regions.
                    for withdrawn in [false, true] {
                        let mut game = source.clone();
                        if withdrawn {
                            game.dropped_players =
                                (0..count).filter(|seat| *seat != player).collect();
                        }
                        assert_eq!(regions(&game), public_regions);
                        game = offer(game, player, card);
                        let choices = &request(&game).choices;
                        assert_eq!(choices.len(), expected.len(), "duplicate representatives");
                        assert_eq!(
                            choices.iter().copied().collect::<BTreeSet<_>>(),
                            expected,
                            "count={count}, layout={layout:?}, player={player}, card={card}, withdrawn={withdrawn}"
                        );
                        let view = server::web_view::view(&game, Some(player));
                        let visible: Vec<_> = view["decision"]["options"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|option| {
                                Position::from_offset(option["position"].as_str().unwrap())
                            })
                            .collect();
                        assert_eq!(&visible, choices);
                        reject(&game, player, nonrepresentative);
                        reject(&game, player, distant);
                        let hidden = game.map.unexplored_blocks.len();
                        game = respond(
                            game,
                            player,
                            EventResponse::SelectPositions(vec![target.position.top_tile]),
                        );
                        if game.current_event_handler().is_some_and(|handler| {
                            matches!(handler.request, PersistentEventRequest::ExploreResolution)
                        }) {
                            game = respond(
                                game,
                                player,
                                EventResponse::ExploreResolution(target.position.rotation),
                            );
                        }
                        assert_eq!(game.map.unexplored_blocks.len(), hidden - 1);
                        for tile in target_tiles {
                            assert!(!game.map.get(*tile).unwrap().is_unexplored());
                        }
                        assert!(game.map.get(distant).unwrap().is_unexplored());
                        assert_eq!(
                            regions(&game),
                            public_regions,
                            "reveal preserves region membership"
                        );
                    }
                }
            }
        }
    }
    assert_eq!(home_rotations, BTreeSet::from([0, 1, 2, 3, 5]));
    assert_eq!(target_rotations, BTreeSet::from([0, 1, 2]));
}

#[test]
fn pending_explorer_choices_survive_reload_and_resolve_both_community_orientations() {
    let mut rotations = BTreeSet::new();
    let mut pending_boards = BTreeSet::new();
    // offer() installs the card/resources/supply directly, so seed replay cannot
    // reconstruct this fixture. Persist actual card-generated pending events
    // instead, and compare their resumed results with the uninterrupted branch.
    for count in 2..=4 {
        for (layout_index, layout) in LAYOUTS.into_iter().enumerate() {
            let initial = setup(count, layout, MapPreset::CommunityV1);
            let public_regions = regions(&initial);
            for player in 0..count {
                let mut source = initial.clone();
                while source.active_player() != player {
                    let active = source.active_player();
                    source =
                        try_execute_action(source, Action::Playing(PlayingAction::EndTurn), active)
                            .unwrap();
                }
                for card in CARDS {
                    let offered = offer(source.clone(), player, card);
                    let restored = reload(&offered);
                    assert_eq!(saved(&restored), saved(&offered));
                    assert_eq!(request(&restored).choices, request(&offered).choices);
                    assert_eq!(
                        server::web_view::view(&restored, Some(player))["decision"],
                        server::web_view::view(&offered, Some(player))["decision"]
                    );
                    assert_eq!(regions(&restored), public_regions);
                    for &representative in &request(&offered).choices {
                        let target = offered
                            .map
                            .unexplored_blocks
                            .iter()
                            .find(|block| block.position.top_tile == representative)
                            .unwrap();
                        let selection = EventResponse::SelectPositions(vec![representative]);
                        let uninterrupted = respond(offered.clone(), player, selection.clone());
                        let pending = respond(restored.clone(), player, selection);
                        assert_eq!(saved(&pending), saved(&uninterrupted));
                        // Some water placements are forced; do not manufacture a
                        // choice by editing terrain or the persistent event stack.
                        if !pending.current_event_handler().is_some_and(|handler| {
                            matches!(handler.request, PersistentEventRequest::ExploreResolution)
                        }) {
                            continue;
                        }
                        pending_boards.insert((count, layout_index, card));
                        let PersistentEventType::ExploreResolution(state) =
                            &pending.current_event().event_type
                        else {
                            panic!("expected a real exploration event");
                        };
                        assert_eq!(&state.block, target);
                        assert!(state.destination.is_none());
                        assert!(state.units.is_empty());
                        let resumed = reload(&pending);
                        assert_eq!(saved(&resumed), saved(&pending));
                        let view = server::web_view::view(&pending, Some(player));
                        let resumed_view = server::web_view::view(&resumed, Some(player));
                        assert_eq!(
                            resumed_view["explorationDecision"],
                            view["explorationDecision"]
                        );
                        assert_eq!(resumed_view["regions"], view["regions"]);
                        let base = target.position.rotation;
                        let choices = view["explorationDecision"]["choices"].as_array().unwrap();
                        assert_eq!(choices.len(), 2);
                        assert_eq!(choices[0]["rotation"], base);
                        assert_eq!(choices[1]["rotation"], base + 3);
                        for rotation in [base, base + 3] {
                            rotations.insert(rotation);
                            let response = EventResponse::ExploreResolution(rotation);
                            let expected = respond(uninterrupted.clone(), player, response.clone());
                            let resolved = respond(resumed.clone(), player, response);
                            assert_eq!(saved(&resolved), saved(&expected));
                            assert!(resolved.current_event_handler().is_none());
                            let mut expected_tiles = offered.map.tiles.clone();
                            expected_tiles.extend(target.block.tiles(&target.position, rotation));
                            assert_eq!(resolved.map.tiles, expected_tiles);
                            let mut expected_hidden = offered.map.unexplored_blocks.clone();
                            expected_hidden.retain(|block| block.position != target.position);
                            assert_eq!(resolved.map.unexplored_blocks, expected_hidden);
                            assert_eq!(regions(&resolved), public_regions);
                            assert_eq!(saved(&reload(&resolved)), saved(&resolved));
                        }
                    }
                }
            }
        }
    }
    assert_eq!(rotations, BTreeSet::from([0, 1, 2, 3, 4, 5]));
    for count in 2..=4 {
        for layout_index in 0..LAYOUTS.len() {
            for card in CARDS {
                assert!(
                    pending_boards.contains(&(count, layout_index, card)),
                    "no pending orientation tested: count={count}, layout={}, card={card}",
                    layout_index
                );
            }
        }
    }
}

#[test]
fn analysis_after_withdrawals_preserves_catalogue_regions_and_accepts_highest_human_seat() {
    for map in [MapPreset::CommunityV1, MapPreset::Standard] {
        for count in 2..=4 {
            for layout in LAYOUTS {
                let mut source = setup(count, layout, map);
                let public_regions = regions(&source);
                assert_eq!(
                    tile_sets(&public_regions),
                    tile_sets(&preview_regions(count, map))
                );
                let mut remaining = catalogue();
                let ordinary = source.map.unexplored_blocks.clone();
                // Reveal all but two ordinary regions. Alternate legal orientations,
                // covering the community board's 0/1/2 rotations and their flips.
                for (index, block) in ordinary.iter().take(ordinary.len() - 2).enumerate() {
                    let catalogue_index = remaining
                        .iter()
                        .position(|candidate| candidate == &block.block)
                        .expect("ordinary region belongs to the published catalogue");
                    remaining.remove(catalogue_index);
                    let rotation = (block.position.rotation + 3 * (index % 2)) % 6;
                    let tiles = block.block.tiles(&block.position, rotation);
                    let public_tiles = public_regions
                        .iter()
                        .find(|region| region.contains(&block.position.top_tile))
                        .unwrap();
                    assert_eq!(
                        tiles.iter().map(|(tile, _)| *tile).collect::<BTreeSet<_>>(),
                        public_tiles.iter().copied().collect()
                    );
                    source.map.tiles.extend(tiles);
                    source
                        .map
                        .unexplored_blocks
                        .retain(|hidden| hidden.position != block.position);
                }
                // Exhaustion must still match the original catalogue terrain.
                let tile = ordinary[0].position.top_tile;
                let terrain = source.map.tiles.get_mut(&tile).unwrap();
                *terrain = Terrain::Exhausted(Box::new(terrain.clone()));
                source.dropped_players = (0..count - 1).collect();
                assert!(source.player(count - 1).is_human());
                assert!(count > count - source.dropped_players.len());
                let public_terrain = source.map.tiles.clone();
                let hidden_positions: Vec<_> = source
                    .map
                    .unexplored_blocks
                    .iter()
                    .map(|block| block.position.clone())
                    .collect();
                for seat in [None, Some(count - 1)] {
                    let branch = analysis::create(
                        source.clone(),
                        seat,
                        "independent-community-analysis",
                    )
                    .unwrap_or_else(|error| {
                        panic!(
                            "map={map:?}, count={count}, layout={layout:?}, seat={seat:?}: {error}"
                        )
                    });
                    assert_eq!(branch.options.map, map);
                    assert_eq!(branch.home_layout, layout);
                    assert_eq!(regions(&branch), public_regions);
                    assert_eq!(branch.map.tiles, public_terrain);
                    assert_eq!(
                        branch
                            .map
                            .unexplored_blocks
                            .iter()
                            .map(|block| block.position.clone())
                            .collect::<Vec<_>>(),
                        hidden_positions
                    );
                    assert!(branch.dropped_players.is_empty());
                    if let Some(player) = seat {
                        assert_eq!(
                            branch.player(player).action_cards,
                            source.player(player).action_cards
                        );
                        assert_eq!(
                            branch.player(player).objective_cards,
                            source.player(player).objective_cards
                        );
                    }
                    let mut pool = remaining.clone();
                    for hidden in &branch.map.unexplored_blocks {
                        let index = pool
                            .iter()
                            .position(|candidate| candidate == &hidden.block)
                            .expect("analysis cannot reuse a publicly revealed catalogue block");
                        pool.remove(index);
                    }
                }
                assert!(
                    analysis::create(source.clone(), Some(count), "npc-seat").is_err(),
                    "NPC is not a requesting human seat"
                );
                assert!(analysis::create(source, Some(99), "invalid-seat").is_err());
            }
        }
    }
}
