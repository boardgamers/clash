use super::great_persons::incident_for_card;
use crate::action::{Action, after_action};
use crate::action_card::{discard_action_card, gain_action_card_from_pile};
use crate::cache::Cache;
use crate::card::HandCardLocation;
use crate::content::persistent_events::{EventResponse, PersistentEventType};
use crate::events::{EventOrigin, EventPlayer};
use crate::game::{Game, GameContext};
use crate::game_api::execute;
use crate::game_data::GameData;
use crate::incident::{draw_and_discard_incident_card_from_pile, trigger_incident};
use crate::playing_actions::PlayingAction;
use crate::resource_pile::ResourcePile;
use crate::wonder::Wonder;

fn setup(mausoleum: bool) -> Game {
    let data: GameData = serde_json::from_str(include_str!(
        "../../../tests/test_games/wonders/great_mausoleum.json"
    ))
    .unwrap();
    let cache = Cache::new(&data.options);
    let mut game = Game::from_data(data, cache, GameContext::Play);
    if !mausoleum {
        game.player_mut(0)
            .wonders_owned
            .remove(Wonder::GreatMausoleum);
        game.player_mut(0).cities[0].pieces.wonders.clear();
    }
    game.action_cards_discarded = vec![3];
    game.incidents_discarded = vec![13];
    game.incidents_left = vec![14];
    game.action_cards_left = vec![4, 5];
    crate::log::add_log_action(&mut game, Action::Playing(PlayingAction::EndTurn));
    game
}

fn origin() -> EventOrigin {
    EventOrigin::Ability("Great Person discard regression".to_string())
}

fn restore(game: &Game, context: GameContext) -> Game {
    let data = serde_json::from_str(&serde_json::to_string(&game.cloned_data()).unwrap()).unwrap();
    Game::from_data(data, game.cache.clone(), context)
}

fn choose_action(game: &mut Game) {
    gain_action_card_from_pile(game, &EventPlayer::new(0, origin()));
    after_action(game, 0);
}

#[test]
fn all_great_people_discard_as_events_for_play_and_other_discards() {
    for mausoleum in [false, true] {
        for destination in [
            HandCardLocation::PlayToDiscard,
            HandCardLocation::DiscardPile,
        ] {
            let base = setup(mausoleum);
            let cards: Vec<_> = base
                .cache
                .get_incidents()
                .iter()
                .filter_map(|i| i.action_card.as_ref().map(|c| (c.id, i.id)))
                .collect();
            assert_eq!(cards.len(), 13);
            for (card, event) in cards {
                let mut game = base.clone();
                game.player_mut(0).action_cards = vec![card];
                discard_action_card(&mut game, 0, card, &origin(), destination.clone());
                assert!(game.player(0).action_cards.is_empty());
                assert_eq!(game.action_cards_discarded, vec![3]);
                assert_eq!(
                    game.incidents_discarded,
                    if mausoleum {
                        vec![event, 13]
                    } else {
                        vec![13, event]
                    }
                );
                assert_eq!(incident_for_card(&game, card), Some(event));
            }
        }
    }
}

#[test]
fn ordinary_action_discards_stay_in_the_action_pile() {
    for mausoleum in [false, true] {
        let mut game = setup(mausoleum);
        game.player_mut(0).action_cards = vec![5];
        discard_action_card(&mut game, 0, 5, &origin(), HandCardLocation::DiscardPile);
        assert_eq!(
            game.action_cards_discarded,
            if mausoleum { vec![5, 3] } else { vec![3, 5] }
        );
        assert_eq!(game.incidents_discarded, vec![13]);
    }
}

#[test]
fn playing_great_person_does_not_make_it_an_action_discard_choice() {
    let mut game = setup(true);
    // Elder Statesman draws action cards as its effect, reproducing the report.
    game.action_cards_discarded.clear();
    let game = execute(game, Action::Playing(PlayingAction::ActionCard(123)), 0);
    assert!(!game.player(0).action_cards.contains(&123));
    assert_eq!(game.action_cards_discarded, Vec::<u8>::new());
    assert_eq!(game.incidents_discarded, vec![23, 13]);
    assert_eq!(game.player(0).action_cards, vec![4, 5]);
    assert_eq!(game.player(0).great_mausoleum_action_cards, 0);

    assert!(
        !game
            .events
            .iter()
            .any(|e| matches!(e.event_type, PersistentEventType::ChooseActionCard))
    );
}

