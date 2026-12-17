use crate::ability_initializer::AbilityInitializerSetup;
use crate::advance::Advance;
use crate::civilization::Civilization;
use crate::combat::{Combat, CombatModifier};
use crate::combat_listeners::CombatRoundEnd;
use crate::consts::STACK_LIMIT;
use crate::content::ability::AbilityBuilder;
use crate::content::advances::AdvanceGroup;
use crate::content::custom_actions::CustomActionType;
use crate::content::persistent_events::{PaymentRequest, UnitsRequest};
use crate::game::{Game, GameState};
use crate::leader::{Leader, LeaderInfo};
use crate::leader_ability::LeaderAbility;
use crate::map::Terrain;
use crate::movement::{MoveState, possible_move_destinations};
use crate::player::{Player, can_add_army_unit};
use crate::position::Position;
use crate::resource_pile::ResourcePile;
use crate::special_advance::{SpecialAdvance, SpecialAdvanceInfo, SpecialAdvanceRequirement};
use crate::tactics_card::CombatRole;
use crate::unit::{Unit, UnitType};
use crate::wonder::Wonder;
use itertools::Itertools;

pub(crate) fn china() -> Civilization {
    Civilization::new(
        "China",
        vec![rice(), expansion(), fireworks(), imperial_army()],
        vec![sun_tzu(), qin(), wu()],
        None,
    )
}

fn rice() -> SpecialAdvanceInfo {
    SpecialAdvanceInfo::builder(
        SpecialAdvance::RiceCultivation,
        SpecialAdvanceRequirement::Advance(Advance::Irrigation),
        "Rice Cultivation",
        "When collecting from Grassland spaces outside your city, gain 1 extra food per space containing at least one of your Settlers, up to 2 extra food per Collect action.",
    )
    .add_transient_event_listener(
        |event| &mut event.collect_total,
        2,
        |i, game, collections, p| {
            let city = game.get_any_city(i.city);
            let food = collections
                .iter()
                .filter(|c| rice_cultivation_tile(game, i.info.player, city.position, c.position))
                .count()
                .min(2);
            i.total += ResourcePile::food(food as u8);
            i.info
                .add_log(p, &format!("Added {}", ResourcePile::food(food as u8)));
        },
    )
    .build()
}

// Shared by the collection effect and the viewer's per-tile yield preview.
pub(crate) fn rice_cultivation_tile(
    game: &Game,
    player: usize,
    city: Position,
    tile: Position,
) -> bool {
    tile != city
        && game.map.get(tile) == Some(&Terrain::Fertile)
        && game
            .player(player)
            .units
            .iter()
            .any(|u| u.position == tile && u.is_settler())
}

fn expansion() -> SpecialAdvanceInfo {
    SpecialAdvanceInfo::builder(
        SpecialAdvance::Expansion,
        SpecialAdvanceRequirement::Advance(Advance::Husbandry),
        "Expansion",
        "After a Recruit action in which you recruit at least one Settler, you may immediately move your Settlers that are in your cities without spending another action. Each may move once; Roads can apply.",
    )
    .add_simple_persistent_event_listener(
        |event| &mut event.recruit,
        10,
        |game, player, r| {
            if r.units.settlers == 0 {
                return;
            }

            let p = player.get(game);
            let settlers = movable_settlers(game, p);
            if settlers.is_empty() {
                return;
            }
            let moved_units = p
                .units
                .iter()
                .filter(|u| !is_movable_settler(game, p, u))
                .map(|u| u.id)
                .collect_vec();

            game.state = GameState::Movement(MoveState {
                moved_units,
                movement_actions_left: settlers.len() as u32,
                ..MoveState::default()
            });

            player.log(
                game,
                &format!(
                    "Expansion allows to move the settlers at {}",
                    settlers.iter().map(ToString::to_string).join(", ")
                ),
            );
        },
    )
    .build()
}

fn movable_settlers(game: &Game, player: &Player) -> Vec<Position> {
    player
        .units
        .iter()
        .filter(|u| is_movable_settler(game, player, u))
        .map(|u| u.position)
        .collect_vec()
}

fn is_movable_settler(game: &Game, player: &Player, u: &Unit) -> bool {
    u.is_settler()
        && player.try_get_city(u.position).is_some()
        && !possible_move_destinations(game, player.index, &[u.id], u.position)
            .list
            .is_empty()
}

fn fireworks() -> SpecialAdvanceInfo {
    ignore_hit_ability(
        SpecialAdvanceInfo::builder(
            SpecialAdvance::Fireworks,
            SpecialAdvanceRequirement::Advance(Advance::Metallurgy),
            "Fireworks",
            "In the first round of combat, you may pay 1 ore and 1 wood to ignore the first hit.",
        ),
        ResourcePile::wood(1) + ResourcePile::ore(1),
        91,
        false,
        |c, _r, _game| c.stats.round == 1,
    )
    .build()
}

