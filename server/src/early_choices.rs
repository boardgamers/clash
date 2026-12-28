//! Private, editable commitments. They never change resolution order or reserve a
//! shared card. Only an ordinary, currently legal response can consume a plan.
use crate::card::{HandCard, validate_card_selection};
use crate::content::persistent_events::{
    EventResponse, PersistentEventPlayer, PersistentEventRequest, PersistentEventType,
    TriggerPersistentEventParams, is_selected_structures_valid,
    trigger_persistent_event_with_listener,
};
use crate::game::{Game, GameContext};
use crate::player_events::{IncidentInfo, IncidentPlayerInfo};
use crate::resource::ResourceType;
use crate::resource_pile::ResourcePile;
use crate::status_phase::StatusPhaseState;
use crate::unit::validate_units_selection;
use itertools::Itertools;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedChoice {
    pub player: usize,
    pub key: String,
    pub response: EventResponse,
}

#[derive(Serialize)]
pub struct OptionChoice {
    pub label: String,
    pub description: String,
    pub response: EventResponse,
}

#[derive(Serialize)]
pub struct Offer {
    pub key: String,
    pub title: String,
    pub options: Vec<OptionChoice>,
    pub selected: Option<EventResponse>,
    #[serde(
        rename = "cancelOnly",
        default,
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub cancel_only: bool,
}

fn scope(game: &Game, index: usize) -> Option<String> {
    let name = match &game.events.get(index)?.event_type {
        PersistentEventType::StatusPhase(phase) => format!("status:{phase:?}"),
        PersistentEventType::Incident(i) => format!("person:{}:{}", i.incident_id, i.active_player),
        _ => return None,
    };
    Some(format!("{}:{}:{index}:{name}/", game.age, game.round))
}

fn option(label: impl Into<String>, response: EventResponse) -> OptionChoice {
    OptionChoice {
        label: label.into(),
        description: String::new(),
        response,
    }
}

fn objective_key(game: &Game, name: &str) -> String {
    format!("{}:objective:{name}", game.age)
}

fn objective_offers(game: &Game, player: usize) -> Vec<Offer> {
    let p = game.player(player);
    let mut names: Vec<_> = p
        .objective_cards
        .iter()
        .filter(|id| **id != 0)
        .flat_map(|id| crate::objective_card::status_phase_completable(game, p, *id))
        .collect();
    names.sort();
    names.dedup();
    names
        .into_iter()
        .map(|name| {
            let key = objective_key(game, &name);
            let mut options = vec![option("Skip", EventResponse::SelectHandCards(vec![]))];
            options.extend(
                p.objective_cards
                    .iter()
                    .filter(|id| **id != 0)
                    .filter(|id| {
                        crate::objective_card::status_phase_completable(game, p, **id)
                            .contains(&name)
                    })
                    .map(|id| {
                        option(
                            game.cache.get_objective_card(*id).name(),
                            EventResponse::SelectHandCards(vec![HandCard::ObjectiveCard(*id)]),
                        )
                    }),
            );
            let selected = game
                .early_choices
                .iter()
                .find(|c| c.player == player && c.key == key)
                .map(|c| c.response.clone());
            Offer {
                key,
                title: name,
                options,
                selected,
                cancel_only: false,
            }
        })
        .collect()
}

pub fn prune_objectives(game: &mut Game) {
    // Obsolete combat plans must never consume an ordinary response.
    game.early_choices.retain(|c| !c.key.ends_with("/tactics"));
    let invalid: Vec<_> = game
        .early_choices
        .iter()
        .enumerate()
        .filter_map(|(index, choice)| {
            if !choice.key.contains(":objective:") {
                return None;
            }
            let valid = objective_offers(game, choice.player).iter().any(|o| {
                o.key == choice.key && o.options.iter().any(|v| v.response == choice.response)
            });
            (!valid).then_some(index)
        })
        .collect();
    for index in invalid.into_iter().rev() {
        game.early_choices.remove(index);
    }
}

fn advance_key(game: &Game, second: bool) -> String {
    if second {
        format!("{}:status/second/advance", game.age)
    } else {
        format!("{}:status/advance", game.age)
    }
}

