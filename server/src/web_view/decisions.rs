//! UI descriptions of the engine's pending requests. Selections are validated here;
//! previews never execute a response or advance the random stream.
use crate::action::Action;
use crate::card::{HandCard, HandCardType, hand_cards, validate_card_selection};
use crate::content::custom_actions::CustomActionType;
use crate::content::incidents::great_persons::GREAT_SEER_BASE_PRIORITY;
use crate::content::persistent_events::*;
use crate::events::EventOrigin;
use crate::game::Game;
use crate::payment::PaymentOptions;
use crate::resource_pile::ResourcePile;
use crate::status_phase::{ChangeGovernment, government_advances};
use crate::structure::Structure;
use crate::unit::validate_units_selection;
use itertools::Itertools;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

fn empty_mausoleum_action_pile(game: &Game) -> bool {
    game.action_cards_discarded.is_empty()
        && game
            .events
            .last()
            .is_some_and(|event| matches!(event.event_type, PersistentEventType::ChooseActionCard))
}

pub(super) fn boolean_choice_labels(
    game: &Game,
    origin: &EventOrigin,
) -> (&'static str, &'static str) {
    match origin.name(game).as_str() {
        "Revolution: “Et tu, Brute?”" => ("Choose a new leader", "Gain 2 victory points"),
        "Metallurgy" => ("Convert 1 ore to 1 gold", "Keep the ore"),
        "Great Athlete" => ("Culture → mood tokens", "Mood → culture tokens"),
        "Retreat" => ("Retreat", "Continue battle"),
        "Great Mausoleum" if empty_mausoleum_action_pile(game) => {
            ("Draw from deck", "Draw from deck")
        }
        "Great Mausoleum" => ("Draw from discard pile", "Draw from deck"),
        "Draw Wonder Card" => ("Take the public wonder", "Draw from deck"),
        "Great Engineer" => ("Construct a building", "Skip construction"),
        "Shogunate" => ("Play without spending an action", "Spend 1 action"),
        "Scholar" => ("Buy an advance", "Skip research"),
        "Buddhism" => ("Reroll with Buddhism", "Keep this roll"),
        "Human Sacrifice" => ("Sacrifice 1 captive", "Resolve the event"),
        "Storm Master" => ("Restore event losses", "Keep event losses"),
        "Horse Master" => ("Cancel 1 hit", "Keep combat value"),
        "Sacrifice" => ("Sacrifice Dido", "Keep Dido"),
        "Rune Stones" => ("Create a Rune Stone", "Keep the Obelisk"),
        "Strategist" => ("Use +2 combat value", "Use tactics card effects"),
        _ => ("Use ability", "Skip ability"),
    }
}

pub(super) fn boolean_choice_consequences(
    game: &Game,
    origin: &EventOrigin,
) -> Option<(&'static str, &'static str)> {
    Some(match origin.name(game).as_str() {
        "Revolution: “Et tu, Brute?”" => (
            "Place one remaining leader in one of your cities or armies. Other unused leaders remain available.",
            "All remaining leaders become unavailable. You cannot recruit leaders for the rest of the game.",
        ),
        "Great Athlete" => (
            "Choose how many culture tokens to exchange for mood tokens.",
            "Choose how many mood tokens to exchange for culture tokens.",
        ),
        "Great Mausoleum" if empty_mausoleum_action_pile(game) => (
            "Draw an unknown card from the deck.",
            "Draw an unknown card from the deck.",
        ),
        "Great Mausoleum" | "Draw Wonder Card" => (
            "Take the displayed card.",
            "Draw an unknown card from the deck.",
        ),
        "Great Engineer" => (
            "Pay the normal resource cost; no extra action or city activation.",
            "Keep your resources and skip the optional building.",
        ),
        "Shogunate" => (
            "Use this turn’s Shogunate card allowance.",
            "Keep Shogunate available for another card this turn.",
        ),
        "Scholar" => (
            "Pay the normal research cost without spending an action.",
            "Keep your resources; do not research an additional advance.",
        ),
        "Human Sacrifice" => (
            "Return 1 captive, cancel this event and its icon, and draw another event.",
            "Keep the captive and resolve this event normally.",
        ),
        "Storm Master" => (
            "Restore the mood and units lost to this event. Event icons still apply.",
            "The mood and units lost to this event are not restored.",
        ),
        "Sacrifice" => (
            "Replace Dido with Infantry and force the attacker to retreat.",
            "Keep Dido and continue the battle.",
        ),
        "Rune Stones" => (
            "Remove 1 Obelisk from your supply and gain 1 objective point.",
            "Keep the Obelisk in your supply; gain no point.",
        ),
        _ => return None,
    })
}

