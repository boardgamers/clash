use super::great_persons::{incident_for_card, normalize_great_person_discards};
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
    game.great_person_discard_from = Some(0);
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
    assert!(game.player(0).action_cards.contains(&4));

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
fn legacy_discard_repair_preserves_known_order_and_does_not_duplicate_cards() {
    let mut game = setup(true);
    game.great_person_discard_from = None;
    game.action_cards_discarded = vec![125, 3, 119, 125, 123, 120, 121];
    game.incidents_discarded = vec![13, 20];
    game.incidents_left = vec![14, 21];
    game.player_mut(0).action_cards = vec![123];
    let historical = restore(&game, GameContext::Replay);
    assert_eq!(
        historical.action_cards_discarded,
        game.action_cards_discarded
    );
    assert_eq!(historical.incidents_discarded, game.incidents_discarded);
    let game = restore(&game, GameContext::Play);
    assert_eq!(game.undo_limit, game.log_index);
    assert!(!game.can_undo());
    assert_eq!(game.action_cards_discarded, vec![3]);
    assert_eq!(game.incidents_discarded, vec![25, 19, 13, 20]);
    assert_eq!(game.incidents_left, vec![14, 21]);
    let again = restore(&game, GameContext::Play);
    assert_eq!(again.incidents_discarded, game.incidents_discarded);
    assert_eq!(again.action_cards_discarded, game.action_cards_discarded);
}

#[test]
fn legacy_pending_mausoleum_action_prompt_is_repaired_even_if_pile_becomes_empty() {
    for ordinary_card in [false, true] {
        let mut game = setup(true);
        game.historical_actions = true;
        game.great_person_discard_from = None;
        game.action_cards_discarded = if ordinary_card {
            vec![3, 125]
        } else {
            vec![125]
        };
        choose_action(&mut game);
        let game = restore(&game, GameContext::Play);
        let text = crate::web_view::view(&game, Some(0))["choiceDecision"].to_string();
        assert!(!text.contains("Great Merchant"));
        if !ordinary_card {
            assert!(text.contains("Draw from deck"));
            assert!(!text.contains("Draw from discard pile"));
            assert!(!text.contains("Take the displayed card."));
            let declined = execute(
                game.clone(),
                Action::Response(EventResponse::Bool(false)),
                0,
            );
            assert!(declined.player(0).action_cards.contains(&4));
            assert!(!declined.player(0).action_cards.contains(&125));
        }
        let game = execute(game, Action::Response(EventResponse::Bool(true)), 0);
        assert!(!game.player(0).action_cards.contains(&125));
        assert!(
            game.player(0)
                .action_cards
                .contains(&if ordinary_card { 3 } else { 4 })
        );
        assert_eq!(game.incidents_discarded, vec![25, 13]);
    }
}

#[test]
fn historical_discards_keep_old_layout_until_the_saved_boundary() {
    for corrected in [false, true] {
        let mut game = setup(false);
        game.historical_actions = true;
        game.great_person_discard_from = if corrected { Some(0) } else { None };
        game.player_mut(0).action_cards = vec![125];
        discard_action_card(
            &mut game,
            0,
            125,
            &origin(),
            HandCardLocation::PlayToDiscard,
        );
        assert_eq!(game.action_cards_discarded.contains(&125), !corrected);
        assert_eq!(game.incidents_discarded.contains(&25), corrected);
        normalize_great_person_discards(&mut game);
        assert_eq!(game.action_cards_discarded.contains(&125), !corrected);
    }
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
fn legacy_history_and_corrected_branch_replay_with_independent_discard_boundary() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/legacy_architect_170.json"
    ))
    .unwrap();
    let before = fixture["before"].as_u64().unwrap() as usize;
    let old = crate::replay::replay(
        serde_json::from_value(fixture["history"].clone()).unwrap(),
        None,
    )
    .unwrap();
    assert!(!old.action_cards_discarded.contains(&155));
    assert!(old.incidents_discarded.contains(&55));
    assert_eq!(
        old.great_person_discard_from,
        Some(crate::game_api::log_length(&old) + 1)
    );
    let branch = crate::replay::replay(
        serde_json::from_value(fixture["history"].clone()).unwrap(),
        Some(before),
    )
    .unwrap();
    let branch = execute(branch, Action::Playing(PlayingAction::ActionCard(155)), 1);
    assert!(!branch.action_cards_discarded.contains(&155));
    assert!(branch.incidents_discarded.contains(&55));
    assert_eq!(branch.great_person_discard_from, Some(before + 1));
    let branch = execute(
        branch,
        Action::Response(EventResponse::Payment(vec![ResourcePile::new(
            3, 2, 7, 0, 0, 0, 2,
        )])),
        1,
    );
    let data =
        serde_json::from_str(&serde_json::to_string(&branch.cloned_data()).unwrap()).unwrap();
    let replayed = crate::replay::replay(data, None).unwrap();
    assert_eq!(replayed.incidents_discarded, branch.incidents_discarded);
    assert_eq!(
        replayed.action_cards_discarded,
        branch.action_cards_discarded
    );
    assert_eq!(replayed.great_person_discard_from, Some(before + 1));
}

