use serde_json::{Value, json};
use server::{
    action::Action,
    action_queue,
    advance::{Advance, AdvanceAction},
    board_history,
    cache::Cache,
    collect::{Collect, PositionCollection},
    content::{
        custom_actions::{CustomAction, CustomActionType},
        effects::{GreatSeerEffect, GreatSeerObjective, PermanentEffect},
        persistent_events::{EventResponse, PersistentEventType},
    },
    early_choices,
    game::{CivSetupOption, Game, GameContext, GameOptions, GameState},
    game_api::{can_undo_move, log_length, strip_secret},
    game_data::GameData,
    game_setup::{GameSetupBuilder, setup_game},
    leader::Leader,
    playing_actions::{PlayingAction, PlayingActionType},
    replay::{ReplayGameData, replay},
    resource_pile::ResourcePile,
    status_phase::StatusPhaseState,
    unit::UnitType,
    wonder::Wonder,
};

fn load(value: Value) -> Game {
    let data: GameData = serde_json::from_value(value).unwrap();
    let cache = Cache::new(&data.options);
    Game::from_data(data, cache, GameContext::Play)
}

fn data(game: &Game) -> Value {
    serde_json::to_value(game.cloned_data()).unwrap()
}

fn play(game: Game, player: usize, action: Action) -> Game {
    board_history::execute(game, action, player).unwrap()
}

fn play_json(game: Game, player: usize, value: Value) -> Game {
    play(game, player, serde_json::from_value(value).unwrap())
}

fn rewind(after: &Game, to: usize) -> Game {
    let r: ReplayGameData = serde_json::from_value(data(after)).unwrap();
    replay(r, Some(to)).unwrap()
}

fn end_turn() -> Action {
    Action::Playing(PlayingAction::EndTurn)
}

fn research(advance: Advance, payment: ResourcePile) -> Action {
    Action::Playing(PlayingAction::Advance(AdvanceAction::new(advance, payment)))
}

fn two_player_game(seed: &str, civs: [&str; 2]) -> Game {
    setup_game(
        &GameSetupBuilder::new(2)
            .seed(seed.into())
            .assigned_civilizations(civs.into_iter().map(str::to_string).collect())
            .build(),
    )
}

fn three_player_game(seed: &str, civs: [&str; 3]) -> Game {
    setup_game(
        &GameSetupBuilder::new(3)
            .seed(seed.into())
            .assigned_civilizations(civs.into_iter().map(str::to_string).collect())
            .build(),
    )
}

fn base_combat_fixture() -> Value {
    let mut v: Value =
        serde_json::from_str(include_str!("test_games/tactics_cards/peltasts.json")).unwrap();
    // Ensure a realistic non-empty action log (real games always start with Setup StartTurn entries).
    v["log"][0]["rounds"][0]["turns"][0]["actions"] = json!([
        {"action": "StartTurn", "player": 0}
    ]);
    v["log_index"] = json!(1);
    v["undo_limit"] = json!(1);
    v
}

#[test]
fn true_case_round_1_and_2_end_turn_and_replay_rewinds_cleanly() {
    let mut game = two_player_game("undo-round-1-2", ["Rome", "Greece"]);
    for expected_round in [1, 1, 2, 2] {
        assert_eq!(game.round, expected_round);
        let actor = game.active_player();
        let before = game.clone();
        let after = play(before.clone(), actor, end_turn());
        assert_ne!(after.active_player(), actor);
        assert!(
            can_undo_move(&before, &after, actor),
            "round {expected_round} EndTurn by seat {actor} must be undoable"
        );
        let rewound = rewind(&after, log_length(&before));
        assert_eq!(rewound.active_player(), actor);
        assert_eq!(rewound.round, before.round);
        assert_eq!(rewound.age, before.age);
        assert_eq!(log_length(&rewound), log_length(&before));
        game = after;
    }
}

#[test]
fn true_case_combat_pausing_at_defender_abilities_steel_weapons() {
    let mut v = base_combat_fixture();
    // Attacker has no combat-start abilities and no tactics cards; defender has Steel Weapons + ore.
    v["players"][0]["action_cards"] = json!([]);
    v["players"][1]["action_cards"] = json!([]);
    v["players"][1]["advances"]
        .as_array_mut()
        .unwrap()
        .push(json!("SteelWeapons"));
    v["players"][1]["resources"]["ore"] = json!(2);
    let before = load(v);
    assert_eq!(before.active_player(), 0);
    let after = play_json(
        before.clone(),
        0,
        json!({"Movement":{"Move":{"units":[0,1,2],"destination":"C1","payment":{}}}}),
    );
    assert_eq!(after.active_player(), 1);
    let after_json = data(&after);
    assert_eq!(
        after_json["events"][0]["event_type"]["CombatRoundStart"]["preparation"],
        json!("DefenderAbilities")
    );
    assert!(
        can_undo_move(&before, &after, 0),
        "pausing at public DefenderAbilities (Steel Weapons) must be undoable"
    );
}