// Advance requests either grant an advance, purchase it in a subsequent payment
// request, or borrow its effect. Keep these distinctions in the shared tree.
pub(super) fn advance_mode(game: &Game, handler: &PersistentEventHandler) -> &'static str {
    if let PersistentEventType::CustomAction(custom) = &game.current_event().event_type {
        match custom.action.action {
            CustomActionType::Scholar | CustomActionType::GoldenAge => return "paid",
            CustomActionType::GreatLibrary => return "borrow",
            _ => {}
        }
    }
    match handler.origin {
        EventOrigin::CivilCard(33 | 34 | 41 | 42) => "paid",
        _ => "free",
    }
}

// Card-granted advances leave the event counter alone, even when their research
// costs resources (e.g. Synergies). The Library only borrows an effect. Regular
// purchases, the status-phase advance, Dogma and leader research use a marker.
pub(super) fn advance_uses_event_marker(game: &Game, handler: &PersistentEventHandler) -> bool {
    !matches!(
        game.events.last().map(|event| &event.event_type),
        Some(PersistentEventType::StatusPhase(
            crate::status_phase::StatusPhaseState::SecondFreeAdvance
        ))
    ) && !matches!(handler.origin, EventOrigin::CivilCard(_))
        && !matches!(&handler.origin, EventOrigin::Ability(name) if name == "Teach us")
        && advance_mode(game, handler) != "borrow"
}

pub(super) fn structure_name(s: &Structure) -> String {
    match s {
        Structure::CityCenter => "City center".into(),
        Structure::Building(b) => b.to_string(),
        Structure::Wonder(w) => w.name(),
    }
}

fn option(
    value: impl serde::Serialize,
    name: impl Into<String>,
    description: impl Into<String>,
    position: Option<crate::position::Position>,
) -> Value {
    json!({"value":value,"name":name.into(),"description":description.into(),"position":position})
}

fn great_seer_choice_description(game: &Game, handler: &PersistentEventHandler) -> Option<String> {
    if handler.origin != EventOrigin::CivilCard(158) {
        return None;
    }
    let order = usize::try_from(GREAT_SEER_BASE_PRIORITY.checked_sub(handler.priority)?).ok()?;
    let players = game.human_players_sorted(game.current_event().player.index);
    let target = *players.get(order)?;
    let recipient = if target == game.active_player() {
        "your next objective card".to_string()
    } else {
        format!(
            "the next objective card for {}",
            game.player(target).civilization.name
        )
    };
    let others = players
        .iter()
        .skip(order + 1)
        .map(|p| game.player(*p).civilization.name.as_str())
        .collect_vec();
    let remaining = match others.as_slice() {
        [] => String::new(),
        [other] => format!(" The other card goes to {other} on their next objective draw."),
        _ => format!(
            " You will assign the remaining cards to {} for their next objective draws.",
            crate::utils::format_list(&others, "", "and")
        ),
    };
    Some(format!("Choose {recipient}.{remaining}"))
}

pub(super) fn resource_field(
    cost: &PaymentOptions,
    name: &str,
    optional: bool,
    available: &ResourcePile,
    reward: bool,
    stock: &ResourcePile,
) -> Value {
    // Resource keys come from the same serialized piles used by every action.
    let types = cost
        .possible_resource_types()
        .into_iter()
        .flat_map(|r| {
            serde_json::to_value(ResourcePile::of(r, 1))
                .unwrap()
                .as_object()
                .unwrap()
                .keys()
                .cloned()
                .collect::<Vec<_>>()
        })
        .unique()
        .collect::<Vec<_>>();
    json!({"name":name,"optional":optional,"resources":types,"initial":if reward {cost.default_payment()} else {cost.first_valid_payment(available).unwrap_or_default()},"cost":cost.default_payment(),
        "choices":payment_choices(cost, stock, reward, optional),
        "variableAmount":cost.conversions.iter().any(|c| c.to.is_empty() && matches!(c.payment_conversion_type, crate::payment::PaymentConversionType::MayOverpay(_)))})
}

