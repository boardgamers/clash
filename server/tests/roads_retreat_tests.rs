//! Live movement/combat regressions for Roads' one-space attacker retreat.
//! These intentionally exercise a paid Move and a pending combat response, not
//! a hand-built Combat: the selected legal route must survive the prompt/save.

mod common;

use common::{JsonTest, move_action};
use server::action::Action;
use server::advance::Advance;
use server::content::effects::PermanentEffect;
use server::content::persistent_events::{
    EventResponse, PersistentEventRequest, PersistentEventType,
};
use server::game::{Game, GameContext, GameState};
use server::game_api::execute;
use server::map::Terrain;
use server::movement::{MoveUnits, MovementAction, MovementRestriction};
use server::position::Position;
use server::resource_pile::ResourcePile;
use server::unit::UnitType;

const COMBAT: JsonTest = JsonTest::new("combat");

fn pos(s: &str) -> Position {
    Position::from_offset(s)
}

/// Four infantry versus four cavalry, with explicit zero-hit dice. C2 -> A1
/// passes through B1 (Mountain). The unrelated settlers remain in C2.
fn land_battle(roads: bool, adjacent: bool) -> Game {
    let mut game = COMBAT.load_game("retreat");
    game.roads_retreat_from = Some(0);
    game.player_mut(0).units.retain(|unit| unit.id < 5);
    for unit in &mut game.player_mut(0).units {
        if unit.id < 4 {
            unit.unit_type = UnitType::Infantry;
        }
    }
    if roads {
        game.player_mut(0).advances.insert(Advance::Roads);
    }
    if !adjacent {
        // A1 was the attacker's other city in the fixture; it is now the
        // defender's city, so C2 remains a valid Roads departure city.
        game.player_mut(0)
            .cities
            .retain(|city| city.position != pos("A1"));
        game.player_mut(1).cities[0].position = pos("A1");
    }
    let target = if adjacent { pos("C1") } else { pos("A1") };
    let defender = game.player(1).units[0].clone();
    game.player_mut(1).units = (0..4)
        .map(|id| {
            let mut unit = defender.clone();
            unit.id = id;
            unit.position = target;
            unit.unit_type = UnitType::Cavalry;
            unit
        })
        .collect();
    game.player_mut(1).next_unit_id = 4;
    game.dice_roll_outcomes = vec![0; 16];
    game
}

fn attack(game: Game, target: &str, paid: bool) -> Game {
    let action = if paid {
        Action::Movement(MovementAction::Move(MoveUnits::new(
            vec![0, 1, 2, 3],
            pos(target),
            None,
            ResourcePile::food(1) + ResourcePile::ore(1),
        )))
    } else {
        move_action(vec![0, 1, 2, 3], pos(target))
    };
    execute(game, action, 0)
}

fn assert_prompt(game: &Game) {
    let event = game.current_event();
    let PersistentEventType::CombatRoundEnd(end) = &event.event_type else {
        panic!("expected combat round end, got {:?}", event.event_type);
    };
    assert_eq!(serde_json::to_value(&end.phase).unwrap(), "Retreat");
    assert_eq!(event.player.index, 0);
    assert!(matches!(
        &event.player.handler.as_ref().unwrap().request,
        PersistentEventRequest::BoolRequest(s) if s == "Do you want to retreat?"
    ));
}

fn reload(game: &Game) -> Game {
    let json = serde_json::to_string(&game.cloned_data()).unwrap();
    let data = serde_json::from_str(&json).unwrap();
    Game::from_data(data, game.cache.clone(), GameContext::Play)
}

fn retreat(game: Game) -> Game {
    execute(game, Action::Response(EventResponse::Bool(true)), 0)
}

