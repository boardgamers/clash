use crate::ability_initializer::{AbilityInitializerSetup, SelectedMultiChoice};
use crate::action_card::{ActionCard, ActionCardBuilder, CivilCardTarget, discard_action_card};
use crate::advance::{Advance, find_non_government_special_advance, gain_advance_without_payment};
use crate::card::{HandCard, HandCardLocation, log_card_transfer};
use crate::content::ability::Ability;
use crate::content::action_cards::inspiration;
use crate::content::advances::theocracy::cities_that_can_add_units;
use crate::content::persistent_events::{
    AdvanceRequest, HandCardsRequest, PaymentRequest, PlayerRequest, PositionRequest,
};
use crate::content::tactics_cards::{
    TacticsCardFactory, archers, defensive_formation, flanking, high_ground, high_morale, surprise,
    wedge_formation,
};
use crate::game::Game;
use crate::objective_card::{
    discard_objective_card, draw_objective_card_from_pile, draw_objective_card_from_pile_excluding,
    gain_objective_card,
};
use crate::player::{Player, gain_unit};
use crate::resource_pile::ResourcePile;
use crate::special_advance::SpecialAdvance;
use crate::unit::UnitType;
use crate::utils::Shuffle;
use inspiration::possible_inspiration_advances;
use itertools::Itertools;
use std::vec;

pub(crate) fn synergies_action_cards() -> Vec<ActionCard> {
    vec![
        new_plans(31, flanking),
        new_plans(32, high_morale),
        synergies(33, defensive_formation),
        synergies(34, archers),
        teach_us(35, defensive_formation),
        teach_us(36, archers),
        militia(37, wedge_formation),
        militia(38, high_morale),
        tech_trade(39, surprise),
        tech_trade(40, high_ground),
        new_ideas(41, high_morale),
        new_ideas(42, flanking),
    ]
}

fn new_plans(id: u8, tactics_card: TacticsCardFactory) -> ActionCard {
    ActionCard::builder(
        id,
        "New Plans",
        "Draw 2 objective cards. \
        You may return an objective card from your hand to keep 1 of them. \
        Reshuffle the returned and not taken cards into the deck.",
        |c| c.action().culture_tokens(1),
        move |_game, p, _| !p.objective_cards.is_empty(),
    )
    .add_hand_card_request(
        |e| &mut e.play_action_card,
        0,
        |game, p, _| {
            let card1 = draw_objective_card_from_pile(game, p);
            let exclude: Vec<u8> = card1.into_iter().collect();
            let card2 = draw_objective_card_from_pile_excluding(game, p, &exclude);
            let cards = vec![card1, card2]
                .into_iter()
                .flatten()
                .chain(p.get(game).objective_cards.clone())
                .map(HandCard::ObjectiveCard)
                .collect_vec();

            let needed = 0..=cards.len() as u8;
            Some(HandCardsRequest::new(
                cards,
                needed,
                "Select objective cards to keep and return",
            ))
        },
        |game, s, _i| {
            for c in &s.choices {
                let id = objective_card_id(c);
                let hand_card = game
                    .player(s.player_index)
                    .objective_cards
                    .contains(&objective_card_id(c));
                for a in new_card_actions(s, c, hand_card) {
                    match a {
                        NewPlanAction::Gain => gain_objective_card(game, s.player_index, id),
                        NewPlanAction::DiscardToDrawPile => {
                            discard_objective_card(
                                game,
                                s.player_index,
                                id,
                                &s.origin,
                                HandCardLocation::DrawPile,
                            );
                            game.objective_cards_left.push(id);
                            game.objective_cards_left.shuffle(&mut game.rng);
                        }
                        NewPlanAction::BackToDrawPile => {
                            log_card_transfer(
                                game,
                                &HandCard::ObjectiveCard(id),
                                HandCardLocation::DrawPilePeeked(s.player_index),
                                HandCardLocation::DrawPile,
                                &s.origin,
                            );
                            game.objective_cards_left.push(id);
                            game.objective_cards_left.shuffle(&mut game.rng);
                        }
                    }
                }
            }
        },
    )
    .tactics_card(tactics_card)
    .build()
}

