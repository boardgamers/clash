use crate::ability_initializer::AbilityInitializerSetup;
use crate::action_card::{gain_action_card, gain_action_card_from_pile};
use crate::card::HandCardLocation;
use crate::combat::{Combat, update_combat_strength};
use crate::combat_listeners::{CombatResult, CombatRoundStart, CombatStrength, kill_combat_units};
use crate::content::civilizations::persia::stack_limit;
use crate::content::persistent_events::{PaymentRequest, PositionRequest, UnitsRequest};
use crate::game::Game;
use crate::leader::Leader;
use crate::position::Position;
use crate::resource_pile::ResourcePile;
use crate::tactics_card::{
    CombatLocation, CombatRole, FighterRequirement, OpponentTacticsStatus, TacticsCard,
    TacticsCardTarget, opponent_tactics_status,
};
use crate::unit::{UnitType, set_unit_position};
use crate::utils::a_or_an;
use itertools::Itertools;
use std::vec;

pub(crate) type TacticsCardFactory = fn(u8) -> TacticsCard;

pub(crate) fn peltasts(id: u8) -> TacticsCard {
    TacticsCard::builder(
        id,
        "Peltasts",
        "Roll a die for each of your Army units. \
        If any die shows 5 or 6, cancel 1 incoming hit in total.",
    )
    .fighter_requirement(FighterRequirement::Army)
    .add_reveal_listener(7, |player, game, combat, s| {
        let mut rolls = Vec::new();
        for _ in &combat.fighting_units(game, player) {
            let roll = game.next_dice_roll().value;
            if roll >= 5 {
                s.roll_log
                    .push(format!("Peltasts rolls a {roll} and ignored a hit",));
                s.hit_cancels += 1;
                return;
            }
            rolls.push(roll.to_string());
        }
        s.roll_log
            .push(format!("Peltasts rolls no 5 or 6 ({})", rolls.join(", ")));
    })
    .build()
}

pub(crate) fn encircled(id: u8) -> TacticsCard {
    TacticsCard::builder(
        id,
        "Encircled",
        "After removing casualties, if your opponent lost the same number of units as you or more: \
        Roll a die. On a 5 or 6, eliminate one more unit. This hit cannot be cancelled",
    )
    .fighter_requirement(FighterRequirement::Army)
    .add_resolve_listener(0, |p, game, e| {
        if e.combat.routing_after_casualties {
            return;
        }
        let combat = &e.combat;
        let opponent = combat.opponent(p.index);
        let role = combat.role(p.index);
        let opponent_role = combat.role(opponent);

        let player_losses = e.losses(role);
        let opponent_losses = e.losses(opponent_role);
        if opponent_losses >= player_losses {
            if opponent_losses == combat.fighting_units(game, opponent).len() as u8 {
                p.log(game, "Cannot do damage - all units already die");
                return;
            }

            let roll = game.next_dice_roll().value;
            if roll >= 5 {
                p.log(
                    game,
                    &format!("rolls a {roll} and added a hit that cannot be ignored"),
                );
                e.update_hits(role, true, |h| h.extra_hits += 1);
            } else {
                p.log(game, &format!("rolls a {roll} (no 5 or 6)"));
            }
        } else {
            p.log(game, "Cannot do damage - opponent has fewer losses");
        }
    })
    .add_after_casualties_listener(0, |p, game, e| {
        let role = e.combat.role(p.index);
        let opponent = e.combat.opponent(p.index);
        let opponent_role = e.combat.role(opponent);
        if e.losses_before_routing(opponent_role) < e.losses_before_routing(role) {
            p.log(game, "Cannot do damage - opponent has fewer losses");
        } else if e.combat.fighting_units(game, opponent).is_empty() {
            p.log(game, "Cannot do damage - all units already die");
        } else {
            let roll = game.next_dice_roll().value;
            if roll >= 5 {
                p.log(
                    game,
                    &format!("rolls a {roll} and added a hit that cannot be ignored"),
                );
                e.update_hits(role, true, |h| h.extra_hits += 1);
            } else {
                p.log(game, &format!("rolls a {roll} (no 5 or 6)"));
            }
        }
    })
    .build()
}

pub(crate) fn wedge_formation(id: u8) -> TacticsCard {
    TacticsCard::builder(
        id,
        "Wedge Formation",
        "Receive 1 combat value for each defending Army unit",
    )
    .fighter_requirement(FighterRequirement::Army)
    .role_requirement(CombatRole::Attacker)
    .add_reveal_listener(10, |_player, game, c, s| {
        let v = c.fighting_units(game, c.defender()).len() as i8;
        s.extra_combat_value += v;
        s.roll_log
            .push(format!("Wedge Formation added {v} combat value",));
    })
    .build()
}

