use crate::action_card::discard_action_card;
use crate::advance::Advance;
use crate::card::{HandCard, HandCardLocation, HandCardType, hand_cards};
use crate::city::City;
use crate::content::incidents::famine::{
    additional_sanitation_damage, famine, kill_incident_units,
};
use crate::content::persistent_events::{
    HandCardsRequest, PaymentRequest, PositionRequest, UnitsRequest,
};
use crate::game::Game;
use crate::incident::{DecreaseMood, Incident, IncidentBaseEffect, MoodModifier};
use crate::log::ActionLogBalance;
use crate::map::{Map, Terrain};
use crate::objective_card::discard_objective_card;
use crate::player::Player;
use crate::player_events::{IncidentInfo, IncidentTarget};
use crate::position::Position;
use crate::resource::ResourceType;
use crate::resource_pile::ResourcePile;
use itertools::Itertools;
use std::ops::RangeInclusive;

pub(crate) fn pandemics_incidents() -> Vec<Incident> {
    vec![pandemics(), black_death(), vermin(), draught(), fire()]
}

fn pandemics() -> Incident {
    Incident::builder(
        49,
        "Pandemics",
        "Every player loses an amount resources, tokens, action or objective cards, \
        or units equal to the half of the number of their cities (rounded down).",
        IncidentBaseEffect::BarbariansMove,
    )
    .with_protection_advance(Advance::Sanitation)
    .add_incident_units_request(
        IncidentTarget::AllPlayers,
        2,
        |game, p, i| {
            p.log(
                game,
                &format!(
                    "Lose a total of {} units, cards, and resources",
                    pandemics_cost(p.get(game))
                ),
            );

            let player = p.get(game);
            Some(UnitsRequest::new(
                p.index,
                player.units.iter().map(|u| u.id).collect_vec(),
                PandemicsContributions::range(game, player, i, 0),
                "Select units to lose (or select a card or resources instead later)",
            ))
        },
        |game, s, i| {
            kill_incident_units(game, s);
            i.player.sacrifice = s.choice.len() as u8;
        },
    )
    .add_incident_hand_card_request(
        IncidentTarget::AllPlayers,
        1,
        |game, p, i| {
            let player = p.get(game);
            Some(HandCardsRequest::new(
                hand_cards(
                    player,
                    &[HandCardType::Action, HandCardType::Objective],
                    game,
                ),
                PandemicsContributions::range(game, player, i, 1),
                "Select cards to lose (or select resources instead later)",
            ))
        },
        |game, s, i| {
            for id in &s.choice {
                match id {
                    HandCard::ActionCard(a) => {
                        discard_action_card(
                            game,
                            s.player_index,
                            *a,
                            &s.origin,
                            HandCardLocation::DiscardPile,
                        );
                    }
                    HandCard::ObjectiveCard(o) => {
                        discard_objective_card(
                            game,
                            s.player_index,
                            *o,
                            &s.origin,
                            HandCardLocation::DiscardPile,
                        );
                    }
                    HandCard::Wonder(_) => panic!("Unexpected card type"),
                }
            }
            i.player.sacrifice += s.choice.len() as u8;
        },
    )
    .add_incident_payment_request(
        IncidentTarget::AllPlayers,
        0,
        |game, p, i| {
            let player = p.get(game);
            let needed = PandemicsContributions::range(game, player, i, 2)
                .min()
                .expect("min not found");

            if needed == 0 {
                return None;
            }

            Some(vec![PaymentRequest::mandatory(
                p.payment_options()
                    .sum(player, needed, &ResourceType::all()),
                "Select resources to lose",
            )])
        },
        |game, s, _| {
            s.log(game, &format!("Lose {}", s.choice[0]));
        },
    )
    .build()
}

struct PandemicsContributions {
    pub max: Vec<u8>,
}

impl PandemicsContributions {
    pub fn new(game: &Game, player: &Player) -> Self {
        let (cards, resources) = if crate::log::uses_pandemics_contributions(game) {
            (
                hand_cards(
                    player,
                    &[HandCardType::Action, HandCardType::Objective],
                    game,
                )
                .len() as u8,
                player
                    .resources
                    .amount()
                    .saturating_sub(player.resources.captives),
            )
        } else {
            (player.action_cards.len() as u8, player.resources.amount())
        };
        Self {
            max: vec![player.units.len() as u8, cards, resources],
        }
    }

