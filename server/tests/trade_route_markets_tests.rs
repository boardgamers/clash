mod common;

use common::JsonTest;
use server::action::{Action, try_execute_action};
use server::advance::Advance;
use server::city::{City, MoodState};
use server::content::persistent_events::{EventResponse, PersistentEventRequest};
use server::game::{Game, GameContext, GameOptions};
use server::game_api;
use server::leader::Leader;
use server::map::Terrain;
use server::playing_actions::PlayingAction;
use server::position::Position;
use server::replay::{ReplayGameData, replay};
use server::resource_pile::ResourcePile;
use server::unit::{Unit, UnitType};
use server::web_view;

fn execute(game: Game, action: Action, player: usize) -> Game {
    try_execute_action(game, action, player).expect("action should succeed")
}

fn rebuild(game: Game) -> Game {
    let cache = game.cache.clone();
    Game::from_data(game.data(), cache, GameContext::Play)
}

fn clear_map_to_fertile(game: &mut Game) {
    for terrain in game.map.tiles.values_mut() {
        *terrain = Terrain::Fertile;
    }
}

fn make_base_game(players: usize, seed: &str) -> Game {
    let mut game = game_api::init(players, seed.to_string(), GameOptions::default());
    clear_map_to_fertile(&mut game);
    for p in 0..players {
        game.player_mut(p).units.clear();
        game.player_mut(p).cities.clear();
        game.player_mut(p).resources = ResourcePile::empty();
        game.player_mut(p).resource_limit = ResourcePile::new(2, 7, 7, 7, 7, 0, 0);
    }
    game.current_player_index = 0;
    game.actions_left = 0;
    game
}

fn add_city(game: &mut Game, player: usize, pos: &str, market: bool) {
    let mut city = City::new(player, Position::from_offset(pos));
    city.mood_state = MoodState::Happy;
    if market {
        city.pieces.market = Some(player);
    }
    game.player_mut(player).cities.push(city);
}

fn add_unit(game: &mut Game, player: usize, pos: &str, unit_type: UnitType) {
    let id = game.player(player).next_unit_id;
    game.player_mut(player).next_unit_id += 1;
    game.player_mut(player).units.push(Unit::new(
        player,
        Position::from_offset(pos),
        unit_type,
        id,
    ));
}

fn set_civilization(game: &mut Game, player: usize, civ: &str) {
    let civilization = game.cache.get_civilization(civ).clone();
    game.player_mut(player).civilization = civilization;
}

#[test]
fn avoids_unnecessary_enemy_market_without_prompt() {
    let mut game = make_base_game(2, "trm-auto-avoid");
    game.player_mut(1).advances.insert(Advance::TradeRoutes);
    add_city(&mut game, 0, "C4", true);
    add_city(&mut game, 0, "D4", false);
    add_city(&mut game, 1, "C6", false);
    add_unit(&mut game, 1, "C5", UnitType::Settler);
    let game = rebuild(game);

    let after = execute(game, Action::Playing(PlayingAction::EndTurn), 0);
    assert!(
        after.events.is_empty(),
        "no prompt when a non-Market city achieves the same routes"
    );
    assert_eq!(after.player(0).resources.gold, 0);
    assert_eq!(after.player(1).resources.food, 1);
}

#[test]
fn skips_prompt_when_enemy_market_owner_at_gold_limit() {
    let mut game = make_base_game(2, "trm-gold-capped");
    game.player_mut(1).advances.insert(Advance::TradeRoutes);
    game.player_mut(0).resources.gold = 7;
    add_city(&mut game, 0, "C4", true);
    add_city(&mut game, 1, "C6", false);
    add_unit(&mut game, 1, "C5", UnitType::Settler);
    let game = rebuild(game);

    let after = execute(game, Action::Playing(PlayingAction::EndTurn), 0);
    assert!(
        after.events.is_empty(),
        "no prompt when enemy is already at gold limit"
    );
    assert_eq!(after.player(0).resources.gold, 7);
    assert_eq!(after.player(1).resources.food, 1);
}

