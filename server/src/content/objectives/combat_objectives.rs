use crate::ability_initializer::AbilityInitializerSetup;
use crate::combat_listeners::is_final_retreat;
use crate::combat_stats::{Battleground, CombatStats};
use crate::content::advances::AdvanceGroup;
use crate::content::advances::trade_routes::find_trade_route_for_unit;
use crate::game::Game;
use crate::log::{TurnType, current_turn_log_without_redo};
use crate::objective_card::{Objective, objective_is_ready};
use crate::player::Player;
use crate::unit::{Unit, UnitType};
use itertools::Itertools;

#[cfg(test)]
#[path = "great_battle_tests.rs"]
mod great_battle_tests;

#[cfg(test)]
#[path = "bold_tests.rs"]
mod bold_tests;

#[cfg(test)]
#[path = "assimilator_tests.rs"]
mod assimilator_tests;

#[cfg(test)]
#[path = "legend_tests.rs"]
mod legend_tests;

#[cfg(test)]
#[path = "brutus_tests.rs"]
mod brutus_tests;

// English card face: https://boardgamegeek.com/image/6509349/bigleaguecreative
pub(crate) fn conqueror() -> Objective {
    let name = "Conqueror";
    Objective::builder(
        name,
        "Immediately after capturing another player's city defended by at least 1 army unit or a Fortress.",
    )
    .requires_player_combat()
    .add_simple_persistent_event_listener(
        |event| &mut event.combat_end,
        1,
        |game, player, s| {
            if s.attacker.player == player.index
                && s.is_winner(player.index)
                && s.battleground.is_city()
                && s.opponent_is_human(player.index, game)
                && (s.battleground == Battleground::CityWithFortress
                    || s.defender.fighters(s.battleground).amount() > 0)
            {
                objective_is_ready(player.get_mut(game), name);
            }
        },
    )
    .build()
}

// Printed O3/O4: the turn belongs to the claimant, but the claimant need not
// be the attacker (a Barbarian attack during their own turn can count).
pub(crate) fn warmonger() -> Objective {
    let name = "Warmonger";
    Objective::builder(
        name,
        "After having fought two battles on your turn against two different Armies or cities (including Barbarians) and winning/capturing at least one.",
    )
    .add_simple_persistent_event_listener(
        |event| &mut event.combat_end,
        2,
        |game, player, _e| {
            let eligible = if warmonger_uses_corrected_rules(game) {
                warmonger_is_eligible(game, player.index)
            } else {
                // Reproduce recorded awards only; the live boundary below
                // never permits a new claim using this legacy aggregate.
                let log = current_turn_log_without_redo(game);
                let battles = log.actions.iter()
                    .filter_map(|a| a.combat_stats.as_ref())
                    .filter(|s| s.battleground.is_land())
                    .collect_vec();
                battles.len() >= 2
                    && battles.iter().any(|s| s.is_winner(player.index))
                    && battles.iter().any(|s| s.defender.position != battles[0].defender.position)
            };
            if eligible {
                objective_is_ready(player.get_mut(game), name);
            }
        },
    )
    .build()
}

pub(crate) fn warmonger_uses_corrected_rules(game: &Game) -> bool {
    !game.historical_actions
        || game
            .warmonger_eligibility_from
            .is_some_and(|from| crate::game_api::log_length(game) >= from)
}

/// Shared by the combat listener and pending-opportunity/claim validation.
/// Never use active_player here: it is the responder, not the turn owner.
pub(crate) fn warmonger_is_eligible(game: &Game, player: usize) -> bool {
    let Some(turn) = game
        .log
        .last()
        .and_then(|age| age.rounds.last())
        .and_then(|round| round.turns.last())
    else {
        return false;
    };
    if turn.turn_type != TurnType::Player(player) {
        return false;
    }

    let battles = turn
        .actions
        .iter()
        .take(game.log_index)
        .filter_map(|action| action.combat_stats.as_ref())
        .filter(|s| {
            // role()/opponent()/is_winner() assume participation. Check it before
            // using them, so an unrelated defensive victory cannot be borrowed.
            (s.attacker.player == player || s.defender.player == player)
                && s.battleground.is_land()
                && ((s.attacker.player == player && s.battleground.is_city())
                    || s.opponent(player).fighters(s.battleground).amount() > 0)
        })
        .collect_vec();
    battles.len() >= 2
        && battles.iter().any(|s| s.is_winner(player))
        // Retain the existing target-identity approximation: distinct battle
        // spaces, not distinct opponents. We do not track moving Army IDs.
        && battles.iter().any(|s| s.defender.position != battles[0].defender.position)
}

#[cfg(test)]
#[path = "warmonger_tests.rs"]
mod warmonger_tests;