// Present complete, engine-validated payments. Large choice spaces use direct
// amount selectors in the viewer instead of building an unbounded list.
pub(super) fn payment_choices(
    cost: &PaymentOptions,
    stock: &ResourcePile,
    reward: bool,
    optional: bool,
) -> Option<Vec<ResourcePile>> {
    use crate::resource::ResourceType;
    fn visit(
        cost: &PaymentOptions,
        stock: &ResourcePile,
        reward: bool,
        types: &[ResourceType],
        remaining: u8,
        pile: ResourcePile,
        result: &mut Vec<ResourcePile>,
        budget: &mut usize,
    ) -> bool {
        if *budget == 0 || result.len() > 128 {
            return false;
        }
        *budget -= 1;
        let Some((resource, rest)) = types.split_first() else {
            if cost.is_valid_payment(&pile) {
                result.push(pile);
            }
            return true;
        };
        let max = if reward {
            remaining
        } else {
            remaining.min(stock.get(resource))
        };
        for amount in 0..=max {
            let mut next = pile.clone();
            next.add_type(*resource, i32::from(amount));
            if !visit(
                cost,
                stock,
                reward,
                rest,
                remaining - amount,
                next,
                result,
                budget,
            ) {
                return false;
            }
        }
        true
    }
    // Keep choice cards for bounded exchanges such as Alphabet (one route can
    // yield two ideas). Validate every candidate against the real conversion rules.
    let mut max_amount = u16::from(
        std::iter::once(&cost.default)
            .chain(cost.alternatives.iter())
            .map(ResourcePile::amount)
            .max()
            .unwrap_or(0),
    );
    for conversion in &cost.conversions {
        let from = conversion
            .from
            .iter()
            .map(ResourcePile::amount)
            .filter(|n| *n > 0)
            .min()
            .unwrap_or(1);
        let to = conversion.to.amount();
        if to > from {
            max_amount = max_amount
                .saturating_mul(u16::from(to))
                .div_ceil(u16::from(from));
        }
    }
    let Ok(max_amount) = u8::try_from(max_amount) else {
        return None;
    };
    let mut types = cost.possible_resource_types();
    types.sort();
    types.dedup();
    let mut result = vec![];
    if !visit(
        cost,
        stock,
        reward,
        &types,
        max_amount,
        ResourcePile::empty(),
        &mut result,
        &mut 10_000,
    ) {
        return None;
    }
    if !reward {
        cost.order_paid_choices(&mut result, stock);
    }
    if optional && !result.iter().any(ResourcePile::is_empty) {
        result.push(ResourcePile::empty());
    }
    Some(result)
}