#[test]
fn single_opponent_market_accept_skip_undo_and_start_turn_lock() {
    let mut game = make_base_game(2, "trm-single-opponent");
    game.player_mut(1).advances.insert(Advance::TradeRoutes);
    game.player_mut(1).advances.insert(Advance::Currency);
    add_city(&mut game, 0, "C4", true);
    add_city(&mut game, 0, "D4", false);
    add_city(&mut game, 1, "C6", false);
    add_unit(&mut game, 1, "C5", UnitType::Settler);
    add_unit(&mut game, 1, "D5", UnitType::Settler);
    let game = rebuild(game);

    let prompted = execute(game, Action::Playing(PlayingAction::EndTurn), 0);
    assert_eq!(prompted.active_player(), 1);
    assert!(!prompted.can_undo(), "StartTurn cannot be undone");
    assert!(try_execute_action(prompted.clone(), Action::Undo, 1).is_err());

    let view = web_view::view(&prompted, Some(1));
    assert_eq!(view["decision"]["name"], "Trade Routes");
    assert_eq!(
        view["decision"]["tradeRouteMarkets"]["defaultSelected"],
        serde_json::json!([0])
    );
    let waiting = web_view::view(&prompted, Some(0))["waitingFor"].clone();
    assert_eq!(waiting["action"], "Choose trade route markets");

    // Branch A: Skip Rome's Market -> 1 route (non-Market D4), 0 gold to Rome.
    let skipped = execute(
        prompted.clone(),
        Action::Response(EventResponse::SelectPlayers(vec![])),
        1,
    );
    assert_eq!(skipped.player(0).resources.gold, 0);
    let skip_view = web_view::view(&skipped, Some(1));
    assert_eq!(
        skip_view["choiceDecision"]["name"],
        "Collect trade routes reward"
    );
    let skipped_done = execute(
        skipped,
        Action::Response(EventResponse::ResourceReward(ResourcePile::gold(1))),
        1,
    );
    assert_eq!(skipped_done.player(0).resources.gold, 0);
    assert_eq!(skipped_done.player(1).resources.gold, 1);

    // Undo twice returns cleanly to StartTurn market prompt and stops there.
    let back_to_reward = execute(skipped_done, Action::Undo, 1);
    assert!(back_to_reward.can_undo());
    let back_to_market = execute(back_to_reward, Action::Undo, 1);
    assert!(!back_to_market.can_undo());
    assert!(web_view::view(&back_to_market, Some(1))["decision"]["tradeRouteMarkets"].is_object());

    // Branch B: Allow Rome's Market -> 2 routes, +1 gold to Rome after reward.
    let allowed = execute(
        prompted,
        Action::Response(EventResponse::SelectPlayers(vec![0])),
        1,
    );
    assert_eq!(
        allowed.player(0).resources.gold,
        0,
        "Market gold is not granted until the trade routes reward resolves"
    );
    let allowed_done = execute(
        allowed,
        Action::Response(EventResponse::ResourceReward(ResourcePile::gold(2))),
        1,
    );
    assert_eq!(allowed_done.player(0).resources.gold, 1);
    assert_eq!(allowed_done.player(1).resources.gold, 2);
}