fn ignore_hit_ability<B: AbilityInitializerSetup>(
    b: B,
    pile: ResourcePile,
    priority: i32,
    once_per_battle: bool,
    filter: impl Fn(&Combat, CombatRole, &Game) -> bool + Send + Sync + 'static + Clone,
) -> B {
    b.add_payment_request_listener(
        |e| &mut e.combat_round_end,
        priority,
        move |game, p, e| {
            let player_index = p.index;
            let player = p.get(game);
            let combat = &e.combat;
            if (once_per_battle
                && combat
                    .modifiers
                    .contains(&CombatModifier::TacticianUsed(player_index)))
                || !filter(combat, combat.role(player_index), game)
            {
                return None;
            }

            let cost = p.payment_options().resources(player, pile.clone());

            // Only ordinary combat-value hits can be canceled. For new battles,
            // test the raw hit before the fighter cap: a 5th hit against four
            // fighters still matters if it is the first of two cancellations.
            let can_cancel = if combat.china_raw_hit_cancellation {
                let hits = if combat.role(player_index).is_attacker() {
                    &e.defender
                } else {
                    &e.attacker
                };
                cancellable_ordinary_hit(hits)
            } else {
                apply_ignore_hit(e, player_index, false)
            };
            if !can_cancel {
                p.log(game, "Won't reduce the hits, no payment made.");
                return None;
            }

            if !player.can_afford(&cost) {
                p.log(game, "Not enough resources, no payment made.");
                return None;
            }

            Some(vec![PaymentRequest::optional(cost, "Ignore 1 hit")])
        },
        move |game, s, e| {
            if !s.choice[0].is_empty() {
                s.log(game, "Ignore the first hit");
                apply_ignore_hit(e, s.player_index, true);
                if once_per_battle {
                    e.combat
                        .modifiers
                        .push(CombatModifier::TacticianUsed(s.player_index));
                }
            }
        },
    )
}

fn cancellable_ordinary_hit(hits: &crate::combat_roll::CombatHits) -> bool {
    hits.opponent_fighters > 0 && hits.combat_value / 5 > hits.opponent_hit_cancels
}

fn apply_ignore_hit(e: &mut CombatRoundEnd, p: usize, do_update: bool) -> bool {
    e.update_hits(e.combat.opponent_role(p), do_update, |h| {
        h.opponent_hit_cancels += 1;
    })
}

fn imperial_army() -> SpecialAdvanceInfo {
    SpecialAdvanceInfo::builder(
        SpecialAdvance::ImperialArmy,
        SpecialAdvanceRequirement::AnyGovernment,
        "Imperial Army",
        "Once per turn, spend 1 action to convert any number of your Settlers into Infantry, and/or your Infantry into Settlers, at their current locations.",
    )
    .add_custom_action(
        CustomActionType::ImperialArmy,
        |c| c.once_per_turn().action().no_resources(),
        use_imperial_army,
        |_game, p| {
            !p.units
                .iter()
                .filter(|u| {
                    // infantry can always be converted - if the settler limit is reached,
                    // the player has to convert a settler to infantry
                    // we're not checking if that settler can be converted here, but later
                    (u.is_settler() && can_add_army_unit(p, u.position)) || u.is_infantry()
                })
                .map(|u| u.id)
                .collect_vec()
                .is_empty()
        },
    )
    .build()
}

fn use_imperial_army(b: AbilityBuilder) -> AbilityBuilder {
    b.add_units_request(
        |event| &mut event.custom_action,
        0,
        |game, p, _| {
            let player_index = p.index;
            let choices = convertible_units(game.player(player_index));
            let max = choices.len() as u8;
            Some(UnitsRequest::new(
                player_index,
                choices,
                1..=max,
                "Select units to convert",
            ))
        },
        |game, s, _| {
            let p = game.player_mut(s.player_index);
            let mut names = vec![];
            for id in &s.choice {
                let unit = p.get_unit_mut(*id);
                names.push(format!(
                    "{} at {}",
                    unit.unit_type.non_leader_name(),
                    unit.position
                ));
                if unit.is_settler() {
                    unit.unit_type = UnitType::Infantry;
                } else {
                    unit.unit_type = UnitType::Settler;
                }
            }

            s.log(game, &format!("Convert {}", names.join(", ")));
        },
    )
}

fn convertible_units(p: &Player) -> Vec<u32> {
    p.units
        .iter()
        .filter(|u| u.is_settler() || u.is_infantry())
        .map(|u| u.id)
        .collect_vec()
}

