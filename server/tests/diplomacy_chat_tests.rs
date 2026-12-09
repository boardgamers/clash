use common::{JsonTest, advance_action, custom_action, payment_response};
use server::action::{Action, execute_action};
use server::advance::Advance;
use server::content::custom_actions::CustomActionType;
use server::content::effects::PermanentEffect;
use server::content::persistent_events::EventResponse;
use server::game::{Game, GameMessage};
use server::movement::{MoveUnits, MovementAction};
use server::player::Player;
use server::playing_actions::PlayingAction;
use server::position::Position;
use server::resource_pile::ResourcePile;

mod common;

fn fixture(name: &str) -> Game {
    let mut game = JsonTest::new("action_cards").load_game(name);
    game.messages.clear();
    game
}

fn reload(game: &Game) -> Game {
    Game::from_data(game.cloned_data(), game.cache.clone(), game.context.clone())
}

fn add_opponents(mut game: Game, count: usize) -> Game {
    // These fixtures have an empty barbarian seat after the two human seats.
    game.players.truncate(2);
    for civilization in ["Egypt", "China"].into_iter().take(count) {
        game.players.push(Player::new(
            game.cache.get_civilization(civilization),
            game.players.len(),
        ));
    }
    game.players.push(Player::new(
        game.cache.get_civilization("Barbarians"),
        game.players.len(),
    ));
    reload(&game)
}

fn play(game: Game, card: u8) -> Game {
    execute_action(game, Action::Playing(PlayingAction::ActionCard(card)), 0)
}

fn pay(game: Game) -> Game {
    execute_action(game, payment_response(ResourcePile::culture_tokens(1)), 0)
}

fn end_turn(game: Game, player: usize) -> Game {
    execute_action(game, Action::Playing(PlayingAction::EndTurn), player)
}

fn effects(game: &Game) -> Vec<(String, String)> {
    game.messages
        .iter()
        .filter_map(|message| match message {
            GameMessage::Keyed { id, text } if id.starts_with("effect-") => {
                Some((id.clone(), text.clone()))
            }
            _ => None,
        })
        .collect()
}

fn assert_undo_redo_after_drain(mut game: Game, player: usize) -> Game {
    let expected = effects(&game);
    assert!(!expected.is_empty());
    game.messages.clear(); // BGS already delivered the announcement.
    let mut undone = execute_action(game, Action::Undo, player);
    undone.messages.clear();
    let redone = execute_action(undone, Action::Redo, player);
    assert_eq!(effects(&redone), expected);
    redone
}

#[test]
fn assassination_waits_for_selected_target_and_has_stable_public_identity() {
    let game = add_opponents(fixture("assassination"), 1);
    let game = play(game, 27);
    assert!(
        effects(&game).is_empty(),
        "Declaration is not a resolved effect"
    );
    let game = pay(game);
    assert!(effects(&game).is_empty(), "No target has been chosen yet");
    let actor = game.player_name(0);
    let target = game.player_name(2);
    let game = execute_action(game, Action::Response(EventResponse::SelectPlayer(2)), 0);
    let messages = effects(&game);
    assert_eq!(messages.len(), 1);
    assert!(messages[0].0.ends_with("-assassination-0-2"));
    assert_eq!(
        messages[0].1,
        format!(
            "{actor} played Assassination against {target}: {target} loses 1 action on their next turn."
        )
    );
    assert!(
        game.permanent_effects
            .contains(&PermanentEffect::AssassinationLoseAction(2))
    );
    assert_undo_redo_after_drain(game, 0);
}

#[test]
fn assassination_turn_effect_is_not_reannounced_and_later_use_has_new_id() {
    let mut game = fixture("assassination");
    game.player_mut(0).action_cards.push(28);
    let mut game = pay(play(reload(&game), 27));
    let first = effects(&game);
    assert_eq!(first.len(), 1);
    game.messages.clear();
    let game = end_turn(game, 0);
    assert_eq!(game.actions_left, 2);
    assert!(
        !game
            .permanent_effects
            .contains(&PermanentEffect::AssassinationLoseAction(1))
    );
    assert!(
        effects(&game).is_empty(),
        "Do not repeat the same effect at turn start"
    );
    let game = end_turn(game, 1);
    let game = pay(play(game, 28));
    let second = effects(&game);
    assert_eq!(second.len(), 1);
    assert_ne!(first[0].0, second[0].0);
    assert_eq!(first[0].1, second[0].1);
    assert_undo_redo_after_drain(game, 0);
}