fn advance_offer(game: &Game, player: usize, second: bool) -> Option<Offer> {
    if game.variable_end.is_some()
        || game.age >= game.options.length.ages()
        || (second && game.options.length != crate::game::GameLength::Shorter)
    {
        return None;
    }
    let status = game
        .events
        .iter()
        .find_map(|event| match &event.event_type {
            PersistentEventType::StatusPhase(phase) => Some((phase, event)),
            _ => None,
        });
    let eligible = match status {
        Some((StatusPhaseState::CompleteObjectives, _)) => true,
        Some((StatusPhaseState::FreeAdvance, event)) => {
            second || !event.players_used.contains(&player)
        }
        Some((StatusPhaseState::SecondFreeAdvance, event)) => {
            second && !event.players_used.contains(&player)
        }
        Some(_) => false,
        None => {
            let order = game.human_players_sorted(game.starting_player_index);
            game.round == 3
                && order
                    .iter()
                    .position(|p| *p == player)
                    .zip(order.iter().position(|p| *p == game.current_player_index))
                    .is_some_and(|(own, current)| own < current)
        }
    };
    if !eligible {
        return None;
    }
    let p = game.player(player);
    let mut ownership = p.advances;
    if second {
        // Preview prerequisites only: never run listeners, bonuses, incidents or
        // random choices while saving a plan. The real request is authoritative.
        let first_key = advance_key(game, false);
        if let Some(EventResponse::SelectAdvance(first)) = game
            .early_choices
            .iter()
            .find(|c| c.player == player && c.key == first_key)
            .map(|c| &c.response)
            && p.can_advance_free(*first, game)
        {
            ownership.insert(*first);
        }
    }
    let mut options: Vec<_> = game
        .cache
        .get_advances()
        .values()
        .filter(|a| {
            !ownership.contains(a.advance)
                && a.required
                    .is_none_or(|required| ownership.contains(required))
                && a.contradicting
                    .iter()
                    .all(|other| !ownership.contains(*other))
        })
        .map(|a| OptionChoice {
            label: a.name.clone(),
            description: a.description.clone(),
            response: EventResponse::SelectAdvance(a.advance),
        })
        .collect();
    options.sort_by(|a, b| a.label.cmp(&b.label));
    if options.is_empty() {
        return None;
    }
    let key = advance_key(game, second);
    let selected = game
        .early_choices
        .iter()
        .find(|c| c.player == player && c.key == key)
        .map(|c| c.response.clone());
    Some(Offer {
        key,
        title: if second {
            "Second free advance"
        } else if game.options.length == crate::game::GameLength::Shorter {
            "First free advance"
        } else {
            "Free Advance"
        }
        .into(),
        options,
        selected,
        cancel_only: false,
    })
}

pub fn offers(game: &Game, player: usize) -> Vec<Offer> {
    if player >= game.players.len()
        || !game.player(player).is_human()
        || game.dropped_players.contains(&player)
        || game.civilization_draft.is_some()
        || matches!(game.state, crate::game::GameState::Finished)
    {
        return vec![];
    }
    let mut result = current_offers(game, player);
    for second in [false, true] {
        if let Some(offer) = advance_offer(game, player, second) {
            result.push(offer);
        }
    }
    result
}

