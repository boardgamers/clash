use crate::city::City;
use crate::combat::Combat;
use crate::combat_listeners::CombatStrength;
use crate::combat_stats::{Battleground, CombatPlayerStats, CombatStats};
use crate::game::{Game, GameContext, GameOptions};
use crate::game_setup::{GameSetupBuilder, setup_game};
use crate::leader::Leader;
use crate::map::{
    HomeLayout, MapPreset, Terrain, block_tiles, capital_city_position, game_map_setup,
};
use crate::unit::{Unit, UnitType, Units};

fn setup(count: usize, layout: HomeLayout, preset: MapPreset) -> Game {
    setup_game(
        &GameSetupBuilder::new(count)
            .seed("alexander-map-regions".into())
            .home_layout(layout)
            .options(GameOptions {
                map: preset,
                ..Default::default()
            })
            .assigned_civilizations(
                ["China", "Rome", "Egypt", "Greece"][4 - count..]
                    .iter()
                    .map(ToString::to_string)
                    .collect(),
            )
            .build(),
    )
}

fn strength(game: &Game, player: usize, defending: bool) -> i8 {
    let home = capital_city_position(game, game.player(player));
    let other = capital_city_position(game, game.player(0));
    let greek = CombatPlayerStats::new(
        player,
        Units::from_iter([UnitType::Leader(Leader::Alexander)]),
        home,
    );
    let enemy = CombatPlayerStats::new(0, Units::empty(), other);
    let (a, d) = if defending {
        (enemy, greek)
    } else {
        (greek, enemy)
    };
    let combat = Combat::new(
        if defending { vec![] } else { vec![99] },
        false,
        CombatStats::new(Battleground::Land, false, a, d, None, None),
    );
    let mut result = CombatStrength::new();
    game.player(player)
        .trigger_event(|e| &e.combat_strength_preview, &mut result, &combat, game);
    result.extra_combat_value
}

fn add_alexander(game: &mut Game, player: usize) {
    let home = capital_city_position(game, game.player(player));
    game.player_mut(player).units.push(Unit::new(
        player,
        home,
        UnitType::Leader(Leader::Alexander),
        99,
    ));
    game.player_mut(player).next_unit_id = 100;
    // Install the real leader's listeners, including both persistent combat and preview.
    let leader = game.cache.get_leader(&Leader::Alexander).clone();
    for ability in &leader.abilities {
        ability.listeners.init(game, player);
    }
}

#[test]
fn alexander_counts_selected_regions_once_excludes_own_home_and_keeps_withdrawn_geometry() {
    for count in 2..=4 {
        for layout in [HomeLayout::Legacy, HomeLayout::ClockwiseV1] {
            for preset in [MapPreset::Standard, MapPreset::CommunityV1] {
                let mut game = setup(count, layout, preset);
                let player = count - 1;
                let setup = game_map_setup(&game);
                let capitals: Vec<_> = (0..count)
                    .map(|i| capital_city_position(&game, game.player(i)))
                    .collect();
                add_alexander(&mut game, player);
                // Two cities in the starting region are both excluded.
                let home = block_tiles(&setup.home_positions[player].position);
                game.player_mut(player)
                    .cities
                    .push(City::new(player, home[1]));
                // Two cities in one ordinary region count once; another region counts once.
                for (i, region) in setup.free_positions[..2].iter().enumerate() {
                    let cells = block_tiles(region);
                    for p in &cells {
                        game.map.tiles.insert(*p, Terrain::Fertile);
                    }
                    game.player_mut(player)
                        .cities
                        .push(City::new(player, cells[0]));
                    if i == 0 {
                        game.player_mut(player)
                            .cities
                            .push(City::new(player, cells[1]));
                    }
                }
                // A captured rival starting region counts (not all homes are excluded).
                game.player_mut(0).cities.clear();
                game.player_mut(player)
                    .cities
                    .push(City::new(player, capitals[0]));
                for defending in [false, true] {
                    assert_eq!(strength(&game, player, defending), 3);
                }
                game.dropped_players = (0..count - 1).collect();
                for (i, capital) in capitals.iter().enumerate() {
                    assert_eq!(capital_city_position(&game, game.player(i)), *capital);
                }
                for defending in [false, true] {
                    assert_eq!(strength(&game, player, defending), 3);
                }
                // Restored leader listeners use the same selected geometry.
                let restored =
                    Game::from_data(game.cloned_data(), game.cache.clone(), GameContext::Play);
                for defending in [false, true] {
                    assert_eq!(strength(&restored, player, defending), 3);
                }
            }
        }
    }
}

