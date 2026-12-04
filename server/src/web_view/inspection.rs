//! Public rules/board inspection, deliberately separate from executable offers.
//! Never call `view(game, Some(subject))`: even a waiting seat view contains a hand.
use crate::content::custom_actions::SpecialActionExecution;
use crate::game::Game;
use crate::player::CostTrigger;
use crate::playing_actions::PlayingActionType;
use serde_json::{Value, json};

pub(super) fn describe(game: &Game) -> Vec<Value> {
    // Defense in depth: callers may have an authoritative or seated game. All
    // calculations below receive spectator-filtered data, including event state.
    let public = crate::game_api::strip_secret(game.clone(), None);
    // Rebuild listeners too: the authoritative clone may still have objective
    // listeners installed from a private hand before it was stripped.
    let public = Game::from_data(
        public.cloned_data(),
        public.cache.clone(),
        public.context.clone(),
    );
    public
        .players
        .iter()
        .filter(|p| p.is_human())
        .map(|p| player(&public, p.index))
        .collect()
}

fn player(game: &Game, subject: usize) -> Value {
    let p = game.player(subject);
    let mut cities = vec![];
    let mut recruit = vec![];
    let mut happiness = vec![];
    // Reuse public cost calculations, but project an allowlisted DTO. No action,
    // choice, query payload, or availability computed from a private hand leaves here.
    for (public_city, city) in p
        .cities
        .iter()
        .zip(super::actions::cities(game, subject, false))
    {
        let position = &city["position"];
        let recruit_payment = |unit: crate::unit::UnitType| {
            let mut units = crate::unit::Units::empty();
            units += &unit;
            crate::recruit::recruit_reference_cost(game, p, &units, public_city.position)
                .cost
                .default_payment()
        };
        for b in city["buildings"].as_array().unwrap() {
            cities.push(
                json!({"name":b["name"],"position":position,"payment":b["payment"],
                "requirement":b["required"],"owned":b["owned"]}),
            );
        }
        for u in city["recruits"].as_array().unwrap() {
            recruit.push(
                json!({"name":u["type"],"position":position,"payment":recruit_payment(serde_json::from_value(u["type"].clone()).unwrap()),
                "available":u["available"],"limit":u["limit"]}),
            );
        }
        for l in city["leaders"].as_array().unwrap() {
            recruit.push(json!({"name":l["name"],"position":position,"payment":recruit_payment(crate::unit::UnitType::Leader(serde_json::from_value(l["id"].clone()).unwrap())),"description":l["description"],"id":l["id"],"abilities":l["abilities"]}));
        }
        for h in city["happiness"].as_array().unwrap() {
            happiness.push(json!({"name":h["mood"],"position":position,"payment":h["payment"],"steps":h["steps"]}));
        }
    }
    let abilities = p.special_actions.values().filter_map(|info| {
        // This built-in rule belongs to a public agreement, not to everyone.
        if info.action == crate::content::custom_actions::SpecialAction::Custom(
            crate::content::custom_actions::CustomActionType::EndDiplomaticRelations
        ) && !game.permanent_effects.iter().any(|effect| matches!(effect,
            crate::content::effects::PermanentEffect::DiplomaticRelations(r) if r.active_player == subject)) {
            return None;
        }
        let SpecialActionExecution::Action(execution) = &info.execution else { return None };
        // In particular, do NOT call is_available, checker, or is_city_available:
        // Idol and Bartering can resolve private card identities in those checks.
        Some(json!({"name":info.event_origin.name(game),"description":execution.ability.description,
            "payment":info.cost.cost.payment_options(p,info.event_origin.clone()).default_payment(),
            "free":info.cost.cost.free}))
    }).collect::<Vec<_>>();
    let movement = p
        .units
        .iter()
        .map(|u| {
            json!({"name":u.unit_type.name(game),"position":u.position,
        "id":u.id,"description":super::movement_notes(game,p,u).join(" · ")})
        })
        .collect::<Vec<_>>();
    let origin = crate::collect::collect_event_origin(&PlayingActionType::Collect, p);
    let mut collect = vec![];
    let mut city_details = vec![];
    for city in &p.cities {
        let info = crate::collect::possible_resource_collections(
            game,
            city.position,
            subject,
            &origin,
            CostTrigger::NoModifiers,
        );
        let mut after = crate::city::City::from_data(city.cloned_data(), subject);
        if city.is_activated() {
            after.mood_state = match city.mood_state {
                crate::city::MoodState::Happy => crate::city::MoodState::Neutral,
                _ => crate::city::MoodState::Angry,
            };
        }
        city_details.push(
            json!({"position":city.position,"capacity":info.max_selection,
            "canActivate":city.can_activate(),"activationMood":after.mood_state,
            "activationCapacity":after.mood_modified_size(p)}),
        );
        let mut choices = info.choices.iter().flat_map(|(position,piles)| piles.iter().map(move |pile|
            json!({"name":"Collect","position":city.position,"target":position,"payment":pile,"capacity":info.max_selection,"maxPerTile":info.max_per_tile,"maxRange2":info.max_range2_tiles})
        )).collect::<Vec<_>>();
        choices.sort_by_key(Value::to_string);
        collect.extend(choices);
    }
    let mut advances = game
        .cache
        .get_advances()
        .keys()
        .map(|a| {
            let mut row = super::advance_description(game, *a);
            row["owned"] = json!(p.can_use_advance(*a));
            row["payment"] = json!(
                p.advance_cost(*a, game, CostTrigger::NoModifiers)
                    .cost
                    .default_payment()
            );
            row["requirement"] = json!(a.info(game).required.map(|required| required.name(game)));
            row
        })
        .collect::<Vec<_>>();
    advances.extend(p.civilization.special_advances.iter().map(|info| json!({
        "name":info.name,"description":info.description,"owned":p.has_special_advance(info.advance),
        "requirement":info.requirement.name(game)
    })));
    advances.sort_by_key(|a| a["name"].as_str().unwrap_or_default().to_owned());
    let mut abilities = abilities;
    abilities.sort_by_key(Value::to_string);
    json!({"subject":subject,"cityDetails":city_details,"sections":{"cities":cities,"recruit":recruit,"happiness":happiness,
        "abilities":abilities,"move":movement,"collect":collect,"advances":advances,"influence":influence(game,subject)}})
}

