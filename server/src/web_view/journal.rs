use crate::game::Game;
use crate::incident::IncidentBaseEffect;
use crate::player_events::IncidentTarget;
use serde_json::{Value, json};

pub(super) fn decision_context(game: &Game, seat: usize) -> Option<Value> {
    use crate::content::persistent_events::PersistentEventType;
    let info = game.events.iter().rev().find_map(|event| {
        if let PersistentEventType::Incident(info) = &event.event_type {
            Some(info)
        } else {
            None
        }
    })?;
    let incident = game.cache.get_incident(info.incident_id);
    let handler = game.current_event_handler()?;
    let during_base = handler.priority >= crate::incident::BASE_EFFECT_PRIORITY;
    let pirate_raid = matches!(
        incident.base_effect,
        IncidentBaseEffect::PiratesSpawnAndRaid
    );
    let pirate_phase = if pirate_raid {
        use crate::content::persistent_events::PersistentEventRequest;
        match (
            &handler.request,
            handler.priority - crate::incident::BASE_EFFECT_PRIORITY,
        ) {
            (PersistentEventRequest::SelectUnits(_), 5) => Some("remove"),
            (PersistentEventRequest::SelectPositions(_), 4 | 3) => Some("place"),
            (PersistentEventRequest::Payment(_), 2) => Some("pay"),
            (PersistentEventRequest::SelectPositions(_), 1) => Some("mood"),
            _ => None,
        }
    } else {
        None
    };
    let card = incident
        .action_card
        .as_ref()
        .filter(|_| info.selected_player.is_none())
        .map(|card| {
            let description = card
                .civil_card
                .description
                .strip_prefix(crate::content::incidents::great_persons::GREAT_PERSON_DESCRIPTION)
                .unwrap_or(&card.civil_card.description)
                .trim();
            json!({"name":card.civil_card.name,"description":description,
            "cost":{"culture_tokens":if info.active_player == seat {1} else {2}},
            "free":card.civil_card.action_type.free,"later":during_base,
            "firstOffer":info.active_player == seat})
        });
    Some(
        json!({"name":incident.name,"rules":incident.description(game),"card":card,
        "piratePhase":pirate_phase,
        "pirateShip":(pirate_phase == Some("place")).then(|| 5 - (handler.priority - crate::incident::BASE_EFFECT_PRIORITY)),
        "raid":if pirate_phase == Some("place") || pirate_phase == Some("remove") {Some("After placement: each player with a city next to pirates pays 1 resource or token. If unable to pay, lower the mood of one such city, unless all are already Angry.")} else {None},
        "placement":if pirate_raid {Some("Place 2 pirate ships on sea spaces without player units. Place the first next to one of your cities if possible.")} else {None}}),
    )
}

/// Calendar's deck has already been shuffled by `strip_secret`, even for its
/// owner. Structure only the event named in the owner's existing payment request;
/// never infer the preview from the (private) next card in the deck.
pub(super) fn calendar_preview(game: &Game, seat: usize) -> Option<Value> {
    use crate::content::custom_actions::CustomActionType;
    use crate::content::persistent_events::{PersistentEventRequest, PersistentEventType};
    let event = game.events.last()?;
    if event.player.index != seat
        || !matches!(&event.event_type, PersistentEventType::CustomAction(action)
            if action.action.action == CustomActionType::Calendar)
    {
        return None;
    }
    let PersistentEventRequest::Payment(requests) = &game.current_event_handler()?.request else {
        return None;
    };
    let request = requests.first()?;
    let incident = game.cache.get_incidents().iter().find(|incident| {
        request
            .name
            .strip_prefix(&incident.name)
            .is_some_and(|rest| rest.starts_with(" · "))
    })?;
    // Only Great Persons need the acquisition/civil-effect layout. Ordinary
    // events retain their existing Calendar presentation and payment controls.
    let card = incident.action_card.as_ref()?;
    let mut rules = incident.description(game);
    rules.retain(|rule| rule != &card.civil_card.description);
    Some(json!({"name":incident.name,"rules":rules,
        "card":{"description":card.civil_card.description,
            "free":card.civil_card.action_type.free}}))
}

fn base_effect_kind(effect: &IncidentBaseEffect) -> Option<&'static str> {
    match effect {
        IncidentBaseEffect::None => None,
        IncidentBaseEffect::BarbariansSpawn => Some("BarbariansSpawn"),
        IncidentBaseEffect::BarbariansMove => Some("BarbariansMove"),
        IncidentBaseEffect::PiratesSpawnAndRaid => Some("PiratesSpawnAndRaid"),
        IncidentBaseEffect::ExhaustedLand => Some("ExhaustedLand"),
        IncidentBaseEffect::GoldDeposits => Some("GoldDeposits"),
    }
}

// Static printed-card metadata only; never inspect a hand or the Event deck.
pub(super) fn action_card_event(game: &Game, card_id: u8) -> Option<Value> {
    game.cache.get_incidents().iter().find_map(|incident| {
        incident
            .action_card
            .as_ref()
            .filter(|card| card.id == card_id)
            .map(|_| {
                json!({"id":incident.id,"baseEffectKind":base_effect_kind(&incident.base_effect)})
            })
    })
}

pub(super) fn catalog(game: &Game) -> Vec<Value> {
    game.cache.get_incidents().iter().map(|incident| json!({
        "id": incident.id,
        "baseEffectKind": base_effect_kind(&incident.base_effect),
        "name": incident.name,
        "rules": incident.description(game),
        "baseEffect": (!matches!(incident.base_effect, IncidentBaseEffect::None))
            .then(|| incident.base_effect.to_string()),
        "protectionAdvance": incident.protection_advance.map(|a| a.id()),
        "protectionSpecialAdvance": incident.protection_special_advance.map(|a| format!("{a:?}")),
        "minimumCities": match incident.id {
            1 | 49 => Some(2),
            29 => Some(4),
            30 | 31 => Some(3),
            _ => None,
        },
        "targets": incident.targets.iter().map(|target| match target {
            IncidentTarget::ActivePlayer => "active",
            IncidentTarget::SelectedPlayer => "selected",
            IncidentTarget::AllPlayers => "all",
        }).collect::<Vec<_>>(),
    })).collect()
}