/// Expose only the current step, never future cards, random results, or another
/// player's hand. Earlier players may still change the available options.
fn current_offers(game: &Game, player: usize) -> Vec<Offer> {
    if player >= game.players.len()
        || !game.player(player).is_human()
        || game.dropped_players.contains(&player)
        || game.civilization_draft.is_some()
        || matches!(game.state, crate::game::GameState::Finished)
    {
        return vec![];
    }
    if game.events.is_empty() {
        return objective_offers(game, player);
    }
    let Some(index) = game.events.iter().rposition(|e| {
        matches!(
            e.event_type,
            PersistentEventType::StatusPhase(_) | PersistentEventType::Incident(_)
        )
    }) else {
        return vec![];
    };
    let event = &game.events[index];
    let first = if matches!(
        event.event_type,
        PersistentEventType::StatusPhase(StatusPhaseState::ChangeGovernmentType(_))
    ) {
        let players: Vec<_> = game
            .human_players_sorted(game.starting_player_index)
            .iter()
            .map(|i| game.player(*i))
            .collect();
        if crate::status_phase::player_that_chooses_next_first_player(&players) == player {
            let key = format!("{}:first", game.age);
            vec![Offer {
                selected: game
                    .early_choices
                    .iter()
                    .find(|c| c.player == player && c.key == key)
                    .map(|c| c.response.clone()),
                key,
                title: "Choose first player".into(),
                options: game
                    .human_players_sorted(game.starting_player_index)
                    .iter()
                    .map(|i| {
                        option(
                            game.player(*i).civilization.name.clone(),
                            EventResponse::SelectPlayer(*i),
                        )
                    })
                    .collect(),
                cancel_only: false,
            }]
        } else {
            vec![]
        }
    } else {
        vec![]
    };
    if event.players_used.contains(&player) {
        return first;
    }
    // Nested research/event reactions must finish before early status choices are
    // offered. Objective selection is the only supported nested request.
    if game.events[index + 1..]
        .iter()
        .any(|e| !matches!(e.event_type, PersistentEventType::SelectObjectives(_)))
    {
        return vec![];
    }
    let prefix = scope(game, index).expect("supported event");
    let p = game.player(player);
    let mut result: Vec<Offer> = first;
    let mut add = |suffix: &str, title: String, options: Vec<OptionChoice>| {
        if options.is_empty() {
            return;
        }
        let key = format!("{prefix}{suffix}");
        let selected = game
            .early_choices
            .iter()
            .find(|c| c.player == player && c.key == key)
            .map(|c| c.response.clone());
        result.push(Offer {
            key,
            title,
            options,
            selected,
            cancel_only: false,
        });
    };
    match &event.event_type {
        PersistentEventType::StatusPhase(StatusPhaseState::RazeSize1City) => {
            let mut options: Vec<_> = p
                .cities
                .iter()
                .filter(|c| c.size() == 1)
                .map(|c| {
                    option(
                        c.position.to_string(),
                        EventResponse::SelectPositions(vec![c.position]),
                    )
                })
                .collect();
            if !options.is_empty() {
                options.insert(
                    0,
                    option("Keep all cities", EventResponse::SelectPositions(vec![])),
                );
                add("raze", "Raze city".into(), options);
            }
        }
        PersistentEventType::StatusPhase(StatusPhaseState::CompleteObjectives) => {
            return objective_offers(game, player);
        }
        PersistentEventType::Incident(i)
            if !i.consumed
                && !i.replaced_by_sacrifice
                && i.passed.is_none()
                && i.selected_player.is_none() =>
        {
            let is_gp_offer = game.cache.get_incident(i.incident_id).action_card.is_some()
                && event.player.handler.as_ref().is_some_and(|h| {
                    matches!(&h.request,
                        PersistentEventRequest::Payment(rs)
                            if rs.iter().any(|r| r.name == "Pay to gain the Action Card"))
                });
            if is_gp_offer {
                let cost = if player == i.active_player { 1 } else { 2 };
                let mut options = vec![option(
                    "Pass",
                    EventResponse::Payment(vec![ResourcePile::empty()]),
                )];
                // No inferred gold/captive conversion: a queued purchase spends
                // precisely the displayed culture payment, or asks again.
                if p.resources.culture_tokens >= cost {
                    options.push(option(
                        format!("Take if offered · {cost} culture"),
                        EventResponse::Payment(vec![ResourcePile::culture_tokens(cost)]),
                    ));
                }
                add(
                    "offer",
                    game.cache.get_incident(i.incident_id).name.clone(),
                    options,
                );
            } else {
                result.extend(probe_incident_offers(game, index, player, i, &prefix));
            }
        }
        _ => {}
    }
    result
}

/// Incidents whose per-player prompts mutate other players' boards/hands or depend on
/// cross-player target selection (excluded from off-turn pre-selection).
fn is_cross_player_incident(incident_id: u8) -> bool {
    matches!(incident_id, 40 | 41 | 42 | 43 | 44 | 48)
}

