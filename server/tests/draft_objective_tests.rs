use serde_json::{Value, json};
use server::action::Action;
use server::cache::Cache;
use server::card::HandCard;
use server::content::persistent_events::{EventResponse, PersistentEventRequest};
use server::game::{Game, GameContext};
use server::game_api;
use server::game_data::GameData;
use server::leader::Leader;
use server::playing_actions::PlayingAction;
use server::position::Position;
use server::recruit::Recruit;
use server::resource_pile::ResourcePile as R;
use server::unit::Units;

fn fixture(civilization: &str, extra_advances: &[&str]) -> Game {
    let mut data: Value = serde_json::from_str(include_str!(
        "test_games/objective_cards/instant/draft.json"
    ))
    .unwrap();
    let setup = game_api::init(2, "draft-objective".into(), Default::default());
    let setup = serde_json::to_value(setup.cloned_data()).unwrap();
    data["players"]
        .as_array_mut()
        .unwrap()
        .extend(setup["players"].as_array().unwrap().iter().skip(2).cloned());
    let p = &mut data["players"][0];
    p["civilization"] = json!(civilization);
    p["advances"] = json!(["Draft", "Farming", "Mining", "Fishing", "Tactics"]);
    p["advances"]
        .as_array_mut()
        .unwrap()
        .extend(extra_advances.iter().map(|a| json!(a)));
    p["resources"] = json!(R::new(7, 7, 7, 7, 7, 7, 7));
    p["resource_limit"]["food"] = json!(7);
    p["units"] = json!([]);
    p["cities"][0]["city_pieces"] = json!({"port":0,"temple":0});
    p["cities"][0]["port_position"] = json!("A2");
    if civilization == "Carthage" {
        p["available_leaders"] = json!(["Hanno"]);
    }
    let data: GameData = serde_json::from_value(data).unwrap();
    let cache = Cache::new(&data.options);
    Game::from_data(data, cache, GameContext::Play)
}

fn recruit(units: Units, payment: R) -> Action {
    Action::Playing(PlayingAction::Recruit(Recruit::new(
        &units,
        Position::from_offset("A1"),
        payment,
    )))
}

fn infantry() -> Units {
    Units::new(0, 1, 0, 0, 0, None)
}

fn ship() -> Units {
    Units::new(0, 0, 1, 0, 0, None)
}

fn offered(game: &Game) -> bool {
    game.current_event_handler().is_some_and(|handler| {
        matches!(&handler.request, PersistentEventRequest::SelectHandCards(request)
            if request.description.contains("Draft") && request.choices.contains(&HandCard::ObjectiveCard(1)))
    })
}

#[test]
fn carthage_draft_counts_ship_infantry_gold_and_mixed_payments() {
    for (first, second, liberties) in [
        (
            recruit(ship(), R::mood_tokens(1)),
            recruit(infantry(), R::mood_tokens(1)),
            false,
        ),
        (
            recruit(infantry(), R::mood_tokens(1)),
            recruit(ship(), R::mood_tokens(1)),
            false,
        ),
        (
            recruit(infantry(), R::gold(1)),
            recruit(infantry(), R::gold(1)),
            false,
        ),
        (
            recruit(ship(), R::gold(1)),
            recruit(infantry(), R::gold(1)),
            false,
        ),
        (
            recruit(ship(), R::gold(1) + R::mood_tokens(1)),
            recruit(infantry(), R::gold(1) + R::mood_tokens(1)),
            true,
        ),
    ] {
        let game = fixture(
            "Carthage",
            if liberties { &["CivilLiberties"] } else { &[] },
        );
        let game = game_api::execute(game, first.clone(), 0);
        assert!(!offered(&game), "One Draft use is insufficient: {first:?}");
        assert!(
            game.player(0).event_info.contains_key("Used Draft"),
            "{first:?}"
        );
        // BGS saves and reloads between the two independent Recruit actions.
        let data = game.cloned_data();
        let cache = Cache::new(&data.options);
        let game = Game::from_data(data, cache, GameContext::Play);
        let game = game_api::execute(game, second.clone(), 0);
        assert!(offered(&game), "{first:?} then {second:?}");
        let game = game_api::execute(
            game,
            Action::Response(EventResponse::SelectHandCards(vec![
                HandCard::ObjectiveCard(1),
            ])),
            0,
        );
        assert_eq!(game.player(0).completed_objectives.len(), 1);
        assert_eq!(game.player(0).completed_objectives[0].name, "Draft");
    }
}

#[test]
fn sparta_culture_payment_also_counts_as_draft() {
    let game = game_api::execute(
        fixture("Greece", &[]),
        recruit(infantry(), R::culture_tokens(1)),
        0,
    );
    assert!(game.player(0).event_info.contains_key("Used Draft"));
    let game = game_api::execute(game, recruit(infantry(), R::mood_tokens(1)), 0);
    assert!(offered(&game));
}

#[test]
fn one_mixed_ship_infantry_recruit_is_only_one_draft_use() {
    let game = game_api::execute(
        fixture("Carthage", &[]),
        recruit(
            Units::new(0, 1, 1, 0, 0, None),
            R::food(1) + R::ore(1) + R::gold(1),
        ),
        0,
    );
    assert!(game.player(0).event_info.contains_key("Used Draft"));
    assert!(!offered(&game));
}