#[test]
fn true_case_attacker_tactics_handoff_to_defender_abilities_and_undo_back_past_attack() {
    let mut v = base_combat_fixture();
    // Both sides have Steel Weapons + ore; attacker holds Peltasts (playable tactics card 6).
    v["players"][0]["advances"]
        .as_array_mut()
        .unwrap()
        .push(json!("SteelWeapons"));
    v["players"][0]["resources"]["ore"] = json!(2);
    v["players"][0]["action_cards"] = json!([6]);
    v["players"][1]["action_cards"] = json!([]);
    v["players"][1]["advances"]
        .as_array_mut()
        .unwrap()
        .push(json!("SteelWeapons"));
    v["players"][1]["resources"]["ore"] = json!(2);

    let pre_attack = load(v);
    let at_abilities = play_json(
        pre_attack.clone(),
        0,
        json!({"Movement":{"Move":{"units":[0,1,2],"destination":"C1","payment":{}}}}),
    );
    assert_eq!(at_abilities.active_player(), 0);
    assert!(
        at_abilities.can_undo(),
        "attack into AttackerAbilities must be undoable"
    );

    let at_tactics = play_json(
        at_abilities.clone(),
        0,
        json!({"Response":{"Payment":[{"ore":1}]}}),
    );
    assert_eq!(at_tactics.active_player(), 0);
    assert!(
        at_tactics.can_undo(),
        "AttackerTactics must remain undoable"
    );
    assert_eq!(
        data(&at_tactics)["events"][0]["event_type"]["CombatRoundStart"]["preparation"],
        json!("AttackerTactics")
    );

    // Both skipping and playing face-down Tactics into public DefenderAbilities must allow buffer undo.
    for response in [
        json!({"Response":{"SelectHandCards":[]}}),
        json!({"Response":{"SelectHandCards":[{"ActionCard":6}]}}),
    ] {
        let handed_off = play_json(at_tactics.clone(), 0, response);
        assert_eq!(handed_off.active_player(), 1);
        assert_eq!(
            data(&handed_off)["events"][0]["event_type"]["CombatRoundStart"]["preparation"],
            json!("DefenderAbilities")
        );
        assert!(
            can_undo_move(&at_tactics, &handed_off, 0),
            "handoff from AttackerTactics into public DefenderAbilities must be buffer-undoable"
        );
    }

    // Once rewound back to AttackerTactics, native Undo must step back through AttackerAbilities and undo the attack.
    let undone_to_abilities = play(at_tactics, 0, Action::Undo);
    assert_eq!(undone_to_abilities.active_player(), 0);
    assert!(undone_to_abilities.can_undo());
    assert_eq!(
        data(&undone_to_abilities)["events"][0]["event_type"]["CombatRoundStart"]["preparation"],
        json!("AttackerAbilities")
    );

    let undone_attack = play(undone_to_abilities, 0, Action::Undo);
    assert_eq!(undone_attack.active_player(), 0);
    assert!(
        undone_attack.events.is_empty(),
        "attack must be completely undone"
    );
    assert_eq!(
        undone_attack.player(0).resources.ore,
        pre_attack.player(0).resources.ore
    );
}

#[test]
fn true_case_undefended_city_capture_pausing_at_place_settler() {
    let mut v = base_combat_fixture();
    v["players"][0]["action_cards"] = json!([]);
    v["players"][0]["objective_cards"] = json!([]);
    v["players"][1]["action_cards"] = json!([]);
    v["players"][1]["objective_cards"] = json!([]);
    v["players"][1]["units"] = json!([]);
    // Give defender two other cities (B2 and B3) so Place Settler must prompt for a choice.
    v["players"][1]["cities"] = json!([
        {"position":"C1","mood_state":"Happy"},
        {"position":"B2","mood_state":"Happy"},
        {"position":"B3","mood_state":"Happy"}
    ]);
    let before = load(v);
    assert_eq!(before.active_player(), 0);
    let after = play_json(
        before.clone(),
        0,
        json!({"Movement":{"Move":{"units":[0],"destination":"C1","payment":{}}}}),
    );
    assert_eq!(after.active_player(), 1);
    assert!(matches!(
        &after.events.last().unwrap().event_type,
        PersistentEventType::CombatEnd(_)
    ));
    assert!(
        can_undo_move(&before, &after, 0),
        "undefended city capture pausing at Place Settler must be undoable"
    );
}