enum NewPlanAction {
    DiscardToDrawPile,
    BackToDrawPile,
    Gain,
}

fn new_card_actions(
    s: &SelectedMultiChoice<Vec<HandCard>>,
    c: &HandCard,
    hand_card: bool,
) -> Vec<NewPlanAction> {
    if hand_card {
        // Return the selected hand card privately to the draw pile.
        if s.choice.contains(c) {
            vec![NewPlanAction::DiscardToDrawPile]
        } else {
            vec![]
        }
    } else {
        // Return unchosen offers privately to the draw pile.
        if s.choice.contains(c) {
            vec![NewPlanAction::Gain]
        } else {
            vec![NewPlanAction::BackToDrawPile]
        }
    }
}

fn objective_card_id(card: &HandCard) -> u8 {
    let HandCard::ObjectiveCard(id) = card else {
        panic!("not an objective card");
    };
    *id
}

pub(crate) fn validate_new_plans(cards: &[HandCard], game: &Game) -> Result<(), String> {
    match cards.len() {
        0 => Ok(()),
        2 => {
            let ids = &game
                .player(game.current_event().player.index)
                .objective_cards;
            if cards
                .iter()
                .filter(|c| {
                    if let HandCard::ObjectiveCard(id) = c {
                        ids.contains(id)
                    } else {
                        false
                    }
                })
                .count()
                == 1
            {
                Ok(())
            } else {
                Err("must select 1 card from your hand".to_string())
            }
        }
        _ => Err("must select 0 or 2 cards".to_string()),
    }
}

fn synergies(id: u8, tactics_card: TacticsCardFactory) -> ActionCard {
    let mut b = ActionCard::builder(
        id,
        "Synergies",
        "Gain 2 advances from the same category without changing the Game Event counter. \
        Pay the price as usual.",
        |c| c.action().no_resources(),
        move |game, p, _| !categories_with_2_affordable_advances(p, game).is_empty(),
    )
    .tactics_card(tactics_card)
    .add_advance_request(
        |e| &mut e.play_action_card,
        3,
        |game, p, i| {
            Some(AdvanceRequest::new(affordable_first_advances(
                p.get(game),
                game,
                i.synergy_ship_construction == Some(true),
            )))
        },
        |game, s, i| {
            let advance = &s.choice;
            s.log(
                game,
                &format!("Selected {} as first advance", advance.name(game)),
            );
            i.selected_advance = Some(*advance);
        },
    );
    b = pay_for_advance(b, 2);
    b = b.add_advance_request(
        |e| &mut e.play_action_card,
        1,
        |game, p, i| {
            let first = i.selected_advance.expect("advance not found");
            Some(AdvanceRequest::new(
                game.cache
                    .get_advance_groups()
                    .iter()
                    .find(|g| g.advances.iter().any(|a| a.advance == first))
                    .expect("Advance group not found")
                    .advances
                    .iter()
                    .filter(|a| p.get(game).can_advance(a.advance, game))
                    .map(|a| a.advance)
                    .collect_vec(),
            ))
        },
        |game, s, i| {
            let advance = &s.choice;
            s.log(
                game,
                &format!("Selected {} as second advance", advance.name(game)),
            );
            i.selected_advance = Some(*advance);
        },
    );
    b = pay_for_advance(b, 0);

    b.build()
}

