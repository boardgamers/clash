use crate::ability_initializer::AbilityInitializerSetup;
use crate::action_card::{ActionCard, ActionCardInfo, on_play_action_card};
use crate::barbarians::get_barbarians_player;
use crate::content::ability::Ability;
use crate::content::custom_actions::is_base_or_modifier;
use crate::content::effects::{CulturalTakeoverEffect, PermanentEffect};
use crate::content::persistent_events::{SelectedStructure, UnitTypeRequest};
use crate::content::tactics_cards::TacticsCardFactory;
use crate::cultural_influence::{
    InfluenceCultureAttemptInfo, available_influence_actions, influence_culture_boost_cost,
};
use crate::game::Game;
use crate::player::{Player, gain_unit, remove_unit};
use crate::playing_actions::PlayingActionType;
use crate::structure::Structure;
use crate::unit::UnitType;
use crate::utils::remove_and_map_element_by;
use itertools::Itertools;

pub(crate) fn cultural_takeover(id: u8, tactics_card: TacticsCardFactory) -> ActionCard {
    ActionCard::builder(
        id,
        "Cultural Takeover",
        "Your next cultural influence attempt this turn may target a size-1 barbarian city. \
        Pay the usual influence action cost. On success, take control of the city. \
        If it contains barbarian units, replace 1 with your own Settler or Infantry and remove the rest. \
        Choose influence next, or end your turn to forfeit this card's effect.",
        |c| c.free_action().no_resources(),
        |game, p, _| pending_takeover(game, p.index).is_none()
            && any_barbarian_city_can_be_influenced(game, p),
    )
    .add_unit_type_request(
        |event| &mut event.play_action_card,
        1,
        |game, player, a| {
            if let Some(position) = a.selected_position {
                //set in use_cultural_takeover

                let barbarians = get_barbarians_player(game);
                let b = barbarians.index;
                let units = barbarians
                    .get_units(position)
                    .iter()
                    .map(|u| u.id)
                    .collect_vec();
                let len = units.len();
                for id in units {
                    remove_unit(b, id, game);
                }
                if len > 0 {
                    let p = player.get_mut(game);
                    let u = p.available_units();
                    let mut t = vec![];
                    if u.settlers > 0 {
                        t.push(UnitType::Settler);
                    }
                    if u.infantry > 0 {
                        t.push(UnitType::Infantry);
                    }
                    return Some(UnitTypeRequest::new(
                        t,
                        player.index,
                        &format!("Select unit to gain at {position}"),
                    ));
                }
            }
            None
        },
        |game, s, a| {
            gain_unit(
                game,
                &s.player(),
                a.selected_position.expect("unit position"),
                s.choice,
            );
        },
    )
    .add_simple_persistent_event_listener(
        |event| &mut event.play_action_card,
        0,
        |game, p, a| {
            if a.selected_position.is_none() {
                // skip this the second time where we only select a unit type to add
                if pending_takeover(game, p.index).is_none() {
                    game.permanent_effects.push(PermanentEffect::CulturalTakeoverPending(
                        CulturalTakeoverEffect {
                            player: p.index,
                            card: a.id,
                            age: game.age,
                            round: game.round,
                            action: card_declaration_index(game, p.index, a.id)
                                .unwrap_or(game.log_index.saturating_sub(1)),
                        },
                    ));
                }
                p.log(game, "You may influence Barbarian cities of size 1.");
            }
        },
    )
    .tactics_card(tactics_card)
    .build()
}

fn any_barbarian_city_can_be_influenced(game: &Game, p: &Player) -> bool {
    let influence = available_influence_actions(game, p.index);
    if influence.is_empty() {
        return false;
    }
    get_barbarians_player(game).cities.iter().any(|c| {
        c.size() == 1
            && influence.iter().any(|i| {
                influence_culture_boost_cost(
                    game,
                    p.index,
                    &SelectedStructure::new(c.position, Structure::CityCenter),
                    i,
                    true,
                    true,
                    c.player_index,
                )
                .is_ok()
            })
    })
}

pub(crate) fn use_cultural_takeover() -> Ability {
    Ability::builder("cultural_takeover", "-")
        .add_transient_event_listener(
            |event| &mut event.is_playing_action_available,
            3,
            |available, game, t, p| {
                if pending_takeover(game, p.index).is_some()
                    && *t != PlayingActionType::EndTurn
                    && !is_base_or_modifier(
                        t,
                        p.get(game),
                        &PlayingActionType::InfluenceCultureAttempt,
                    )
                {
                    *available =
                        Err("Cultural Takeover: Choose influence next, or end your turn to forfeit the effect.".to_string());
                }
            },
        )
        .add_transient_event_listener(
            |event| &mut event.on_influence_culture_attempt,
            5,
            |c, _, game, _| {
                if let Ok(i) = c
                    && i.target_unit.is_none()
                    && matches!(i.structure, Structure::CityCenter)
                    && !(is_barbarian_takeover(game, i)
                        || i.barbarian_takeover
                        || crate::content::civilizations::celts::can_mark_city(
                            game,
                            i.info.player,
                            i.position,
                        ))
                {
                    *c = Err("City center can't be influenced".to_string());
                }
            },
        )
        .add_transient_event_listener(
            |event| &mut event.on_influence_culture_resolve,
            1,
            |game, outcome, (), _| {
                let pending = pending_takeover(game, outcome.player).cloned();
                let card = pending.and_then(|pending| {
                    remove_and_map_element_by(&mut game.permanent_effects, |effect| match effect {
                        PermanentEffect::CulturalTakeoverPending(e) if *e == pending => {
                            Some(e.card)
                        }
                        _ => None,
                    })
                });
                if let Some(card) = card
                    && outcome.success
                    && outcome.barbarian_takeover
                {
                    let mut info = ActionCardInfo::new(card, None, None);
                    info.selected_position = Some(outcome.position);
                    on_play_action_card(game, outcome.player, info);
                }
            },
        )
        .build()
}

pub(crate) fn is_barbarian_takeover(game: &Game, c: &InfluenceCultureAttemptInfo) -> bool {
    if c.target_unit.is_some() || !matches!(c.structure, Structure::CityCenter) {
        return false;
    }
    let city = game.get_any_city(c.position);
    // Public inspection snapshots may omit the NPC seat entirely.
    game.players
        .iter()
        .any(|p| p.index == city.player_index && p.civilization.is_barbarian())
        && city.size() == 1
        && pending_takeover(game, c.info.player).is_some()
}

pub(crate) fn pending_takeover(game: &Game, player: usize) -> Option<&CulturalTakeoverEffect> {
    game.permanent_effects
        .iter()
        .find_map(|effect| match effect {
            PermanentEffect::CulturalTakeoverPending(e)
                if e.player == player
                    && e.player == game.current_player_index
                    && e.age == game.age
                    && e.round == game.round =>
            {
                Some(e)
            }
            _ => None,
        })
}

fn card_declaration_index(game: &Game, player: usize, card: u8) -> Option<usize> {
    let turn = game.log.last()?.rounds.last()?.turns.last()?;
    if turn.turn_type != crate::log::TurnType::Player(player) {
        return None;
    }
    turn.actions[..game.log_index.min(turn.actions.len())]
        .iter()
        .rposition(|entry| {
            entry.player == player
                && entry.action
                    == crate::action::Action::Playing(
                        crate::playing_actions::PlayingAction::ActionCard(card),
                    )
        })
}