/// Dry-run `player`'s own incident listeners on a sanitized clone to surface clean,
/// self-contained off-turn pre-choices (e.g. Epidemics, Black Death, Pandemics, Pirate
/// Raid bribes, Myths payments, mood-loss cities, Heavy Earthquake structures, Trade
/// rewards). Never peeks at RNG/decks; chains through saved earlier steps automatically.
fn probe_incident_offers(
    game: &Game,
    index: usize,
    player: usize,
    info: &IncidentInfo,
    prefix: &str,
) -> Vec<Offer> {
    if player == game.active_player() || is_cross_player_incident(info.incident_id) {
        return vec![];
    }
    // Wait until cancellation (`HumanSacrifice` at 10000) and map-changing base effects
    // (Barbarian spawn/move & Pirate placement at priority >= 103) have finished.
    let Some(active_handler) = game.events[index].player.handler.as_ref() else {
        return vec![];
    };
    if active_handler.priority > 102 {
        return vec![];
    }

    let mut probe = game.clone();
    probe.context = GameContext::AI;
    probe.events.truncate(index + 1);
    let mut probe_info = info.clone();
    probe_info.player = IncidentPlayerInfo::new();

    let others: Vec<usize> = probe
        .human_players_sorted(info.active_player)
        .into_iter()
        .filter(|&p| p != player)
        .collect();
    let state = &mut probe.events[index];
    state.event_type = PersistentEventType::Incident(probe_info.clone());
    state.players_used = others;
    state.player = PersistentEventPlayer::new(player);
    // Skip priority >= 103 (HumanSacrifice / base map placement) and probe per-player steps.
    state.player.last_priority_used = Some(103);

    let before_rng = probe.rng.clone();
    let before_decks = (
        probe.incidents_left.len(),
        probe.wonders_left.len(),
        probe.action_cards_left.len(),
        probe.objective_cards_left.len(),
    );
    let listeners = probe.cache.get_incident(info.incident_id).listeners.clone();
    let incident_name = probe.cache.get_incident(info.incident_id).name.clone();

    let mut offers = Vec::new();
    for _step in 0..4 {
        let PersistentEventType::Incident(cur_info) = probe.events[index].event_type.clone() else {
            break;
        };
        let _ = trigger_persistent_event_with_listener(
            &mut probe,
            &[player],
            |events| &mut events.incident,
            &listeners,
            cur_info,
            PersistentEventType::Incident,
            TriggerPersistentEventParams {
                next_player: |i| i.player = IncidentPlayerInfo::new(),
                ..Default::default()
            },
        );

        let after_decks = (
            probe.incidents_left.len(),
            probe.wonders_left.len(),
            probe.action_cards_left.len(),
            probe.objective_cards_left.len(),
        );
        if probe.rng != before_rng || after_decks != before_decks || probe.events.len() != index + 1
        {
            break;
        }
        let Some(handler) = probe.events[index].player.handler.clone() else {
            break;
        };
        if probe.events[index].player.index != player {
            break;
        }
        // Great Person purchase uses the dedicated `"offer"` key.
        if matches!(
            &handler.request,
            PersistentEventRequest::Payment(rs)
                if rs.iter().any(|r| r.name == "Pay to gain the Action Card")
        ) {
            break;
        }
        let options = incident_request_options(&probe, player, &handler.request);
        if options.is_empty() {
            break;
        }
        let key = format!("{prefix}inc:{}", handler.priority);
        let selected = game
            .early_choices
            .iter()
            .find(|c| c.player == player && c.key == key)
            .map(|c| c.response.clone());
        let title = incident_offer_title(&incident_name, &handler.request);
        offers.push(Offer {
            key,
            title,
            options,
            selected: selected.clone(),
            cancel_only: false,
        });

        // If the player already saved a valid choice for this step, apply it on the dry-run
        // probe so any subsequent step (e.g. Pandemics card/resource loss or Pestilence mood)
        // can also be queued in one visit!
        let Some(saved) = selected else {
            break;
        };
        if !validate_response(&handler.request, &saved, &probe, player) {
            break;
        }
        if let Some(h) = probe.events[index].player.handler.as_mut() {
            h.response = Some(saved);
        }
    }
    offers
}