#[test]
fn paid_roads_battle_retreats_one_tile_and_keeps_source_units_and_payment() {
    let before = land_battle(true, false);
    let resources = before.player(0).resources.clone();
    let pending = attack(before, "A1", true);
    assert_prompt(&pending);
    let mut expected_resources = resources;
    expected_resources -= ResourcePile::food(1) + ResourcePile::ore(1);
    assert_eq!(pending.player(0).resources, expected_resources);
    assert_eq!(pending.player(0).get_unit(4).position, pos("C2"));
    let GameState::Movement(m) = &pending.state else {
        panic!("expected movement state")
    };
    assert_eq!(m.movement_actions_left, 1);
    let after = retreat(reload(&pending));
    assert!(after.events.is_empty());
    for id in 0..4 {
        let unit = after.player(0).get_unit(id);
        assert_eq!(
            unit.position,
            pos("B1"),
            "attacker {id} should retreat from A1, not teleport to C2"
        );
        assert!(
            unit.movement_restrictions
                .contains(&MovementRestriction::Battle)
        );
        assert!(
            !unit
                .movement_restrictions
                .contains(&MovementRestriction::Mountain),
            "Roads retreat ignores mountain arrival penalty"
        );
    }
    assert_eq!(after.player(0).get_unit(4).position, pos("C2"));
    assert_eq!(after.player(0).resources, pending.player(0).resources);
    let GameState::Movement(m) = &after.state else {
        panic!("expected movement state")
    };
    assert_eq!(
        m.movement_actions_left, 1,
        "retreat is not another Move action"
    );
    assert_eq!(after.player(1).units.len(), pending.player(1).units.len());
}

#[test]
fn adjacent_paid_roads_and_ordinary_attacks_retreat_to_the_origin() {
    for (roads, adjacent, target, paid) in [(true, true, "C1", true), (false, true, "C1", false)] {
        let pending = attack(land_battle(roads, adjacent), target, paid);
        assert_prompt(&pending);
        let after = retreat(pending);
        assert!(after.events.is_empty());
        for id in 0..4 {
            assert_eq!(after.player(0).get_unit(id).position, pos("C2"));
        }
        assert_eq!(after.player(0).get_unit(4).position, pos("C2"));
    }
}

#[test]
fn old_pending_combat_without_roads_destination_retreats_to_original_source() {
    let pending = attack(land_battle(true, false), "A1", true);
    assert_prompt(&pending);
    let mut value = serde_json::to_value(pending.cloned_data()).unwrap();
    // Legacy persisted combats have no route field; don't invent one when the
    // prompt is answered after loading a save.
    let combat = &mut value["events"].as_array_mut().unwrap().last_mut().unwrap()["event_type"]["CombatRoundEnd"]
        ["combat"];
    combat
        .as_object_mut()
        .unwrap()
        .remove("roads_retreat_position");
    let data = serde_json::from_value(value).unwrap();
    let old = Game::from_data(data, pending.cache.clone(), GameContext::Play);
    let after = retreat(old);
    for id in 0..4 {
        assert_eq!(after.player(0).get_unit(id).position, pos("C2"));
    }
}

#[test]
fn solar_eclipse_forced_retreat_uses_the_same_road_intermediate() {
    let mut game = land_battle(true, false);
    game.permanent_effects.push(PermanentEffect::SolarEclipse);
    let result = attack(game, "A1", true);
    // Solar Eclipse ends combat automatically after the first round: no
    // voluntary-retreat prompt may substitute for this forced withdrawal.
    assert!(
        result.events.is_empty(),
        "Solar Eclipse must force retreat without a response"
    );
    for id in 0..4 {
        assert_eq!(result.player(0).get_unit(id).position, pos("B1"));
    }
    assert_eq!(result.player(0).get_unit(4).position, pos("C2"));
}

#[test]
fn fleet_retreats_entire_sea_distance_with_its_cargo() {
    let mut game = COMBAT.load_game("ship_combat");
    game.roads_retreat_from = Some(0);
    // Connected C3 - C4 - C5 sea route; Roads cannot shorten ship retreat.
    game.player_mut(1).get_unit_mut(1).position = pos("C5");
    game.dice_roll_outcomes = vec![0; 16];
    let pending = execute(game, move_action(vec![7, 8], pos("C5")), 0);
    assert_prompt(&pending);
    let after = retreat(reload(&pending));
    assert!(after.events.is_empty());
    for id in [7, 8, 1, 2, 22] {
        assert_eq!(
            after.player(0).get_unit(id).position,
            pos("C3"),
            "ship/cargo {id}"
        );
    }
}