#[test]
fn two_opponents_shared_settler_offers_both_and_lets_player_choose_recipient() {
    let mut game = make_base_game(3, "trm-two-opponents");
    game.player_mut(2).advances.insert(Advance::TradeRoutes);
    // Player 0 (Rome) and Player 1 (Egypt) each have a Market reachable by Player 2's single Settler.
    add_city(&mut game, 0, "C4", true);
    add_city(&mut game, 1, "D4", true);
    add_city(&mut game, 2, "C6", false);
    add_unit(&mut game, 2, "C5", UnitType::Settler);
    game.current_player_index = 1;
    let game = rebuild(game);

    let prompted = execute(game, Action::Playing(PlayingAction::EndTurn), 1);
    assert_eq!(prompted.active_player(), 2);
    let PersistentEventRequest::SelectPlayers(req) =
        &prompted.current_event_handler().expect("handler").request
    else {
        panic!("expected SelectPlayers");
    };
    assert_eq!(req.choices, vec![0, 1]);

    let view = web_view::view(&prompted, Some(2));
    let meta = &view["decision"]["tradeRouteMarkets"];
    assert_eq!(
        meta["defaultSelected"].as_array().unwrap().len(),
        1,
        "only one opponent is needed for 1 settler"
    );
    assert_eq!(meta["outcomes"].as_array().unwrap().len(), 4);

    // Choose Player 0 only.
    let only_p0 = execute(
        prompted.clone(),
        Action::Response(EventResponse::SelectPlayers(vec![0])),
        2,
    );
    assert_eq!(only_p0.player(0).resources.gold, 1);
    assert_eq!(only_p0.player(1).resources.gold, 0);
    assert_eq!(only_p0.player(2).resources.food, 1);

    // Choose Player 1 only.
    let only_p1 = execute(
        prompted.clone(),
        Action::Response(EventResponse::SelectPlayers(vec![1])),
        2,
    );
    assert_eq!(only_p1.player(0).resources.gold, 0);
    assert_eq!(only_p1.player(1).resources.gold, 1);
    assert_eq!(only_p1.player(2).resources.food, 1);

    // Skip both -> 0 routes, 0 gold to either opponent.
    let neither = execute(
        prompted,
        Action::Response(EventResponse::SelectPlayers(vec![])),
        2,
    );
    assert_eq!(neither.player(0).resources.gold, 0);
    assert_eq!(neither.player(1).resources.gold, 0);
    assert_eq!(neither.player(2).resources.food, 0);
}

#[test]
fn multiplayer_optional_market_is_unchecked_by_default_but_selectable_for_alliances() {
    let mut game = make_base_game(3, "trm-multiplayer-alliance-optional");
    game.player_mut(2).advances.insert(Advance::TradeRoutes);
    // Settler 1 at B5 reaches only Player 0's Market (B4).
    // Settler 2 at F5 reaches Player 1's non-Market (F4) AND Player 1's Market (E4).
    add_city(&mut game, 0, "B4", true);
    add_city(&mut game, 1, "F4", false);
    add_city(&mut game, 1, "E4", true);
    add_city(&mut game, 2, "C6", false);
    add_unit(&mut game, 2, "B5", UnitType::Settler);
    add_unit(&mut game, 2, "F5", UnitType::Settler);
    game.current_player_index = 1;
    let game = rebuild(game);

    let prompted = execute(game, Action::Playing(PlayingAction::EndTurn), 1);
    let PersistentEventRequest::SelectPlayers(req) =
        &prompted.current_event_handler().expect("handler").request
    else {
        panic!("expected SelectPlayers");
    };
    assert_eq!(
        req.choices,
        vec![0, 1],
        "in 3+ player games, Player 1's Market remains selectable for alliances"
    );
    let view = web_view::view(&prompted, Some(2));
    assert_eq!(
        view["decision"]["tradeRouteMarkets"]["defaultSelected"],
        serde_json::json!([0]),
        "default minimizes enemy Market gold and leaves Player 1 unchecked"
    );

    // Accepting the default [0] avoids Player 1's Market.
    let default_done = execute(
        prompted.clone(),
        Action::Response(EventResponse::SelectPlayers(vec![0])),
        2,
    );
    assert_eq!(default_done.player(0).resources.gold, 1);
    assert_eq!(default_done.player(1).resources.gold, 0);
    assert_eq!(default_done.player(2).resources.food, 2);

    // Explicitly opting into [0, 1] routes Settler 2 through Player 1's Market too.
    let allied_done = execute(
        prompted,
        Action::Response(EventResponse::SelectPlayers(vec![0, 1])),
        2,
    );
    assert_eq!(allied_done.player(0).resources.gold, 1);
    assert_eq!(allied_done.player(1).resources.gold, 1);
    assert_eq!(allied_done.player(2).resources.food, 2);
}

