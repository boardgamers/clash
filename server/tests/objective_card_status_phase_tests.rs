use crate::common::{JsonTest, TestAction};
use server::action::Action;
use server::card::HandCard;
use server::content::persistent_events::EventResponse;
use server::playing_actions::PlayingAction;

mod common;

const JSON: JsonTest = JsonTest::child("objective_cards", "status_phase");

#[test]
fn test_large_civ() {
    JSON.test(
        "large_civ",
        vec![
            TestAction::not_undoable(1, Action::Playing(PlayingAction::EndTurn)).skip_json(),
            TestAction::undoable(
                0,
                Action::Response(EventResponse::SelectHandCards(vec![
                    HandCard::ObjectiveCard(4),
                ])),
            )
            .skip_json(),
            TestAction::undoable(
                0,
                Action::Response(EventResponse::SelectHandCards(vec![
                    HandCard::ObjectiveCard(6),
                ])),
            )
            .skip_json(),
            TestAction::undoable(
                0,
                Action::Response(EventResponse::SelectHandCards(vec![
                    HandCard::ObjectiveCard(24),
                ])),
            )
            .skip_json(),
            TestAction::undoable(
                0,
                Action::Response(EventResponse::SelectHandCards(vec![
                    HandCard::ObjectiveCard(1),
                ])),
            )
            .skip_json(),
            TestAction::undoable(
                0,
                Action::Response(EventResponse::SelectHandCards(vec![
                    HandCard::ObjectiveCard(11),
                ])),
            )
            .skip_json(),
            TestAction::undoable(
                0,
                Action::Response(EventResponse::SelectHandCards(vec![
                    HandCard::ObjectiveCard(5),
                ])),
            )
            .skip_json(),
            TestAction::undoable(
                0,
                Action::Response(EventResponse::SelectHandCards(vec![
                    HandCard::ObjectiveCard(9),
                ])),
            )
            .skip_json(),
            TestAction::not_undoable(
                0,
                Action::Response(EventResponse::SelectHandCards(vec![
                    HandCard::ObjectiveCard(7),
                ])),
            ),
        ],
    )
}

#[test]
fn test_colony() {
    // Final status now completes Colony and Outpost without either manual response.
    let game = server::game_api::execute(
        JSON.load_game("colony"),
        Action::Playing(PlayingAction::EndTurn),
        0,
    );
    assert_eq!(game.state, server::game::GameState::Finished);
    assert!(game.events.is_empty());
    assert!(game.player(1).objective_cards.is_empty());
    let completed: Vec<_> = game
        .player(1)
        .completed_objectives
        .iter()
        .map(|o| (o.card, o.name.as_str()))
        .collect();
    assert_eq!(completed, [(17, "Colony"), (32, "Outpost")]);
    assert!(!game.can_undo());
}

#[test]
fn test_standing_army() {
    JSON.test(
        "standing_army",
        vec![
            TestAction::not_undoable(1, Action::Playing(PlayingAction::EndTurn)).skip_json(),
            TestAction::not_undoable(
                0,
                Action::Response(EventResponse::SelectHandCards(vec![
                    HandCard::ObjectiveCard(14),
                ])),
            ),
        ],
    )
}

#[test]
fn colony_does_not_count_distance_through_unexplored_regions() {
    let mut game = JSON.load_game("colony");
    for pos in ["D4", "D5", "D6"] {
        game.map.tiles.insert(
            server::position::Position::from_offset(pos),
            server::map::Terrain::Unexplored,
        );
    }
    let game = server::game_api::execute(game, Action::Playing(PlayingAction::EndTurn), 0);
    assert_eq!(game.state, server::game::GameState::Finished);
    assert!(game.events.is_empty());
    assert_eq!(game.player(1).objective_cards, [17]);
    let completed = &game.player(1).completed_objectives;
    assert_eq!(completed.len(), 1);
    assert_eq!(
        (completed[0].card, completed[0].name.as_str()),
        (32, "Outpost")
    );
}