#[test]
fn roads_route_skips_enemy_blocked_or_overstacked_intermediate() {
    // C2 -> A2 has two possible intermediates, B1 (Mountain) and B2
    // (Forest). Blocking B1 must choose B2; filling B2 must choose B1.
    for block_enemy in [true, false] {
        let mut game = land_battle(true, false);
        game.map.tiles.insert(pos("A2"), Terrain::Fertile);
        game.player_mut(1).cities[0].position = pos("A2");
        for unit in &mut game.player_mut(1).units {
            unit.position = pos("A2");
        }
        if block_enemy {
            let mut blocker = game.player(1).units[0].clone();
            blocker.id = 4;
            blocker.position = pos("B1");
            game.player_mut(1).units.push(blocker);
            game.player_mut(1).next_unit_id = 5;
        } else {
            for id in 5..9 {
                let mut blocker = game.player(0).units[0].clone();
                blocker.id = id;
                blocker.position = pos("B2");
                game.player_mut(0).units.push(blocker);
            }
            game.player_mut(0).next_unit_id = 9;
        }
        let pending = attack(game, "A2", true);
        assert_prompt(&pending);
        let expected = if block_enemy { pos("B2") } else { pos("B1") };
        let after = retreat(reload(&pending));
        for id in 0..4 {
            assert_eq!(after.player(0).get_unit(id).position, expected);
        }
        if block_enemy {
            assert_eq!(after.player(1).get_unit(4).position, pos("B1"));
        } else {
            for id in 5..9 {
                assert_eq!(after.player(0).get_unit(id).position, pos("B2"));
            }
        }
    }
}

#[test]
fn road_battle_victory_captures_target_instead_of_retreating() {
    let mut game = land_battle(true, false);
    game.player_mut(1).units.retain(|unit| unit.id == 0);
    // The defender rolls first; then four attacking 6s kill its sole unit.
    game.dice_roll_outcomes = [vec![0; 4], vec![11; 4]].concat();
    let after = attack(game, "A1", true);
    assert!(
        after.events.is_empty(),
        "pending victory event: {:?}",
        after.events
    );
    for id in 0..4 {
        assert_eq!(after.player(0).get_unit(id).position, pos("A1"));
    }
    assert_eq!(after.player(0).get_unit(4).position, pos("C2"));
}

#[test]
fn undo_redo_retreat_response_preserves_the_pending_route_and_marker() {
    use server::action::try_execute_action;
    let pending = attack(land_battle(true, false), "A1", true);
    assert_prompt(&pending);
    let pending_value = serde_json::to_value(pending.cloned_data()).unwrap();
    assert_eq!(pending_value["roads_retreat_from"], 0);
    assert_eq!(
        pending_value["events"][0]["event_type"]["CombatRoundEnd"]["combat"]["roads_retreat_position"],
        "B1"
    );
    for id in 0..4 {
        assert_eq!(pending.player(0).get_unit(id).position, pos("C2"));
    }
    let retreated = retreat(pending);
    for id in 0..4 {
        assert_eq!(retreated.player(0).get_unit(id).position, pos("B1"));
    }
    // Native undo is only legal if the information boundary allows it. Never
    // mutate undo_limit or force a replay through a forbidden response.
    assert!(
        retreated.can_undo(),
        "retreat response must be undoable before an information barrier"
    );
    {
        let undone = try_execute_action(retreated, Action::Undo, 0).expect("legal retreat undo");
        assert_prompt(&undone);
        for id in 0..4 {
            assert_eq!(undone.player(0).get_unit(id).position, pos("C2"));
        }
        let undone_value = serde_json::to_value(undone.cloned_data()).unwrap();
        assert_eq!(undone_value["roads_retreat_from"], 0);
        assert_eq!(
            undone_value["events"][0]["event_type"]["CombatRoundEnd"]["combat"]["roads_retreat_position"],
            "B1"
        );
        let redone = try_execute_action(undone, Action::Redo, 0).expect("legal retreat redo");
        for id in 0..4 {
            assert_eq!(redone.player(0).get_unit(id).position, pos("B1"));
        }
        assert_eq!(
            serde_json::to_value(redone.cloned_data()).unwrap()["roads_retreat_from"],
            0
        );
    }
}

#[test]
fn accompanying_settler_retreats_with_the_attackers_but_unselected_settler_stays() {
    let mut game = land_battle(true, false);
    let mut staying = game.player(0).get_unit(4).clone();
    staying.id = 5;
    game.player_mut(0).units.push(staying);
    game.player_mut(0).next_unit_id = 6;
    let moving = vec![0, 1, 2, 3, 4];
    let pending = execute(
        game,
        Action::Movement(MovementAction::Move(MoveUnits::new(
            moving.clone(),
            pos("A1"),
            None,
            ResourcePile::food(1) + ResourcePile::ore(1),
        ))),
        0,
    );
    assert_prompt(&pending);
    let after = retreat(reload(&pending));
    for id in moving {
        assert_eq!(
            after.player(0).get_unit(id).position,
            pos("B1"),
            "moving unit {id}"
        );
    }
    assert_eq!(after.player(0).get_unit(5).position, pos("C2"));
}