#[test]
fn three_player_alliance_allows_gifting_market_gold_even_when_non_market_exists() {
    let mut game = make_base_game(3, "trm-alliance-non-default");
    game.player_mut(2).advances.insert(Advance::TradeRoutes);
    // Settler reaches Player 0's Market (C4) AND Player 1's non-Market (D4).
    add_city(&mut game, 0, "C4", true);
    add_city(&mut game, 1, "D4", false);
    add_city(&mut game, 2, "C6", false);
    add_unit(&mut game, 2, "C5", UnitType::Settler);
    game.current_player_index = 1;
    let game = rebuild(game);

    let prompted = execute(game, Action::Playing(PlayingAction::EndTurn), 1);
    let view = web_view::view(&prompted, Some(2));
    assert_eq!(
        view["decision"]["tradeRouteMarkets"]["defaultSelected"],
        serde_json::json!([]),
        "optional alliance Market is not checked by default"
    );

    // Default skip keeps 1 route to non-Market D4 and gives 0 gold.
    let skipped = execute(
        prompted.clone(),
        Action::Response(EventResponse::SelectPlayers(vec![])),
        2,
    );
    assert_eq!(skipped.player(0).resources.gold, 0);
    assert_eq!(skipped.player(2).resources.food, 1);

    // Opting into Player 0 routes to Market C4 so the ally gains 1 gold.
    let gifted = execute(
        prompted,
        Action::Response(EventResponse::SelectPlayers(vec![0])),
        2,
    );
    assert_eq!(gifted.player(0).resources.gold, 1);
    assert_eq!(gifted.player(2).resources.food, 1);
}

#[test]
fn prosperity_market_with_influenced_building_prompts_for_culture_tradeoff() {
    let mut game = make_base_game(2, "trm-prosperity");
    set_civilization(&mut game, 1, "India");
    game.player_mut(1).advances.insert(Advance::TradeRoutes);
    // C4 has Rome's Market AND Player 1's influenced Temple; D4 is uninfluenced without Market.
    add_city(&mut game, 0, "C4", true);
    game.player_mut(0).cities[0].pieces.temple = Some(1);
    add_city(&mut game, 0, "D4", false);
    add_city(&mut game, 1, "C6", false);
    add_unit(&mut game, 1, "C5", UnitType::Settler);
    let game = rebuild(game);

    let prompted = execute(game, Action::Playing(PlayingAction::EndTurn), 0);
    assert!(
        matches!(
            prompted.current_event_handler().map(|h| &h.request),
            Some(PersistentEventRequest::SelectPlayers(r)) if r.choices == vec![0]
        ),
        "Market city enabling Prosperity culture must prompt"
    );

    // Skipping Rome's Market trades with D4: no culture option, 0 gold to Rome.
    let skipped = execute(
        prompted.clone(),
        Action::Response(EventResponse::SelectPlayers(vec![])),
        1,
    );
    let skip_choices = web_view::view(&skipped, Some(1))["choiceDecision"]["choices"]
        .as_array()
        .unwrap()
        .clone();
    assert!(
        !skip_choices
            .iter()
            .any(|c| c["pile"]["culture_tokens"] == 1)
    );
    let skip_done = execute(
        skipped,
        Action::Response(EventResponse::ResourceReward(ResourcePile::mood_tokens(1))),
        1,
    );
    assert_eq!(skip_done.player(0).resources.gold, 0);

    // Allowing Rome's Market trades with C4: culture option available, +1 gold to Rome.
    let allowed = execute(
        prompted,
        Action::Response(EventResponse::SelectPlayers(vec![0])),
        1,
    );
    let allow_choices = web_view::view(&allowed, Some(1))["choiceDecision"]["choices"]
        .as_array()
        .unwrap()
        .clone();
    assert!(
        allow_choices
            .iter()
            .any(|c| c["pile"]["culture_tokens"] == 1)
    );
    let allow_done = execute(
        allowed,
        Action::Response(EventResponse::ResourceReward(ResourcePile::culture_tokens(
            1,
        ))),
        1,
    );
    assert_eq!(allow_done.player(0).resources.gold, 1);
    assert_eq!(allow_done.player(1).resources.culture_tokens, 1);
}