fn incident_offer_title(incident_name: &str, request: &PersistentEventRequest) -> String {
    let subtitle = match request {
        PersistentEventRequest::Payment(rs) if rs.len() == 1 => rs[0].name.as_str(),
        PersistentEventRequest::ResourceReward(r) => r.name.as_str(),
        PersistentEventRequest::SelectPositions(r) => r.description.as_str(),
        PersistentEventRequest::SelectUnits(r) => r.request.description.as_str(),
        PersistentEventRequest::SelectStructures(r) => r.description.as_str(),
        PersistentEventRequest::SelectHandCards(r) => r.description.as_str(),
        PersistentEventRequest::BoolRequest(text) => text.as_str(),
        _ => "",
    };
    if subtitle.is_empty() || subtitle == "-" || subtitle == incident_name {
        incident_name.to_owned()
    } else {
        format!("{incident_name} · {subtitle}")
    }
}

fn incident_request_options(
    game: &Game,
    player: usize,
    request: &PersistentEventRequest,
) -> Vec<OptionChoice> {
    let p = game.player(player);
    match request {
        PersistentEventRequest::Payment(rs) if rs.len() == 1 => {
            let req = &rs[0];
            let mut out = Vec::new();
            let mut seen: Vec<ResourcePile> = Vec::new();
            if req.optional || req.cost.is_valid_payment(&ResourcePile::empty()) {
                seen.push(ResourcePile::empty());
                out.push(option(
                    "Skip",
                    EventResponse::Payment(vec![ResourcePile::empty()]),
                ));
            }
            let total = req.cost.default.amount();
            if total > 0 {
                // Offer every affordable single-resource payment (e.g. 1 food / 1 wood / 1 gold / 1 culture).
                for r in ResourceType::all() {
                    if p.resources.get(&r) < total {
                        continue;
                    }
                    let mut pile = ResourcePile::empty();
                    *pile.get_mut(&r) = total;
                    if req.cost.is_valid_payment(&pile) && !seen.contains(&pile) {
                        let label = pile.to_string();
                        seen.push(pile.clone());
                        out.push(option(label, EventResponse::Payment(vec![pile])));
                    }
                }
                // Also include the engine's recommended/first valid mixed payment if not already listed.
                if let Some(pile) = req.cost.first_valid_payment(&p.resources)
                    && !pile.is_empty()
                    && !seen.contains(&pile)
                {
                    let label = pile.to_string();
                    seen.push(pile.clone());
                    out.push(option(label, EventResponse::Payment(vec![pile])));
                }
            }
            out.truncate(10);
            out
        }
        PersistentEventRequest::ResourceReward(r) => {
            let opts = &r.reward.payment_options;
            let total = opts.default.amount();
            let mut out = Vec::new();
            let mut seen: Vec<ResourcePile> = Vec::new();
            if total > 0 {
                for res in ResourceType::all() {
                    let mut pile = ResourcePile::empty();
                    *pile.get_mut(&res) = total;
                    if opts.is_valid_payment(&pile) && !seen.contains(&pile) {
                        let label = pile.to_string();
                        seen.push(pile.clone());
                        out.push(option(label, EventResponse::ResourceReward(pile)));
                    }
                }
                if opts.is_valid_payment(&opts.default) && !seen.contains(&opts.default) {
                    let label = opts.default.to_string();
                    out.push(option(
                        label,
                        EventResponse::ResourceReward(opts.default.clone()),
                    ));
                }
            }
            out.truncate(10);
            out
        }
        PersistentEventRequest::SelectPositions(r) => {
            let min_k = *r.needed.start() as usize;
            let max_k = (*r.needed.end() as usize).min(r.choices.len());
            if max_k > 1 && r.choices.len() > 5 {
                return vec![];
            }
            let mut out = Vec::new();
            if min_k == 0 {
                out.push(option("Skip", EventResponse::SelectPositions(vec![])));
            }
            for k in min_k.max(1)..=max_k {
                for combo in r.choices.iter().copied().combinations(k).take(12) {
                    let label = combo.iter().map(ToString::to_string).join(", ");
                    out.push(option(label, EventResponse::SelectPositions(combo)));
                }
            }
            out.truncate(12);
            out
        }
        PersistentEventRequest::SelectUnits(r) => {
            let min_k = *r.request.needed.start() as usize;
            let max_k = (*r.request.needed.end() as usize).min(r.request.choices.len());
            if max_k > 1 && r.request.choices.len() > 5 {
                return vec![];
            }
            let mut out = Vec::new();
            if min_k == 0 {
                out.push(option("Skip", EventResponse::SelectUnits(vec![])));
            }
            for k in min_k.max(1)..=max_k {
                for combo in r.request.choices.iter().copied().combinations(k) {
                    if validate_units_selection(&combo, game, p).is_err() {
                        continue;
                    }
                    let label = combo
                        .iter()
                        .filter_map(|id| p.try_get_unit(*id))
                        .map(|u| format!("{} ({})", u.unit_type.name(game), u.position))
                        .join(", ");
                    out.push(option(label, EventResponse::SelectUnits(combo)));
                    if out.len() >= 12 {
                        return out;
                    }
                }
            }
            out
        }
        PersistentEventRequest::SelectStructures(r) => {
            let min_k = *r.needed.start() as usize;
            let max_k = (*r.needed.end() as usize).min(r.choices.len());
            if max_k > 1 && r.choices.len() > 5 {
                return vec![];
            }
            let mut out = Vec::new();
            if min_k == 0 {
                out.push(option("Skip", EventResponse::SelectStructures(vec![])));
            }
            for k in min_k.max(1)..=max_k {
                for mut combo in r.choices.iter().cloned().combinations(k) {
                    combo.sort();
                    if !is_selected_structures_valid(game, &combo) {
                        continue;
                    }
                    let label = combo
                        .iter()
                        .map(|s| {
                            let label = match &s.structure {
                                crate::structure::Structure::CityCenter => "City".to_owned(),
                                crate::structure::Structure::Building(b) => b.name().to_owned(),
                                crate::structure::Structure::Wonder(w) => w.name(),
                            };
                            format!("{label} ({})", s.position)
                        })
                        .join(", ");
                    out.push(option(label, EventResponse::SelectStructures(combo)));
                    if out.len() >= 12 {
                        return out;
                    }
                }
            }
            out
        }
        PersistentEventRequest::SelectHandCards(r) => {
            let min_k = *r.needed.start() as usize;
            let max_k = (*r.needed.end() as usize).min(r.choices.len());
            if max_k > 1 && r.choices.len() > 5 {
                return vec![];
            }
            let mut out = Vec::new();
            if min_k == 0 {
                out.push(option("Skip", EventResponse::SelectHandCards(vec![])));
            }
            for k in min_k.max(1)..=max_k {
                for combo in r.choices.iter().cloned().combinations(k) {
                    if validate_card_selection(&combo, game).is_err() {
                        continue;
                    }
                    let label = combo
                        .iter()
                        .map(|c| match c {
                            HandCard::ActionCard(id) => {
                                game.cache.get_action_card(*id).civil_card.name.clone()
                            }
                            HandCard::ObjectiveCard(id) => {
                                game.cache.get_objective_card(*id).name()
                            }
                            HandCard::Wonder(w) => w.name(),
                        })
                        .join(", ");
                    out.push(option(label, EventResponse::SelectHandCards(combo)));
                    if out.len() >= 12 {
                        return out;
                    }
                }
            }
            out
        }
        PersistentEventRequest::BoolRequest(_) => vec![
            option("Yes", EventResponse::Bool(true)),
            option("No", EventResponse::Bool(false)),
        ],
        _ => vec![],
    }
}