pub(super) fn describe(game: &Game, seat: usize) -> Option<Value> {
    if seat != game.active_player() {
        return None;
    }
    let h = game.current_event_handler()?;
    if h.response.is_some() {
        return None;
    }
    let mut title = h.origin.name(game);
    let mut description = String::new();
    let mut min = 1;
    let mut max = 1;
    let mut fields = vec![];
    let p = game.player(game.current_event().player.index);
    let objective_exchange = matches!(&h.request, PersistentEventRequest::SelectHandCards(_))
        && matches!(&h.origin, EventOrigin::CivilCard(31 | 32));
    let trade_route_markets = crate::content::advances::economy::is_trade_route_markets_handler(h);
    let tactics_selection = matches!(&h.request, PersistentEventRequest::SelectHandCards(_))
        && (matches!(
            &h.origin,
            EventOrigin::Advance(crate::advance::Advance::Tactics)
        ) || matches!(&h.origin, EventOrigin::LeaderAbility(name) if name == "Loyalty"));
    let tactics_context = if tactics_selection
        && let PersistentEventType::CombatRoundStart(round) = &game.current_event().event_type
    {
        // Loyalty supplies the hand, but the Barbarian army is the combatant.
        let player = if matches!(&h.origin, EventOrigin::LeaderAbility(name) if name == "Loyalty") {
            round
                .combat
                .players()
                .into_iter()
                .find(|index| game.player(*index).civilization.is_barbarian())
        } else {
            Some(p.index)
        };
        player.map(|player| (player, round))
    } else {
        None
    };
    let options = match &h.request {
        PersistentEventRequest::ExploreResolution => return None,
        PersistentEventRequest::BoolRequest(_) => return None,
        PersistentEventRequest::ResourceReward(r)
            if r.reward.payment_options.default.amount() == 1
                && payment_choices(
                    &r.reward.payment_options,
                    &ResourcePile::empty(),
                    true,
                    false,
                )
                .is_some() =>
        {
            return None;
        }
        PersistentEventRequest::Payment(requests) => {
            if requests
                .iter()
                .any(|r| r.name == "Pay to gain the Action Card")
                && let crate::events::EventOrigin::Incident(id) = h.origin
                && let Some(card) = &game.cache.get_incident(id).action_card
            {
                let text = card
                    .civil_card
                    .description
                    .strip_prefix(
                        crate::content::incidents::great_persons::GREAT_PERSON_DESCRIPTION,
                    )
                    .unwrap_or(&card.civil_card.description)
                    .trim();
                description = format!(
                    "When played ({}): {text}",
                    if card.civil_card.action_type.free {
                        "free action"
                    } else {
                        "1 action"
                    }
                );
            }
            let mut available = p.resources.clone();
            for r in requests {
                let name = r
                    .name
                    .replace("the one affected city", "your affected city");
                let field =
                    resource_field(&r.cost, &name, r.optional, &available, false, &p.resources);
                let initial: ResourcePile =
                    serde_json::from_value(field["initial"].clone()).unwrap();
                available -= initial;
                fields.push(field);
            }
            min = 0;
            max = 0;
            vec![]
        }
        PersistentEventRequest::ResourceReward(r) => {
            title = r.name.clone();
            fields.push(resource_field(
                &r.reward.payment_options,
                &r.name,
                false,
                &p.resources,
                true,
                &p.resources,
            ));
            min = 0;
            max = 0;
            vec![]
        }
        PersistentEventRequest::SelectAdvance(r) => {
            description = match &h.origin {
                EventOrigin::CivilCard(33 | 34) if h.priority == 3 =>
                    "Choose the first of two advances from one category. Pay each research cost; event markers stay unchanged.",
                EventOrigin::CivilCard(33 | 34) =>
                    "Choose the second advance from the same category. Pay its research cost; event markers stay unchanged.",
                _ => match advance_mode(game, h) {
                    "paid" => "Choose an advance, then pay its research cost.",
                    "borrow" => "Use one advance until the end of your turn. No research bonuses or victory points.",
                    _ => "Choose one free advance.",
                },
            }.into();
            r.choices
                .iter()
                .map(|a| {
                    option(
                        a,
                        a.name(game),
                        &game.cache.get_advance(*a).description,
                        None,
                    )
                })
                .collect()
        }
        PersistentEventRequest::SelectPlayer(r) => {
            description.clone_from(&r.description);
            let spy = h.origin.name(game) == "Spy";
            r.choices
                .iter()
                .map(|i| {
                    let player = game.player(*i);
                    let mut choice = option(i, &player.civilization.name, "", None);
                    if spy {
                        // Counts survive redaction; identities stay hidden until selection.
                        // Use Spy's hand categories, excluding public Great Person cards.
                        choice["handCounts"] = json!({
                            "action": hand_cards(player, &[HandCardType::Action], game).len(),
                            "objective": hand_cards(player, &[HandCardType::Objective], game).len(),
                            "wonder": hand_cards(player, &[HandCardType::Wonder], game).len(),
                        });
                    }
                    choice
                })
                .collect()
        }
        PersistentEventRequest::SelectPlayers(r) => {
            min = *r.needed.start();
            max = *r.needed.end();
            description.clone_from(&r.description);
            r.choices
                .iter()
                .map(|i| {
                    let player = game.player(*i);
                    let market_cities = if trade_route_markets {
                        crate::content::advances::trade_routes::reachable_market_cities(game, p, *i)
                    } else {
                        vec![]
                    };
                    let mut choice = option(
                        i,
                        &player.civilization.name,
                        "",
                        market_cities.first().copied(),
                    );
                    if trade_route_markets {
                        choice["marketCities"] = json!(market_cities);
                    }
                    choice
                })
                .collect()
        }
        PersistentEventRequest::SelectUnitType(r) => {
            description.clone_from(&r.description);
            r.choices
                .iter()
                .map(|u| option(u, u.name(game), "", None))
                .collect()
        }
        PersistentEventRequest::SelectPositions(r) => {
            min = *r.needed.start();
            max = *r.needed.end();
            description.clone_from(&r.description);
            let is_new_colonies = h.origin.name(game) == "New Colonies";
            r.choices
                .iter()
                .map(|pos| {
                    let note = if is_new_colonies {
                        let (diplomat, beloved) =
                            crate::content::civilizations::vikings::new_colonies_attack_fees(
                                game, p, *pos,
                            );
                        let mut parts = Vec::new();
                        if diplomat > 0 {
                            parts.push("This attack costs 2 culture tokens, ends your diplomatic agreement and discards Great Diplomat.".to_string());
                        }
                        if beloved > 0 {
                            parts.push(format!("Beloved · {beloved} culture to attack"));
                        }
                        parts.join(" ")
                    } else {
                        String::new()
                    };
                    let mut o = option(pos, pos.to_string(), note, Some(*pos));
                    o["terrain"] = json!(game.map.get(*pos));
                    o
                })
                .collect()
        }
        PersistentEventRequest::SelectUnits(r) => {
            min = *r.request.needed.start();
            max = *r.request.needed.end();
            description.clone_from(&r.request.description);
            r.request
                .choices
                .iter()
                .map(|id| {
                    let u = game.player(r.player).get_unit(*id);
                    let mut o = option(
                        id,
                        format!("{} #{} · {}", u.unit_type.name(game), id + 1, u.position),
                        "",
                        Some(u.position),
                    );
                    o["mapTarget"] =
                        json!({"kind":"unit","player":r.player,"unit":id,"unitType":u.unit_type});
                    o
                })
                .collect()
        }
        PersistentEventRequest::SelectCaptives(r) => {
            min = *r.needed.start();
            max = *r.needed.end();
            description.clone_from(&r.description);
            r.choices
                .iter()
                .map(|c| {
                    option(
                        c,
                        format!(
                            "{} · {}",
                            game.player(c.owner).civilization.name,
                            c.unit_type.name(game)
                        ),
                        "",
                        None,
                    )
                })
                .collect()
        }
        PersistentEventRequest::SelectStructures(r) => {
            min = *r.needed.start();
            max = *r.needed.end();
            description.clone_from(&r.description);
            r.choices
                .iter()
                .map(|s| {
                    let mut o = option(
                        s,
                        format!("{} · {}", structure_name(&s.structure), s.position),
                        "",
                        Some(s.position),
                    );
                    let city = game.get_any_city(s.position);
                    let owner = match &s.structure {
                        Structure::CityCenter => Some(city.player_index),
                        Structure::Building(building) => city.pieces.building_owner(*building),
                        Structure::Wonder(wonder) => game
                            .players
                            .iter()
                            .find(|p| {
                                city.pieces.wonders.contains(wonder)
                                    && p.wonders_owned.contains(*wonder)
                            })
                            .map(|p| p.index),
                    };
                    o["mapTarget"] = json!({
                        "kind":"structure", "structure":s.structure,
                        "cityOwner": city.player_index,
                        "owner": owner.map(|player| json!({
                            "player": player,
                            "civilization": game.player(player).civilization.name,
                        })),
                    });
                    o
                })
                .collect()
        }
        PersistentEventRequest::SelectHandCards(r) => {
            // Objective claims already have their dedicated compact panel.
            if matches!(
                game.events.last()?.event_type,
                PersistentEventType::SelectObjectives(_)
            ) {
                return None;
            }
            min = *r.needed.start();
            max = *r.needed.end();
            description =
                great_seer_choice_description(game, h).unwrap_or_else(|| r.description.clone());
            r.choices
                .iter()
                .filter(|card| {
                    if let Some((player, round)) = tactics_context
                        && let HandCard::ActionCard(id) = card
                    {
                        return crate::tactics_card::can_play_tactics_card(
                            game, player, game.cache.get_action_card(*id), round,
                        );
                    }
                    true
                })
                .map(|card| {
                    let text = match card {
                        HandCard::ActionCard(id) => {
                            let c = game.cache.get_action_card(*id);
                            format!(
                                "{}{}",
                                c.civil_card.description,
                                c.tactics_card
                                    .as_ref()
                                    .map(|t| format!("\n{}: {}", t.name, t.description))
                                    .unwrap_or_default()
                            )
                        }
                        HandCard::ObjectiveCard(id) => game
                            .cache
                            .get_objective_card(*id)
                            .objectives
                            .iter()
                            .map(|o| o.description.clone())
                            .join("\n"),
                        HandCard::Wonder(w) => w.info(game).description.clone(),
                    };
                    let owner = game.players.iter().find(|player| match card {
                        HandCard::ActionCard(id) => *id != 0 && player.action_cards.contains(id),
                        HandCard::ObjectiveCard(id) => *id != 0 && player.objective_cards.contains(id),
                        HandCard::Wonder(w) => *w != crate::wonder::Wonder::Hidden && player.wonder_cards.contains(w),
                    }).or_else(|| {
                        // Spies reveals choices, but the opponent's hand stays redacted.
                        if h.origin.name(game) != "Spy" { return None; }
                        if let PersistentEventType::ActionCard(info) = &game.current_event().event_type {
                            info.selected_player.map(|index| game.player(index))
                        } else { None }
                    });
                    let mut choice = option(card, card.name(game), text, None);
                    if objective_exchange {
                        choice["exchangeRole"] = json!(if matches!(card, HandCard::ObjectiveCard(id) if p.objective_cards.contains(id)) { "return" } else { "keep" });
                    }
                    if let Some(owner) = owner {
                        choice["owner"] = json!({"player":owner.index,"civilization":owner.civilization.name,"you":owner.index == seat});
                    }
                    let spy_target = if h.origin.name(game) == "Spy"
                        && let PersistentEventType::ActionCard(info) = &game.current_event().event_type
                    {
                        info.selected_player.map(|index| game.player(index))
                    } else {
                        None
                    };
                    choice["card"] = match card {
                        HandCard::ObjectiveCard(id) => {
                            let info = game.cache.get_objective_card(*id);
                            // New Plans' drawn cards are offered before they enter the
                            // chooser's hand. Evaluate them for the chooser without
                            // inventing an owner or installing objective listeners.
                            // Spies shows both the chooser's and the spied opponent's
                            // progress so players can compare before swapping.
                            let progress_player = if spy_target.is_some() {
                                Some(game.player(seat))
                            } else {
                                owner.or_else(|| objective_exchange.then(|| game.player(seat)))
                            };
                            json!({"kind":"objective", "objectives":info.objectives.iter()
                                .map(|o| {
                                    let mut desc = super::objective_description(game, o, progress_player);
                                    if let Some(other) = spy_target {
                                        let comparison = super::objective_description(game, o, Some(other));
                                        desc["otherProgress"] = json!({
                                            "civilization": other.civilization.name,
                                            "progress": comparison["progress"],
                                            "conditionMet": comparison["conditionMet"],
                                        });
                                    }
                                    desc
                                }).collect::<Vec<_>>()})
                        }
                        HandCard::ActionCard(id) => {
                            let info = game.cache.get_action_card(*id);
                            json!({"kind":"action", "name":info.civil_card.name,
                                "description":info.civil_card.description,
                                "tactics":info.tactics_card.as_ref().map(|t| json!({"name":t.name,"description":t.description}))})
                        }
                        HandCard::Wonder(_) => Value::Null,
                    };
                    choice
                })
                .collect()
        }
        PersistentEventRequest::ChangeGovernment => {
            description = "Choose a government and its advances".into();
            government_choices(game, seat)
                .into_iter()
                .map(|c| {
                    let text = c
                        .additional_advances
                        .iter()
                        .map(|a| a.name(game))
                        .join(", ");
                    option(&c, c.new_government.clone(), text, None)
                })
                .collect()
        }
    };
    let event_context = super::journal::decision_context(game, seat);
    if let Some(context) = &event_context {
        match context["piratePhase"].as_str() {
            Some("place") => {
                title = "Place pirates".into();
                description = format!(
                    "Ship {} of 2 · Choose a highlighted sea space.",
                    context["pirateShip"].as_u64().unwrap_or(1)
                );
            }
            Some("remove") => {
                title = "Return pirate ships".into();
                description =
                    format!("Return {min} to the supply so 2 pirate ships can be placed.");
            }
            Some("pay") => {
                title = "Pirate raid".into();
                description =
                    "Pay 1 resource or token total, regardless of city mood or number of pirates."
                        .into();
            }
            Some("mood") => {
                title = "Pirate raid".into();
                description = "Unable to pay · Lower the mood of one highlighted city.".into();
            }
            _ => {}
        }
    }
    let mut decision = json!({"origin":h.origin,"name":title,"description":description,"min":min,"max":max,"options":options,"fields":fields,
        "eventContext":event_context,
        "calendarPreview":super::journal::calendar_preview(game, seat),
        "reward":matches!(h.request,PersistentEventRequest::ResourceReward(_)),
        "objectiveExchange":objective_exchange,
        "tacticsSelection":tactics_selection,
        "advanceSelection":matches!(h.request,PersistentEventRequest::SelectAdvance(_)),
        "advanceMode":matches!(h.request,PersistentEventRequest::SelectAdvance(_)).then(|| advance_mode(game, h)),
        "endOfAge":crate::status_phase::get_status_phase(game).is_some()});
    // The declaration is public; identify only that card, never the player's hand.
    // Use its id rather than its title (civil titles can have different battle uses).
    if matches!(
        h.origin,
        EventOrigin::SpecialAdvance(crate::special_advance::SpecialAdvance::Subterfuge)
    ) && let PersistentEventType::DeclareActionCard(announcement) =
        &game.current_event().event_type
    {
        decision["pendingActionCard"] = json!(announcement.card);
        decision["pendingActionCardPlayer"] = json!(announcement.player);
        if let Some(target) = announcement.target {
            decision["pendingActionCardTarget"] = json!(target);
        }
        if let crate::action_cost::ActionResourceCost::Resources(cost) = &game
            .cache
            .get_civil_card(announcement.card)
            .action_type
            .cost
            && !cost.is_empty()
        {
            decision["pendingActionCardCost"] = json!(cost);
        }
    }
    if let Some((player, round)) = tactics_context {
        decision["opponentTactics"] = json!(crate::tactics_card::opponent_tactics_status(
            game, player, round,
        ));
    }
    if trade_route_markets && let PersistentEventRequest::SelectPlayers(r) = &h.request {
        decision["tradeRouteMarkets"] = trade_route_markets_preview(game, p, &h.origin, &r.choices);
    }
    Some(decision)
}