fn pay_for_advance(b: ActionCardBuilder, priority: i32) -> ActionCardBuilder {
    b.add_payment_request_listener(
        |e| &mut e.play_action_card,
        priority,
        |game, player, i| {
            let p = player.get(game);
            let advance = i.selected_advance.expect("advance not found");
            let cost = p.advance_cost(advance, game, game.execute_cost_trigger());
            if cost.cost.is_free() {
                let payment = ResourcePile::empty();
                cost.pay(game, &payment);
                gain_advance_without_payment(game, advance, player, payment, false);
                return None;
            }
            Some(vec![PaymentRequest::mandatory(
                cost.cost,
                &format!("Pay for {}", advance.name(game)),
            )])
        },
        |game, s, i| {
            let advance = i.selected_advance.expect("advance not found");
            gain_advance_without_payment(game, advance, &s.player(), s.choice[0].clone(), false);
        },
    )
}

pub(crate) fn uses_ship_construction_eligibility(game: &Game) -> bool {
    // Live queries include a newly branched replay's next action, even when
    // its boundary is cursor + 1. Only recorded actions honor the old gate.
    !game.historical_actions
        || game
            .synergy_ship_construction_from
            .is_some_and(|from| crate::game_api::log_length(game) >= from)
}

pub(super) fn categories_with_2_affordable_advances(p: &Player, game: &Game) -> Vec<Advance> {
    affordable_first_advances(p, game, uses_ship_construction_eligibility(game))
}

fn affordable_first_advances(p: &Player, game: &Game, ship_construction: bool) -> Vec<Advance> {
    game.cache
        .get_advance_groups()
        .iter()
        .flat_map(|g| {
            let vec = g
                .advances
                .iter()
                .filter(|a| !p.has_advance(a.advance))
                .collect_vec();
            if vec.len() < 2 {
                return vec![];
            }
            vec.iter()
                .permutations(2)
                .filter(|pair| {
                    let a = pair[0];
                    let b = pair[1];
                    let mut cost = p
                        .advance_cost(a.advance, game, game.execute_cost_trigger())
                        .cost;
                    if !(ship_construction
                        && b.advance == Advance::Navigation
                        && find_non_government_special_advance(a.advance, p)
                            == Some(SpecialAdvance::ShipConstruction))
                    {
                        cost.default += p
                            .advance_cost(b.advance, game, game.execute_cost_trigger())
                            .cost
                            .default;
                    }
                    p.can_afford(&cost)
                        && p.can_advance_free(a.advance, game)
                        // don't check requirements for second advance,
                        // because it can only be to have the leading advance of the group
                        // which is already checked
                        && !p.has_advance(b.advance)
                })
                .map(|pair| pair[0].advance)
                .collect_vec()
        })
        .collect()
}

fn teach_us(id: u8, tactics_card: TacticsCardFactory) -> ActionCard {
    ActionCard::builder(
        id,
        "Teach Us",
        "If you just captured a city: Gain 1 advance from the loser for free \
         without changing the Game Event counter.",
        |c| c.free_action().no_resources(),
        // is played by "use_teach_us"
        |_game, _player, _a| false,
    )
    .tactics_card(tactics_card)
    .build()
}

pub(crate) fn use_teach_us() -> Ability {
    // this action card is special - it's played directly after a battle - like objective cards
    Ability::builder(
        "Teach us",
        "If you just captured a city: Gain 1 advance from the loser for free \
             without changing the Game Event counter.",
    )
    .add_hand_card_request(
        |e| &mut e.combat_end,
        91,
        |game, p, s| {
            let player = p.index;
            s.selected_card = None;
            if s.is_winner(player)
                && s.battleground.is_city()
                && !teachable_advances(s.opponent_player(player, game), game.player(player), game)
                    .is_empty()
            {
                let p = game.player(player);
                let cards = p
                    .action_cards
                    .iter()
                    .filter(|a| game.cache.get_action_card(**a).civil_card.name == "Teach Us")
                    .map(|a| HandCard::ActionCard(*a))
                    .collect_vec();
                return Some(HandCardsRequest::new(cards, 0..=1, "Select Teach Us card"));
            }
            None
        },
        |game, s, e| {
            if s.choice.is_empty() {
                return;
            }
            let HandCard::ActionCard(id) = s.choice[0] else {
                panic!("Teach Us card not found");
            };
            discard_action_card(
                game,
                s.player_index,
                id,
                &s.origin,
                HandCardLocation::PlayToDiscard,
            );
            e.selected_card = Some(id);
        },
    )
    .add_advance_request(
        |e| &mut e.combat_end,
        90,
        |game, player, e| {
            e.selected_card.map(|_| {
                AdvanceRequest::new(teachable_advances(
                    e.opponent_player(player.index, game),
                    player.get(game),
                    game,
                ))
            })
        },
        |game, s, _| {
            gain_advance_without_payment(game, s.choice, &s.player(), ResourcePile::empty(), false);
        },
    )
    .build()
}