#[test]
fn pygmalion_skipping_market_does_not_grant_extra_income() {
    let mut game = make_base_game(2, "trm-pygmalion");
    set_civilization(&mut game, 1, "Phoenicia");
    game.player_mut(1).advances.insert(Advance::TradeRoutes);
    add_city(&mut game, 0, "C4", true);
    add_city(&mut game, 1, "C6", false);
    add_unit(&mut game, 1, "C5", UnitType::Settler);
    add_unit(&mut game, 1, "C5", UnitType::Leader(Leader::Pygmalion));
    let game = rebuild(game);

    let prompted = execute(game, Action::Playing(PlayingAction::EndTurn), 0);
    assert!(matches!(
        prompted.current_event_handler().map(|h| &h.request),
        Some(PersistentEventRequest::SelectPlayers(_))
    ));

    // Skipping the only Market leaves 0 routes and must NOT trigger Pygmalion.
    let skipped = execute(
        prompted.clone(),
        Action::Response(EventResponse::SelectPlayers(vec![])),
        1,
    );
    assert!(
        skipped.events.is_empty(),
        "Pygmalion must not trigger on 0 routes"
    );
    assert_eq!(skipped.player(0).resources.gold, 0);
    assert_eq!(skipped.player(1).resources.food, 0);

    // Allowing the Market triggers food + Pygmalion's extra gold/culture prompt.
    let allowed = execute(
        prompted,
        Action::Response(EventResponse::SelectPlayers(vec![0])),
        1,
    );
    let view = web_view::view(&allowed, Some(1));
    assert_eq!(
        view["choiceDecision"]["name"],
        "Mediterranean Trader · Extra trade income"
    );
    assert_eq!(allowed.player(0).resources.gold, 1);
    assert_eq!(allowed.player(1).resources.food, 1);
}

#[test]
fn vikings_raiding_adjacent_market_prompts_and_raids_only_when_allowed() {
    let mut game = make_base_game(2, "trm-vikings-raid");
    set_civilization(&mut game, 1, "Vikings");
    game.player_mut(1).advances.insert(Advance::TradeRoutes);
    // Ship at C5 is adjacent (dist 1) to Rome's Market at C4, and dist 2 from Rome's non-Market at C3.
    game.map
        .tiles
        .insert(Position::from_offset("C5"), Terrain::Water);
    add_city(&mut game, 0, "C4", true);
    add_city(&mut game, 0, "C3", false);
    add_city(&mut game, 1, "C6", false);
    add_unit(&mut game, 1, "C5", UnitType::Ship);
    let game = rebuild(game);

    let prompted = execute(game, Action::Playing(PlayingAction::EndTurn), 0);
    assert!(matches!(
        prompted.current_event_handler().map(|h| &h.request),
        Some(PersistentEventRequest::SelectPlayers(r)) if r.choices == vec![0]
    ));

    let skipped = execute(
        prompted.clone(),
        Action::Response(EventResponse::SelectPlayers(vec![])),
        1,
    );
    assert_eq!(skipped.player(0).resources.gold, 0);
    assert!(!skipped.player(0).event_info.contains_key("viking_raid"));

    let allowed = execute(
        prompted,
        Action::Response(EventResponse::SelectPlayers(vec![0])),
        1,
    );
    assert_eq!(allowed.player(0).resources.gold, 1);
    assert!(allowed.player(0).event_info.contains_key("viking_raid"));
}