    pub fn range(
        game: &Game,
        player: &Player,
        i: &IncidentInfo,
        level: usize,
    ) -> RangeInclusive<u8> {
        PandemicsContributions::new(game, player)
            .range_impl(level, pandemics_cost(player) - i.player.sacrifice)
    }

    fn range_impl(&self, level: usize, needed: u8) -> RangeInclusive<u8> {
        let current_max = self.max[level];
        let remaining: u8 = self
            .max
            .iter()
            .skip(level + 1)
            .copied()
            .fold(0_u8, u8::saturating_add);

        let i = needed.saturating_sub(remaining);
        let min = i.min(current_max);
        let max = needed.min(current_max);

        min..=max
    }
}

fn pandemics_cost(player: &Player) -> u8 {
    (player.cities.len() / 2) as u8
}

fn black_death() -> Incident {
    Incident::builder(
        50,
        "Black Death",
        "Every player with at least 4 units: \
        Lose 1 unit for every 4 units they have (rounded down). \
        If you have Roads, Navigation, or Trade Routes, you lose 1 additional unit. \
        Gain 1 victory point for every unit lost.",
        IncidentBaseEffect::None,
    )
    .add_incident_units_request(
        IncidentTarget::AllPlayers,
        0,
        |game, p, _i| {
            let player = p.get(game);
            let units = player.units.iter().map(|u| u.id).collect_vec();
            if units.len() < 4 {
                return None;
            }

            let mut needed = (units.len() / 4) as u8;
            if additional_sanitation_damage(player) {
                needed += 1;
            }

            Some(UnitsRequest::new(
                p.index,
                units,
                needed..=needed,
                "Select units to lose",
            ))
        },
        |game, s, _| {
            kill_incident_units(game, s);
            let vp = s.choice.len() as f32;
            s.log(game, &format!("Gain {vp} victory points"));
            game.player_mut(s.player_index)
                .gain_event_victory_points(vp, &s.origin);
        },
    )
    .build()
}

fn vermin() -> Incident {
    famine(
        51,
        "Famine: Vermin",
        "Every player with Storage: Pay 1 food (gold not allowed). If you cannot pay, make 1 city Angry.",
        IncidentTarget::AllPlayers,
        IncidentBaseEffect::None,
        |_, _| 1,
        |p| p.can_use_advance(Advance::Storage),
        |_, _| true,
    )
}

fn draught() -> Incident {
    famine(
        52,
        "Famine: Draught",
        "Pay 1 food for every city on or adjacent to Barren Land (up to 3 food, gold not allowed). If you cannot pay the full amount, make 1 of those cities Angry.",
        IncidentTarget::ActivePlayer,
        IncidentBaseEffect::None,
        |p, game| {
            p.cities
                .iter()
                .filter(|c| on_or_adjacent_to_barren(c, game))
                .count()
                .min(3) as u8
        },
        |_| true,
        on_or_adjacent_to_barren,
    )
}

fn on_or_adjacent_to_barren(c: &City, game: &Game) -> bool {
    game.map.get(c.position) == Some(&Terrain::Barren)
        || c.position
            .neighbors()
            .iter()
            .any(|p| game.map.get(*p) == Some(&Terrain::Barren))
}