#[test]
fn true_case_non_final_free_advance_and_false_case_final_free_advance_draw_cards() {
    let mut game = two_player_game("undo-free-advance", ["Rome", "Greece"]);
    for p in &mut game.players {
        p.objective_cards.clear();
    }
    for _ in 0..6 {
        let p = game.active_player();
        game = play(game, p, end_turn());
    }
    assert!(matches!(
        game.events.last().map(|e| &e.event_type),
        Some(PersistentEventType::StatusPhase(
            StatusPhaseState::FreeAdvance
        ))
    ));
    let first = game.active_player();
    let before_first = game.clone();
    let after_first = play(
        before_first.clone(),
        first,
        Action::Response(EventResponse::SelectAdvance(Advance::Storage)),
    );
    let second = after_first.active_player();
    assert_ne!(second, first);
    assert!(
        can_undo_move(&before_first, &after_first, first),
        "non-final FreeAdvance picking a deterministic advance must be undoable"
    );
    let rewound = rewind(&after_first, log_length(&before_first));
    assert_eq!(rewound.active_player(), first);
    assert!(!rewound.player(first).has_advance(Advance::Storage));

    // Final FreeAdvance transitions into DrawCards (draws hidden action + objective cards) -> false!
    let after_second = play(
        after_first.clone(),
        second,
        Action::Response(EventResponse::SelectAdvance(Advance::Storage)),
    );
    assert!(
        !can_undo_move(&after_first, &after_second, second),
        "final FreeAdvance triggering DrawCards must NOT be undoable"
    );
}

#[test]
fn true_case_post_reveal_incident_handoff() {
    let v: Value = serde_json::from_str(include_str!(
        "test_games/incidents/great_persons/great_seer.json"
    ))
    .unwrap();
    let initial = load(v);
    let revealed = play(
        initial.clone(),
        0,
        research(Advance::Storage, ResourcePile::food(2)),
    );
    assert!(
        !can_undo_move(&initial, &revealed, 0),
        "triggering/revealing an incident must NOT be undoable"
    );
    let mut revealed_val = data(&revealed);
    revealed_val["players"][1]["resources"]["culture_tokens"] = json!(2);
    let before_pass = load(revealed_val);
    assert_eq!(before_pass.active_player(), 0);
    let after_pass = play(
        before_pass.clone(),
        0,
        Action::Response(EventResponse::Payment(vec![ResourcePile::empty()])),
    );
    assert_eq!(after_pass.active_player(), 1);
    assert!(
        can_undo_move(&before_pass, &after_pass, 0),
        "post-reveal Great Person offer pass handing off to next player must be undoable"
    );
}

#[test]
fn false_case_defender_tactics_prompt() {
    let mut v = base_combat_fixture();
    v["players"][0]["action_cards"] = json!([]);
    // Defender has Tactics advance and playable Peltasts tactics card (id 6), NO DefenderAbilities.
    v["players"][1]["action_cards"] = json!([6]);
    let before = load(v);
    let after = play_json(
        before.clone(),
        0,
        json!({"Movement":{"Move":{"units":[0,1,2],"destination":"C1","payment":{}}}}),
    );
    assert_eq!(after.active_player(), 1);
    assert_eq!(
        data(&after)["events"][0]["event_type"]["CombatRoundStart"]["preparation"],
        json!("DefenderTactics")
    );
    assert!(
        !can_undo_move(&before, &after, 0),
        "combat pausing at DefenderTactics leaks hidden tactics hand and must NOT be undoable"
    );
}

#[test]
fn false_case_combat_dice_roll() {
    let mut v = base_combat_fixture();
    v["players"][0]["action_cards"] = json!([]);
    v["players"][1]["action_cards"] = json!([]);
    v["dice_roll_outcomes"] = json!([0, 0, 0, 0, 0, 0]);
    let before = load(v);
    let after = play_json(
        before.clone(),
        0,
        json!({"Movement":{"Move":{"units":[0,1,2],"destination":"C1","payment":{}}}}),
    );
    assert_ne!(before.dice_roll_log, after.dice_roll_log);
    assert!(
        !can_undo_move(&before, &after, 0),
        "combat rolling dice must NOT be undoable"
    );
}