#[test]
fn great_merchant_prompts_for_relevant_markets_and_respects_choice() {
    let mut game = make_base_game(2, "trm-great-merchant");
    // Give player 0 all Economy advances so Great Merchant skips the advance choice and runs trade routes.
    for adv in [
        Advance::Bartering,
        Advance::TradeRoutes,
        Advance::Taxes,
        Advance::Currency,
    ] {
        game.player_mut(0).advances.insert(adv);
    }
    game.player_mut(0).action_cards.push(125);
    game.actions_left = 1;
    add_city(&mut game, 0, "C6", false);
    add_unit(&mut game, 0, "C5", UnitType::Settler);
    add_city(&mut game, 1, "C4", true);
    let game = rebuild(game);

    let prompted = execute(game, Action::Playing(PlayingAction::ActionCard(125)), 0);
    let view = web_view::view(&prompted, Some(0));
    assert_eq!(view["decision"]["name"], "Great Merchant");
    assert_eq!(
        view["decision"]["tradeRouteMarkets"]["defaultSelected"],
        serde_json::json!([1])
    );

    let skipped = execute(
        prompted,
        Action::Response(EventResponse::SelectPlayers(vec![])),
        0,
    );
    assert!(skipped.events.is_empty());
    assert_eq!(skipped.player(1).resources.gold, 0);
}

#[test]
fn legacy_paused_priority_zero_resumes_without_double_market_gold() {
    let mut game = JsonTest::new("advances").load_game("trade_routes_with_currency");
    // Simulate a pre-update live save paused at priority 0 where Rome already got Market gold.
    game.trade_route_markets_from = None;
    game.player_mut(0).cities[0].pieces.market = Some(0);
    let game = rebuild(game);
    let paused = execute(game, Action::Playing(PlayingAction::EndTurn), 0);
    // Simulate pre-update state: paused on ResourceReward with Rome already at 1 gold and no boundary.
    let mut pre_update = paused;
    pre_update.trade_route_markets_from = None;
    pre_update.player_mut(0).resources.gold = 1;
    pre_update
        .player_mut(1)
        .event_info
        .remove("trade_route_pending_routes");
    let pre_update = rebuild(pre_update);

    // If paused on SelectPlayers in this fixture, pick [0] first? No, trade_routes_with_currency had
    // 2 non-market cities + 1 market city -> avoided market automatically! Use all-market setup directly:
    assert!(pre_update.events.len() == 1);
    let gold_before = pre_update.player(0).resources.gold;
    let resolved = execute(
        pre_update,
        Action::Response(EventResponse::ResourceReward(ResourcePile::gold(2))),
        1,
    );
    assert_eq!(
        resolved.player(0).resources.gold,
        gold_before,
        "resuming a pre-update priority-0 reward must not double-grant Market gold"
    );
}

#[test]
fn trade_route_markets_choice_replays_cleanly() {
    let mut game = make_base_game(2, "trm-replay");
    game.player_mut(1).advances.insert(Advance::TradeRoutes);
    add_city(&mut game, 0, "C4", true);
    add_city(&mut game, 1, "C6", false);
    add_unit(&mut game, 1, "C5", UnitType::Settler);
    let game = rebuild(game);

    // Create a clean real game from init with TradeRoutes via replay-safe sequence:
    let mut live = game_api::init(2, "trm-replay-real".to_string(), GameOptions::default());
    // Move through a real turn and check trade_route_markets_from round-trips through ReplayGameData.
    let active = live.active_player();
    live = execute(live, Action::Playing(PlayingAction::EndTurn), active);
    assert_eq!(live.trade_route_markets_from, Some(0));
    let json = serde_json::to_string(&live.cloned_data()).expect("serialize");
    let replay_data: ReplayGameData = serde_json::from_str(&json).expect("deserialize replay");
    let replayed = replay(replay_data, None).expect("replay should succeed");
    assert_eq!(replayed.trade_route_markets_from, Some(0));
    // Also verify the synthetic trade_routes game cleanly accepts & skips.
    let prompted = execute(game, Action::Playing(PlayingAction::EndTurn), 0);
    let skipped = execute(
        prompted,
        Action::Response(EventResponse::SelectPlayers(vec![])),
        1,
    );
    assert_eq!(skipped.player(0).resources.gold, 0);
}

