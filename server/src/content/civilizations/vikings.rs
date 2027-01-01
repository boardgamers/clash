use crate::ability_initializer::{AbilityInitializerSetup, SelectedMultiChoice};
use crate::advance::Advance;
use crate::city::MoodState;
use crate::city_pieces::Building;
use crate::civilization::Civilization;
use crate::combat::move_with_possible_combat;

use crate::combat_stats::CombatStats;
use crate::consts::STACK_LIMIT;
use crate::content::ability::{Ability, AbilityBuilder};
use crate::content::advances::economy::use_taxes;
use crate::content::advances::trade_routes::TradeRoute;
use crate::content::custom_actions::{CustomActionType, SpecialAction};
use crate::content::persistent_events::{PaymentRequest, PositionRequest, UnitsRequest};
use crate::events::EventOrigin;
use crate::game::Game;
use crate::leader::{Leader, LeaderInfo, leader_position};
use crate::leader_ability::{LeaderAbility, activate_leader_city, can_activate_leader_city};
use crate::log::{ActionLogEntry, add_start_turn_action_if_needed};
use crate::map::{Block, Terrain, block_for_position, capital_city_position};
use crate::movement::{MoveUnits, complete_ship_construction_landing};
use crate::player::{Data, Player};
use crate::position::Position;
use crate::resource::ResourceType;
use crate::resource_pile::ResourcePile;
use crate::special_advance::{SpecialAdvance, SpecialAdvanceInfo, SpecialAdvanceRequirement};
use crate::unit::{Unit, UnitType, Units, carried_units};
use crate::victory_points::{
    SpecialVictoryPoints, VictoryPointAttribution, add_special_victory_points,
};
use itertools::Itertools;
use std::ops::RangeInclusive;

#[cfg(test)]
#[path = "retreat_civilization_tests.rs"]
mod retreat_civilization_tests;

pub(crate) fn vikings() -> Civilization {
    Civilization::new(
        "Vikings",
        vec![ship_construction(), longships(), raids(), runes()],
        vec![knut(), erik(), ragnar()],
        Some(Block::new([
            Terrain::Fertile,
            Terrain::Mountain,
            Terrain::Forest,
            Terrain::Water,
        ])),
    )
}

fn ship_construction() -> SpecialAdvanceInfo {
    SpecialAdvanceInfo::builder(
        SpecialAdvance::ShipConstruction,
        SpecialAdvanceRequirement::Advance(Advance::Fishing),
        "Ship Construction",
        "May move settlers and infantry in and out of water (if there is no enemy), \
        converting them to ships and back (or being carried by other ships). \
        The cost of Navigation is reduced to 0 resources.",
    )
    .add_units_request(
        |e| &mut e.ship_construction_conversion,
        0,
        |game, p, units| {
            let player_index = p.index;
            let dest = p.get(game).get_unit(units[0]).position;

            let range = convert_to_settler_range(
                &units
                    .iter()
                    .map(|&id| p.get(game).get_unit(id))
                    .collect_vec(),
                player_index,
                dest,
                game,
            )
            .expect("Ship construction should always have a valid range");
            // Generic optional selections skip their callback when max == 0.
            // Here an empty selection means mandatory conversion to Infantry.
            if *range.end() == 0 {
                convert_ships(
                    game,
                    &SelectedMultiChoice::new(p, false, units.clone(), vec![]),
                    units,
                );
                return None;
            }
            Some(UnitsRequest::new(
                player_index,
                units.clone(),
                range,
                "Select units to convert to settlers (instead of infantry)",
            ))
        },
        |game, s, all_ships| convert_ships(game, s, all_ships),
    )
    .add_transient_event_listener(
        |event| &mut event.advance_cost,
        4,
        |i, &a, _, p| {
            if a == Advance::Navigation {
                i.set_zero_resources(p);
            }
        },
    )
    .build()
}

fn convert_ships(game: &mut Game, s: &SelectedMultiChoice<Vec<u32>>, all_ships: &[u32]) {
    let player = game.player_mut(s.player_index);
    let mut units = Units::empty();
    let mut unload = vec![];
    for id in all_ships {
        let target = if s.choice.contains(id) {
            UnitType::Settler
        } else {
            UnitType::Infantry
        };
        units += &target;
        player.get_unit_mut(*id).unit_type = target;
        unload.extend(carried_units(*id, player));
    }
    let mut unload_units = Units::empty();
    for id in &unload {
        let unit = player.get_unit_mut(*id);
        unit.carrier_id = None;
        unload_units += &unit.unit_type;
    }
    complete_ship_construction_landing(game, s.player_index, all_ships, &unload);
    if !unload_units.is_empty() {
        s.log(
            game,
            &format!("Unloaded {} from ships", unload_units.to_string(Some(game))),
        );
    }
    s.log(
        game,
        &format!(
            "Converted {} to {}",
            Units::new(0, 0, all_ships.len() as u8, 0, 0, None).to_string(None),
            units.to_string(None)
        ),
    );
}