pub(crate) fn teachable_advances(teacher: &Player, student: &Player, game: &Game) -> Vec<Advance> {
    teacher
        .advances
        .iter()
        .filter(|a| student.can_advance_free(*a, game))
        .collect()
}

fn militia(id: u8, tactics_card: TacticsCardFactory) -> ActionCard {
    ActionCard::builder(
        id,
        "Militia",
        "Gain 1 infantry in one of your cities.",
        |c| c.free_action().culture_tokens(1),
        |_game, player, _a| {
            player.available_units().infantry > 0 && !cities_that_can_add_units(player).is_empty()
        },
    )
    .tactics_card(tactics_card)
    .add_position_request(
        |e| &mut e.play_action_card,
        0,
        |game, p, _| {
            let player = p.get(game);
            let cities = cities_that_can_add_units(player);
            Some(PositionRequest::new(
                cities,
                1..=1,
                "Select city to add infantry",
            ))
        },
        |game, s, _| {
            gain_unit(game, &s.player(), s.choice[0], UnitType::Infantry);
        },
    )
    .build()
}

fn tech_trade(id: u8, tactics_card: TacticsCardFactory) -> ActionCard {
    ActionCard::builder(
        id,
        "Technology Trade",
        "Gain 1 advance for free (without changing the Game Event counter) \
                that a player owns who has a unit or city within range 2 of your units or cities. \
                Then that player gains 1 advance from you for free the same way.",
        |c| c.free_action().no_resources(),
        |game, player, _a| !possible_inspiration_advances(game, player).is_empty(),
    )
    .tactics_card(tactics_card)
    .target(CivilCardTarget::AllPlayers)
    .add_target_player_request(
        1,
        |game, p, a| {
            if a.active_player != Some(p.index) {
                // only active player can select the target player
                return None;
            }
            let player = p.get(game);
            let choices = inspiration::players_in_range2(game, player)
                .into_iter()
                .map(|index| game.player(index))
                .filter(|teacher| !teachable_advances(teacher, player, game).is_empty())
                .map(|p| p.index)
                .collect();
            Some(PlayerRequest::new(
                choices,
                "Select player to trade advances with",
            ))
        },
        |game, s, a| {
            let p = s.choice;
            s.log(
                game,
                &format!("Selected {} as trade partner", game.player_name(p)),
            );
            a.selected_player = Some(p);
        },
    )
    .add_advance_request(
        |e| &mut e.play_action_card,
        0,
        |game, p, a| {
            let player_index = p.index;
            if a.active_player == Some(player_index) || a.selected_player == Some(player_index) {
                let trade_partner = if a.active_player == Some(player_index) {
                    a.selected_player
                } else {
                    a.active_player
                }
                .expect("target player not found");
                return Some(AdvanceRequest::new(teachable_advances(
                    game.player(trade_partner),
                    game.player(player_index),
                    game,
                )));
            }
            None
        },
        |game, s, _| {
            gain_advance_without_payment(game, s.choice, &s.player(), ResourcePile::empty(), false);
        },
    )
    .build()
}