fn reload(game: &Game) -> Game {
    let data =
        serde_json::from_value(serde_json::to_value(game.cloned_data()).expect("serialize save"))
            .expect("deserialize save");
    Game::from_data(data, game.cache.clone(), GameContext::Play)
}

fn attack_action() -> crate::action::Action {
    crate::action::Action::Movement(crate::movement::MovementAction::Move(
        crate::movement::MoveUnits::new(
            vec![99],
            crate::position::Position::from_offset("C3"),
            None,
            crate::resource_pile::ResourcePile::empty(),
        ),
    ))
}

fn combat_fixture(preset: MapPreset) -> Game {
    use crate::{
        action::{Action, try_execute_action},
        advance::Advance,
        playing_actions::PlayingAction,
        position::Position,
    };
    let mut game = setup(4, HomeLayout::ClockwiseV1, preset);
    while game.active_player() != 3 {
        let active = game.active_player();
        game = try_execute_action(game, Action::Playing(PlayingAction::EndTurn), active)
            .expect("reach Greek turn");
    }
    game.dropped_players = vec![1, 2];
    // Synthetic public board position; retained action replay starts here, not
    // from the seed. Actual movement, combat listeners, prompts and undo run.
    game.map.unexplored_blocks.clear();
    for terrain in game.map.tiles.values_mut() {
        if *terrain == Terrain::Unexplored {
            *terrain = Terrain::Fertile;
        }
    }
    game.player_mut(3)
        .cities
        .push(City::new(3, Position::from_offset("B3")));
    for (player, position, unit) in [
        (3, "C4", UnitType::Leader(Leader::Alexander)),
        (0, "C3", UnitType::Infantry),
    ] {
        let p = game.player_mut(player);
        p.advances.insert(Advance::Tactics);
        p.action_cards = vec![3];
        p.units = vec![Unit::new(player, Position::from_offset(position), unit, 99)];
        p.next_unit_id = 100;
    }
    reload(&game)
}

fn pending_bonus(game: &Game) -> i8 {
    use crate::content::persistent_events::{PersistentEventRequest, PersistentEventType};
    assert!(matches!(
        game.current_event_handler()
            .expect("pending tactics")
            .request,
        PersistentEventRequest::SelectHandCards(_)
    ));
    let PersistentEventType::CombatRoundStart(round) = &game.current_event().event_type else {
        panic!("expected a persisted combat round");
    };
    assert_eq!(round.combat.attacker(), 3);
    assert_eq!(round.combat.defender(), 0);
    round.attacker_strength.extra_combat_value
}

#[test]
fn real_alexander_combat_uses_selected_regions_through_pending_reload_and_redo() {
    use crate::action::{Action, try_execute_action};
    for preset in [MapPreset::Standard, MapPreset::CommunityV1] {
        let game = combat_fixture(preset);
        let battle = try_execute_action(game, attack_action(), 3).expect("attack");
        assert_eq!(pending_bonus(&battle), 1);
        let battle = reload(&battle);
        assert_eq!(pending_bonus(&battle), 1);
        let undone = try_execute_action(battle, Action::Undo, 3).expect("undo attack");
        let redone = try_execute_action(reload(&undone), Action::Redo, 3).expect("redo attack");
        assert_eq!(pending_bonus(&redone), 1);
    }
}