#[test]
fn mausoleum_action_choice_draws_only_the_action_top_and_can_decline() {
    for accept in [false, true] {
        let mut game = setup(true);
        game.player_mut(0).action_cards = vec![125];
        discard_action_card(&mut game, 0, 125, &origin(), HandCardLocation::DiscardPile);
        choose_action(&mut game);
        let view = crate::web_view::view(&game, Some(0));
        assert_eq!(
            view["choiceDecision"]["preview"]["name"],
            game.cache.get_action_card(3).civil_card.name
        );
        let game = execute(game, Action::Response(EventResponse::Bool(accept)), 0);
        assert_eq!(
            game.player(0).action_cards,
            vec![if accept { 3 } else { 4 }]
        );
        assert_eq!(game.incidents_discarded, vec![25, 13]);
    }
}

#[test]
fn mausoleum_event_choice_resolves_great_person_purchase_not_a_free_action_draw() {
    let mut game = setup(true);
    game.players.push(crate::player::Player::new(
        game.cache.get_civilization("Barbarians"),
        game.players.len(),
    ));
    game.player_mut(1).action_cards = vec![125];
    discard_action_card(&mut game, 1, 125, &origin(), HandCardLocation::DiscardPile);
    assert_eq!(game.incidents_discarded, vec![13, 25]);
    trigger_incident(&mut game, 0, origin());
    let view = crate::web_view::view(&game, Some(0));
    assert_eq!(view["choiceDecision"]["preview"]["name"], "Great Merchant");
    let game = execute(game, Action::Response(EventResponse::Bool(true)), 0);
    assert!(!game.player(0).action_cards.contains(&125));
    let culture = game.player(0).resources.culture_tokens;
    let game = execute(
        game,
        Action::Response(EventResponse::Payment(vec![ResourcePile::culture_tokens(
            1,
        )])),
        0,
    );
    assert!(game.player(0).action_cards.contains(&125));
    assert_eq!(game.player(0).resources.culture_tokens, culture - 1);
    assert!(!game.incidents_discarded.contains(&25));
    assert!(!game.action_cards_discarded.contains(&125));
}

#[test]
fn discarded_great_people_reenter_event_deck_but_held_people_do_not() {
    let mut game = setup(false);
    game.player_mut(0).action_cards = vec![125, 123];
    discard_action_card(&mut game, 0, 125, &origin(), HandCardLocation::DiscardPile);
    game.incidents_left.clear();
    let drawn = draw_and_discard_incident_card_from_pile(&mut game, &EventPlayer::new(0, origin()));
    assert!(drawn == 25 || game.incidents_left.contains(&25));
    assert_ne!(drawn, 23);
    assert!(!game.incidents_left.contains(&23));
}

#[test]
fn corrected_play_survives_reload_undo_and_redo() {
    let game = execute(
        setup(true),
        Action::Playing(PlayingAction::ActionCard(123)),
        0,
    );
    assert!(game.can_undo());
    assert_eq!(game.incidents_discarded, vec![23, 13]);
    assert_eq!(game.action_cards_discarded, vec![3]);
    let game = restore(&game, GameContext::Play);
    let game = execute(game, Action::Undo, 0);
    assert!(game.player(0).action_cards.contains(&123));
    assert_eq!(game.incidents_discarded, vec![13]);
    assert_eq!(game.action_cards_discarded, vec![3]);
    let game = execute(game, Action::Redo, 0);
    assert!(!game.player(0).action_cards.contains(&123));
    assert_eq!(game.incidents_discarded, vec![23, 13]);
    assert_eq!(game.action_cards_discarded, vec![3]);
}