#[test]
fn ordinary_payment_and_unrelated_mood_costs_do_not_count_as_draft() {
    for (units, payment, advances) in [
        (infantry(), R::food(1) + R::ore(1), vec![]),
        (ship(), R::wood(2), vec![]),
        (
            Units::new(0, 1, 0, 0, 0, Some(Leader::Hanno)),
            R::food(1) + R::ore(1) + R::mood_tokens(1) + R::culture_tokens(1),
            vec![],
        ),
        // Mood pays Sanitation, not the normally paid Infantry.
        (
            Units::new(1, 1, 0, 0, 0, None),
            R::food(1) + R::ore(1) + R::mood_tokens(1),
            vec!["Sanitation"],
        ),
    ] {
        let action = recruit(units, payment);
        let game = game_api::execute(fixture("Carthage", &advances), action.clone(), 0);
        assert!(
            !game.player(0).event_info.contains_key("Used Draft"),
            "{action:?}"
        );
        let game = game_api::execute(game, recruit(infantry(), R::mood_tokens(1)), 0);
        assert!(
            !offered(&game),
            "{action:?} must not count as the first Draft use"
        );
    }
}

#[test]
fn incoming_action_cannot_forge_draft_usage() {
    let mut action = serde_json::to_value(recruit(infantry(), R::food(1) + R::ore(1))).unwrap();
    action["Playing"]["Recruit"]["used_draft"] = json!(true);
    let game = game_api::execute(
        fixture("Carthage", &[]),
        serde_json::from_value(action).unwrap(),
        0,
    );
    assert!(!game.player(0).event_info.contains_key("Used Draft"));
}

#[test]
fn draft_attribution_survives_pending_recruitment_and_legacy_saves() {
    for legacy in [false, true] {
        let mut data = serde_json::to_value(fixture("Celts", &[]).cloned_data()).unwrap();
        data["players"][0]["units"] = json!([
            {"id": 0, "position": "A1", "unit_type": {"Leader": "Vercingetorix"}}
        ]);
        data["players"][0]["recruited_leaders"] = json!(["Vercingetorix"]);
        let data: GameData = serde_json::from_value(data).unwrap();
        let cache = Cache::new(&data.options);
        let game = Game::from_data(data, cache, GameContext::Play);
        let game = game_api::execute(game, recruit(infantry(), R::mood_tokens(1)), 0);
        assert!(matches!(
            game.current_event_handler().unwrap().request,
            PersistentEventRequest::SelectPositions(_)
        ));
        assert!(!game.player(0).event_info.contains_key("Used Draft"));
        let mut data = serde_json::to_value(game.cloned_data()).unwrap();
        let pending = &mut data["events"][0]["event_type"]["Recruit"];
        assert_eq!(pending["used_draft"], json!(true));
        if legacy {
            pending.as_object_mut().unwrap().remove("used_draft");
        }
        let data: GameData = serde_json::from_value(data).unwrap();
        let cache = Cache::new(&data.options);
        let game = Game::from_data(data, cache, GameContext::Play);
        let game = game_api::execute(
            game,
            Action::Response(EventResponse::SelectPositions(vec![])),
            0,
        );
        assert!(game.player(0).event_info.contains_key("Used Draft"));
        assert!(!offered(&game));
    }
}

#[test]
fn shogunate_card_draft_and_infantry_draft_are_two_uses() {
    let mut card = Recruit::new(
        &Units::empty(),
        Position::from_offset("A1"),
        R::mood_tokens(1),
    );
    card.draft_card = true;
    let game = game_api::execute(
        fixture("Japan", &["Nationalism"]),
        Action::Playing(PlayingAction::Recruit(card)),
        0,
    );
    assert!(game.player(0).event_info.contains_key("Used Draft"));
    let game = game_api::execute(game, recruit(infantry(), R::mood_tokens(1)), 0);
    assert!(offered(&game));
}

#[test]
fn historical_draft_detection_keeps_its_boundary_but_live_play_is_corrected() {
    for (context, from, expected) in [
        (GameContext::Replay, usize::MAX, false),
        (GameContext::Replay, 0, true),
        (GameContext::Play, usize::MAX, true),
    ] {
        let mut game = fixture("Carthage", &[]);
        game.draft_objective_from = Some(from);
        let data = game.cloned_data();
        let cache = Cache::new(&data.options);
        let game = Game::from_data(data, cache, context);
        let game = game_api::execute(game, recruit(ship(), R::gold(1)), 0);
        assert_eq!(
            game.player(0).event_info.contains_key("Used Draft"),
            expected
        );
        let game = game_api::execute(game, recruit(infantry(), R::gold(1)), 0);
        assert_eq!(offered(&game), expected);
        assert_eq!(game.draft_objective_from, Some(from));
    }
}

#[test]
fn draft_uses_do_not_accumulate_across_turns() {
    let game = game_api::execute(fixture("Carthage", &[]), recruit(ship(), R::gold(1)), 0);
    assert!(game.player(0).event_info.contains_key("Used Draft"));
    let game = game_api::execute(game, Action::Playing(PlayingAction::EndTurn), 0);
    assert!(!game.player(0).event_info.contains_key("Used Draft"));
    let game = game_api::execute(game, Action::Playing(PlayingAction::EndTurn), 1);
    let game = game_api::execute(game, recruit(infantry(), R::gold(1)), 0);
    assert!(!offered(&game));
}