fn trade_route_markets_preview(
    game: &Game,
    player: &crate::player::Player,
    origin: &EventOrigin,
    choices: &[usize],
) -> Value {
    use crate::advance::Advance;
    use crate::content::advances::trade_routes::{
        find_trade_routes_with_markets, market_gold_recipients, trade_route_prosperity_count,
        trade_route_raid_targets, trade_route_reward_for_routes, trade_route_uses_pygmalion,
    };
    let currency = player.can_use_advance(Advance::Currency);
    let event_player = crate::events::EventPlayer::new(player.index, origin.clone());
    let default_routes = find_trade_routes_with_markets(game, player, false, None);
    let default_selected: Vec<usize> = market_gold_recipients(game, &default_routes)
        .into_iter()
        .filter(|p| choices.contains(p))
        .collect();
    let subsets = 1usize << choices.len();
    let mut outcomes = Vec::with_capacity(subsets);
    for mask in 0..subsets {
        let mut players: Vec<usize> = choices
            .iter()
            .enumerate()
            .filter_map(|(bit, &p)| ((mask & (1 << bit)) != 0).then_some(p))
            .collect();
        players.sort_unstable();
        let routes = find_trade_routes_with_markets(game, player, false, Some(&players));
        let market_gold = market_gold_recipients(game, &routes);
        let prosperity_culture = trade_route_prosperity_count(game, player, &routes);
        let pygmalion = trade_route_uses_pygmalion(player, &routes);
        let raids = trade_route_raid_targets(game, player, &routes);
        let waste = if routes.is_empty() {
            None
        } else {
            let reward = trade_route_reward_for_routes(game, &event_player, &routes, currency);
            super::turn::reward_waste(player, &reward)
        };
        let routes_json: Vec<Value> = routes
            .iter()
            .map(|r| json!({"from": r.from, "to": r.to, "unit": r.unit_id}))
            .collect();
        outcomes.push(json!({
            "players": players,
            "routes": routes_json,
            "marketGold": market_gold,
            "prosperityCulture": prosperity_culture,
            "pygmalion": pygmalion,
            "raids": raids,
            "waste": waste,
        }));
    }
    json!({
        "defaultSelected": default_selected,
        "outcomes": outcomes,
    })
}