#[test]
fn false_case_viriatus_loyalty_both_paused_and_skipped() {
    // Subcase A: Viriatus holds a playable tactics card -> pauses at Loyalty for Celts (seat 1).
    let mut v = base_combat_fixture();
    v["players"][0]["action_cards"] = json!([]);
    v["players"][1]["civilization"] = json!("Celts");
    v["players"][1]["advances"] = json!(["Farming", "Mining", "Tactics"]);
    v["players"][1]["action_cards"] = json!([6]); // Peltasts
    v["players"][1]["cities"] = json!([]);
    v["players"][1]["units"] = json!([
        {"id": 10, "position": "B2", "unit_type": {"Leader": "Viriatus"}}
    ]);
    v["players"].as_array_mut().unwrap().push(json!({
        "id": 2,
        "civilization": "Barbarians",
        "units": [{"id": 20, "position": "C1", "unit_type": "Infantry"}],
        "next_unit_id": 21
    }));
    let before_pause = load(v.clone());
    let after_pause = play_json(
        before_pause.clone(),
        0,
        json!({"Movement":{"Move":{"units":[0,1,2],"destination":"C1","payment":{}}}}),
    );
    assert_eq!(after_pause.active_player(), 1);
    assert_eq!(
        data(&after_pause)["events"][0]["event_type"]["CombatRoundStart"]["phase"],
        json!("Loyalty")
    );
    assert!(
        !can_undo_move(&before_pause, &after_pause, 0),
        "pausing at Viriatus Loyalty must NOT be undoable"
    );

    // Subcase B: Viriatus holds ZERO playable tactics cards -> Loyalty is skipped!
    let mut v_skip = v;
    v_skip["players"][1]["action_cards"] = json!([]);
    v_skip["dice_roll_outcomes"] = json!([0, 0, 0, 0, 0, 0]);
    let before_skip = load(v_skip);
    let after_skip = play_json(
        before_skip.clone(),
        0,
        json!({"Movement":{"Move":{"units":[0,1,2],"destination":"C1","payment":{}}}}),
    );
    assert!(
        !can_undo_move(&before_skip, &after_skip, 0),
        "skipping Viriatus Loyalty must NOT be undoable"
    );

    // Subcase C: Even when combat pauses at DefenderAbilities with ZERO RNG/dice changes
    // (Barbarians attacking defender near another player's Viriatus who skipped Loyalty),
    // viriatus_loyalty_crossed must still return false!
    let mut steel_val = base_combat_fixture();
    steel_val["players"][0]["action_cards"] = json!([]);
    steel_val["players"][1]["action_cards"] = json!([]);
    steel_val["players"][1]["advances"]
        .as_array_mut()
        .unwrap()
        .push(json!("SteelWeapons"));
    steel_val["players"][1]["resources"]["ore"] = json!(2);
    let before_steel = load(steel_val);
    let after_steel = play_json(
        before_steel.clone(),
        0,
        json!({"Movement":{"Move":{"units":[0,1,2],"destination":"C1","payment":{}}}}),
    );
    assert!(can_undo_move(&before_steel, &after_steel, 0));

    // Take that real CombatRoundStart(DefenderAbilities) event and place it in a 3-player game
    // with Barbarians (seat 3) vs Greece (seat 1) within 2 spaces of Celts' Viriatus (seat 2).
    let mut g3 = three_player_game(
        "viriatus-skip-defender-abilities",
        ["Rome", "Greece", "Celts"],
    );
    let barb_index = g3
        .players
        .iter()
        .position(|p| p.civilization.is_barbarian())
        .unwrap();
    let target = g3.player(1).cities[0].position;
    let adj = target
        .neighbors()
        .into_iter()
        .find(|pos| g3.map.is_land(*pos))
        .unwrap();
    g3.player_mut(1).advances.insert(Advance::SteelWeapons);
    g3.player_mut(1).resources.ore = 2;
    g3.player_mut(2).units.push(server::unit::Unit::new(
        2,
        adj,
        UnitType::Leader(Leader::Viriatus),
        900,
    ));
    g3.player_mut(2).action_cards.clear();
    while g3.active_player() != 0 {
        let p = g3.active_player();
        g3 = play(g3, p, end_turn());
    }
    let before3 = g3.clone();
    let after3_base = play(before3.clone(), 0, end_turn());
    let mut event_json = data(&after_steel)["events"][0].clone();
    event_json["player"] = json!(1);
    event_json["event_type"]["CombatRoundStart"]["combat"]["stats"]["attacker"]["player"] =
        json!(barb_index);
    event_json["event_type"]["CombatRoundStart"]["combat"]["stats"]["defender"]["player"] =
        json!(1);
    event_json["event_type"]["CombatRoundStart"]["combat"]["stats"]["defender"]["position"] =
        json!(target);
    let mut after3_val = data(&after3_base);
    after3_val["events"] = json!([event_json]);
    let after3 = load(after3_val);
    assert_eq!(after3.active_player(), 1);
    assert_eq!(before3.rng, after3.rng);
    assert!(
        !can_undo_move(&before3, &after3, 0),
        "Barbarian combat crossing Viriatus Loyalty must return false even at DefenderAbilities without RNG change"
    );
}

#[test]
fn false_case_round_3_end_turn_entering_or_crossing_complete_objectives() {
    let mut game = two_player_game("undo-round3-complete-obj", ["Rome", "Greece"]);
    for _ in 0..5 {
        let p = game.active_player();
        game = play(game, p, end_turn());
    }
    assert_eq!(game.round, 3);
    let last_player = game.active_player();
    let other = 1 - last_player;

    // Case A: Opponent holds a completable status-phase objective (card 13 with 7 wood) -> pauses at CompleteObjectives!
    let mut g_with_obj = game.clone();
    g_with_obj.player_mut(other).resources.wood = 7;
    g_with_obj.player_mut(other).objective_cards = vec![13];
    g_with_obj.player_mut(last_player).objective_cards.clear();
    let before_pause = load(data(&g_with_obj));
    let after_pause = play(before_pause.clone(), last_player, end_turn());
    assert!(
        after_pause.events.iter().any(|e| matches!(
            e.event_type,
            PersistentEventType::SelectObjectives(_)
                | PersistentEventType::StatusPhase(StatusPhaseState::CompleteObjectives)
        )),
        "expected pause at CompleteObjectives / SelectObjectives"
    );
    assert!(
        !can_undo_move(&before_pause, &after_pause, last_player),
        "round-3 EndTurn pausing at CompleteObjectives must NOT be undoable"
    );

    // Case B: Neither player has a completable objective -> crosses CompleteObjectives straight into FreeAdvance!
    let mut g_skip = game;
    for p in &mut g_skip.players {
        p.objective_cards.clear();
    }
    let before_skip = load(data(&g_skip));
    let after_skip = play(before_skip.clone(), last_player, end_turn());
    assert!(matches!(
        after_skip.events.last().map(|e| &e.event_type),
        Some(PersistentEventType::StatusPhase(
            StatusPhaseState::FreeAdvance
        ))
    ));
    assert_ne!(after_skip.active_player(), last_player);
    assert!(
        !can_undo_move(&before_skip, &after_skip, last_player),
        "round-3 EndTurn skipping past CompleteObjectives into FreeAdvance still probes hidden objective hands and must NOT be undoable"
    );
}