pub(crate) fn is_ship_construction_move(game: &Game, units: &Vec<&Unit>, dest: Position) -> bool {
    let p = game.player(units[0].player_index);
    if !p.has_special_advance(SpecialAdvance::ShipConstruction)
        || game.enemy_player(p.index, dest).is_some()
    {
        return false;
    }

    if units.iter().all(|u| u.is_settler() || u.is_infantry()) {
        return p.available_units().ships >= units.len() as u8;
    }

    if units.iter().all(|u| u.is_ship()) {
        return convert_to_settler_range(units, p.index, dest, game).is_some();
    }

    false
}

pub(crate) fn convert_to_settler_range(
    units: &[&Unit],
    player: usize,
    dest: Position,
    game: &Game,
) -> Option<RangeInclusive<u8>> {
    let p = game.player(player);

    let present = p.get_units(dest);
    let carried: u8 = units
        .iter()
        .map(|u| {
            carried_units(u.id, p)
                .iter()
                .filter(|&c| p.get_unit(*c).is_army_unit())
                .count()
        })
        .sum::<usize>() as u8;
    let standing = present
        .iter()
        .filter(|u| {
            u.is_army_unit()
                && !u
                    .carrier_id
                    .is_some_and(|id| units.iter().any(|ship| ship.id == id))
        })
        .count() as u8;
    let max = units.len() as u8;
    (0..=max)
        .filter(|&i| can_add(p, carried + standing, i, max - i))
        .minmax()
        .into_option()
        .map(|(min, max)| min..=max)
}

fn can_add(p: &Player, army_units: u8, settlers: u8, infantry: u8) -> bool {
    p.available_units().settlers >= settlers
        && p.available_units().infantry >= infantry
        && army_units + infantry <= STACK_LIMIT as u8
}

fn longships() -> SpecialAdvanceInfo {
    SpecialAdvanceInfo::builder(
        SpecialAdvance::Longships,
        SpecialAdvanceRequirement::Advance(Advance::WarShips),
        "Longships",
        "Ignore battle movement restrictions for ships. \
        Ships can carry up to 3 units.",
    )
    .build()
}

const RAID: &str = "viking_raid";

fn raids() -> SpecialAdvanceInfo {
    SpecialAdvanceInfo::builder(
        SpecialAdvance::Raiding,
        SpecialAdvanceRequirement::Advance(Advance::TradeRoutes),
        "Raiding",
        "Trade routes: Ships that are adjacent to enemy cities raid: \
        That player loses 1 resource.",
    )
    .build()
}

pub(crate) fn lose_raid_resource() -> Ability {
    Ability::builder(
        "Viking Raids",
        "Lose 1 resource to Viking Raids (triggered by Trade Routes)",
    )
    .add_payment_request_listener(
        |e| &mut e.turn_start,
        4,
        |game, p, ()| {
            let c = p
                .payment_options()
                .sum(p.get(game), 1, &ResourceType::resources());
            let p = p.get_mut(game);
            if !p.can_afford(&c) {
                return None;
            }

            p.event_info
                .remove(RAID)
                .is_some()
                .then_some(vec![PaymentRequest::mandatory(c, "Pay 1 resource")])
        },
        |game, s, ()| {
            add_start_turn_action_if_needed(game, s.player_index);
            s.log(game, &format!("Lose {}", s.choice[0]));
        },
    )
    .build()
}

pub(crate) fn add_raid_bonus(game: &mut Game, player: usize, routes: &[TradeRoute]) {
    for r in routes {
        let Some(id) = r.unit_id else {
            continue;
        };
        let u = game.player(player).get_unit(id);
        if u.is_ship() && u.position.distance(r.to) == 1 {
            let city = game.get_any_city(r.to);
            let position = city.position;
            let opponent = game.player_mut(city.player_index);
            let opponent_name = opponent.get_name();
            if opponent
                .event_info
                .insert(RAID.to_string(), "true".to_string())
                .is_none()
            {
                game.log(
                    player,
                    &EventOrigin::SpecialAdvance(SpecialAdvance::Raiding),
                    &format!("Raided {opponent_name} at {position}"),
                );
            }
        }
    }
}