fn saved_choice<'a>(game: &'a Game, player: usize, key: &str) -> Option<&'a SavedChoice> {
    game.early_choices
        .iter()
        .find(|choice| choice.player == player && choice.key == key)
}

pub fn is_saved_offer(game: &Game, player: usize, key: &str) -> bool {
    saved_choice(game, player, key).is_some()
}

pub fn can_save(game: &Game, player: usize, key: &str, response: Option<&EventResponse>) -> bool {
    // Clearing an existing private commitment is always safe, including while
    // this player answers a nested incident. It neither resolves that incident
    // nor consumes the saved response. New/edited commitments remain off-turn.
    if response.is_none() && saved_choice(game, player, key).is_some() {
        return true;
    }
    (player != game.active_player() || (game.events.is_empty() && key.contains(":objective:")))
        && offers(game, player).iter().any(|offer| {
            offer.key == key
                && response.is_none_or(|r| offer.options.iter().any(|o| &o.response == r))
        })
}

pub fn save(
    game: &mut Game,
    player: usize,
    key: &str,
    response: Option<EventResponse>,
) -> Result<(), String> {
    if !can_save(game, player, key, response.as_ref()) {
        return Err("This early choice is no longer available".into());
    }
    let first = key == advance_key(game, false);
    game.early_choices.retain(|c| c.player != player || (c.key != key && !matches!((&c.response, &response),
        (EventResponse::SelectHandCards(a), Some(EventResponse::SelectHandCards(b))) if !a.is_empty() && a == b && key.contains(":objective:"))));
    if let Some(response) = response {
        game.early_choices.push(SavedChoice {
            player,
            key: key.to_owned(),
            response,
        });
    }
    if first {
        // Editing or clearing pass one may invalidate a dependent pass two.
        let second = advance_offer(game, player, true);
        let second_key = advance_key(game, true);
        game.early_choices.retain(|c| {
            c.player != player
                || c.key != second_key
                || second
                    .as_ref()
                    .is_some_and(|o| o.options.iter().any(|v| v.response == c.response))
        });
    }
    if key.contains("/inc:") {
        // Editing or clearing an earlier multi-step incident choice prunes now-stale
        // follow-up incident steps for this player.
        let valid_offers = offers(game, player);
        game.early_choices.retain(|c| {
            c.player != player
                || !c.key.contains("/inc:")
                || valid_offers
                    .iter()
                    .any(|o| o.key == c.key && o.options.iter().any(|v| v.response == c.response))
        });
    }
    // Metadata-only platform update; not a turn, journal entry or undo boundary.
    game.early_choice_update = true;
    Ok(())
}