fn influence(game: &Game, subject: usize) -> Vec<Value> {
    use crate::cultural_influence::{
        influence_reference_cost_from, influence_start_positions, structures,
    };
    let p = game.player(subject);
    // This is a public baseline reference, not a claim that the action is legal
    // now. Keep blocked targets and their public reasons, even with no actions left.
    let kind = PlayingActionType::InfluenceCultureAttempt;
    let action_payment = kind.payment_options(game, subject).default_payment();
    let mut rows = game.players.iter().flat_map(|owner| &owner.cities).flat_map(structures).map(|target| {
        let result = influence_reference_cost_from(game, subject, &target, None);
        let mut origins = influence_start_positions(game,p).into_iter().map(|(position,_)|position).collect::<Vec<_>>();
        if game.get_any_city(target.position).player_index == subject { origins.push(target.position); }
        origins.sort(); origins.dedup();
        let origins = origins.into_iter().map(|position| {
            let cost = influence_reference_cost_from(game,subject,&target,Some(position));
            match cost {
                Ok(info) => json!({"position":position,"payment":info.range_boost_cost.default_payment(),"rollBonus":info.roll_boost,"preventBoost":info.prevent_boost,"settlers":game.try_get_any_city(position).is_none()}),
                Err(reason) => json!({"position":position,"reason":reason}),
            }
        }).collect::<Vec<_>>();
        json!({"name":super::decisions::structure_name(&target.structure),"position":target.position,
            "structure":target.structure,"payment":action_payment,"origins":origins,"reason":result.err()})
    }).collect::<Vec<_>>();
    rows.sort_by_key(|row| {
        (
            !row["reason"].is_null(),
            row["position"].to_string(),
            row["name"].to_string(),
        )
    });
    rows
}