fn runes() -> SpecialAdvanceInfo {
    SpecialAdvanceInfo::builder(
        SpecialAdvance::RuneStones,
        SpecialAdvanceRequirement::Advance(Advance::Rituals),
        "Rune Stones",
        "After losing at least 2 units in one battle, you may set aside 1 Obelisk from your supply as a Rune Stone worth 1 objective point.",
    )
    .add_bool_request(
        |event| &mut event.combat_end,
        24,
        |game, p, s| rune_stone_request(game, p.index, s),
        convert_rune_stone,
    )
    .build()
}

fn rune_stone_request(game: &Game, player: usize, s: &CombatStats) -> Option<String> {
    if s.attacker.player != player && s.defender.player != player {
        return None;
    }
    (s.player(player).fighter_losses(s.battleground).amount() >= 2
        && game
            .player(player)
            .is_building_available(Building::Obelisk, game))
    .then_some("Do you want to convert an Obelisk to a Rune Stone?".to_string())
}

fn convert_rune_stone(
    game: &mut Game,
    s: &crate::ability_initializer::SelectedWithoutChoices<bool>,
    _: &mut impl Sized,
) {
    if s.choice {
        let p = game.player_mut(s.player_index);
        p.destroyed_structures.add_building(Building::Obelisk);
        p.gain_objective_victory_points(1.0, &s.origin);
        let limit = p.building_piece_limit(Building::Obelisk);
        s.log(
            game,
            "Converted an Obelisk to a Rune Stone for 1 objective point",
        );
        s.log(
            game,
            &format!("Obelisk total piece limit reduced to {limit}"),
        );
    } else {
        s.log(game, "Did not convert an Obelisk to a Rune Stone");
    }
}

fn knut() -> LeaderInfo {
    LeaderInfo::new(
        Leader::Knut,
        "Knut the Great",
        ruler_of_the_north(),
        danegeld(),
    )
}

fn danegeld() -> LeaderAbility {
    LeaderAbility::builder(
        "Danegeld",
        "If you have Taxes: Once per turn, as an action, you may activate the leader city: \
        Collect taxes (cannot be used in the same turn as the regular Tax action)",
    )
    .add_custom_action(
        CustomActionType::Danegeld,
        |c| {
            c.once_per_turn_mutually_exclusive(SpecialAction::Custom(CustomActionType::Taxes))
                .action()
                .no_resources()
        },
        |b| {
            use_taxes(b.add_simple_persistent_event_listener(
                |event| &mut event.custom_action,
                -1,
                |game, player, _| {
                    activate_leader_city(game, player);
                },
            ))
        },
        |game, p| can_activate_leader_city(game, p) && p.can_use_advance(Advance::Taxes),
    )
    .build()
}

fn ruler_of_the_north() -> LeaderAbility {
    LeaderAbility::builder(
        "Ruler of the North",
        "Knut is worth half a point per distance to your capital",
    )
    .add_transient_event_listener(
        |event| &mut event.dynamic_victory_points,
        0,
        move |s, game, (), player| {
            let p = player.get(game);
            let points = if p.active_leader().is_some_and(|l| l == Leader::Knut) {
                game.map
                    .revealed_distance(leader_position(p), capital_city_position(game, p))
                    .unwrap_or(0) as f32
                    / 2.0
            } else {
                0_f32
            };
            s.push(SpecialVictoryPoints::new(
                points,
                player.origin.clone(),
                VictoryPointAttribution::Events,
            ));
        },
    )
    .build()
}

fn erik() -> LeaderInfo {
    LeaderInfo::new(Leader::Erik, "Erik the Red", explorer(), new_colonies())
}