#[test]
fn legacy_architect_pending_repair_seals_obsolete_undo_patches() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/legacy_architect_170.json"
    ))
    .unwrap();
    let pending = crate::replay::replay(
        serde_json::from_value(fixture["history"].clone()).unwrap(),
        Some(fixture["pending"].as_u64().unwrap() as usize),
    )
    .unwrap();
    assert_eq!(pending.actions_left, 3);
    assert!(pending.incidents_discarded.contains(&55));
    assert!(!pending.action_cards_discarded.contains(&155));
    assert!(!pending.can_undo());
    assert_eq!(pending.undo_limit, pending.log_index);
}

#[test]
fn legacy_architect_redo_from_unrepaired_cursor_retains_old_discard_and_cost_policy() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/legacy_architect_170.json"
    ))
    .unwrap();
    let pending_index = fixture["pending"].as_u64().unwrap() as usize;
    let mut before = crate::replay::replay(
        serde_json::from_value(fixture["history"].clone()).unwrap(),
        Some(fixture["before"].as_u64().unwrap() as usize),
    )
    .unwrap();
    // Reconstruct a real legacy save with the card and its payment undone.
    // Historical context is only used to generate the old recorded actions and
    // patches; the serialized cursor below is loaded in normal live context.
    before.context = GameContext::Replay;
    before.historical_actions = true;
    before.great_person_discard_from = Some(pending_index + 2);
    before.great_architect_action_cost_from = Some(pending_index + 2);
    let card = Action::Playing(PlayingAction::ActionCard(155));
    let payment = Action::Response(EventResponse::Payment(vec![ResourcePile::new(
        3, 2, 7, 0, 0, 0, 2,
    )]));
    let pending = execute(before, card.clone(), 1);
    assert!(pending.action_cards_discarded.contains(&155));
    let built = execute(pending, payment, 1);
    assert_eq!(built.actions_left, 3);
    let pending = execute(built, Action::Undo, 1);
    let undone = execute(pending, Action::Undo, 1);
    let undone = restore(&undone, GameContext::Play);
    assert!(undone.can_redo());
    assert!(undone.player(1).action_cards.contains(&155));
    let redone = execute(undone.clone(), Action::Redo, 1);
    assert_eq!(redone.actions_left, 3);
    assert!(redone.action_cards_discarded.contains(&155));
    assert!(!redone.incidents_discarded.contains(&55));
    assert!(redone.can_redo());
    let built = execute(redone, Action::Redo, 1);
    assert_eq!(built.actions_left, 3);
    assert!(built.player(1).wonders_built.contains(&Wonder::GreatWall));
    let migrated = restore(&built, GameContext::Play);
    assert!(migrated.incidents_discarded.contains(&55));
    assert!(!migrated.action_cards_discarded.contains(&155));
    assert!(!migrated.can_undo());

    let branch = execute(undone, card, 1);
    assert_eq!(branch.actions_left, 2);
    assert!(branch.incidents_discarded.contains(&55));
    assert!(!branch.action_cards_discarded.contains(&155));
    assert_eq!(branch.great_person_discard_from, Some(pending_index));
    assert_eq!(branch.great_architect_action_cost_from, Some(pending_index));
}