pub(crate) fn high_morale(id: u8) -> TacticsCard {
    TacticsCard::builder(id, "High Morale", "Gain 2 combat value.")
        .add_reveal_listener(5, |_player, _game, _c, s| {
            s.extra_combat_value += 2;
            s.roll_log
                .push("High Morale added 2 combat value".to_string());
        })
        .build()
}

pub(crate) fn heavy_resistance(id: u8) -> TacticsCard {
    TacticsCard::builder(
        id,
        "Heavy Resistance",
        "Your opponent loses 1 combat value per attacking unit in this combat round.",
    )
    .target(TacticsCardTarget::Opponent)
    .role_requirement(CombatRole::Defender)
    .add_reveal_listener(3, |player, game, c, s| {
        let v = c.fighting_units(game, player).len() as i8;
        s.extra_combat_value -= v;
        s.roll_log.push(format!(
            "Defiant Stand: -{v} total combat value (1 per attacking unit)"
        ));
    })
    .build()
}

pub(crate) fn high_ground(id: u8) -> TacticsCard {
    TacticsCard::builder(
        id,
        "High Ground",
        "Unless you attack a city: Your opponent can't use dice-symbol abilities this round.",
    )
    .location_requirement(CombatLocation::Land)
    .checker(|player, game, round| {
        let combat = &round.combat;
        combat.role(player) == CombatRole::Defender || combat.defender_city(game).is_none()
    })
    .target(TacticsCardTarget::Opponent)
    .add_reveal_listener(4, |_player, _game, _combat, s| {
        s.roll_log
            .push("High Ground prevents opponent from using dice-symbol abilities".to_string());
        s.deny_combat_abilities = true;
    })
    .build()
}

pub(crate) fn surprise(id: u8) -> TacticsCard {
    TacticsCard::builder(
        id,
        "Surprise",
        "Add 1 to combat value. Draw 1 action card if you eliminate at least 1 enemy unit in this combat round.",
    )
    .add_reveal_listener(9, |_player, _game, _c, s| {
        s.extra_combat_value += 1;
        s.roll_log
            .push("Surprise added 1 to combat value".to_string());
    })
    .add_resolve_listener(1, |p, game, e| {
        if e.hits(e.role(p.index)) > 0 {
            p.log(game, "Draw 1 action card for Surprise tactics");
            gain_action_card_from_pile(game, p);
        }
    })
    .build()
}

pub(crate) fn siege(id: u8) -> TacticsCard {
    TacticsCard::builder(
        id,
        "Siege",
        "Gain 1 to your combat value. \
            Your opponent can't use dice-symbol abilities this round unless they pay 2 food.",
    )
    .fighter_requirement(FighterRequirement::Army)
    .role_requirement(CombatRole::Attacker)
    .location_requirement(CombatLocation::City)
    .add_reveal_listener(8, |_player, _game, _combat, s| {
        s.extra_combat_value += 1;
        s.roll_log.push("Siege added 1 to combat value".to_string());
    })
    .add_payment_request_listener(
        |event| &mut event.combat_round_start_tactics,
        0,
        move |game, player, s| {
            if s.is_active(player.index, id, TacticsCardTarget::Opponent) {
                let p = player.get(game);
                let cost = player.payment_options().resources(p, ResourcePile::food(2));
                if p.can_afford(&cost) {
                    return Some(vec![PaymentRequest::optional(
                        cost,
                        "Pay 2 food to use dice-symbol abilities this round",
                    )]);
                }
                apply_siege(game, s, player.index);
            }
            None
        },
        move |game, s, r| {
            let pile = &s.choice[0];
            if pile.is_empty() {
                apply_siege(game, r, s.player_index);
            } else {
                s.log(game, "Can use dice-symbol abilities this round");
            }
        },
    )
    .build()
}

fn apply_siege(game: &mut Game, r: &mut CombatRoundStart, player: usize) {
    update_combat_strength(
        game,
        player,
        r,
        |_game, _combat, s: &mut CombatStrength, _role| {
            s.roll_log
                .push("Siege prevents opponent from using dice-symbol abilities".to_string());
            s.deny_combat_abilities = true;
        },
    );
}

pub(crate) fn for_the_people(id: u8) -> TacticsCard {
    TacticsCard::builder(id, "For the People", "Add 1 die to your roll.")
        .role_requirement(CombatRole::Defender)
        .location_requirement(CombatLocation::City)
        .add_reveal_listener(2, |_player, _game, _c, s| {
            s.extra_dies += 1;
            s.roll_log
                .push("For The People added 1 extra die".to_string());
        })
        .build()
}

pub(crate) fn improved_defenses(id: u8) -> TacticsCard {
    TacticsCard::builder(id, "Improved Defenses", "Ignore 1 hit.")
        .role_requirement(CombatRole::Defender)
        .location_requirement(CombatLocation::City)
        .add_reveal_listener(6, |_player, _game, _c, s| {
            s.hit_cancels += 1;
            s.roll_log
                .push("Improved Defenses ignored 1 hit.".to_string());
        })
        .build()
}