fn new_colonies() -> LeaderAbility {
    LeaderAbility::builder(
        "New Colonies",
        "As a free action, if Erik is on a ship: \
        Unload all units to an adjacent land space, which may start a battle",
    )
    .add_custom_action(
        CustomActionType::NewColonies,
        |c| c.any_times().free_action().no_resources(),
        |b| {
            b.add_position_request(
                |event| &mut event.custom_action,
                1,
                |game, p, _| {
                    Some(PositionRequest::new(
                        unload_positions(game, p.get(game)),
                        1..=1,
                        "Select a land position to unload Erik's ship(s)",
                    ))
                },
                |game, s, a| {
                    let to = s.choice[0];
                    let p = game.player(s.player_index);
                    let start = leader_position(p);
                    let all_units = p
                        .get_units(start)
                        .iter()
                        .filter(|u| !u.is_ship())
                        .map(|u| u.id)
                        .collect_vec();
                    let fits_stack = validate_new_colonies_landing(game, p, to, &all_units).is_ok();
                    if fits_stack {
                        execute_new_colonies_unload(game, &s.player(), start, to, all_units);
                    } else {
                        a.action.city = Some(to);
                    }
                },
            )
            .add_units_request(
                |event| &mut event.custom_action,
                0,
                |game, p, a| {
                    let to = a.action.city?;
                    let player = p.get(game);
                    let start = leader_position(player);
                    let units = player
                        .get_units(start)
                        .iter()
                        .filter(|u| !u.is_ship())
                        .map(|u| u.id)
                        .collect_vec();
                    let max_pick = units.len() as u8;
                    let _ = to;
                    Some(crate::content::persistent_events::UnitsRequest::new(
                        p.index,
                        units,
                        1..=max_pick,
                        "New Colonies · Select units to unload with Erik (max 4 army units)",
                    ))
                },
                |game, s, a| {
                    let to = a.action.city.take().expect("New Colonies destination");
                    let p = game.player(s.player_index);
                    validate_new_colonies_landing(game, p, to, &s.choice)
                        .expect("New Colonies landing validation");
                    let start = leader_position(p);
                    execute_new_colonies_unload(game, &s.player(), start, to, s.choice.clone());
                },
            )
        },
        |game, p| !unload_positions(game, p).is_empty(),
    )
    .build()
}

/// Culture-token fees required to attack `dest` via `New Colonies`:
/// `(great_diplomat_fee, beloved_fee)`.
pub(crate) fn new_colonies_attack_fees(game: &Game, player: &Player, dest: Position) -> (u8, u8) {
    let diplomat = game
        .enemy_player(player.index, dest)
        .filter(|&defender| {
            crate::content::incidents::great_diplomat::diplomatic_relations_partner(
                game,
                player.index,
            ) == Some(defender)
        })
        .map_or(0, |_| 2);
    let beloved = game
        .try_get_any_city(dest)
        .filter(|city| city.player_index != player.index)
        .map_or(0, |city| {
            crate::content::civilizations::egypt::protection(game.player(city.player_index), dest)
        });
    (diplomat, beloved)
}

fn execute_new_colonies_unload(
    game: &mut Game,
    player: &crate::events::EventPlayer,
    start: Position,
    to: Position,
    units: Vec<u32>,
) {
    let (diplomat_fee, beloved_fee) = new_colonies_attack_fees(game, game.player(player.index), to);
    let total_fee = diplomat_fee + beloved_fee;
    if total_fee > 0 {
        let available = game.player(player.index).resources.culture_tokens;
        if game.context != crate::game::GameContext::Replay {
            assert!(
                available >= total_fee,
                "Not enough culture tokens to attack {to} via New Colonies (need {total_fee}, have {available})"
            );
        }
        if diplomat_fee > 0 {
            let paid = game
                .player(player.index)
                .resources
                .culture_tokens
                .min(diplomat_fee);
            if paid > 0 {
                crate::resource::lose_resources(
                    game,
                    player.index,
                    ResourcePile::culture_tokens(paid),
                    EventOrigin::Ability("Diplomatic Relations".into()),
                    vec![EventOrigin::Incident(
                        crate::content::incidents::great_diplomat::DIPLOMAT_ID,
                    )],
                    crate::log::ActionLogBalance::Pay,
                );
            }
        }
        if beloved_fee > 0 {
            let paid = game
                .player(player.index)
                .resources
                .culture_tokens
                .min(beloved_fee);
            if paid > 0 {
                crate::resource::lose_resources(
                    game,
                    player.index,
                    ResourcePile::culture_tokens(paid),
                    player.origin.clone(),
                    vec![EventOrigin::LeaderAbility("Beloved".into())],
                    crate::log::ActionLogBalance::Pay,
                );
            }
            crate::content::civilizations::egypt::remove_protection(game, to);
            player.log(game, &format!("Paid Beloved protection to enter {to}"));
        }
    }

    let p = game.player(player.index);
    let m = MoveUnits::new(units, to, None, ResourcePile::empty());
    player.add_log_entry(game, ActionLogEntry::move_units(p, &m));

    if game.map.get(to).is_some_and(Terrain::is_unexplored) {
        crate::explore::move_to_unexplored_tile(game, player, &m.units, start, to);
    } else {
        move_with_possible_combat(game, player.index, &m);
    }
}