fn government_choices(game: &Game, seat: usize) -> Vec<ChangeGovernment> {
    let p = game.player(seat);
    let count = government_advances(p, game).len().saturating_sub(1);
    game.cache
        .get_governments()
        .iter()
        .filter(|g| p.can_advance_ignore_contradicting(g.advances[0].advance, game))
        .flat_map(|g| {
            g.advances
                .iter()
                .skip(1)
                .map(|a| a.advance)
                .combinations(count)
                .map(|a| ChangeGovernment::new(g.name.clone(), a))
                .collect::<Vec<_>>()
        })
        .collect()
}

fn selected<T: DeserializeOwned + PartialEq + Ord>(
    values: &Value,
    r: &MultiRequest<T>,
) -> Result<Vec<T>, String> {
    let choices: Vec<T> = serde_json::from_value(values.clone()).map_err(|e| e.to_string())?;
    if !r.is_valid(&choices)
        || choices.iter().any(|v| !r.choices.contains(v))
        || choices
            .iter()
            .enumerate()
            .any(|(i, v)| choices[..i].contains(v))
    {
        return Err(format!(
            "Select {}–{} choices",
            r.needed.start(),
            r.needed.end()
        ));
    }
    Ok(choices)
}

fn single<T: DeserializeOwned + PartialEq>(values: &Value, choices: &[T]) -> Result<T, String> {
    let mut v: Vec<T> = serde_json::from_value(values.clone()).map_err(|e| e.to_string())?;
    if v.len() != 1 || !choices.contains(&v[0]) {
        return Err("Select one choice".into());
    }
    Ok(v.remove(0))
}