fn new_ideas(id: u8, tactics_card: TacticsCardFactory) -> ActionCard {
    let b = ActionCard::builder(
        id,
        "New Ideas",
        "Gain 1 advance for the regular price (without changing the Game Event counter), \
        then gain 2 ideas.",
        |c| c.action().no_resources(),
        |game, player, _a| !advances_that_can_be_gained(player, game).is_empty(),
    )
    .tactics_card(tactics_card)
    .add_advance_request(
        |e| &mut e.play_action_card,
        2,
        |game, p, _| {
            let player = p.get(game);
            Some(AdvanceRequest::new(advances_that_can_be_gained(
                player, game,
            )))
        },
        |game, s, i| {
            let advance = &s.choice;
            s.log(
                game,
                &format!("Selected {} as advance for New Ideas.", advance.name(game)),
            );
            i.selected_advance = Some(*advance);
        },
    );
    pay_for_advance(b, 1)
        .add_simple_persistent_event_listener(
            |e| &mut e.play_action_card,
            0,
            |game, p, _| {
                p.gain_resources(game, ResourcePile::ideas(2));
            },
        )
        .build()
}

pub(super) fn advances_that_can_be_gained(player: &Player, game: &Game) -> Vec<Advance> {
    game.cache
        .get_advances()
        .values()
        .filter(|a| player.can_advance(a.advance, game))
        .map(|a| a.advance)
        .collect()
}

#[cfg(test)]
mod ship_construction_tests {
    use super::*;
    use crate::{
        action::{Action, try_execute_action},
        cache::Cache,
        content::persistent_events::{EventResponse, PersistentEventType},
        game::GameContext,
        game_data::GameData,
        game_setup::{GameSetupBuilder, setup_game},
        playing_actions::PlayingAction,
        replay::replay,
    };

    fn load(value: serde_json::Value) -> Game {
        let data: GameData = serde_json::from_value(value).unwrap();
        let cache = Cache::new(&data.options);
        Game::from_data(data, cache, GameContext::Play)
    }

    fn save(game: &Game) -> serde_json::Value {
        serde_json::to_value(game.cloned_data()).unwrap()
    }

    fn fixture(civilization: &str, resources: u8, advances: &[&str]) -> Game {
        let mut data: serde_json::Value = serde_json::from_str(include_str!(
            "../../../tests/test_games/action_cards/synergies.json"
        ))
        .unwrap();
        data["players"][0]["civilization"] = civilization.into();
        data["players"][0]["resources"] = serde_json::json!({"food": resources});
        data["players"][0]["advances"] = serde_json::json!(advances);
        data["players"][0]["action_cards"] = serde_json::json!([33]);
        data["synergy_ship_construction_from"] = serde_json::json!(0);
        load(data)
    }

    fn play_card(game: Game) -> Result<Game, String> {
        try_execute_action(game, Action::Playing(PlayingAction::ActionCard(33)), 0)
    }

    #[test]
    fn fishing_navigation_costs_only_first_advance_and_keeps_counter() {
        let game = fixture("Vikings", 2, &["Farming", "Mining"]);
        let before = save(&game);
        let before_rng = game.rng.seed;
        for _ in 0..3 {
            assert_eq!(
                categories_with_2_affordable_advances(game.player(0), &game),
                vec![Advance::Fishing]
            );
            assert_eq!(
                crate::content::action_cards::research_choices(&game, game.player(0), "Synergies"),
                vec![Advance::Fishing]
            );
        }
        assert_eq!(save(&game), before);
        assert_eq!(game.rng.seed, before_rng);
        let tokens = game.player(0).incident_tokens;
        let actions = game.actions_left;
        let mut game = play_card(game).unwrap();
        assert_eq!(game.actions_left, actions - 1);
        // Fishing is a singleton here and is selected automatically.
        assert_eq!(
            game.current_event()
                .player
                .handler
                .as_ref()
                .unwrap()
                .request,
            crate::content::persistent_events::PersistentEventRequest::Payment(vec![
                PaymentRequest::mandatory(
                    game.player(0)
                        .advance_cost(Advance::Fishing, &game, game.execute_cost_trigger())
                        .cost,
                    "Pay for Fishing"
                )
            ])
        );
        game = try_execute_action(
            game,
            Action::Response(EventResponse::Payment(vec![ResourcePile::food(2)])),
            0,
        )
        .unwrap();
        assert!(game.player(0).has_advance(Advance::Fishing));
        assert!(game.player(0).has_advance(Advance::Navigation));
        assert_eq!(game.player(0).resources.food, 0);
        assert_eq!(game.player(0).incident_tokens, tokens);
        assert_eq!(game.actions_left, actions - 1);
        assert!(
            game.events
                .iter()
                .all(|e| !matches!(e.event_type, PersistentEventType::ActionCard(_)))
        );
    }