#[test]
fn false_case_settle_auto_executing_opponent_early_choice() {
    let mut game = two_player_game("undo-early-choice-settle", ["Rome", "Greece"]);
    for p in &mut game.players {
        p.objective_cards.clear();
    }
    for _ in 0..6 {
        let p = game.active_player();
        game = play(game, p, end_turn());
    }
    let first = game.active_player();
    let second = 1 - first;
    let offer = early_choices::offers(&game, second)
        .into_iter()
        .find(|o| o.key.ends_with("/advance"))
        .expect("second player should have FreeAdvance early choice offer");
    let chosen = offer
        .options
        .iter()
        .find(|opt| opt.response == EventResponse::SelectAdvance(Advance::Storage))
        .unwrap()
        .response
        .clone();
    let before = play(
        game,
        second,
        Action::QueueChoice {
            key: offer.key,
            response: Some(chosen),
        },
    );
    assert_eq!(before.early_choices.len(), 1);
    let after = play(
        before.clone(),
        first,
        Action::Response(EventResponse::SelectAdvance(Advance::Storage)),
    );
    assert!(
        !can_undo_move(&before, &after, first),
        "move where settle() executed opponent's early_choice must NOT be undoable"
    );
}

#[test]
fn false_case_card_draw_and_exploration() {
    let mut game = two_player_game("undo-card-draw", ["Rome", "Greece"]);
    let actor = game.active_player();
    game.player_mut(actor).resources.food = 6;
    let before_draw = game.clone();
    let after_draw = play(
        before_draw.clone(),
        actor,
        research(Advance::Writing, ResourcePile::food(2)),
    );
    assert!(!after_draw.can_undo());
    assert!(!can_undo_move(&before_draw, &after_draw, actor));

    // Exploration: move settler onto an unexplored tile (or adjacent tile then unexplored).
    let mut exp_before =
        load(serde_json::from_str(include_str!("test_games/action_cards/explorer.json")).unwrap());
    let exp_actor = exp_before.active_player();
    // Place actor's settler adjacent to an unexplored tile.
    let unexplored = *exp_before
        .map
        .tiles
        .iter()
        .find_map(|(pos, t)| {
            (t.is_unexplored() && pos.neighbors().iter().any(|n| exp_before.map.is_land(*n)))
                .then_some(pos)
        })
        .expect("unexplored tile adjacent to land");
    let start = unexplored
        .neighbors()
        .into_iter()
        .find(|n| exp_before.map.is_land(*n))
        .unwrap();
    let settler_id = exp_before
        .player(exp_actor)
        .units
        .iter()
        .find(|u| u.unit_type == UnitType::Settler)
        .map(|u| u.id)
        .unwrap_or_else(|| {
            let id = exp_before.player(exp_actor).next_unit_id;
            exp_before.player_mut(exp_actor).next_unit_id += 1;
            exp_before
                .player_mut(exp_actor)
                .units
                .push(server::unit::Unit::new(
                    exp_actor,
                    start,
                    UnitType::Settler,
                    id,
                ));
            id
        });
    exp_before
        .player_mut(exp_actor)
        .get_unit_mut(settler_id)
        .position = start;
    exp_before.actions_left = 3;
    let exp_before = load(data(&exp_before));
    let exp_after = play_json(
        exp_before.clone(),
        exp_actor,
        json!({"Movement":{"Move":{"units":[settler_id],"destination":unexplored,"payment":{}}}}),
    );
    assert!(!exp_after.can_undo());
    assert!(!can_undo_move(&exp_before, &exp_after, exp_actor));
    // Even if forced to look like a handoff, ExploreResolution / unexplored_blocks rejects it!
    let mut exp_handoff = exp_after;
    exp_handoff.current_player_index = 1 - exp_actor;
    assert!(!can_undo_move(&exp_before, &exp_handoff, exp_actor));
}

