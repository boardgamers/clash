//! Free-advance plans preview ownership only, and remain scoped to their pass.
use server::{
    advance::Advance,
    content::persistent_events::EventResponse,
    early_choices::{self, Offer},
    game::{Game, GameLength, GameOptions},
    game_setup::{GameSetupBuilder, setup_game},
};

fn setup(length: GameLength) -> Game {
    let mut game = setup_game(
        &GameSetupBuilder::new(2)
            .seed("early-advance-queue".into())
            .assigned_civilizations(vec!["Rome".into(), "Greece".into()])
            .options(GameOptions {
                length,
                ..GameOptions::default()
            })
            .build(),
    );
    game.starting_player_index = 0;
    game.current_player_index = 1;
    game.round = 3;
    game
}

fn advances(game: &Game) -> Vec<Offer> {
    early_choices::offers(game, 0)
        .into_iter()
        .filter(|o| o.key.ends_with("/advance"))
        .collect()
}

fn save(game: &mut Game, second: bool, advance: Option<Advance>) {
    let key = format!(
        "{}:status/{}advance",
        game.age,
        if second { "second/" } else { "" }
    );
    early_choices::save(game, 0, &key, advance.map(EventResponse::SelectAdvance)).unwrap();
}

#[test]
fn dependent_second_preview_does_not_grant_bonuses_or_ownership() {
    let mut game = setup(GameLength::Shorter);
    let ownership = game.player(0).advances;
    let resources = game.player(0).resources.clone();
    let markers = game.player(0).incident_tokens;
    assert_eq!(advances(&game).len(), 2);
    assert!(
        !advances(&game)[1]
            .options
            .iter()
            .any(|o| o.response == EventResponse::SelectAdvance(Advance::Medicine))
    );
    save(&mut game, false, Some(Advance::Math));
    save(&mut game, true, Some(Advance::Medicine));
    assert!(
        !advances(&game)[1]
            .options
            .iter()
            .any(|o| o.response == EventResponse::SelectAdvance(Advance::Math))
    );
    assert_eq!(game.player(0).advances, ownership);
    assert_eq!(game.player(0).resources, resources);
    assert_eq!(game.player(0).incident_tokens, markers);
    assert_eq!(game.early_choices.len(), 2);
    save(&mut game, false, None);
    assert!(game.early_choices.is_empty());
}

#[test]
fn clearing_and_editing_slots_preserves_independent_choices() {
    let mut game = setup(GameLength::Shorter);
    save(&mut game, false, Some(Advance::Math));
    save(&mut game, true, Some(Advance::Irrigation));
    save(&mut game, false, Some(Advance::Storage));
    assert_eq!(game.early_choices.len(), 2);
    save(&mut game, true, None);
    assert_eq!(game.early_choices.len(), 1);
    assert_eq!(
        game.early_choices[0].response,
        EventResponse::SelectAdvance(Advance::Storage)
    );
}

#[test]
fn hypothetical_government_excludes_conflicting_second_government() {
    let mut game = setup(GameLength::Shorter);
    // Both leading governments would be legal separately, but not together.
    game.player_mut(0).advances.insert(Advance::Philosophy);
    game.player_mut(0).advances.insert(Advance::Draft);
    save(&mut game, false, Some(Advance::Voting));
    let second = &advances(&game)[1];
    assert!(
        second
            .options
            .iter()
            .any(|o| o.response == EventResponse::SelectAdvance(Advance::CivilLiberties))
    );
    assert!(
        !second
            .options
            .iter()
            .any(|o| o.response == EventResponse::SelectAdvance(Advance::Nationalism))
    );
}

#[test]
fn active_player_can_clear_only_an_existing_choice_without_resolving_the_event() {
    let mut game = setup(GameLength::Standard);
    save(&mut game, false, Some(Advance::Math));
    game.current_player_index = 0;
    let before = game.clone();
    let key = format!("{}:status/advance", game.age);
    assert!(early_choices::can_save(&game, 0, &key, None));
    assert!(!early_choices::can_save(
        &game,
        0,
        &key,
        Some(&EventResponse::SelectAdvance(Advance::Storage))
    ));
    early_choices::save(&mut game, 0, &key, None).unwrap();
    assert!(game.early_choices.is_empty());
    assert!(game.early_choice_update);
    assert_eq!(game.active_player(), before.active_player());
    assert_eq!(game.events, before.events);
    let after_data = serde_json::to_value(game.cloned_data()).unwrap();
    let before_data = serde_json::to_value(before.cloned_data()).unwrap();
    assert_eq!(after_data["players"], before_data["players"]);
    assert_eq!(after_data["log"], before_data["log"]);
    assert!(early_choices::save(&mut game, 0, &key, None).is_err());
}

#[test]
fn only_shorter_nonfinal_finished_round_three_players_get_two_slots() {
    for (length, count) in [
        (GameLength::Shorter, 2),
        (GameLength::Standard, 1),
        (GameLength::Epic, 1),
    ] {
        let mut game = setup(length);
        assert_eq!(advances(&game).len(), count);
        game.age = game.options.length.ages();
        assert!(advances(&game).is_empty());
    }
    let mut game = setup(GameLength::Shorter);
    game.round = 2;
    assert!(advances(&game).is_empty());
    game.round = 3;
    game.current_player_index = 0;
    assert!(advances(&game).is_empty());
}
