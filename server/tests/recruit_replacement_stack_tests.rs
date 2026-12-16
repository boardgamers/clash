use serde_json::{Value, json};
use server::action::{Action, execute_action, try_execute_action};
use server::cache::Cache;
use server::game::{Game, GameContext};
use server::game_data::GameData;
use server::leader::Leader;
use server::player::CostTrigger;
use server::playing_actions::PlayingAction;
use server::position::Position;
use server::recruit::{Recruit, recruit_cost_without_replaced};
use server::resource_pile::ResourcePile;
use server::unit::{Unit, UnitType, Units};
use server::web_view;

fn city() -> Position {
    Position::from_offset("C2")
}

fn remote() -> Position {
    Position::from_offset("A1")
}

// Real game data and action/query paths, with only the units and city reset to
// make the final stack (rather than an unrelated activation) decide each case.
fn fixture(local: &[UnitType]) -> Game {
    let mut data: Value =
        serde_json::from_str(include_str!("test_games/base/recruit.json")).unwrap();
    let p = &mut data["players"][0];
    p["civilization"] = json!("Persia");
    p["advances"] = json!(["Farming", "Mining"]);
    p["available_leaders"] = json!(["Cyrus", "Darius", "Xerxes"]);
    p["cities"] = json!([{
        "position": city(), "mood_state": "Neutral",
        "city_pieces": {"academy":0, "fortress":0, "temple":0}
    }]);
    p["units"] = Value::Array(
        local
            .iter()
            .enumerate()
            .map(|(id, kind)| json!({"id":id, "position":city(), "unit_type":kind}))
            .collect(),
    );
    p["next_unit_id"] = json!(local.len());
    p["resources"] = json!({"food":7,"wood":7,"ore":7,"ideas":7,
        "gold":7,"mood_tokens":7,"culture_tokens":7});
    p["resource_limit"] = p["resources"].clone();
    data["players"][1]["units"] = json!([]);
    data["players"][1]["cities"] = json!([{"position":"C1", "mood_state":"Neutral"}]);
    data["actions_left"] = json!(3);
    let data: GameData = serde_json::from_value(data).unwrap();
    let cache = Cache::new(&data.options);
    Game::from_data(data, cache, GameContext::Play)
}

fn old() -> UnitType {
    UnitType::Leader(Leader::Cyrus)
}

fn infantry() -> UnitType {
    UnitType::Infantry
}

fn troops(infantry: u8, settlers: u8, leader: Option<Leader>) -> Units {
    Units::new(settlers, infantry, 0, 0, 0, leader)
}

fn quote(game: &Game, units: &Units, replaced: &[u32]) -> Result<Value, String> {
    web_view::query(
        game,
        0,
        json!({
            "kind":"recruit", "city":city(), "units":units, "replaced":replaced
        }),
    )
}

fn action(units: &Units, replaced: &[u32]) -> Action {
    let payment: ResourcePile = units.clone().to_vec().iter().map(UnitType::cost).sum();
    Action::Playing(PlayingAction::Recruit(
        Recruit::new(units, city(), payment).with_replaced_units(replaced),
    ))
}

fn play(game: Game, units: &Units, replaced: &[u32]) -> Result<Game, String> {
    try_execute_action(game, action(units, replaced), 0)
}

fn army(game: &Game) -> usize {
    game.player(0)
        .get_units(city())
        .iter()
        .filter(|u| u.is_army_unit())
        .count()
}

fn assert_rejected(game: &Game, units: &Units, replaced: &[u32], reason: &str) {
    assert_eq!(quote(game, units, replaced).unwrap_err(), reason);
    assert_eq!(play(game.clone(), units, replaced).err().unwrap(), reason);
}