    #[test]
    fn eligibility_is_only_ordered_ship_construction_then_navigation() {
        for (civ, resources, advances, expected) in [
            ("Vikings", 1, vec!["Farming", "Mining"], false),
            ("Rome", 2, vec!["Farming", "Mining"], false),
            ("Vikings", 2, vec!["Farming", "Mining", "Fishing"], false),
        ] {
            let game = fixture(civ, resources, &advances);
            assert_eq!(
                categories_with_2_affordable_advances(game.player(0), &game)
                    .contains(&Advance::Fishing),
                expected
            );
            if expected == false && advances.len() == 2 {
                assert!(play_card(game).is_err());
            }
        }
        let game = fixture("Vikings", 2, &["Farming", "Mining", "Navigation"]);
        assert!(
            !categories_with_2_affordable_advances(game.player(0), &game)
                .contains(&Advance::Fishing)
        );
        let game = fixture("Vikings", 4, &["Farming", "Mining", "Fishing"]);
        // Already-owned Fishing grants the existing free Navigation cost; no special ordered-pair discount.
        assert!(
            game.player(0)
                .advance_cost(Advance::Navigation, &game, game.execute_cost_trigger())
                .cost
                .is_free()
        );
    }

    #[test]
    fn old_singleton_choice_and_live_pending_card_survive_serialization() {
        let mut legacy = fixture("Vikings", 2, &["Farming", "Mining"]);
        legacy.synergy_ship_construction_from = Some(usize::MAX);
        legacy.historical_actions = true;
        assert!(
            !categories_with_2_affordable_advances(legacy.player(0), &legacy)
                .contains(&Advance::Fishing)
        );
        // A pending old Synergies event has no saved format bit and must retain its old choice flow.
        let mut saved = save(&fixture("Vikings", 2, &["Farming", "Mining"]));
        saved
            .as_object_mut()
            .unwrap()
            .remove("synergy_ship_construction_from");
        let live = load(saved);
        assert_eq!(
            categories_with_2_affordable_advances(live.player(0), &live),
            vec![Advance::Fishing]
        );
        let pending = play_card(live).unwrap();
        let saved = save(&pending);
        assert_eq!(
            saved["events"][0]["event_type"]["ActionCard"]["synergy_ship_construction"],
            true
        );
        assert_eq!(save(&load(saved.clone())), saved);
        let mut old_pending = saved;
        old_pending["events"][0]["event_type"]["ActionCard"]
            .as_object_mut()
            .unwrap()
            .remove("synergy_ship_construction");
        let old_pending = load(old_pending);
        assert_eq!(
            match &old_pending.current_event().event_type {
                PersistentEventType::ActionCard(i) => i.synergy_ship_construction,
                _ => None,
            },
            None
        );
        // A pre-upgrade card has no per-card bit. On a live response its event
        // must not be retroactively stamped with the new rule by the resume path.
        let old_pending = try_execute_action(
            old_pending,
            Action::Response(EventResponse::Payment(vec![ResourcePile::food(2)])),
            0,
        )
        .unwrap();
        assert!(old_pending.player(0).has_advance(Advance::Fishing));
        assert!(old_pending.player(0).has_advance(Advance::Navigation));

        let mut old_card = fixture("Vikings", 4, &["Farming", "Mining"]);
        old_card.synergy_ship_construction_from = Some(usize::MAX);
        old_card.historical_actions = true;
        let pending = play_card(old_card).unwrap();
        let mut old_json = save(&pending);
        old_json["events"][0]["event_type"]["ActionCard"]
            .as_object_mut()
            .unwrap()
            .remove("synergy_ship_construction");
        let old_card = load(old_json);
        assert!(matches!(
            old_card
                .current_event()
                .player
                .handler
                .as_ref()
                .map(|h| &h.request),
            Some(crate::content::persistent_events::PersistentEventRequest::SelectAdvance(_))
        ));
        let resumed = try_execute_action(
            old_card,
            Action::Response(EventResponse::SelectAdvance(Advance::Fishing)),
            0,
        )
        .unwrap();
        assert_eq!(
            match &resumed.current_event().event_type {
                PersistentEventType::ActionCard(i) => i.synergy_ship_construction,
                _ => None,
            },
            None
        );
    }