pub(super) fn preview(game: &Game, seat: usize, input: &Value) -> Result<Value, String> {
    if seat != game.active_player() {
        return Err("Wait for your turn".into());
    }
    let h = game.current_event_handler().ok_or("No decision pending")?;
    let values = &input["values"];
    let piles = || {
        serde_json::from_value::<Vec<ResourcePile>>(input["payments"].clone())
            .map_err(|e| e.to_string())
    };
    let response = match &h.request {
        PersistentEventRequest::Payment(requests) => {
            let payments = piles()?;
            if payments.len() != requests.len() {
                return Err("Choose each payment".into());
            }
            let mut available = game
                .player(game.current_event().player.index)
                .resources
                .clone();
            for (r, p) in requests.iter().zip(&payments) {
                if !(r.optional && p.is_empty()) && !r.cost.is_valid_payment(p) {
                    return Err(format!("Choose a valid payment for {}", r.name));
                }
                if !available.has_at_least(p) {
                    return Err("Not enough resources".into());
                }
                available -= p.clone();
            }
            EventResponse::Payment(payments)
        }
        PersistentEventRequest::ResourceReward(r) => {
            let payments = piles()?;
            if payments.len() != 1 || !r.reward.payment_options.is_valid_payment(&payments[0]) {
                return Err("Choose the resources to gain".into());
            }
            EventResponse::ResourceReward(payments[0].clone())
        }
        PersistentEventRequest::SelectAdvance(r) => {
            EventResponse::SelectAdvance(single(values, &r.choices)?)
        }
        PersistentEventRequest::SelectPlayer(r) => {
            EventResponse::SelectPlayer(single(values, &r.choices)?)
        }
        PersistentEventRequest::SelectPlayers(r) => {
            EventResponse::SelectPlayers(selected(values, r)?)
        }
        PersistentEventRequest::SelectUnitType(r) => {
            EventResponse::SelectUnitType(single(values, &r.choices)?)
        }
        PersistentEventRequest::SelectPositions(r) => {
            EventResponse::SelectPositions(selected(values, r)?)
        }
        PersistentEventRequest::SelectUnits(r) => {
            let s = selected(values, &r.request)?;
            validate_units_selection(&s, game, game.player(r.player))?;
            EventResponse::SelectUnits(s)
        }
        PersistentEventRequest::SelectCaptives(r) => {
            EventResponse::SelectCaptives(selected(values, r)?)
        }
        PersistentEventRequest::SelectStructures(r) => {
            let mut s = selected(values, r)?;
            s.sort();
            if !is_selected_structures_valid(game, &s) {
                return Err("Select all pieces of a city before its city center".into());
            }
            EventResponse::SelectStructures(s)
        }
        PersistentEventRequest::SelectHandCards(r) => {
            let s = selected(values, r)?;
            validate_card_selection(&s, game)?;
            EventResponse::SelectHandCards(s)
        }
        PersistentEventRequest::ChangeGovernment => {
            EventResponse::ChangeGovernmentType(single(values, &government_choices(game, seat))?)
        }
        _ => return Err("Use the current decision controls".into()),
    };
    Ok(json!({"action":Action::Response(response)}))
}