#[test]
fn negotiations_announces_directional_restrictions_and_actual_expiration() {
    let game = fixture("negotiations");
    let actor = game.player_name(0);
    let target = game.player_name(1);
    let game = play(game, 23);
    assert!(effects(&game).is_empty());
    let game = pay(game);
    assert_eq!(
        effects(&game)[0].1,
        format!(
            "{actor} started Negotiations with {target}: {actor} may not attack {target} this turn; {target} may not attack {actor} on their next turn."
        )
    );
    let mut game = assert_undo_redo_after_drain(game, 0);
    game.messages.clear();
    let game = end_turn(game, 0);
    assert!(effects(&game).is_empty());
    assert!(game.permanent_effects.iter().any(|effect| matches!(
        effect, PermanentEffect::Negotiations(n) if n.remaining_turns == 1
    )));
    let game = end_turn(game, 1);
    let messages = effects(&game);
    assert_eq!(messages.len(), 1);
    assert!(messages[0].0.ends_with("-negotiations-end-0-1"));
    assert_eq!(
        messages[0].1,
        format!("Negotiations between {actor} and {target} have ended.")
    );
    assert!(
        !game
            .permanent_effects
            .iter()
            .any(|e| matches!(e, PermanentEffect::Negotiations(_)))
    );
}

#[test]
fn negotiations_expiration_uses_removed_pair_not_current_players_first_partner() {
    let mut game = add_opponents(fixture("negotiations"), 2);
    // The existing resolver decrements all negotiations when a participant starts
    // a turn. Do not silently change that mechanic as part of chat attribution.
    for (actor, target, remaining_turns) in [(0, 1, 2), (2, 3, 1)] {
        game.permanent_effects.push(
            serde_json::from_value(serde_json::json!({
                "Negotiations": {
                    "active_player": actor,
                    "passive_player": target,
                    "remaining_turns": remaining_turns
                }
            }))
            .unwrap(),
        );
    }
    let expected = format!(
        "Negotiations between {} and {} have ended.",
        game.player_name(2),
        game.player_name(3)
    );
    let game = end_turn(game, 0);
    let messages = effects(&game);
    assert_eq!(messages.len(), 1);
    assert!(messages[0].0.ends_with("-negotiations-end-2-3"));
    assert_eq!(messages[0].1, expected);
    assert_eq!(
        game.permanent_effects
            .iter()
            .filter(|e| matches!(e, PermanentEffect::Negotiations(_)))
            .count(),
        1
    );
}

fn diplomat_offer() -> Game {
    let mut game = JsonTest::child("incidents", "great_persons").load_game("great_diplomat");
    game.messages.clear();
    let game = execute_action(
        game,
        advance_action(Advance::Storage, ResourcePile::food(2)),
        0,
    );
    assert!(effects(&game).is_empty());
    game
}

fn diplomat() -> Game {
    pay(diplomat_offer())
}

#[test]
fn private_great_diplomat_purchase_plan_does_not_announce_a_treaty() {
    let game = diplomat_offer();
    let offer = server::early_choices::offers(&game, 1)
        .into_iter()
        .find(|offer| offer.title == "Great Diplomat")
        .expect("other player can precommit a purchase");
    let response = offer
        .options
        .into_iter()
        .find(|option| option.label.starts_with("Take if offered"))
        .expect("other player has enough culture")
        .response;
    let before = server::game_api::log_length(&game);
    let game = execute_action(
        game,
        Action::QueueChoice {
            key: offer.key,
            response: Some(response),
        },
        1,
    );
    assert_eq!(server::game_api::log_length(&game), before);
    assert!(effects(&game).is_empty());
    assert!(reload(&game).messages.is_empty());
    let game = pay(game);
    assert_eq!(effects(&game).len(), 1);
    assert!(effects(&game)[0].0.ends_with("-great-diplomat-start-0-1"));
}

#[test]
fn off_turn_diplomat_buyer_announces_only_after_explicit_partner_choice() {
    let game = JsonTest::child("incidents", "great_persons").load_game("great_diplomat");
    let mut game = add_opponents(game, 1);
    game.messages.clear();
    let game = execute_action(
        game,
        advance_action(Advance::Storage, ResourcePile::food(2)),
        0,
    );
    let offer = server::early_choices::offers(&game, 1)
        .into_iter()
        .find(|offer| offer.title == "Great Diplomat")
        .unwrap();
    let response = offer
        .options
        .into_iter()
        .find(|option| option.label.starts_with("Take if offered"))
        .unwrap()
        .response;
    let game = execute_action(
        game,
        Action::QueueChoice {
            key: offer.key,
            response: Some(response),
        },
        1,
    );
    assert!(effects(&game).is_empty());
    // The drawer declines; the authoritative settlement path consumes the
    // off-turn player's private purchase plan before waiting for a partner.
    let game =
        server::board_history::execute(game, payment_response(ResourcePile::empty()), 0).unwrap();
    assert_eq!(game.active_player(), 1);
    assert!(
        effects(&game).is_empty(),
        "the buyer has not selected a partner yet"
    );
    let buyer = game.player_name(1);
    let partner = game.player_name(2);
    let game = execute_action(game, Action::Response(EventResponse::SelectPlayer(2)), 1);
    let messages = effects(&game);
    assert_eq!(messages.len(), 1);
    assert!(messages[0].0.ends_with("-great-diplomat-start-1-2"));
    assert_eq!(
        messages[0].1,
        format!(
            "{buyer} established a Great Diplomat treaty with {partner}: either player must pay the other 2 culture tokens to attack them, ending the treaty."
        )
    );
}