#[test]
fn hidden_info_fix_draw_great_seer_card_locks_undo_and_rejects_can_undo_move() {
    let mut game = two_player_game("great-seer-draw-fix", ["Rome", "Greece"]);
    let assigned_card = game.objective_cards_left.remove(0);
    game.permanent_effects
        .push(PermanentEffect::GreatSeer(GreatSeerEffect {
            player: 0,
            assigned_objectives: vec![GreatSeerObjective {
                player: 1,
                objective_card: assigned_card,
            }],
        }));
    if game.active_player() == 0 {
        game = play(game, 0, end_turn());
    }
    assert_eq!(game.active_player(), 1);
    let home = game.player(1).cities[0].position;
    let after_collect = play(
        game.clone(),
        1,
        Action::Playing(PlayingAction::Collect(Collect::new(
            home,
            vec![PositionCollection::new(home, ResourcePile::food(1))],
            PlayingActionType::Collect,
        ))),
    );
    assert!(after_collect.can_undo(), "collect starts undoable");

    // Empty the action card deck & recycle pool so Writing ONLY draws via draw_great_seer_card!
    let mut only_seer = after_collect;
    only_seer.action_cards_left.clear();
    let all_action_ids: Vec<u8> = only_seer
        .cache
        .get_action_cards()
        .iter()
        .map(|c| c.id)
        .collect();
    only_seer.player_mut(0).action_cards = all_action_ids;
    only_seer.player_mut(1).resources.food = 6;
    let before_writing = load(data(&only_seer));
    let after_writing = play(
        before_writing.clone(),
        1,
        research(Advance::Writing, ResourcePile::food(2)),
    );
    assert!(
        after_writing
            .player(1)
            .objective_cards
            .contains(&assigned_card)
    );
    assert!(
        !after_writing.can_undo(),
        "non-Great-Seer player drawing Great Seer card must call information_revealed() and lock undo"
    );
    assert!(!can_undo_move(&before_writing, &after_writing, 1));

    let mut after_handoff = after_writing;
    after_handoff.current_player_index = 0;
    assert!(
        !can_undo_move(&before_writing, &after_handoff, 1),
        "can_undo_move must return false on handoff after Great Seer draw"
    );
}

#[test]
fn hidden_info_fix_force_draw_wonder_from_anywhere_locks_undo_and_rejects_can_undo_move() {
    // Subcase A: Qin pulls GreatWall from another player's hidden wonder_cards.
    let before_steal = load(
        serde_json::from_str(include_str!(
            "test_games/civilizations/china/great_wall.json"
        ))
        .unwrap(),
    );
    assert!(
        before_steal
            .player(1)
            .wonder_cards
            .contains(&Wonder::GreatWall)
    );
    let after_steal = play(
        before_steal.clone(),
        0,
        research(Advance::Engineering, ResourcePile::food(2)),
    );
    assert!(
        after_steal
            .player(0)
            .wonder_cards
            .contains(&Wonder::GreatWall)
    );
    assert!(
        !after_steal
            .player(1)
            .wonder_cards
            .contains(&Wonder::GreatWall)
    );
    assert!(
        !after_steal.can_undo(),
        "force_draw_wonder_from_anywhere pulling from opponent's hidden wonder_cards must lock undo"
    );
    let mut steal_handoff = after_steal;
    steal_handoff.current_player_index = 1;
    assert!(
        !can_undo_move(&before_steal, &steal_handoff, 0),
        "can_undo_move must return false when wonder was pulled from opponent's hand"
    );

    // Subcase B: Qin pulls GreatWall from hidden wonders_left pile.
    let mut from_pile_val = data(&before_steal);
    from_pile_val["players"][1]["wonder_cards"] = json!([]);
    from_pile_val["wonders_left"]
        .as_array_mut()
        .unwrap()
        .push(json!("GreatWall"));
    let before_pile = load(from_pile_val);
    let after_pile = play(
        before_pile.clone(),
        0,
        research(Advance::Engineering, ResourcePile::food(2)),
    );
    assert!(
        after_pile
            .player(0)
            .wonder_cards
            .contains(&Wonder::GreatWall)
    );
    assert!(
        !after_pile.can_undo(),
        "force_draw_wonder_from_anywhere pulling from wonders_left must lock undo"
    );
    let mut pile_handoff = after_pile;
    pile_handoff.current_player_index = 1;
    assert!(
        !can_undo_move(&before_pile, &pile_handoff, 0),
        "can_undo_move must return false when wonder was pulled from wonders_left"
    );
}