// Keep one attempt's context visible through action fees, range payment and rerolls.
pub(super) fn influence_context(game: &Game, seat: usize) -> Option<Value> {
    let event = game.events.last()?;
    if event.player.index != seat {
        return None;
    }
    let handler = game.current_event_handler()?;
    match &event.event_type {
        PersistentEventType::InfluenceCultureBoost(info) => {
            let stage = match &handler.request {
                PersistentEventRequest::BoolRequest(_) => "reroll",
                PersistentEventRequest::Payment(requests)
                    if requests.iter().any(|r| r.optional) =>
                {
                    "boost"
                }
                PersistentEventRequest::Payment(_) => "range",
                _ => return None,
            };
            let a = &info.attempt;
            Some(
                json!({"stage":stage,"source":a.starting_city_position,"target":a.position,
                "name":if a.target_unit.is_some() { "Army unit".to_string() } else { structure_name(&a.structure) },
                "roll":(stage != "range").then_some(info.roll),"rollBonus":a.roll_boost,"threshold":crate::consts::INFLUENCE_MIN_ROLL}),
            )
        }
        PersistentEventType::PayAction(payment) => {
            let crate::playing_actions::PlayingAction::InfluenceCultureAttempt(a) = &payment.action
            else {
                return None;
            };
            Some(
                json!({"stage":"payment","source":a.starting_position,"target":a.selected_structure.position,
                "name":if a.target_unit.is_some() {"Army unit".to_string()} else {structure_name(&a.selected_structure.structure)},
                "roll":null,"rollBonus":0,"threshold":crate::consts::INFLUENCE_MIN_ROLL}),
            )
        }
        _ => None,
    }
}

#[cfg(test)]
mod payment_order_tests {
    use super::*;
    use crate::events::check_event_origin;
    use crate::payment::PaymentConversion;

    #[test]
    fn paid_roads_order_rewards_declines_and_fallback() {
        let cost = PaymentOptions::fixed_resources(
            ResourcePile::food(1) + ResourcePile::ore(1),
            check_event_origin(),
        );
        let stock = ResourcePile::food(1) + ResourcePile::ore(1) + ResourcePile::gold(2);
        let expected = vec![
            ResourcePile::food(1) + ResourcePile::ore(1),
            ResourcePile::ore(1) + ResourcePile::gold(1),
            ResourcePile::food(1) + ResourcePile::gold(1),
            ResourcePile::gold(2),
        ];
        assert_eq!(
            payment_choices(&cost, &stock, false, false),
            Some(expected.clone())
        );
        let mut optional = expected.clone();
        optional.push(ResourcePile::empty());
        assert_eq!(payment_choices(&cost, &stock, false, true), Some(optional));
        assert_eq!(
            payment_choices(&cost, &stock, true, false),
            Some(vec![
                expected[3].clone(),
                expected[1].clone(),
                expected[2].clone(),
                expected[0].clone()
            ])
        );
        assert_eq!(
            payment_choices(&cost, &ResourcePile::gold(2), false, false),
            Some(vec![ResourcePile::gold(2)])
        );
        let huge = PaymentOptions::fixed_resources(ResourcePile::food(200), check_event_origin());
        assert!(
            payment_choices(
                &huge,
                &(ResourcePile::food(200) + ResourcePile::gold(200)),
                false,
                false
            )
            .is_none()
        );
    }

    #[test]
    fn ordering_retains_all_exact_discounted_and_fee_payments() {
        let mut cost = PaymentOptions::fixed_resources(
            ResourcePile::food(2) + ResourcePile::gold(1),
            check_event_origin(),
        );
        cost.conversions.push(PaymentConversion::limited(
            ResourcePile::food(1),
            ResourcePile::empty(),
            1,
        ));
        cost.default += ResourcePile::mood_tokens(1);
        cost.separate_fee = vec![ResourcePile::mood_tokens(1)];
        let stock = ResourcePile::food(2) + ResourcePile::gold(3) + ResourcePile::mood_tokens(1);
        let choices = payment_choices(&cost, &stock, false, false).unwrap();
        assert_eq!(choices.first(), cost.first_valid_payment(&stock).as_ref());
        let mut exact = vec![];
        for food in 0..=2 {
            for gold in 0..=3 {
                let pile = ResourcePile::food(food)
                    + ResourcePile::gold(gold)
                    + ResourcePile::mood_tokens(1);
                if cost.is_valid_payment(&pile) {
                    exact.push(pile);
                }
            }
        }
        assert_eq!(choices.len(), exact.len());
        assert!(exact.iter().all(|p| choices.contains(p)));
        assert!(choices.iter().all(|p| p.gold >= 1 && p.mood_tokens == 1));
    }
}