/// Validate Erik's `New Colonies` disembarkation: must include Erik and respect the
/// land army stack limit (combining landing armies with any friendly armies already at `to`).
pub(crate) fn validate_new_colonies_landing(
    _game: &Game,
    p: &Player,
    to: Position,
    units: &[u32],
) -> Result<(), String> {
    if !units
        .iter()
        .any(|&id| p.get_unit(id).unit_type == UnitType::Leader(Leader::Erik))
    {
        return Err("Erik must be included in the landing group".to_string());
    }
    let existing_armies = p.get_units(to).iter().filter(|u| u.is_army_unit()).count();
    let landing_armies = units
        .iter()
        .filter(|&&id| p.get_unit(id).is_army_unit())
        .count();
    let limit = crate::content::civilizations::persia::stack_limit(p, to);
    if existing_armies + landing_armies > limit {
        return Err("At most 4 army units may share a land space".to_string());
    }
    Ok(())
}

fn unload_positions(game: &Game, p: &Player) -> Vec<Position> {
    let position = leader_position(p);
    if !game.map.is_sea(position) {
        return vec![];
    }
    position
        .neighbors()
        .into_iter()
        .filter(|n| {
            let existing_armies = p.get_units(*n).iter().filter(|u| u.is_army_unit()).count();
            let limit = crate::content::civilizations::persia::stack_limit(p, *n);
            let (diplomat_fee, beloved_fee) = new_colonies_attack_fees(game, p, *n);
            game.map
                .get(*n)
                .is_some_and(|t| t.is_land() || t.is_unexplored())
                && existing_armies < limit
                && game.enemy_player(p.index, *n).is_none_or(|defender| {
                    game.can_attack_player(p.index, defender)
                        && crate::content::action_cards::negotiation::negotiations_partner(
                            game, p.index,
                        ) != Some(defender)
                })
                && p.resources.culture_tokens >= diplomat_fee + beloved_fee
        })
        .collect_vec()
}

fn explorer() -> LeaderAbility {
    LeaderAbility::builder(
        "Legendary Explorer",
        "As an action, if Erik is on a ship, pay 1 culture token: \
        Place an explorer token a region that has no explorer token yet. \
        Each token is worth 1 objective point at the end of the game.",
    )
    .add_custom_action(
        CustomActionType::LegendaryExplorer,
        |c| {
            c.any_times()
                .action()
                .resources(ResourcePile::culture_tokens(1))
        },
        use_legendary_explorer,
        |game, p| {
            let position = leader_position(p);
            game.map.is_sea(position) && !is_current_block_tagged(game, p, position)
        },
    )
    .build()
}

fn use_legendary_explorer(b: AbilityBuilder) -> AbilityBuilder {
    b.add_simple_persistent_event_listener(
        |event| &mut event.custom_action,
        0,
        move |game, p, _| {
            let player = p.get_mut(game);
            let position = leader_position(player);

            add_special_victory_points(player, 1.0, &p.origin, VictoryPointAttribution::Objectives);

            player
                .custom_data
                .entry(String::from("explorer"))
                .or_insert(Data::Positions(Vec::new()))
                .positions_mut()
                .push(position);
            p.log(game, &format!("Place an explorer token at {position}"));
        },
    )
}

fn is_current_block_tagged(game: &Game, player: &Player, position: Position) -> bool {
    let region_id = block_for_position(game, position).0;
    player.custom_data.get("explorer").is_some_and(|data| {
        data.positions()
            .iter()
            .any(|p| block_for_position(game, *p).0 == region_id)
    })
}

#[must_use]
pub fn has_explore_token(game: &Game, position: Position) -> bool {
    game.players.iter().any(|player| {
        player
            .custom_data
            .get("explorer")
            .is_some_and(|v| v.positions().contains(&position))
    })
}

fn ragnar() -> LeaderInfo {
    LeaderInfo::new(
        Leader::Ragnar,
        "Ragnar Lodbrok",
        LeaderAbility::builder("Prey", "When you captured a non-Angry city: Gain 2 gold")
            .add_simple_persistent_event_listener(
                |event| &mut event.combat_end,
                25,
                |game, player, s| {
                    if s.attacker.survived_leader()
                        && s.captured_city(player.index)
                            .is_some_and(|m| m != MoodState::Angry)
                    {
                        player.gain_resources(game, ResourcePile::gold(2));
                    }
                },
            )
            .build(),
        LeaderAbility::builder(
            "Horror of the North",
            "In leader battles when disembarking: Get +2 combat value",
        )
        .add_combat_strength_listener(106, |game, c, s, r| {
            if c.has_leader(r, game) && c.is_disembarking_attacker(r, game) {
                s.extra_combat_value += 2;
                s.roll_log.push("Ragnar adds 2 combat value".to_string());
            }
        })
        .build(),
    )
}