pub(crate) fn general() -> Objective {
    let name = "General";
    Objective::builder(
        name,
        "You eliminated at least 3 enemy army units in one land battle, including barbarian army units.",
    )
    .add_simple_persistent_event_listener(
        |event| &mut event.combat_end,
        3,
        |game, player, s| check_general(game, player.index, s),
    )
    .add_simple_persistent_event_listener(
        |event| &mut event.combat_retreat,
        -11,
        |game, player, r| {
            if crate::log::uses_retreat_objectives(game) && is_final_retreat(r) {
                check_general(game, player.index, &r.combat.stats);
            }
        },
    )
    .build()
}

fn check_general(game: &mut Game, player: usize, s: &CombatStats) {
    if s.attacker.player != player && s.defender.player != player {
        return;
    }
    let army_units_killed_by_you: u8 = s
        .opponent(player)
        .fighter_losses(s.battleground)
        .clone()
        .into_iter()
        .filter_map(|(u, loss)| u.is_army_unit().then_some(loss))
        .sum();
    if s.battleground.is_land() && army_units_killed_by_you >= 3 {
        objective_is_ready(game.player_mut(player), "General");
    }
}

pub(crate) fn great_battle() -> Objective {
    let name = "Great Battle";
    Objective::builder(
        name,
        "You participated in a land battle with at least 6 army units on both sides combined.",
    )
    .add_simple_persistent_event_listener(
        |event| &mut event.combat_end,
        4,
        |game, player, s| check_great_battle(game, player.index, s),
    )
    .add_simple_persistent_event_listener(
        |event| &mut event.combat_retreat,
        -2, // after the retreat decision (priority 0), including forced retreats
        |game, player, r| {
            if crate::log::uses_great_battle_retreat(game) && is_final_retreat(r) {
                // Retreats do not fire combat_end. Participation still counts,
                // without firing unrelated combat/victory rewards.
                check_great_battle(game, player.index, &r.combat.stats);
            }
        },
    )
    .build()
}

fn check_great_battle(game: &mut Game, player: usize, s: &CombatStats) {
    if (s.attacker.player != player && s.defender.player != player) || !s.is_battle() {
        return;
    }

    let b = s.battleground;
    let army_units_present: u8 = s.attacker.fighters(b).amount() + s.defender.fighters(b).amount();
    if s.battleground.is_land() && army_units_present >= 6 {
        objective_is_ready(game.player_mut(player), "Great Battle");
    }
}

pub(crate) fn defiance() -> Objective {
    let name = "Defiance";
    Objective::builder(
        name,
        "You won a battle against a human player despite having fewer units than them.",
    )
    .requires_player_combat()
    .add_simple_persistent_event_listener(
        |event| &mut event.combat_end,
        5,
        |game, p, s| {
            if !s.is_battle() {
                return;
            }

            let player = p.index;
            let b = s.battleground;
            let fewer_fighters =
                s.player(player).fighters(b).amount() < s.opponent(player).fighters(b).amount();
            if fewer_fighters && s.opponent_is_human(player, game) && s.is_winner(player) {
                objective_is_ready(game.player_mut(player), name);
            }
        },
    )
    .build()
}

pub(crate) fn naval_assault() -> Objective {
    let name = "Naval Assault";
    Objective::builder(
        name,
        "Immediately after capturing another player's city with your army disembarking from a ship.",
    )
    .requires_player_combat()
    .add_simple_persistent_event_listener(
        |event| &mut event.combat_end,
        6,
        |game, player, e| {
            let p = player.index;
            if e.attacker.player == p
                && e.disembarked
                && e.opponent_is_human(p, game)
                && e.is_winner(p)
                && e.battleground.is_city()
            {
                objective_is_ready(game.player_mut(p), "Naval Assault");
            }
        },
    )
    .build()
}

pub(crate) fn bold() -> Objective {
    let name = "Bold";
    Objective::builder(
        name,
        "You won a battle against a player that has more Warfare advances - or despite having fewer units than them.",
    )
    .add_simple_persistent_event_listener(
        |event| &mut event.combat_end,
        7,
        |game, p, s| {
            if !s.is_battle() {
                return;
            }

            let player = p.index;
            let b = s.battleground;
            let o = s.opponent(player);
            let fewer_fighters =
                s.player(player).fighters(b).amount() < o.fighters(b).amount();
            let fewer_warfare = warfare_advances(game.player(player), game) < warfare_advances(game.player(o.player), game);
            if s.is_winner(player) && (fewer_fighters || fewer_warfare) {
                objective_is_ready(game.player_mut(player), name);
            }
        },
    )
    .build()
}

fn warfare_advances(player: &Player, game: &Game) -> usize {
    game.cache
        .get_advance_group(AdvanceGroup::Warfare)
        .advances
        .iter()
        .filter(|a| player.has_advance(a.advance))
        .count()
}