#[test]
fn false_case_calendar_disclosure_on_handoff_and_look_only_calendar() {
    let mut game = two_player_game("undo-calendar-handoff", ["Maya", "Rome"]);
    if game.active_player() != 0 {
        game = play(game, 1, end_turn());
    }
    game = play(game, 0, research(Advance::Math, ResourcePile::food(2)));
    let home = game.player(0).cities[0].position;
    for _ in 0..2 {
        game = play(
            game,
            0,
            Action::Playing(PlayingAction::Collect(Collect::new(
                home,
                vec![PositionCollection::new(home, ResourcePile::food(1))],
                PlayingActionType::Collect,
            ))),
        );
    }
    game = play(game, 0, end_turn());
    game = play(game, 1, end_turn());
    game = play(game, 0, research(Advance::Astronomy, ResourcePile::food(2)));
    assert!(game.calendar_knowledge.is_some());

    // Look-only Calendar (uncommitted_calendar) is NOT undoable via canUndoMove.
    let calendar_open = play(
        game.clone(),
        0,
        Action::Playing(PlayingAction::Custom(CustomAction::new(
            CustomActionType::Calendar,
            None,
        ))),
    );
    assert!(calendar_open.uncommitted_calendar);
    assert!(!can_undo_move(&game, &calendar_open, 0));

    // Maya ends turn to Rome: calendar_knowledge does NOT change, so Maya's EndTurn IS undoable!
    let before_maya_end = game.clone();
    let after_maya_end = play(before_maya_end.clone(), 0, end_turn());
    assert_eq!(
        before_maya_end.calendar_knowledge,
        after_maya_end.calendar_knowledge
    );
    assert!(
        can_undo_move(&before_maya_end, &after_maya_end, 0),
        "Maya ending turn to Rome reveals nothing new and is undoable"
    );

    // Partial replay of Maya's EndTurn MUST preserve Maya's existing calendar_knowledge and Astronomy seal!
    let rewound_maya = rewind(&after_maya_end, log_length(&before_maya_end));
    assert_eq!(
        rewound_maya.calendar_knowledge, before_maya_end.calendar_knowledge,
        "partial replay for undo must preserve Maya's existing calendar_knowledge"
    );
    assert!(
        !rewound_maya.can_undo(),
        "Astronomy acquisition disclosure seal must remain locked after partial replay"
    );

    // Rome ends turn back to Maya: settle() discloses the top incident to Maya -> calendar_knowledge changes!
    let before_rome_end = after_maya_end;
    let after_rome_end = play(before_rome_end.clone(), 1, end_turn());
    assert_ne!(
        before_rome_end.calendar_knowledge,
        after_rome_end.calendar_knowledge
    );
    assert!(
        !can_undo_move(&before_rome_end, &after_rome_end, 1),
        "EndTurn handing off to Maya (disclosing Calendar knowledge) must NOT be undoable"
    );
}

#[test]
fn false_case_draft_finished_same_player_and_stripped() {
    let draft = setup_game(
        &GameSetupBuilder::new(2)
            .seed("undo-draft".into())
            .options(GameOptions {
                civilization: CivSetupOption::DraftThree,
                ..GameOptions::default()
            })
            .build(),
    );
    let pick = draft.civilization_draft.as_ref().unwrap().offers[0][0].clone();
    let after_pick = play(draft.clone(), 0, Action::ChooseCivilization(pick));
    assert!(!can_undo_move(&draft, &after_pick, 0));

    let g = two_player_game("undo-same-player", ["Rome", "Greece"]);
    let actor = g.active_player();
    let home = g.player(actor).cities[0].position;
    let after_collect = play(
        g.clone(),
        actor,
        Action::Playing(PlayingAction::Collect(Collect::new(
            home,
            vec![PositionCollection::new(home, ResourcePile::food(1))],
            PlayingActionType::Collect,
        ))),
    );
    assert_eq!(after_collect.active_player(), actor);
    assert!(!can_undo_move(&g, &after_collect, actor));

    let after_end = play(g.clone(), actor, end_turn());
    assert!(can_undo_move(&g, &after_end, actor));
    assert!(!can_undo_move(
        &strip_secret(g.clone(), Some(actor)),
        &strip_secret(after_end.clone(), Some(actor)),
        actor
    ));

    let mut finished = after_end;
    finished.state = GameState::Finished;
    assert!(!can_undo_move(&g, &finished, actor));
}