fn fire() -> Incident {
    Incident::builder(
        53,
        "Fire",
        "Select one of your cities that is placed on a Forest. \
        Decrease the mood in that city, and all cities adjacent that are part of the same forest, \
        regardless of who owns them. If you have no cities on a Forest, lose 1 wood.",
        IncidentBaseEffect::GoldDeposits,
    )
    .add_incident_position_request(
        IncidentTarget::ActivePlayer,
        11,
        |game, p, _i| {
            let player = p.get(game);
            let cities = player
                .cities
                .iter()
                .filter(|c| game.map.get(c.position) == Some(&Terrain::Forest))
                .map(|c| c.position)
                .collect_vec();
            if cities.is_empty() {
                if player.resources.wood > 0 {
                    p.lose_resources(game, ResourcePile::wood(1), ActionLogBalance::Loss);
                    return None;
                }
                p.log(game, "No cities on a Forest and no wood to lose");
                return None;
            }
            let needed = 1..=1;
            Some(PositionRequest::new(
                cities,
                needed,
                "Select a city to set on fire",
            ))
        },
        |_game, s, i| {
            i.selected_position = Some(s.choice[0]);
        },
    )
    .add_decrease_mood(
        IncidentTarget::AllPlayers,
        MoodModifier::Decrease,
        |p, game, i| {
            let b = burning_cities(p, game, i);
            let a = b.len() as u8;
            DecreaseMood::new(b, a)
        },
    )
    .build()
}

fn burning_cities(p: &Player, game: &Game, i: &IncidentInfo) -> Vec<Position> {
    if let Some(pos) = i.selected_position {
        let mut fire = vec![];
        spread_fire(pos, &game.map, &mut fire);
        p.cities
            .iter()
            .filter(|c| fire.contains(&c.position))
            .map(|c| c.position)
            .collect_vec()
    } else {
        vec![]
    }
}

fn spread_fire(p: Position, map: &Map, fire: &mut Vec<Position>) {
    if fire.contains(&p) {
        return;
    }
    if map.get(p) == Some(&Terrain::Forest) {
        fire.push(p);
        for n in p.neighbors() {
            spread_fire(n, map, fire);
        }
    }
}

#[cfg(test)]
pub mod tests {
    use crate::content::incidents::pandemics;
    use crate::game_api;
    use crate::player_events::IncidentInfo;
    use crate::resource_pile::ResourcePile;

    #[test]
    pub fn get_test_range_impl() {
        let c = pandemics::PandemicsContributions { max: vec![7, 2, 3] };
        assert_eq!(c.range_impl(0, 4), 0..=4);
        assert_eq!(c.range_impl(1, 4), 1..=2);
        assert_eq!(c.range_impl(2, 4), 3..=3);

        assert_eq!(c.range_impl(2, 3), 3..=3);
        assert_eq!(c.range_impl(2, 2), 2..=2);
    }

    #[test]
    fn contributions_count_objectives_and_exclude_public_cards_and_captives() {
        let mut game = game_api::init(2, "pandemics-contributions".into(), Default::default());
        let p = &mut game.players[0];
        let pos = p.cities[0].position;
        p.cities.push(crate::city::City::new(0, pos));
        p.action_cards = vec![155]; // Public Great Architect: not discardable via hand_cards.
        p.objective_cards = vec![1, 2];
        p.resources = ResourcePile::captives(3); // Captives are not accepted by ResourceType::all().
        let info = IncidentInfo::new(49, 0, crate::events::EventOrigin::Incident(49));

        // 2 cities -> cost 1; 2 objective cards cover the cost, so units can be skipped
        // and the card prompt offers 1..=1 (no resources/tokens available, captives excluded).
        assert_eq!(
            pandemics::PandemicsContributions::range(&game, &game.players[0], &info, 0),
            0..=1
        );
        assert_eq!(
            pandemics::PandemicsContributions::range(&game, &game.players[0], &info, 1),
            1..=1
        );

        // With 0 objectives, only public Great Architect + captives -> units are mandatory.
        game.players[0].objective_cards.clear();
        assert_eq!(
            pandemics::PandemicsContributions::range(&game, &game.players[0], &info, 0),
            1..=1
        );
        assert_eq!(
            pandemics::PandemicsContributions::range(&game, &game.players[0], &info, 1),
            0..=0
        );

        // Legacy historical replay without boundary preserves pre-fix counts.
        game.historical_actions = true;
        game.pandemics_contributions_from = None;
        assert_eq!(
            pandemics::PandemicsContributions::range(&game, &game.players[0], &info, 0),
            0..=1
        );
        assert_eq!(
            pandemics::PandemicsContributions::range(&game, &game.players[0], &info, 1),
            0..=1
        );
    }
}