// Printed O18, Legend: "Immediately: After a battle (regardless of outcome)
// against either a size 5 city or a city with a [Wonder]. You must have attacked
// with an Army of 3+ units."
pub(crate) fn legendary_battle() -> Objective {
    let name = "Legendary Battle";
    Objective::builder(
        name,
        "After a battle (regardless of outcome) against either a size 5 city or a city with a Wonder. You must have attacked with an Army of 3+ units.",
    )
    .add_simple_persistent_event_listener(
        |event| &mut event.combat_end,
        8,
        |game, p, s| check_legendary_battle(game, p.index, s),
    )
    .add_simple_persistent_event_listener(
        |event| &mut event.combat_retreat,
        -3, // after the retreat decision (priority 0), including forced retreats
        |game, p, r| {
            if game.context != crate::game::GameContext::CombatPreview && is_final_retreat(r) {
                // Retreats do not fire combat_end. Check this outcome-independent
                // objective without firing unrelated combat/victory rewards.
                r.combat.stats.record_defender_city(game);
                check_legendary_battle(game, p.index, &r.combat.stats);
            }
        },
    )
    .build()
}

fn check_legendary_battle(game: &mut Game, player: usize, s: &CombatStats) {
    if s.is_battle()
        && s.battleground.is_city()
        && s.attacker.player == player
        && s.attacker.fighters(s.battleground).amount() >= 3
        && (s.city_size_at_least_five || s.city_had_wonder)
    {
        objective_is_ready(game.player_mut(player), "Legendary Battle");
    }
}

pub(crate) fn scavenger() -> Objective {
    let name = "Scavenger";
    Objective::builder(
        name,
        "You killed a settler or ship that could have been used for Trade Routes.",
    )
    .requires_player_combat()
    .add_simple_persistent_event_listener(
        |event| &mut event.combat_end,
        9,
        |game, p, s| {
            let player = p.index;
            let o = s.opponent(player);
            let opponent = game.player(o.player);
            let units = &o.losses;
            if units.settlers > 0 || units.ships > 0 {
                // just the position and type matter
                let unit = Unit::new(o.player, s.defender.position, UnitType::Settler, 0);
                if !find_trade_route_for_unit(game, opponent, &unit).is_empty() {
                    objective_is_ready(game.player_mut(player), name);
                }
            }
        },
    )
    .build()
}

pub(crate) fn aggressor() -> Objective {
    let name = "Aggressor";
    Objective::builder(
        name,
        "Immediately after eliminating at least 2 army units in a battle you started against another player.",
    )
    .requires_player_combat()
    .add_simple_persistent_event_listener(
        |event| &mut event.combat_end,
        10,
        |game, player, s| check_aggressor(game, player.index, s),
    )
    .add_simple_persistent_event_listener(
        |event| &mut event.combat_retreat,
        -13,
        |game, player, r| {
            if crate::log::uses_retreat_objectives(game) && is_final_retreat(r) {
                check_aggressor(game, player.index, &r.combat.stats);
            }
        },
    )
    .build()
}

fn check_aggressor(game: &mut Game, player: usize, s: &CombatStats) {
    if s.attacker.player != player && s.defender.player != player {
        return;
    }
    // The boundary is the action evaluating combat_end, not the battle's
    // start: an old pending battle completed by a new move uses new rules.
    let eligible = if s.result.is_none() {
        // A retreat has no winner. Only the corrected printed rule applies.
        s.is_attacker(player) && s.opponent_is_human(player, game)
    } else {
        let corrected = game
            .aggressor_eligibility_from
            .is_some_and(|from| crate::game_api::log_length(game) >= from);
        if corrected {
            s.is_attacker(player) && s.opponent_is_human(player, game)
        } else {
            s.is_winner(player)
        }
    };
    if eligible
        && s.battleground.is_land()
        && s.opponent(player).fighter_losses(s.battleground).amount() >= 2
    {
        objective_is_ready(game.player_mut(player), "Aggressor");
    }
}

pub(crate) fn barbarian_conquest() -> Objective {
    let name = "Barbarian Conquest";
    Objective::builder(
        name,
        "Immediately after capturing a barbarian city defended by at least 2 barbarian army units.",
    )
    .add_simple_persistent_event_listener(
        |event| &mut event.combat_end,
        11,
        |game, p, s| {
            let player = p.index;
            if s.is_attacker(player)
                && s.is_winner(player)
                && s.battleground.is_city()
                && s.opponent_player(player, game).civilization.is_barbarian()
                && s.defender.fighters(s.battleground).amount() >= 2
            {
                objective_is_ready(game.player_mut(player), name);
            }
        },
    )
    .build()
}