#[test]
fn local_leader_swap_counts_final_army_in_query_preview_and_execution() {
    let game = fixture(&[old(), infantry(), infantry()]);
    let units = troops(1, 0, Some(Leader::Darius));
    assert!(
        recruit_cost_without_replaced(
            &game,
            game.player(0),
            &units,
            city(),
            CostTrigger::NoModifiers
        )
        .is_ok(),
        "a preview must infer the mandatory local leader replacement"
    );
    let quoted = quote(&game, &units, &[0]).unwrap();
    assert_eq!(
        quoted["action"]["Playing"]["Recruit"]["replaced_units"],
        json!([0])
    );
    let after = try_execute_action(
        game.clone(),
        serde_json::from_value(quoted["action"].clone()).unwrap(),
        0,
    )
    .unwrap();
    assert_eq!(army(&after), 4);
    assert!(!after.player(0).units.iter().any(|u| u.id == 0));
    assert!(
        after
            .player(0)
            .get_units(city())
            .iter()
            .any(|u| u.unit_type == UnitType::Leader(Leader::Darius))
    );
    assert_eq!(
        after.player(0).resources.food,
        game.player(0).resources.food - 1
    );
    assert_eq!(
        after.player(0).resources.ore,
        game.player(0).resources.ore - 1
    );
}

#[test]
fn full_army_can_swap_leader_but_cannot_add_a_fifth_non_xerxes_unit() {
    let game = fixture(&[old(), infantry(), infantry(), infantry()]);
    let leader = troops(0, 0, Some(Leader::Darius));
    assert!(
        recruit_cost_without_replaced(
            &game,
            game.player(0),
            &leader,
            city(),
            CostTrigger::NoModifiers
        )
        .is_ok()
    );
    assert!(quote(&game, &leader, &[0]).is_ok());
    assert_eq!(army(&play(game.clone(), &leader, &[0]).unwrap()), 4);
    let overflow = troops(1, 0, Some(Leader::Darius));
    assert_eq!(
        recruit_cost_without_replaced(
            &game,
            game.player(0),
            &overflow,
            city(),
            CostTrigger::NoModifiers
        )
        .unwrap_err(),
        "Too many units in stack"
    );
    assert_rejected(&game, &overflow, &[0], "Too many units in stack");
}

#[test]
fn replacing_remote_leader_does_not_create_local_space() {
    let mut game = fixture(&[old(), infantry(), infantry(), infantry(), infantry()]);
    game.player_mut(0).get_unit_mut(0).position = remote();
    let units = troops(0, 0, Some(Leader::Darius));
    assert_rejected(&game, &units, &[0], "Too many units in stack");
    assert_eq!(
        recruit_cost_without_replaced(
            &game,
            game.player(0),
            &units,
            city(),
            CostTrigger::NoModifiers
        )
        .unwrap_err(),
        "Too many units in stack"
    );
}

#[test]
fn incoming_xerxes_grants_five_but_replacing_xerxes_removes_it() {
    let incoming = troops(1, 0, Some(Leader::Xerxes));
    let game = fixture(&[old(), infantry(), infantry(), infantry()]);
    assert!(quote(&game, &incoming, &[0]).is_ok());
    assert_eq!(army(&play(game, &incoming, &[0]).unwrap()), 5);

    let outgoing = fixture(&[
        UnitType::Leader(Leader::Xerxes),
        infantry(),
        infantry(),
        infantry(),
        infantry(),
    ]);
    let replacement = troops(0, 0, Some(Leader::Darius));
    assert_rejected(&outgoing, &replacement, &[0], "Too many units in stack");
    let four = fixture(&[
        UnitType::Leader(Leader::Xerxes),
        infantry(),
        infantry(),
        infantry(),
    ]);
    assert!(quote(&four, &replacement, &[0]).is_ok());
    assert_eq!(army(&play(four, &replacement, &[0]).unwrap()), 4);
}