#[test]
fn elder_statesman_queues_two_independent_mausoleum_choices_across_reload() {
    for first in [false, true] {
        for second in [false, true] {
            let mut game = setup(true);
            game.action_cards_discarded = vec![3, 5];
            game.action_cards_left = vec![4, 6];
            game = execute(game, Action::Playing(PlayingAction::ActionCard(123)), 0);
            assert_eq!(game.player(0).great_mausoleum_action_cards, 1);
            assert!(matches!(
                game.events.last().unwrap().event_type,
                PersistentEventType::ChooseActionCard
            ));
            let clone = game.clone();
            assert_eq!(clone.player(0).great_mausoleum_action_cards, 1);
            let saved = serde_json::to_value(game.cloned_data()).unwrap();
            assert_eq!(saved["players"][0]["great_mausoleum_action_cards"], 1);
            game = restore(&game, GameContext::Play);
            game = execute(game, Action::Response(EventResponse::Bool(first)), 0);
            assert_eq!(game.player(0).great_mausoleum_action_cards, 0);
            assert!(matches!(
                game.events.last().unwrap().event_type,
                PersistentEventType::ChooseActionCard
            ));
            assert_eq!(game.action_cards_discarded.len(), if first { 1 } else { 2 });
            game = restore(&game, GameContext::Play);
            game = execute(game, Action::Response(EventResponse::Bool(second)), 0);
            assert!(game.events.is_empty());
            assert_eq!(game.player(0).great_mausoleum_action_cards, 0);
            assert_eq!(
                game.player(0).action_cards,
                vec![
                    if first { 5 } else { 4 },
                    if second {
                        if first { 3 } else { 5 }
                    } else {
                        if first { 4 } else { 6 }
                    }
                ]
            );
            assert_eq!(
                game.action_cards_discarded.len(),
                2 - usize::from(first) - usize::from(second)
            );
            assert!(
                serde_json::to_value(game.cloned_data()).unwrap()["players"][0]
                    .get("great_mausoleum_action_cards")
                    .is_none()
            );
        }
    }
}

#[test]
fn elder_statesman_drains_empty_discard_and_respects_single_remaining_choice() {
    let mut empty = setup(true);
    empty.action_cards_discarded.clear();
    empty.action_cards_left = vec![4, 6];
    let empty = execute(empty, Action::Playing(PlayingAction::ActionCard(123)), 0);
    assert!(empty.events.is_empty());
    assert_eq!(empty.player(0).action_cards, vec![4, 6]);
    assert_eq!(empty.player(0).great_mausoleum_action_cards, 0);

    let mut one = setup(true);
    one.action_cards_discarded = vec![3];
    one.action_cards_left = vec![4, 6];
    let one = execute(one, Action::Playing(PlayingAction::ActionCard(123)), 0);
    assert_eq!(one.player(0).great_mausoleum_action_cards, 1);
    let one = execute(
        restore(&one, GameContext::Play),
        Action::Response(EventResponse::Bool(true)),
        0,
    );
    assert_eq!(one.player(0).action_cards, vec![3, 4]);
    assert!(one.events.is_empty());
    assert_eq!(one.player(0).great_mausoleum_action_cards, 0);

    let mut no_wonder = setup(false);
    no_wonder.action_cards_discarded = vec![3, 5];
    no_wonder.action_cards_left = vec![4, 6];
    let no_wonder = execute(
        no_wonder,
        Action::Playing(PlayingAction::ActionCard(123)),
        0,
    );
    assert_eq!(no_wonder.player(0).action_cards, vec![4, 6]);
    assert!(no_wonder.events.is_empty());
    assert_eq!(no_wonder.action_cards_discarded, vec![3, 5]);
}

#[test]
fn pending_draws_survive_clone_and_undo_patches_and_old_saves_default_to_zero() {
    let mut game = setup(true);
    game.action_cards_discarded = vec![3, 5];
    game.action_cards_left = vec![4, 6];
    let game = execute(game, Action::Playing(PlayingAction::ActionCard(123)), 0);
    assert_eq!(game.clone().player(0).great_mausoleum_action_cards, 1);
    let mut old = serde_json::to_value(game.cloned_data()).unwrap();
    old["players"][0]
        .as_object_mut()
        .unwrap()
        .remove("great_mausoleum_action_cards");
    let old = restore(
        &Game::from_data(
            serde_json::from_value(old).unwrap(),
            game.cache.clone(),
            GameContext::Play,
        ),
        GameContext::Play,
    );
    assert_eq!(old.player(0).great_mausoleum_action_cards, 0);
    // Draws disclose a hidden card, so this response is not undoable. Its
    // counter must nevertheless remain in ordinary undo snapshots/patches.
    let next = execute(
        game.clone(),
        Action::Response(EventResponse::Bool(false)),
        0,
    );
    let before = crate::undo::diff_snapshot(&game);
    let after = crate::undo::diff_snapshot(&next);
    let patch = crate::undo::clean_patch(json_patch::diff(&after, &before).0);
    assert!(
        patch
            .iter()
            .any(|op| op.path().as_str().contains("great_mausoleum_action_cards"))
    );
    let mut reverted = after;
    json_patch::patch(&mut reverted, &json_patch::Patch(patch)).unwrap();
    assert_eq!(reverted["players"][0]["great_mausoleum_action_cards"], 1);
}