// Printed as Defiance on objective cards 27 and 28.
pub(crate) fn resistance() -> Objective {
    let name = "Resistance";
    Objective::builder(
        name,
        "Immediately after a battle where you were attacked and eliminated at least 2 army units (including barbarian army units).",
    )
    .add_simple_persistent_event_listener(
        |event| &mut event.combat_end,
        12,
        |game, player, s| check_resistance(game, player.index, s),
    )
    .add_simple_persistent_event_listener(
        |event| &mut event.combat_retreat,
        -14,
        |game, player, r| {
            if crate::log::uses_retreat_objectives(game) && is_final_retreat(r) {
                check_resistance(game, player.index, &r.combat.stats);
            }
        },
    )
    .build()
}

fn check_resistance(game: &mut Game, player: usize, s: &CombatStats) {
    if !s.is_battle() || s.defender.player != player {
        return;
    }

    let army_losses: u8 = s
        .opponent(player)
        .losses
        .clone()
        .into_iter()
        .filter_map(|(unit, count)| unit.is_army_unit().then_some(count))
        .sum();
    if army_losses >= 2 {
        objective_is_ready(game.player_mut(player), "Resistance");
    }
}

pub(crate) fn great_commander() -> Objective {
    let name = "Great Commander";
    Objective::builder(
        name,
        "You won a battle with a leader where you did not have more army units than your opponent.",
    )
    .add_simple_persistent_event_listener(
        |event| &mut event.combat_end,
        13,
        |game, p, s| {
            if !s.is_battle() {
                return;
            }

            let player = p.index;
            let b = s.battleground;
            let o = s.opponent(player);
            let not_more_fighters = s.player(player).fighters(b).amount() <= o.fighters(b).amount();

            if s.is_winner(player) && s.player(player).present.has_leader() && not_more_fighters {
                objective_is_ready(game.player_mut(player), name);
            }
        },
    )
    .build()
}

pub(crate) fn brutus() -> Objective {
    let name = "Brutus";
    Objective::builder(name, "Immediately after winning a battle where you defeated an enemy Leader and at least 2 Army units (or if a Naval battle, at least 2 Ships).")
        .requires_player_combat()
        .add_simple_persistent_event_listener(
            |event| &mut event.combat_end,
            14,
            |game, p, s| {
                let player = p.index;
                let losses = &s.opponent(player).losses;
                if !losses.has_leader() {
                    return;
                }
                let units = losses.clone().to_vec();
                let eligible = if crate::log::uses_brutus_rules(game) {
                    s.is_winner(player)
                        && if s.battleground.is_land() {
                            units.iter().filter(|unit| unit.is_army_unit()).count() >= 3
                        } else {
                            units.iter().filter(|unit| unit.is_ship()).count() >= 2
                        }
                } else {
                    // Historical actions retain the old award and response cursor.
                    units.iter().filter(|unit| unit.is_army_unit() || unit.is_ship()).count() >= 3
                };
                if eligible {
                    objective_is_ready(game.player_mut(player), name);
                }
            },
        )
        .build()
}

pub(crate) fn trample() -> Objective {
    let name = "Trample";
    Objective::builder(
        name,
        "You won a land battle as attacker where 1 elephant or 1 cavalry unit survived.",
    )
    .add_simple_persistent_event_listener(
        |event| &mut event.combat_end,
        15,
        |game, player, s| {
            if !s.is_battle() {
                return;
            }

            let player = player.index;
            let p = s.player(player);
            let mut survived = p.present.clone();
            for l in p.losses.clone().to_vec() {
                survived -= &l;
            }

            if s.is_winner(player)
                && s.battleground.is_land()
                && s.attacker.player == player
                && (survived.elephants > 0 || survived.cavalry > 0)
            {
                objective_is_ready(game.player_mut(player), name);
            }
        },
    )
    .build()
}

pub(crate) fn sea_cleansing() -> Objective {
    let name = "Sea Cleansing";
    Objective::builder(name, "You won the second battle against Pirates this turn.")
        .add_simple_persistent_event_listener(
            |event| &mut event.combat_end,
            16,
            |game, p, _e| {
                let player = p.index;
                let battles = current_turn_log_without_redo(game)
                    .actions
                    .iter()
                    .filter_map(|i| {
                        i.combat_stats.as_ref().filter(|s| {
                            s.is_winner(player)
                                && s.battleground == Battleground::Sea
                                && !s.opponent_is_human(player, game)
                        })
                    })
                    .count();
                if battles >= 2 {
                    objective_is_ready(game.player_mut(player), name);
                }
            },
        )
        .build()
}

#[cfg(test)]
#[path = "resistance_tests.rs"]
mod resistance_tests;

#[cfg(test)]
#[path = "aggressor_tests.rs"]
mod aggressor_tests;

#[cfg(test)]
#[path = "retreat_objective_tests.rs"]
mod retreat_objective_tests;
