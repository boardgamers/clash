use super::*;
use crate::action::{Action, execute_action};
use crate::advance::AdvanceAction;
use crate::cache::Cache;
use crate::construct::{ConstructDiscount, available_buildings};
use crate::content::persistent_events::EventResponse;
use crate::events::EventOrigin;
use crate::game::GameContext;
use crate::game_data::GameData;
use crate::incident::trigger_incident;
use crate::playing_actions::PlayingAction;
use crate::wonder::Wonder;

fn setup(protected_drawer: bool) -> Game {
    let data: GameData = serde_json::from_str(include_str!(
        "../../../tests/test_games/incidents/famine/pestilence.json"
    ))
    .unwrap();
    let cache = Cache::new(&data.options);
    let mut game = Game::from_data(data, cache, GameContext::Play);
    game.plague_rules_from = Some(0);
    if protected_drawer {
        game.player_mut(0).advances.insert(Advance::Sanitation);
    }
    game
}

fn draw(game: Game) -> Game {
    execute_action(
        game,
        Action::Playing(PlayingAction::Advance(AdvanceAction::new(
            Advance::Storage,
            ResourcePile::gold(2),
        ))),
        0,
    )
}

fn finish_protected_drawer_event(game: Game) -> Game {
    assert_eq!(
        game.active_player(),
        1,
        "unprotected opponent still responds"
    );
    execute_action(
        game,
        Action::Response(EventResponse::Payment(vec![ResourcePile::mood_tokens(1)])),
        1,
    )
}

fn restore(game: &Game) -> Game {
    let data = serde_json::from_str(&serde_json::to_string(&game.cloned_data()).unwrap()).unwrap();
    Game::from_data(data, game.cache.clone(), game.context.clone())
}

#[test]
fn protected_drawer_installs_global_plague_and_responses_do_not_expire_it() {
    let game = draw(setup(true));
    let effect = PermanentEffect::PestilenceUntilNextIncident(0);
    assert!(game.permanent_effects.contains(&effect));
    let game = finish_protected_drawer_event(restore(&game));
    assert!(game.events.is_empty());
    assert!(game.permanent_effects.contains(&effect));
    assert!(check_pestilence_construction(&game, game.player(0)).is_ok());
    assert!(check_pestilence_construction(&game, game.player(1)).is_err());
    let view = crate::web_view::view(&game, Some(1));
    let text = view.to_string();
    assert!(text.contains("draws another event"));
}

#[test]
fn plague_expires_only_on_drawers_next_event_including_mausoleum_choice() {
    let game = finish_protected_drawer_event(draw(setup(true)));
    let effect = PermanentEffect::PestilenceUntilNextIncident(0);
    for next_player in [0, 1] {
        for mausoleum in [false, true] {
            let mut next = restore(&game);
            next.incidents_left = vec![13];
            if mausoleum {
                next.player_mut(next_player)
                    .wonders_owned
                    .insert(Wonder::GreatMausoleum);
            }
            trigger_incident(
                &mut next,
                next_player,
                EventOrigin::Advance(Advance::Fishing),
            );
            assert_eq!(next.permanent_effects.contains(&effect), next_player != 0);
        }
    }
}

#[test]
fn plague_blocks_discounted_buildings_and_wonders_but_sanitation_exempts_player() {
    let mut game = setup(false);
    let pos = Position::from_offset("C2");
    assert!(!available_buildings(&game, 0, pos, &[]).is_empty());
    game.permanent_effects
        .push(PermanentEffect::PestilenceUntilNextIncident(1));
    assert!(PlayingActionType::Construct.is_available(&game, 0).is_err());
    assert!(
        available_buildings(
            &game,
            0,
            pos,
            &[
                ConstructDiscount::NoCityActivation,
                ConstructDiscount::NoResourceCost,
            ]
        )
        .is_empty()
    );
    let wonder = Wonder::Pyramids;
    let cost = crate::wonder::wonder_cost(&game, game.player(0), wonder);
    let reason = crate::wonder::can_construct_wonder(
        game.player(0).get_city(pos),
        wonder,
        game.player(0),
        &game,
        cost,
        crate::player::CostTrigger::NoModifiers,
    )
    .err()
    .unwrap();
    assert!(reason.contains("Sanitation"));
    game.player_mut(0).advances.insert(Advance::Sanitation);
    assert!(PlayingActionType::Construct.is_available(&game, 0).is_ok());
    assert!(!available_buildings(&game, 0, pos, &[]).is_empty());
    assert!(
        game.permanent_effects
            .contains(&PermanentEffect::PestilenceUntilNextIncident(1)),
        "one player's Sanitation does not release other players"
    );
}