pub fn expire_current_event(game: &mut Game) {
    if let Some(PersistentEventType::StatusPhase(phase)) = game.events.last().map(|e| &e.event_type)
        && matches!(
            phase,
            StatusPhaseState::FreeAdvance | StatusPhaseState::SecondFreeAdvance
        )
    {
        let key = advance_key(game, *phase == StatusPhaseState::SecondFreeAdvance);
        game.early_choices.retain(|c| c.key != key);
    }
    if game.events.last().is_some_and(|e| {
        matches!(
            e.event_type,
            PersistentEventType::StatusPhase(StatusPhaseState::CompleteObjectives)
        )
    }) {
        let prefix = format!("{}:objective:", game.age);
        game.early_choices.retain(|c| !c.key.starts_with(&prefix));
    }
    if game.events.last().is_some_and(|e| {
        matches!(
            e.event_type,
            PersistentEventType::StatusPhase(StatusPhaseState::DetermineFirstPlayer(_))
        )
    }) {
        game.early_choices
            .retain(|c| c.key != format!("{}:first", game.age));
    }
    if let Some(prefix) = scope(game, game.events.len().saturating_sub(1)) {
        game.early_choices.retain(|c| !c.key.starts_with(&prefix));
    }
}

/// Validate against the *real* request, including costs and prerequisites after
/// intervening events. Invalid plans are removed and the normal prompt remains.
pub fn take_ready(game: &mut Game) -> Option<EventResponse> {
    let player = game.active_player();
    let event = game.events.last()?;
    let handler = event.player.handler.as_ref()?;
    let (index, suffix) = match &event.event_type {
        PersistentEventType::StatusPhase(StatusPhaseState::DetermineFirstPlayer(_)) => {
            (game.events.len() - 1, "first".into())
        }
        PersistentEventType::StatusPhase(StatusPhaseState::FreeAdvance) => {
            (game.events.len() - 1, "advance".into())
        }
        PersistentEventType::StatusPhase(StatusPhaseState::SecondFreeAdvance) => {
            (game.events.len() - 1, "second/advance".into())
        }
        PersistentEventType::StatusPhase(StatusPhaseState::RazeSize1City) => {
            (game.events.len() - 1, "raze".into())
        }
        PersistentEventType::SelectObjectives(i) => {
            let index = game.events.iter().rposition(|e| {
                matches!(
                    e.event_type,
                    PersistentEventType::StatusPhase(StatusPhaseState::CompleteObjectives)
                )
            })?;
            (index, format!("objective:{}", i.shown_objective.as_ref()?))
        }
        PersistentEventType::Incident(_) => {
            let suffix = if matches!(
                &handler.request,
                PersistentEventRequest::Payment(rs)
                    if rs.iter().any(|r| r.name == "Pay to gain the Action Card")
            ) {
                "offer".to_owned()
            } else {
                format!("inc:{}", handler.priority)
            };
            (game.events.len() - 1, suffix)
        }
        _ => return None,
    };
    let key = if suffix == "advance" || suffix == "second/advance" {
        advance_key(game, suffix == "second/advance")
    } else if suffix == "first" {
        format!("{}:first", game.age)
    } else if let Some(name) = suffix.strip_prefix("objective:") {
        objective_key(game, name)
    } else {
        format!("{}{suffix}", scope(game, index)?)
    };
    let at = game
        .early_choices
        .iter()
        .position(|c| c.player == player && c.key == key)?;
    let response = &game.early_choices[at].response;
    let valid = validate_response(&handler.request, response, game, player);
    let choice = game.early_choices.remove(at);
    valid.then_some(choice.response)
}

