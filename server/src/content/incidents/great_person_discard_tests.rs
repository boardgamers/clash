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
    let marker_patch = crate::undo::clean_patch(
        json_patch::diff(
            &serde_json::json!({"mausoleum_draws_from": 0}),
            &serde_json::json!({"mausoleum_draws_from": 1}),
        )
        .0,
    );
    assert!(marker_patch.is_empty());
}

#[test]
fn mausoleum_boundary_survives_full_partial_replay_and_legacy_branch() {
    use crate::game_api::log_length;
    use crate::game_setup::{GameSetupBuilder, setup_game};
    use crate::replay::replay;

    let game = setup_game(
        &GameSetupBuilder::new(2)
            .seed("mausoleum-draws-history-boundary".into())
            .build(),
    );
    assert_eq!(game.mausoleum_draws_from, Some(0));
    let player = game.active_player();
    let game = execute(game, Action::Playing(PlayingAction::EndTurn), player);
    let first = log_length(&game);
    let player = game.active_player();
    let game = execute(game, Action::Playing(PlayingAction::EndTurn), player);
    let saved = serde_json::to_value(game.cloned_data()).unwrap();
    assert_eq!(saved["mausoleum_draws_from"], 0);
    for cursor in [None, Some(first), Some(log_length(&game))] {
        let reconstructed = replay(serde_json::from_value(saved.clone()).unwrap(), cursor).unwrap();
        assert_eq!(reconstructed.mausoleum_draws_from, Some(0));
    }
    let mut legacy = saved;
    legacy
        .as_object_mut()
        .unwrap()
        .remove("mausoleum_draws_from");
    for cursor in [None, Some(first), Some(log_length(&game))] {
        let reconstructed =
            replay(serde_json::from_value(legacy.clone()).unwrap(), cursor).unwrap();
        assert_eq!(
            reconstructed.mausoleum_draws_from,
            Some(cursor.unwrap_or(log_length(&game)) + 1)
        );
    }
    let branch = replay(serde_json::from_value(legacy).unwrap(), Some(first)).unwrap();
    let player = branch.active_player();
    let branch = execute(branch, Action::Playing(PlayingAction::EndTurn), player);
    assert_eq!(branch.mausoleum_draws_from, Some(first + 1));
    let branch = replay(
        serde_json::from_value(serde_json::to_value(branch.cloned_data()).unwrap()).unwrap(),
        None,
    )
    .unwrap();
    assert_eq!(branch.mausoleum_draws_from, Some(first + 1));
}

#[test]
fn legacy_recorded_two_choice_continuation_is_not_discarded() {
    let mut game = setup(true);
    game.mausoleum_draws_from = Some(usize::MAX);
    game.historical_actions = true;
    game.action_cards_discarded = vec![3, 5];
    game.action_cards_left = vec![4, 6];
    let game = execute(game, Action::Playing(PlayingAction::ActionCard(123)), 0);
    assert_eq!(game.player(0).great_mausoleum_action_cards, 1);
    let game = execute(game, Action::Response(EventResponse::Bool(true)), 0);
    assert_eq!(game.player(0).great_mausoleum_action_cards, 0);
    assert!(matches!(
        game.events.last().unwrap().event_type,
        PersistentEventType::ChooseActionCard
    ));
    let game = execute(game, Action::Response(EventResponse::Bool(true)), 0);
    assert_eq!(game.player(0).action_cards, vec![5, 3]);
    assert!(game.events.is_empty());
}

#[test]
fn legacy_mausoleum_replay_uses_real_transfers_not_unrelated_bool_or_new_draw() {
    use crate::log::{ActionLogAction, current_turn_log};
    use crate::replay::{reconcile_legacy_mausoleum_queue, retained_mausoleum_draws};

    let mut pending = setup(true);
    pending.mausoleum_draws_from = Some(usize::MAX);
    pending.historical_actions = true;
    pending.action_cards_discarded = vec![3, 5];
    pending.action_cards_left = vec![4, 6];
    pending = execute(pending, Action::Playing(PlayingAction::ActionCard(123)), 0);
    assert_eq!(pending.player(0).great_mausoleum_action_cards, 1);
    let first = execute(
        pending.clone(),
        Action::Response(EventResponse::Bool(true)),
        0,
    );
    let second = execute(
        first.clone(),
        Action::Response(EventResponse::Bool(false)),
        0,
    );
    let entries = &current_turn_log(&second).actions;
    let responses: Vec<_> = entries
        .iter()
        .filter(|a| matches!(a.action, Action::Response(_)))
        .collect();
    assert_eq!(responses.len(), 2);
    assert_eq!(retained_mausoleum_draws(&responses, 0, true), 2);
    // These are actual ability-origin card transfers, not invented Wonder-origin entries.
    assert!(responses.iter().all(|a| {
        a.items
            .iter()
            .any(|i| i.origin == EventOrigin::Ability("Great Mausoleum".into()))
    }));
    let mut retained = pending.clone();
    reconcile_legacy_mausoleum_queue(&mut retained, &responses, 0);
    assert_eq!(retained.player(0).great_mausoleum_action_cards, 1);
    // A partial replay stopped before the second response still sees the FULL
    // retained entries. An unrelated Bool in the same response run proves nothing.
    let unrelated = ActionLogAction::new(Action::Response(EventResponse::Bool(true)), 0, None, 0);
    let only_one = [responses[0], &unrelated];
    assert_eq!(retained_mausoleum_draws(&only_one, 0, true), 1);
    reconcile_legacy_mausoleum_queue(&mut retained, &only_one, 0);
    assert_eq!(retained.player(0).great_mausoleum_action_cards, 0);
    let mut next_play = responses[1].clone();
    next_play.action = Action::Playing(PlayingAction::ActionCard(123));
    assert_eq!(
        retained_mausoleum_draws(&[responses[0], &next_play], 0, true),
        1
    );
    // The following unrelated play's own Mausoleum draw must not repair the
    // old queue and cause a third card to be drawn on the first response.
    let mut no_extra = pending;
    reconcile_legacy_mausoleum_queue(&mut no_extra, &[responses[0], &next_play], 0);
    let no_extra = execute(no_extra, Action::Response(EventResponse::Bool(true)), 0);
    assert!(no_extra.events.is_empty());
}