fn prophet_setup(protected: bool) -> Game {
    let mut game = setup(protected);
    let player = game.player_mut(0);
    player.action_cards = vec![120];
    // Already own the card's entire advance group, so only construction remains.
    for advance in [
        Advance::Myths,
        Advance::Rituals,
        Advance::Priesthood,
        Advance::StateReligion,
    ] {
        player.advances.insert(advance);
    }
    game
}

#[test]
fn plague_also_blocks_great_prophets_direct_temple_construction() {
    for (protected, legacy) in [(false, false), (true, false), (false, true)] {
        let mut game = prophet_setup(protected);
        if legacy {
            game.historical_actions = true;
            game.plague_rules_from = Some(usize::MAX);
            game.permanent_effects.push(PermanentEffect::Pestilence);
        } else {
            game.permanent_effects
                .push(PermanentEffect::PestilenceUntilNextIncident(1));
        }
        let game = execute_action(game, Action::Playing(PlayingAction::ActionCard(120)), 0);
        assert_eq!(game.current_event_handler().is_some(), protected || legacy);
        assert!(
            game.player(0)
                .cities
                .iter()
                .all(|city| city.pieces.temple.is_none())
        );
    }
}

#[test]
fn plague_refunds_a_previously_saved_great_prophet_payment() {
    let game = execute_action(
        prophet_setup(false),
        Action::Playing(PlayingAction::ActionCard(120)),
        0,
    );
    let mut game = execute_action(
        game,
        Action::Response(EventResponse::SelectPositions(vec![Position::from_offset(
            "A1",
        )])),
        0,
    );
    game.permanent_effects
        .push(PermanentEffect::PestilenceUntilNextIncident(1));
    let resources = game.player(0).resources.clone();
    let game = execute_action(
        restore(&game),
        Action::Response(EventResponse::Payment(vec![ResourcePile::gold(3)])),
        0,
    );
    assert_eq!(game.player(0).resources, resources);
    assert!(
        game.player(0)
            .cities
            .iter()
            .all(|city| city.pieces.temple.is_none())
    );
    assert!(game.events.is_empty());
}

#[test]
fn legacy_plague_variant_still_loads_without_inventing_an_expiry_owner() {
    let mut game = setup(false);
    game.permanent_effects
        .push(serde_json::from_str("\"Pestilence\"").unwrap());
    let mut game = restore(&game);
    assert!(check_pestilence_construction(&game, game.player(0)).is_err());
    expire_pestilence(&mut game, 0);
    assert!(
        game.permanent_effects
            .contains(&PermanentEffect::Pestilence)
    );
}

#[test]
fn plague_installation_preserves_legacy_history_but_corrected_history_enforces_it() {
    for (protected, corrected) in [(true, false), (false, false), (true, true), (false, true)] {
        let mut game = setup(protected);
        game.historical_actions = true;
        game.plague_rules_from = Some(if corrected { 0 } else { usize::MAX });
        let mut game = draw(game);
        // Unprotected drawer first pays Myths and reduces the other city's mood.
        if !protected {
            game = execute_action(
                game,
                Action::Response(EventResponse::Payment(vec![ResourcePile::mood_tokens(1)])),
                0,
            );
            game = execute_action(
                game,
                Action::Response(EventResponse::SelectPositions(vec![Position::from_offset(
                    "A1",
                )])),
                0,
            );
        }
        game = finish_protected_drawer_event(game);
        assert_eq!(
            game.permanent_effects
                .contains(&PermanentEffect::Pestilence),
            !corrected && !protected
        );
        assert_eq!(
            game.permanent_effects
                .contains(&PermanentEffect::PestilenceUntilNextIncident(0)),
            corrected
        );
        assert_eq!(
            check_pestilence_construction(&game, game.player(1)).is_ok(),
            !corrected && protected
        );
    }
}

#[test]
fn plague_boundary_survives_undo_redo_and_branching() {
    let mut game = setup(true);
    game.plague_rules_from = None;
    game.player_mut(0).incident_tokens = 3;
    let after = draw(game);
    let boundary = after.plague_rules_from;
    assert!(boundary.is_some());
    let undone = execute_action(after, Action::Undo, 0);
    assert_eq!(undone.plague_rules_from, boundary);
    let redone = execute_action(undone.clone(), Action::Redo, 0);
    assert_eq!(redone.plague_rules_from, boundary);
    let branched = execute_action(
        undone,
        Action::Playing(PlayingAction::Advance(AdvanceAction::new(
            Advance::Fishing,
            ResourcePile::gold(2),
        ))),
        0,
    );
    assert_eq!(branched.plague_rules_from, boundary);
}