#[test]
fn exhausted_infantry_supply_only_credits_local_replacements_for_stack() {
    let units = troops(1, 0, None);
    let mut local = fixture(&[infantry(), infantry(), infantry(), infantry()]);
    // All sixteen Infantry pieces are already on the board. The replacement
    // is mandatory, so no unrelated free supply can mask its position.
    let reserves = [
        remote(),
        Position::from_offset("B1"),
        Position::from_offset("B2"),
    ];
    for i in 0..12 {
        let p = local.player_mut(0);
        p.units
            .push(Unit::new(0, reserves[i / 4], infantry(), p.next_unit_id));
        p.next_unit_id += 1;
        assert_eq!(usize::from(p.available_units().infantry), 11 - i);
    }
    assert_eq!(local.player(0).available_units().infantry, 0);
    assert!(
        recruit_cost_without_replaced(
            &local,
            local.player(0),
            &units,
            city(),
            CostTrigger::NoModifiers
        )
        .is_ok()
    );
    assert!(quote(&local, &units, &[0]).is_ok());
    assert_eq!(army(&play(local.clone(), &units, &[0]).unwrap()), 4);
    let mut remote_replacement = local;
    remote_replacement.player_mut(0).get_unit_mut(0).position = remote();
    // Keep four Infantry in the city, with the piece to be replaced elsewhere.
    remote_replacement.player_mut(0).get_unit_mut(4).position = city();
    assert_rejected(&remote_replacement, &units, &[0], "Too many units in stack");
    // A replacement-free preview can still propose discarding a *different*,
    // local Infantry; the explicit remote replacement cannot borrow that slot.
    assert!(
        recruit_cost_without_replaced(
            &remote_replacement,
            remote_replacement.player(0),
            &units,
            city(),
            CostTrigger::NoModifiers
        )
        .is_ok()
    );
}

#[test]
fn settlers_do_not_take_army_slots_even_when_replacing_a_leader() {
    let game = fixture(&[old(), infantry(), infantry(), infantry(), UnitType::Settler]);
    let units = troops(0, 1, Some(Leader::Darius));
    assert!(quote(&game, &units, &[0]).is_ok());
    let after = play(game, &units, &[0]).unwrap();
    assert_eq!(army(&after), 4);
    assert_eq!(
        after
            .player(0)
            .get_units(city())
            .iter()
            .filter(|u| u.is_settler())
            .count(),
        2
    );
}

#[test]
fn replacement_does_not_bypass_city_capacity_or_payment() {
    let mut game = fixture(&[old(), infantry(), infantry(), infantry()]);
    let units = troops(1, 0, Some(Leader::Darius));
    game.player_mut(0).get_city_mut(city()).mood_state = server::city::MoodState::Angry;
    assert_rejected(&game, &units, &[0], "Too many units");
    let mut game = fixture(&[old(), infantry(), infantry()]);
    game.player_mut(0).resources = ResourcePile::empty();
    assert!(quote(&game, &units, &[0]).is_err());
    assert!(play(game, &units, &[0]).is_err());
    let game = fixture(&[old(), infantry(), infantry()]);
    let query_input = json!({"kind":"recruit","city":city(),"units":units,
        "replaced":[0],"payment":ResourcePile::empty()});
    assert_eq!(
        web_view::query(&game, 0, query_input).unwrap_err(),
        "Choose a valid recruitment payment"
    );
}

#[test]
fn legal_leader_swap_survives_undo_and_redo() {
    let before = fixture(&[old(), infantry(), infantry(), infantry()]);
    let units = troops(0, 0, Some(Leader::Darius));
    let after = play(before.clone(), &units, &[0]).unwrap();
    assert_eq!(army(&after), 4);
    assert!(after.can_undo());
    let reloaded = Game::from_data(after.cloned_data(), after.cache.clone(), GameContext::Play);
    let undone = execute_action(reloaded, Action::Undo, 0);
    assert_eq!(
        serde_json::to_value(undone.cloned_data()).unwrap()["players"][0]["units"],
        serde_json::to_value(before.cloned_data()).unwrap()["players"][0]["units"]
    );
    let redone = execute_action(undone, Action::Redo, 0);
    assert_eq!(
        serde_json::to_value(redone.cloned_data()).unwrap()["players"][0]["units"],
        serde_json::to_value(after.cloned_data()).unwrap()["players"][0]["units"]
    );
    assert_eq!(army(&redone), 4);
}