pub(crate) fn tactical_retreat(id: u8) -> TacticsCard {
    TacticsCard::builder(
        id,
        "Tactical Retreat",
        "The battle ends after all On Reveal effects are resolved. \
        Withdraw your units to an adjacent land space without enemy units or cities. \
        The opponent is considered to have won the battle.",
    )
    .fighter_requirement(FighterRequirement::Army)
    .role_requirement(CombatRole::Defender)
    .checker(|_, game, round| !tactical_retreat_targets(&round.combat, game).is_empty())
    .add_position_request(
        |event| &mut event.combat_round_start_tactics,
        0,
        move |game, p, s| {
            (p.index == s.combat.defender()).then_some(PositionRequest::new(
                tactical_retreat_targets(&s.combat, game),
                1..=1,
                "Select a position to withdraw to",
            ))
        },
        move |game, s, r| {
            r.final_result = Some(CombatResult::AttackerWins);
            let to = s.choice[0];
            s.log(
                game,
                &format!("{} withdraws to {}", game.player_name(s.player_index), to),
            );
            for unit in game
                .player_mut(s.player_index)
                .get_units_mut(r.combat.defender_position())
                .iter()
                .map(|u| u.id)
                .collect_vec()
            {
                set_unit_position(s.player_index, unit, to, game);
            }
        },
    )
    .build()
}

fn tactical_retreat_targets(c: &Combat, game: &Game) -> Vec<Position> {
    let player = game.player(c.defender());
    let moving_army = player
        .get_units(c.defender_position())
        .iter()
        .filter(|u| u.is_army_unit() && !u.is_transported())
        .count();
    let moving_xerxes = player
        .get_units(c.defender_position())
        .iter()
        .any(|u| u.unit_type == UnitType::Leader(Leader::Xerxes));
    c.defender_position()
        .neighbors()
        .into_iter()
        .filter(|&p| {
            let existing_army = player
                .get_units(p)
                .iter()
                .filter(|u| u.is_army_unit() && !u.is_transported())
                .count();
            let limit = if moving_xerxes {
                5
            } else {
                stack_limit(player, p)
            };
            game.map.is_land(p)
                && game.enemy_player(player.index, p).is_none()
                && moving_army + existing_army <= limit
        })
        .collect()
}

pub(crate) fn defensive_formation(id: u8) -> TacticsCard {
    TacticsCard::builder(id, "Defensive Formation", "Roll 1 extra die.")
        .role_requirement(CombatRole::Defender)
        .add_reveal_listener(0, |_player, _game, _c, s| {
            s.extra_dies += 1;
            s.roll_log
                .push("Defensive Formation added 1 extra die.".to_string());
        })
        .build()
}

pub(crate) fn scout(id: u8) -> TacticsCard {
    TacticsCard::builder(
        id,
        "Scout",
        "Ignore the enemy tactics card and take it to your hand.",
    )
    .checker(|player, game, round| {
        opponent_tactics_status(game, player, round) != OpponentTacticsStatus::None
    })
    .add_simple_persistent_event_listener(
        |event| &mut event.combat_round_start_reveal_tactics,
        0,
        move |game, p, s| {
            if s.is_active(p.index, id, TacticsCardTarget::ActivePlayer) {
                update_combat_strength(
                    game,
                    s.combat.opponent(p.index),
                    s,
                    |game, _combat, st, _role| {
                        if let Some(tactics_card) = st.tactics_card.take() {
                            p.log(game, "Ignore the enemy tactics");
                            gain_action_card(game, p, tactics_card, HandCardLocation::DiscardPile);
                        } else {
                            p.log(game, "Cannot use - opponent didn't play a tactics card");
                        }
                    },
                );
            }
        },
    )
    .build()
}

// Non-delegated NPCs cannot answer a platform decision. Keep the ordinary
// combat casualty ordering (pirates first, then stable fighter order), and
// offer only that casualty so the shared request helper resolves it immediately.
// Humans and Loyalty-controlled Barbarians retain their full choice. This also
// runs during replay: no extra response is recorded for an automatic casualty.
fn tactics_casualty_choices(game: &Game, combat: &Combat, player: usize) -> Vec<u32> {
    let mut choices = combat.fighting_units(game, player);
    if !game.player(player).is_human()
        && crate::content::civilizations::celts::delegated_player(game, player) == player
    {
        choices.sort_by_key(|id| !game.player(player).get_unit(*id).pirate);
        choices.truncate(1);
    }
    choices
}