#[test]
fn great_diplomat_start_and_owner_end_name_both_players_and_survive_redo() {
    let game = diplomat();
    let actor = game.player_name(0);
    let target = game.player_name(1);
    let messages = effects(&game);
    assert_eq!(messages.len(), 1);
    assert!(messages[0].0.ends_with("-great-diplomat-start-0-1"));
    assert_eq!(
        messages[0].1,
        format!(
            "{actor} established a Great Diplomat treaty with {target}: either player must pay the other 2 culture tokens to attack them, ending the treaty."
        )
    );
    let mut game = assert_undo_redo_after_drain(game, 0);
    game.messages.clear();
    let game = execute_action(
        game,
        custom_action(CustomActionType::EndDiplomaticRelations),
        0,
    );
    let messages = effects(&game);
    assert_eq!(messages.len(), 1);
    assert!(messages[0].0.ends_with("-great-diplomat-end-0-1"));
    assert_eq!(
        messages[0].1,
        format!("{actor} ended the Great Diplomat treaty with {target}.")
    );
    assert!(
        !game
            .permanent_effects
            .iter()
            .any(|e| matches!(e, PermanentEffect::DiplomaticRelations(_)))
    );
    assert_undo_redo_after_drain(game, 0);
}

#[test]
fn attacking_breaks_great_diplomat_treaty_with_public_payment_summary() {
    for attacker in [0, 1] {
        let mut game = diplomat();
        game.messages.clear();
        if attacker == 1 {
            game.player_mut(1).advances.insert(Advance::Tactics);
            game = end_turn(reload(&game), 0);
        }
        let defender = 1 - attacker;
        let actor = game.player_name(attacker);
        let target = game.player_name(defender);
        let destination = if attacker == 0 { "B1" } else { "C2" };
        let game = execute_action(
            game,
            Action::Movement(MovementAction::Move(MoveUnits::new(
                vec![0],
                Position::from_offset(destination),
                None,
                ResourcePile::culture_tokens(2),
            ))),
            attacker,
        );
        let messages = effects(&game);
        assert_eq!(messages.len(), 1);
        assert!(
            messages[0]
                .0
                .ends_with(&format!("-great-diplomat-attack-{attacker}-{defender}"))
        );
        assert_eq!(
            messages[0].1,
            format!(
                "{actor} broke the Great Diplomat treaty by attacking {target} and paid them 2 culture tokens."
            )
        );
        assert!(
            !game
                .permanent_effects
                .iter()
                .any(|e| matches!(e, PermanentEffect::DiplomaticRelations(_)))
        );
    }
}

#[test]
fn seeded_replay_does_not_backfill_effect_chat() {
    // Find a genuine starting hand rather than injecting a card that replay
    // could not reproduce from the seed.
    let (mut game, actor, card) = (0..200)
        .find_map(|seed| {
            let game = server::game_api::init(2, format!("effect-chat-{seed}"), Default::default());
            let actor = game.active_player();
            let card = game
                .player(actor)
                .action_cards
                .iter()
                .copied()
                .find(|card| matches!(card, 27 | 28))?;
            Some((game, actor, card))
        })
        .expect("a seeded starting hand contains Assassination");
    game = execute_action(
        game,
        advance_action(Advance::Arts, ResourcePile::food(2)),
        actor,
    );
    game.messages.clear();
    game = execute_action(
        game,
        Action::Playing(PlayingAction::ActionCard(card)),
        actor,
    );
    game = execute_action(
        game,
        payment_response(ResourcePile::culture_tokens(1)),
        actor,
    );
    assert_eq!(effects(&game).len(), 1);
    let data = serde_json::from_value(serde_json::to_value(game.cloned_data()).unwrap()).unwrap();
    let replayed = server::replay::replay(data, None).unwrap();
    assert_eq!(replayed.permanent_effects, game.permanent_effects);
    assert!(
        replayed.messages.is_empty(),
        "replay must not backfill chat"
    );
}

#[test]
fn reloading_resolved_effects_does_not_create_new_announcements() {
    for mut game in [
        pay(play(fixture("assassination"), 27)),
        pay(play(fixture("negotiations"), 23)),
        diplomat(),
    ] {
        assert_eq!(effects(&game).len(), 1);
        game.messages.clear();
        let game = reload(&game);
        assert!(game.messages.is_empty());
        let game = reload(&game);
        assert!(game.messages.is_empty());
    }
}