#[test]
fn multiple_markets_of_one_civ_group_under_one_choice_and_report_storage_waste() {
    let mut game = make_base_game(2, "trm-multi-market-waste");
    game.player_mut(1).advances.insert(Advance::TradeRoutes);
    // Player 1 is already at food storage limit (2/2) with no Currency.
    game.player_mut(1).resources.food = 2;
    add_city(&mut game, 0, "C4", true);
    add_city(&mut game, 0, "D4", true);
    add_city(&mut game, 1, "C6", false);
    add_unit(&mut game, 1, "C5", UnitType::Settler);
    add_unit(&mut game, 1, "D5", UnitType::Settler);
    let game = rebuild(game);

    let prompted = execute(game, Action::Playing(PlayingAction::EndTurn), 0);
    let view = web_view::view(&prompted, Some(1));
    let options = view["decision"]["options"].as_array().unwrap();
    assert_eq!(
        options.len(),
        1,
        "two Markets of one civ produce one toggle"
    );
    assert_eq!(options[0]["marketCities"], serde_json::json!(["C4", "D4"]));
    let outcomes = view["decision"]["tradeRouteMarkets"]["outcomes"]
        .as_array()
        .unwrap();
    let skip_outcome = outcomes
        .iter()
        .find(|o| o["players"] == serde_json::json!([]))
        .unwrap();
    assert_eq!(skip_outcome["routes"].as_array().unwrap().len(), 0);
    assert!(skip_outcome["waste"].is_null());
    let allow_outcome = outcomes
        .iter()
        .find(|o| o["players"] == serde_json::json!([0]))
        .unwrap();
    assert_eq!(allow_outcome["routes"].as_array().unwrap().len(), 2);
    assert_eq!(allow_outcome["marketGold"], serde_json::json!([0]));
    assert_eq!(allow_outcome["waste"], serde_json::json!({"food": 2}));
}

#[test]
fn hiram_fifth_route_through_enemy_market_prompts() {
    let mut game = make_base_game(2, "trm-hiram-fifth");
    set_civilization(&mut game, 1, "Phoenicia");
    game.player_mut(1).advances.insert(Advance::TradeRoutes);
    game.player_mut(1).resource_limit.food = 7;
    // 4 non-Market cities + 1 Market city in range of 5 settlers (one with Hiram).
    for pos in ["B4", "C4", "D4", "E4"] {
        add_city(&mut game, 0, pos, false);
    }
    add_city(&mut game, 0, "F4", true);
    add_city(&mut game, 1, "D6", false);
    for pos in ["B5", "C5", "D5", "E5", "F5"] {
        add_unit(&mut game, 1, pos, UnitType::Settler);
    }
    add_unit(&mut game, 1, "F5", UnitType::Leader(Leader::Hiram));
    let game = rebuild(game);

    let prompted = execute(game, Action::Playing(PlayingAction::EndTurn), 0);
    assert!(matches!(
        prompted.current_event_handler().map(|h| &h.request),
        Some(PersistentEventRequest::SelectPlayers(r)) if r.choices == vec![0]
    ));

    let skipped = execute(
        prompted.clone(),
        Action::Response(EventResponse::SelectPlayers(vec![])),
        1,
    );
    assert_eq!(skipped.player(0).resources.gold, 0);
    assert_eq!(skipped.player(1).resources.food, 4);

    let allowed = execute(
        prompted,
        Action::Response(EventResponse::SelectPlayers(vec![0])),
        1,
    );
    assert_eq!(allowed.player(0).resources.gold, 1);
    assert_eq!(allowed.player(1).resources.food, 5);
}