#[test]
fn plague_chat_announces_only_real_onset_and_instance_expiry() {
    let mut game = setup(true);
    game.messages.clear();
    let drawer = game.player_name(0);
    let game = draw(game);
    assert_eq!(game.messages.len(), 1);
    let crate::game::GameMessage::Keyed { id, text } = &game.messages[0] else {
        panic!("effect chat must have a deduplication key");
    };
    assert!(id.ends_with("pestilence-start-0"));
    assert_eq!(
        text,
        &format!(
            "{drawer} drew Pestilence: players without Sanitation cannot construct buildings or wonders until that player draws another event."
        )
    );
    let announcement = game.messages.clone();
    let mut game = finish_protected_drawer_event(restore(&game));
    assert_eq!(
        game.messages, announcement,
        "resuming the event must not announce again"
    );
    game.messages.clear();
    expire_pestilence(&mut game, 1);
    assert!(game.messages.is_empty());
    game.permanent_effects
        .push(PermanentEffect::PestilenceUntilNextIncident(1));
    expire_pestilence(&mut game, 0);
    assert_eq!(game.messages.len(), 1);
    assert!(
        game.permanent_effects
            .contains(&PermanentEffect::PestilenceUntilNextIncident(1))
    );
    let crate::game::GameMessage::Keyed { text, .. } = &game.messages[0] else {
        unreachable!()
    };
    assert_eq!(
        text,
        &format!("The Pestilence drawn by {drawer} ended as they drew another event.")
    );
    game.messages.clear();
    expire_pestilence(&mut game, 0);
    assert!(
        game.messages.is_empty(),
        "no announcement without an actual removal"
    );
}

#[test]
fn renewed_plague_has_a_new_id_and_responses_do_not_repeat_announcements() {
    let mut game = setup(true);
    game.messages.clear();
    let game = draw(game);
    let first = game.messages[0].clone();
    let mut game = finish_protected_drawer_event(game);
    game.messages.clear();
    let mut game = restore(&game);
    game.incidents_left = vec![1];
    game.player_mut(0).incident_tokens = 1;
    let mut game = execute_action(
        game,
        Action::Playing(PlayingAction::Advance(AdvanceAction::new(
            Advance::Fishing,
            ResourcePile::gold(2),
        ))),
        0,
    );
    assert_eq!(
        game.messages.len(),
        2,
        "previous instance ends before the new one starts"
    );
    let crate::game::GameMessage::Keyed { id: first_id, .. } = first else {
        unreachable!()
    };
    let crate::game::GameMessage::Keyed { id: end_id, .. } = &game.messages[0] else {
        unreachable!()
    };
    let crate::game::GameMessage::Keyed { id: next_id, .. } = &game.messages[1] else {
        unreachable!()
    };
    assert!(end_id.ends_with("pestilence-end-0"));
    assert!(next_id.ends_with("pestilence-start-0"));
    assert_ne!(&first_id, next_id);
    assert_ne!(end_id, next_id);
    game.messages.clear();
    let game = finish_protected_drawer_event(restore(&game));
    assert!(
        game.messages.is_empty(),
        "drained messages stay drained when the event resumes"
    );
}

#[test]
fn sanitation_chat_requires_an_active_plague() {
    for active in [false, true] {
        let mut game = setup(true);
        // Exercise the incident's existing cleanup listener, without changing
        // when incident listeners are registered in live games.
        pestilence().listeners.init(&mut game, 1);
        game.messages.clear();
        if active {
            game.permanent_effects.push(PermanentEffect::Pestilence);
        }
        crate::log::add_log_action(
            &mut game,
            Action::Response(EventResponse::SelectAdvance(Advance::Sanitation)),
        );
        crate::advance::gain_advance_without_payment(
            &mut game,
            Advance::Sanitation,
            &crate::events::EventPlayer::new(1, EventOrigin::Incident(1)),
            ResourcePile::empty(),
            false,
        );
        assert_eq!(game.messages.len(), usize::from(active));
        if active {
            let crate::game::GameMessage::Keyed { text, .. } = &game.messages[0] else {
                unreachable!()
            };
            assert_eq!(text, "Pestilence ended: all players now have Sanitation.");
        }
    }
}

#[test]
fn plague_replay_boundary_round_trips_and_old_history_defaults_after_its_end() {
    let game = crate::game_api::init(2, "plague-replay-boundary".into(), Default::default());
    let value = serde_json::to_value(game.cloned_data()).unwrap();
    let replayed =
        crate::replay::replay(serde_json::from_value(value.clone()).unwrap(), None).unwrap();
    assert_eq!(replayed.plague_rules_from, Some(0));
    let mut old = value;
    old.as_object_mut().unwrap().remove("plague_rules_from");
    let replayed = crate::replay::replay(serde_json::from_value(old).unwrap(), None).unwrap();
    assert_eq!(
        replayed.plague_rules_from,
        Some(crate::game_api::log_length(&replayed) + 1)
    );
}