    #[test]
    fn pending_boundary_survives_undo_redo_and_branch() {
        let mut old = fixture("Vikings", 4, &["Farming", "Mining"]);
        old.synergy_ship_construction_from = Some(usize::MAX);
        old.historical_actions = true;
        let pending = play_card(old).unwrap();
        let old_json = save(&pending);
        let undone = try_execute_action(load(old_json.clone()), Action::Undo, 0).unwrap();
        assert_eq!(undone.synergy_ship_construction_from, Some(usize::MAX));
        let redone = try_execute_action(undone.clone(), Action::Redo, 0).unwrap();
        assert_eq!(save(&redone), old_json);
        // Replacing an undone recorded card with a live action clamps the
        // rule boundary to the replacement action, without rewriting Redo.
        let branched =
            try_execute_action(undone, Action::Playing(PlayingAction::ActionCard(33)), 0).unwrap();
        assert_ne!(branched.synergy_ship_construction_from, Some(usize::MAX));
    }

    #[test]
    fn boundary_replays_and_new_branches_without_activating_old_history() {
        let game = setup_game(
            &GameSetupBuilder::new(2)
                .seed("synergy-boundary".into())
                .build(),
        );
        assert_eq!(game.synergy_ship_construction_from, Some(0));
        let player = game.active_player();
        let game =
            try_execute_action(game, Action::Playing(PlayingAction::EndTurn), player).unwrap();
        let saved = save(&game);
        assert_eq!(load(saved.clone()).synergy_ship_construction_from, Some(0));
        let replayed = replay(serde_json::from_value(saved.clone()).unwrap(), None).unwrap();
        assert_eq!(replayed.synergy_ship_construction_from, Some(0));
        let mut old = saved;
        old.as_object_mut()
            .unwrap()
            .remove("synergy_ship_construction_from");
        let replayed = replay(serde_json::from_value(old).unwrap(), None).unwrap();
        let next = crate::game_api::log_length(&replayed) + 1;
        assert_eq!(replayed.synergy_ship_construction_from, Some(next));
        // Preflight on that branch runs before the next action is logged.
        let mut branch = fixture("Vikings", 2, &["Farming", "Mining"]);
        branch.synergy_ship_construction_from = Some(crate::game_api::log_length(&branch) + 1);
        assert_eq!(
            categories_with_2_affordable_advances(branch.player(0), &branch),
            vec![Advance::Fishing]
        );
        assert!(play_card(branch.clone()).is_ok());
        branch.historical_actions = true;
        assert!(categories_with_2_affordable_advances(branch.player(0), &branch).is_empty());
        // A recorded action at the switch point is checked after append (index + 1).
        assert!(play_card(branch).is_ok());
    }
}
