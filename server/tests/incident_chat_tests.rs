use common::{JsonTest, advance_action, move_action, payment_response};
use server::action::{Action, execute_action};
use server::advance::Advance;
use server::card::HandCard;
use server::content::persistent_events::EventResponse;
use server::game::{Game, GameMessage};
use server::position::Position;
use server::resource_pile::ResourcePile;

mod common;

fn text(game: &Game, suffix: &str) -> String {
    let messages: Vec<_> = game
        .messages
        .iter()
        .filter_map(|message| match message {
            GameMessage::Keyed { id, text } if id.ends_with(suffix) => Some(text.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(messages.len(), 1, "exactly one {suffix} announcement");
    messages[0].clone()
}

fn draw(name: &str) -> Game {
    let mut game = JsonTest::child("incidents", "trojan").load_game(name);
    game.messages.clear();
    execute_action(
        game,
        advance_action(Advance::Storage, ResourcePile::gold(2)),
        0,
    )
}

#[test]
fn trojan_horse_chat_announces_availability_and_paid_activation_only() {
    let mut game = draw("trojan_horse");
    let attacker = game.player_name(0);
    let defender = game.player_name(1);
    assert_eq!(
        text(&game, "trojan-horse-start-0"),
        format!(
            "{attacker} drew Trojan Horse: any player attacking another player's defended city by land may pay 1 wood and 1 culture token to gain 1 victory point and deny the defender tactics cards in the first round."
        )
    );
    game.messages.clear();
    let game = execute_action(
        game,
        move_action(vec![0, 1, 2, 3, 4, 5], Position::from_offset("C1")),
        0,
    );
    assert!(
        game.messages.is_empty(),
        "the payment prompt is not activation"
    );
    let declined = execute_action(game.clone(), payment_response(ResourcePile::empty()), 0);
    assert!(declined.messages.is_empty(), "declining does not spam chat");
    let game = execute_action(
        game,
        payment_response(ResourcePile::culture_tokens(1) + ResourcePile::gold(1)),
        0,
    );
    assert_eq!(
        text(&game, "trojan-horse-used-0-1"),
        format!(
            "{attacker} activated Trojan Horse against {defender} and gained 1 victory point. The defender cannot use tactics cards in the first round."
        )
    );
    assert_eq!(game.messages.len(), 1);
}

#[test]
fn solar_eclipse_chat_names_combatants_and_point_recipient() {
    let mut game = draw("solar_eclipse");
    let attacker = game.player_name(0);
    let defender = game.player_name(1);
    assert_eq!(
        text(&game, "solar-eclipse-start-0"),
        format!(
            "{attacker} drew Solar Eclipse: the next land battle between players ends after the first round. The winner gains 1 victory point (defender if tied)."
        )
    );
    game.messages.clear();
    let game = execute_action(
        game,
        move_action(vec![0, 1, 2, 3, 4, 5], Position::from_offset("C1")),
        0,
    );
    assert!(
        game.messages.is_empty(),
        "battle has not resolved its first round"
    );
    let game = execute_action(
        game,
        Action::Response(EventResponse::SelectHandCards(vec![HandCard::ActionCard(
            17,
        )])),
        1,
    );
    let winner = game
        .players
        .iter()
        .find(|player| {
            player
                .special_victory_points
                .iter()
                .any(|vp| vp.origin == server::events::EventOrigin::Incident(41))
        })
        .unwrap();
    assert_eq!(
        text(&game, "solar-eclipse-used-0-1"),
        format!(
            "Solar Eclipse ended the battle between {attacker} and {defender} after one round. {} gained 1 victory point.",
            game.player_name(winner.index)
        )
    );
    assert_eq!(game.messages.len(), 1);
    let reloaded = Game::from_data(game.cloned_data(), game.cache.clone(), game.context.clone());
    assert_eq!(
        reloaded.messages, game.messages,
        "loading cannot add announcements"
    );
}