/// Authoritative validation of any saved `EventResponse` against the real live request.
/// Centralized here so future policy-driven queued choices (e.g. max-boost Influence) can
/// plug into one shared validation/resolution boundary.
fn validate_response(
    request: &PersistentEventRequest,
    response: &EventResponse,
    game: &Game,
    player: usize,
) -> bool {
    let p = game.player(player);
    match (request, response) {
        (PersistentEventRequest::SelectPlayer(r), EventResponse::SelectPlayer(choice)) => {
            r.choices.contains(choice)
        }
        (PersistentEventRequest::SelectPlayers(r), EventResponse::SelectPlayers(v)) => {
            r.needed.contains(&(v.len() as u8)) && v.iter().all(|c| r.choices.contains(c))
        }
        (PersistentEventRequest::SelectAdvance(r), EventResponse::SelectAdvance(a)) => {
            r.choices.contains(a)
        }
        (PersistentEventRequest::SelectUnitType(r), EventResponse::SelectUnitType(u)) => {
            r.choices.contains(u)
        }
        (PersistentEventRequest::SelectPositions(r), EventResponse::SelectPositions(v)) => {
            r.needed.contains(&(v.len() as u8)) && v.iter().all(|pos| r.choices.contains(pos))
        }
        (PersistentEventRequest::SelectUnits(r), EventResponse::SelectUnits(v)) => {
            r.request.needed.contains(&(v.len() as u8))
                && v.iter().all(|id| r.request.choices.contains(id))
                && validate_units_selection(v, game, p).is_ok()
        }
        (PersistentEventRequest::SelectStructures(r), EventResponse::SelectStructures(v)) => {
            let mut sorted = v.clone();
            sorted.sort();
            r.needed.contains(&(sorted.len() as u8))
                && sorted.iter().all(|s| r.choices.contains(s))
                && is_selected_structures_valid(game, &sorted)
        }
        (PersistentEventRequest::SelectHandCards(r), EventResponse::SelectHandCards(v)) => {
            r.needed.contains(&(v.len() as u8))
                && v.iter().all(|c| r.choices.contains(c))
                && validate_card_selection(v, game).is_ok()
        }
        (PersistentEventRequest::Payment(rs), EventResponse::Payment(v)) => {
            if rs.len() != v.len() {
                return false;
            }
            let mut avail = p.resources.clone();
            for (req, pile) in rs.iter().zip(v.iter()) {
                if !avail.has_at_least(pile) {
                    return false;
                }
                let ok = (req.optional && pile.is_empty()) || req.cost.is_valid_payment(pile);
                if !ok {
                    return false;
                }
                avail -= pile.clone();
            }
            true
        }
        (PersistentEventRequest::ResourceReward(r), EventResponse::ResourceReward(pile)) => {
            r.reward.payment_options.is_valid_payment(pile)
        }
        (PersistentEventRequest::BoolRequest(_), EventResponse::Bool(_)) => true,
        _ => false,
    }
}