pub(crate) fn validate_imperial_army(units: &[u32], p: &Player) -> Result<(), String> {
    let settler_to_infantry = units
        .iter()
        .filter(|&&u| p.get_unit(u).is_settler())
        .collect_vec();
    let infantry_to_settler = units
        .iter()
        .filter(|&&u| p.get_unit(u).is_infantry())
        .collect_vec();

    let net_to_settler = infantry_to_settler.len() as i8 - settler_to_infantry.len() as i8;
    if (p.available_units().settlers as i8) < net_to_settler {
        return Err(format!(
            "Cannot convert {} infantry to settlers, only {} available",
            net_to_settler,
            p.available_units().settlers
        ));
    }

    let net_to_infantry = settler_to_infantry.len() as i8 - infantry_to_settler.len() as i8;
    if (p.available_units().infantry as i8) < net_to_infantry {
        return Err(format!(
            "Cannot convert {} settlers to infantry, only {} available",
            net_to_infantry,
            p.available_units().infantry
        ));
    }

    for pos in settler_to_infantry.iter().map(|&u| p.get_unit(*u).position) {
        let army_size = p
            .get_units(pos)
            .iter()
            .filter(|u| {
                (u.is_army_unit() && !infantry_to_settler.contains(&&u.id))
                    || settler_to_infantry.contains(&&u.id)
            })
            .count();
        if army_size > STACK_LIMIT {
            return Err(format!(
                "Cannot convert settlers at {pos} to infantry, stack limit exceeded"
            ));
        }
    }
    Ok(())
}

fn sun_tzu() -> LeaderInfo {
    LeaderInfo::new(
        Leader::SunTzu,
        "Sun Tzu",
        LeaderAbility::advance_gain_custom_action(
            "The Art of War",
            CustomActionType::ArtOfWar,
            AdvanceGroup::Warfare,
        ),
        LeaderAbility::builder(
            "Fast War",
            "Sun Tzu survives a land battle against army units and wins after the first round: \
            Gain 1 mood token and 1 culture token.",
        )
        .add_simple_persistent_event_listener(
            |event| &mut event.combat_end,
            23,
            |game, p, s| {
                let player_index = p.index;
                let c = s.player(player_index);
                if s.is_winner(player_index)
                    && s.round == 1
                    && s.opponent(player_index).fighters(s.battleground).amount() > 0
                    && s.battleground.is_land()
                    && c.survived_leader()
                {
                    p.gain_resources(
                        game,
                        ResourcePile::mood_tokens(1) + ResourcePile::culture_tokens(1),
                    );
                }
            },
        )
        .build(),
    )
}

fn qin() -> LeaderInfo {
    LeaderInfo::new(
        Leader::Qin,
        "Qin Shi Huang",
        LeaderAbility::wonder_expert(Wonder::GreatWall),
        ignore_hit_ability(
            LeaderAbility::builder(
                "Tactician",
                "Land battle with leader: Once per battle, you may pay 2 culture tokens to ignore a hit.",
            ),
            ResourcePile::culture_tokens(2),
            92,
            true,
            Combat::has_leader,
        )
        .build(),
    )
}

fn wu() -> LeaderInfo {
    LeaderInfo::new(
        Leader::Wu,
        "Wu Zetian",
        LeaderAbility::advance_gain_custom_action(
            "Agriculture Economist",
            CustomActionType::AgricultureEconomist,
            AdvanceGroup::Agriculture,
        ),
        LeaderAbility::builder(
            "Brilliant Conqueror",
            "Land battle with leader: \
            If you have at least as many units as the opponent: Gain +2 combat value.",
        )
        .add_combat_strength_listener(105, |game, c, s, r| {
            let p = c.player(r);
            if c.is_land_battle_with_leader(r, game)
                && c.fighting_units(game, p).len() >= c.fighting_units(game, c.opponent(p)).len()
            {
                s.extra_combat_value += 2;
                s.roll_log
                    .push("Wu Zetian adds +2 combat value".to_string());
            }
        })
        .build(),
    )
}

#[cfg(test)]
mod cancellation_eligibility_tests {
    use super::*;
    use crate::combat_roll::CombatHits;

    #[test]
    fn ignores_fighter_cap_but_not_existing_cancels_or_uncancellable_extra_hits() {
        let mut h = CombatHits::new(None, 0, 4, 28);
        assert_eq!(h.hits(), 4);
        assert!(cancellable_ordinary_hit(&h));
        h.opponent_hit_cancels = 1;
        assert_eq!(h.hits(), 4);
        assert!(cancellable_ordinary_hit(&h));
        h.opponent_hit_cancels = 2;
        assert_eq!(h.hits(), 3);
        assert!(cancellable_ordinary_hit(&h));
        h.opponent_hit_cancels = 5;
        h.extra_hits = 1;
        assert_eq!(h.hits(), 1);
        assert!(!cancellable_ordinary_hit(&h));
        h.opponent_fighters = 0;
        h.opponent_hit_cancels = 0;
        assert!(!cancellable_ordinary_hit(&h));
    }
}