pub(crate) fn martyr(id: u8) -> TacticsCard {
    TacticsCard::builder(
        id,
        "Martyr",
        "Remove 1 unit before the die roll: \
        Your opponent has to remove 1 unit. Ignore the enemy tactics card.",
    )
    .fighter_any_requirement(&[FighterRequirement::Army, FighterRequirement::Ship])
    .add_units_request(
        |event| &mut event.combat_round_start_tactics,
        0,
        move |game, p, s| {
            if !s.is_active(p.index, id, TacticsCardTarget::AllPlayers) {
                return None;
            }
            Some(UnitsRequest::new(
                p.index,
                tactics_casualty_choices(game, &s.combat, p.index),
                1..=1,
                "Select a unit to sacrifice",
            ))
        },
        move |game, s, r| {
            let unit = s.choice[0];
            s.log(
                game,
                &format!(
                    "{} sacrifices {}",
                    game.player_name(s.player_index),
                    a_or_an(
                        &game
                            .player(s.player_index)
                            .get_unit(unit)
                            .unit_type
                            .name(game)
                    )
                ),
            );
            kill_combat_units(game, &mut r.combat, s.player_index, &[unit]);
        },
    )
    .add_simple_persistent_event_listener(
        |event| &mut event.combat_round_start_reveal_tactics,
        0,
        move |game, p, s| {
            if s.is_active(p.index, id, TacticsCardTarget::Opponent) {
                update_combat_strength(game, p.index, s, |game, _combat, st, _role| {
                    p.log(game, "Cannot use tactics card (but it is still discarded)");
                    st.tactics_card = None;
                });
            }
        },
    )
    .build()
}

pub(crate) fn archers(id: u8) -> TacticsCard {
    TacticsCard::builder(
        id,
        "Archers",
        "Roll a die: On a 5 or 6, the opponent loses 1 unit immediately.",
    )
    .fighter_requirement(FighterRequirement::Army)
    .add_units_request(
        |event| &mut event.combat_round_start_tactics,
        0,
        move |game, p, s| {
            if !s.is_active(p.index, id, TacticsCardTarget::Opponent) {
                return None;
            }

            let roll = game.next_dice_roll().value;
            if roll >= 5 {
                p.log(game, &format!("rolls a {roll} and scored a hit"));
            } else {
                p.log(game, &format!("rolls a {roll} and did not score a hit"));
                return None;
            }

            Some(UnitsRequest::new(
                p.index,
                tactics_casualty_choices(game, &s.combat, p.index),
                1..=1,
                "Select a unit to sacrifice for Archers",
            ))
        },
        move |game, s, r| {
            let unit = s.choice[0];
            s.log(
                game,
                &format!(
                    "{} sacrifices {} for Archers",
                    game.player_name(s.player_index),
                    a_or_an(
                        &game
                            .player(s.player_index)
                            .get_unit(unit)
                            .unit_type
                            .name(game)
                    )
                ),
            );
            kill_combat_units(game, &mut r.combat, s.player_index, &[unit]);
        },
    )
    .build()
}

pub(crate) fn flanking(id: u8) -> TacticsCard {
    TacticsCard::builder(id, "Flanking", "Add 1 die to your roll.")
        .role_requirement(CombatRole::Attacker)
        .add_reveal_listener(1, |_player, _game, _c, s| {
            s.extra_dies += 1;
            s.roll_log.push("Flanking added 1 extra die".to_string());
        })
        .build()
}

#[cfg(test)]
mod retreat_tests {
    use super::tactical_retreat_targets;
    use crate::game::{Game, GameContext};
    use crate::game_data::GameData;
    use crate::leader::Leader;
    use crate::unit::{Unit, UnitType};

    #[test]
    fn xerxes_can_retreat_into_a_five_army_stack() {
        let data: GameData = serde_json::from_str(include_str!(
            "../../tests/test_games/tactics_cards/heavy_resistance.json"
        ))
        .unwrap();
        let cache = crate::cache::Cache::new(&data.options);
        let mut game = Game::from_data(data, cache, GameContext::Play);
        let from = crate::position::Position::from_offset("C1");
        let destination = crate::position::Position::from_offset("B1");
        game.players[1].civilization = game.cache.get_civilization("Persia");
        game.players[1].units.clear();
        for id in 0..3 {
            game.players[1]
                .units
                .push(Unit::new(1, from, UnitType::Infantry, id));
        }
        game.players[1]
            .units
            .push(Unit::new(1, from, UnitType::Leader(Leader::Xerxes), 4));
        game.players[1]
            .units
            .push(Unit::new(1, destination, UnitType::Infantry, 5));
        let combat = crate::combat::Combat::new(
            vec![],
            false,
            crate::combat_stats::new_combat_stats(&game, 1, from, 0, &[0], None),
        );
        assert_eq!(tactical_retreat_targets(&combat, &game), vec![destination]);
    }
}