#[test]
fn replay_preserves_other_players_early_choices_and_action_plan_on_undo() {
    // 1. Preserve another player's early_choices during 3-player FreeAdvance handoff undo.
    let mut g3 = three_player_game("replay-preserve-early", ["Rome", "Greece", "Egypt"]);
    for p in &mut g3.players {
        p.objective_cards.clear();
    }
    for _ in 0..9 {
        let p = g3.active_player();
        g3 = play(g3, p, end_turn());
    }
    let first = g3.active_player();
    let order = g3.human_players_sorted(first);
    let second = order[1];
    let third = order[2];
    let offer = early_choices::offers(&g3, third)
        .into_iter()
        .find(|o| o.key.ends_with("/advance"))
        .expect("third player FreeAdvance offer");
    let before = play(
        g3,
        third,
        Action::QueueChoice {
            key: offer.key,
            response: Some(EventResponse::SelectAdvance(Advance::Storage)),
        },
    );
    assert_eq!(before.early_choices.len(), 1);
    assert_eq!(before.early_choices[0].player, third);

    let after = play(
        before.clone(),
        first,
        Action::Response(EventResponse::SelectAdvance(Advance::Storage)),
    );
    assert_eq!(after.active_player(), second);
    assert!(can_undo_move(&before, &after, first));

    let rewound = rewind(&after, log_length(&before));
    assert_eq!(rewound.active_player(), first);
    assert_eq!(
        rewound.early_choices, before.early_choices,
        "replay rewind must preserve third player's queued early_choices"
    );

    // 2. Preserve turn owner's action_plan during 3-player Great Person offer pass-around undo.
    let mut gp_seed = None;
    for n in 0..500 {
        let candidate = format!("gp-plan-seed-{n}");
        let g = three_player_game(&candidate, ["Rome", "Greece", "Egypt"]);
        if let Some(&top) = g.incidents_left.first()
            && matches!(
                g.cache.get_incident(top).base_effect,
                server::incident::IncidentBaseEffect::BarbariansMove
            )
            && g.cache.get_incident(top).name.starts_with("Great ")
        {
            gp_seed = Some(candidate);
            break;
        }
    }
    let seed = gp_seed.expect("should find seed with a BarbariansMove Great Person on top");
    let mut g = three_player_game(&seed, ["Rome", "Greece", "Egypt"]);
    let owner = g.active_player();
    let seq = g.human_players_sorted(owner);
    let mid = seq[1];
    let last = seq[2];
    let owner_city = g.player(owner).cities[0].position;

    let collect_food = |game: Game, seat: usize| -> Game {
        let city = game.player(seat).cities[0].position;
        play(
            game,
            seat,
            Action::Playing(PlayingAction::Collect(Collect::new(
                city,
                vec![PositionCollection::new(city, ResourcePile::food(1))],
                PlayingActionType::Collect,
            ))),
        )
    };

    // Round 1: owner advances Storage; mid and last advance Arts (+1 culture) and collect 2 food.
    g = collect_food(g, owner);
    g = play(g, owner, research(Advance::Storage, ResourcePile::food(2)));
    g = play(g, owner, end_turn());
    for seat in [mid, last] {
        g = play(g, seat, research(Advance::Arts, ResourcePile::food(2)));
        g = collect_food(g, seat);
        g = collect_food(g, seat);
        g = play(g, seat, end_turn());
    }

    // Round 2: owner advances Irrigation; mid and last advance Math (+1 culture -> 2 culture total!).
    g = collect_food(g, owner);
    g = collect_food(g, owner);
    g = play(
        g,
        owner,
        research(Advance::Irrigation, ResourcePile::food(2)),
    );
    g = play(g, owner, end_turn());
    for seat in [mid, last] {
        g = play(g, seat, research(Advance::Math, ResourcePile::food(2)));
        g = play(g, seat, end_turn());
    }
    assert!(g.player(mid).resources.culture_tokens >= 2);
    assert!(g.player(last).resources.culture_tokens >= 2);

    // Round 3: owner advances Math (+1 culture -> 3rd incident token triggers the Great Person!).
    g = collect_food(g, owner);
    g = collect_food(g, owner);
    g = play(g, owner, research(Advance::Math, ResourcePile::food(2)));
    assert_eq!(g.active_player(), owner);
    // Owner passes the 1-culture Great Person offer -> hands off to `mid`!
    g = play(
        g,
        owner,
        Action::Response(EventResponse::Payment(vec![ResourcePile::empty()])),
    );
    assert_eq!(g.active_player(), mid);

    let (plan_key, _) =
        action_queue::offer(&g, owner).expect("owner can queue during Great Person offer");
    let _ = owner_city;
    let before_mid = play(
        g,
        owner,
        Action::QueueMoves {
            key: plan_key,
            actions: vec![end_turn()],
            waiting: false,
        },
    );
    assert!(before_mid.action_plan.is_some());

    // `mid` passes the 2-culture Great Person offer -> hands off to `last`; `owner`'s action_plan stays intact!
    let after_mid = play(
        before_mid.clone(),
        mid,
        Action::Response(EventResponse::Payment(vec![ResourcePile::empty()])),
    );
    assert_eq!(after_mid.active_player(), last);
    assert_eq!(after_mid.action_plan, before_mid.action_plan);
    assert!(
        can_undo_move(&before_mid, &after_mid, mid),
        "mid's Great Person offer pass handing off to last must be undoable"
    );

    let rewound_mid = rewind(&after_mid, log_length(&before_mid));
    assert_eq!(rewound_mid.active_player(), mid);
    assert_eq!(
        rewound_mid.action_plan, before_mid.action_plan,
        "partial replay for undo must preserve turn owner's queued action_plan"
    );

    // When `last` passes the Great Person offer, settle() resumes `owner`'s action_plan -> NOT undoable!
    let after_last = play(
        after_mid.clone(),
        last,
        Action::Response(EventResponse::Payment(vec![ResourcePile::empty()])),
    );
    assert_ne!(after_mid.action_plan, after_last.action_plan);
    assert!(
        !can_undo_move(&after_mid, &after_last, last),
        "when settle() resumes another player's action_plan, can_undo_move must return false"
    );
}