#[test]
fn legacy_empty_discard_queue_cannot_leak_into_next_ordinary_action() {
    use crate::replay::reconcile_legacy_mausoleum_queue;

    let mut game = setup(true);
    game.mausoleum_draws_from = Some(usize::MAX);
    game.historical_actions = true;
    game.action_cards_discarded.clear();
    game.action_cards_left = vec![4, 6, 7];
    game = execute(game, Action::Playing(PlayingAction::ActionCard(123)), 0);
    assert_eq!(game.player(0).action_cards, vec![4]);
    assert_eq!(game.player(0).great_mausoleum_action_cards, 1);
    assert!(game.events.is_empty());
    // If an uninterrupted native history explicitly recorded the deferred
    // automatic draw on EndTurn, retain it while reconstructing that history.
    let mut transfer_action =
        crate::log::ActionLogAction::new(Action::Playing(PlayingAction::EndTurn), 0, None, 0);
    transfer_action.items.push(crate::log::ActionLogItem::new(
        0,
        crate::log::ActionLogEntry::hand_card(
            crate::card::HandCard::ActionCard(6),
            HandCardLocation::DrawPile,
            HandCardLocation::Hand(0),
        ),
        EventOrigin::Ability("Great Mausoleum".into()),
        vec![],
    ));
    let mut retained = game.clone();
    reconcile_legacy_mausoleum_queue(&mut retained, &[&transfer_action], 0);
    assert_eq!(retained.player(0).great_mausoleum_action_cards, 1);
    // An old save serialized here forgets the transient queue. Reconstruction
    // must do the same if no later draw is recorded.
    reconcile_legacy_mausoleum_queue(&mut game, &[], 0);
    assert_eq!(game.player(0).great_mausoleum_action_cards, 0);
    let game = execute(game, Action::Playing(PlayingAction::EndTurn), 0);
    assert_eq!(game.player(0).action_cards, vec![4]);
}

#[test]
fn legacy_deferred_draw_on_ordinary_advance_is_not_confused_with_writings_new_draw() {
    use crate::advance::{Advance, AdvanceAction};
    use crate::log::current_turn_log;
    use crate::replay::reconcile_legacy_mausoleum_queue;

    let mut before = setup(true);
    before.mausoleum_draws_from = Some(usize::MAX);
    before.historical_actions = true;
    before.action_cards_discarded.clear();
    before.action_cards_left = vec![4, 6, 7];
    before = execute(before, Action::Playing(PlayingAction::ActionCard(123)), 0);
    assert_eq!(before.player(0).action_cards, vec![4]);
    assert_eq!(before.player(0).great_mausoleum_action_cards, 1);

    for advance in [Advance::Storage, Advance::Writing] {
        let action = Action::Playing(PlayingAction::Advance(AdvanceAction {
            advance,
            payment: ResourcePile::ideas(2),
        }));
        let mut recorded_before = before.clone();
        if advance == Advance::Writing {
            // BGS reloaded between moves, losing the old queue. Writing creates
            // a new draw; its transfer is not evidence for the lost Elder draw.
            recorded_before.player_mut(0).great_mausoleum_action_cards = 0;
        }
        let recorded = execute(recorded_before, action.clone(), 0);
        assert_eq!(recorded.player(0).action_cards, vec![4, 6]);
        let entry = current_turn_log(&recorded).actions.last().unwrap();
        let mut reconstructed = before.clone();
        reconcile_legacy_mausoleum_queue(&mut reconstructed, &[entry], 0);
        assert_eq!(
            reconstructed.player(0).great_mausoleum_action_cards,
            u8::from(advance == Advance::Storage)
        );
        let replayed = execute(reconstructed, action, 0);
        assert_eq!(
            replayed.player(0).action_cards,
            recorded.player(0).action_cards
        );
        assert_eq!(replayed.action_cards_left, recorded.action_cards_left);
        assert_eq!(replayed.player(0).great_mausoleum_action_cards, 0);
    }
}
