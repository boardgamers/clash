#![allow(clippy::pedantic)]

extern crate console_error_panic_hook;
use crate::cache::Cache;
use crate::game::{GameContext, GameOptions};
use crate::game_data::GameData;
use crate::replay::ReplayGameData;
use crate::{game::Game, game_api, replay};
use serde::{Deserialize, Serialize};
use std::mem;
use wasm_bindgen::prelude::*;

#[derive(Serialize, Deserialize)]
pub struct PlayerMetaData {
    name: String,
}

fn get_game(data: String) -> Game {
    console_error_panic_hook::set_once();
    let game_data: GameData = serde_json::from_str(&data).expect("Could not deserialize game data");
    let cache = Cache::new(&game_data.options);
    Game::from_data(game_data, cache, GameContext::Play)
}

thread_local! {
    // Only immutable viewer queries share this state. Keep one exact snapshot;
    // changing games, seats' filtered data, Undo or predictions replaces it.
    static VIEW_GAME: std::cell::RefCell<Option<(String, Game)>> = const { std::cell::RefCell::new(None) };
}

fn with_view_game<T>(data: String, query: impl FnOnce(&Game) -> T) -> T {
    VIEW_GAME.with(|cache| {
        let mut cached = cache.borrow_mut();
        if cached.as_ref().is_none_or(|(raw, _)| raw != &data) {
            let game = get_game(data.clone());
            *cached = Some((data, game));
        }
        query(&cached.as_ref().expect("cached viewer state").1)
    })
}

fn from_game(game: Game) -> String {
    serde_json::to_string(&game.data()).expect("game should be serializable")
}

// BGS saves these separately from moves. Do not advance the game here: its
// settings endpoint does not update the active player, timers or move log.
#[wasm_bindgen(js_name = "setPlayerSettings")]
pub fn set_player_settings(
    data: String,
    player: usize,
    settings: JsValue,
) -> Result<String, JsValue> {
    let settings: crate::player::PlayerSettings =
        serde_wasm_bindgen::from_value(settings).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let mut game = get_game(data);
    let p = game
        .players
        .get_mut(player)
        .filter(|p| p.is_human())
        .ok_or_else(|| JsValue::from_str("Invalid player"))?;
    if settings.skip_raze_city.is_some() {
        p.settings.skip_raze_city = settings.skip_raze_city;
    }
    if settings.keep_government.is_some() {
        p.settings.keep_government = settings.keep_government;
    }
    Ok(from_game(game))
}

#[wasm_bindgen(js_name = "playerSettings")]
pub fn player_settings(data: String, player: usize) -> Result<JsValue, JsValue> {
    let game = get_game(data);
    let p = game
        .players
        .get(player)
        .filter(|p| p.is_human())
        .ok_or_else(|| JsValue::from_str("Invalid player"))?;
    serde_wasm_bindgen::to_value(&p.settings).map_err(|e| JsValue::from_str(&e.to_string()))
}

#[derive(Deserialize)]
pub struct AnalysisOptions {
    player: Option<usize>,
    seed: String,
}

#[wasm_bindgen(js_name = "canLaunchAnalysisMode")]
pub fn can_launch_analysis_mode(data: String) -> bool {
    let game = get_game(data);
    !game.cancelled && (game_api::ended(&game) || crate::analysis::can_create(&game))
}

#[wasm_bindgen(js_name = "createAnalysisScenario")]
pub fn create_analysis_scenario(data: String, options: JsValue) -> Result<String, JsValue> {
    let options: AnalysisOptions =
        serde_wasm_bindgen::from_value(options).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let game = get_game(data);
    if game.cancelled {
        return Err(JsValue::from_str(
            "Analysis is unavailable for a cancelled game",
        ));
    }
    let game = crate::analysis::create(game, options.player, &options.seed)
        .map_err(|e| JsValue::from_str(&e))?;
    // Canonical object ordering also covers custom_data maps.
    let value = serde_json::to_value(game.data()).map_err(|e| JsValue::from_str(&e.to_string()))?;
    serde_json::to_string(&value).map_err(|e| JsValue::from_str(&e.to_string()))
}

#[derive(Deserialize)]
pub struct CreateAnalysisOptions {
    to: usize,
}

#[wasm_bindgen(js_name = "createAnalysis")]
pub fn create_analysis(data: String, options: JsValue) -> Result<String, JsValue> {
    let options: CreateAnalysisOptions =
        serde_wasm_bindgen::from_value(options).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let mut game = get_game(data);
    if game.cancelled {
        return Err(JsValue::from_str(
            "Analysis is unavailable for a cancelled game",
        ));
    }
    if options.to != game_api::log_length(&game) {
        return Err(JsValue::from_str(
            "Clash analysis starts from the current position; historical board snapshots cannot be used to simulate hidden cards.",
        ));
    }
    game.board_history = Default::default();
    game.trade_offers.clear();
    game.trade_marks.clear();
    game.next_trade_id = 0;
    game.trade_asks_this_turn = 0;
    game.early_choice_update = false;
    for player in &mut game.players {
        player.settings = Default::default();
    }
    Ok(from_game(game))
}

#[wasm_bindgen]
pub async fn init(
    player_amount: usize,
    _expansions: JsValue,
    options: JsValue,
    seed: String,
    _creator: JsValue,
) -> String {
    let options = serde_wasm_bindgen::from_value::<GameOptions>(options)
        .expect("options should be serializable");
    let game = game_api::init(player_amount, seed, options);
    from_game(game)
}

#[wasm_bindgen(js_name = move)]
pub fn execute_move(game: String, move_data: String, player_index: usize) -> String {
    let game = get_game(game);
    let action = serde_json::from_str(&move_data).expect("move should be of type action");
    let game = crate::board_history::execute(game, action, player_index)
        .expect("could not execute action");
    from_game(game)
}

/// BGS bot engine contract: play one AI move for `player_index` (optional `profile`:
/// `"casual"` for heuristic, `"mid"` / omitted for the neural value bot when compiled
/// with `--features bot-nn`) and return the updated serialized `GameData`.
#[wasm_bindgen(js_name = "moveAI")]
pub fn move_ai(
    data: String,
    player_index: usize,
    profile: Option<String>,
) -> Result<String, JsValue> {
    let game = get_game(data);
    let next = crate::bot::execute_ai_move_for_profile(game, player_index, profile.as_deref())
        .map_err(|e| JsValue::from_str(&e))?;
    Ok(from_game(next))
}

#[wasm_bindgen]
pub fn ended(game: String) -> JsValue {
    let game = get_game(game);
    JsValue::from_bool(game_api::ended(&game))
}

#[wasm_bindgen]
pub fn cancelled(game: String) -> JsValue {
    let game = get_game(game);
    JsValue::from_bool(game_api::cancelled(&game))
}

/// Public catalog; contains no game or player data.
#[wasm_bindgen(js_name = "achievementDefinitions")]
pub fn achievement_definitions() -> JsValue {
    serde_wasm_bindgen::to_value(&crate::achievements::definitions())
        .expect("achievement definitions should be serializable")
}

/// Query only authoritative, completed saves; never infer feats from a viewer snapshot.
#[wasm_bindgen]
pub fn achievements(game: String) -> JsValue {
    let game = get_game(game);
    serde_wasm_bindgen::to_value(&crate::achievements::achievements(&game))
        .expect("achievement results should be serializable")
}

#[wasm_bindgen]
pub fn scores(game: String) -> JsValue {
    let game = get_game(game);
    let scores = game_api::scores(&game);
    serde_wasm_bindgen::to_value(&scores).expect("scores should be serializable")
}

#[wasm_bindgen]
pub fn teams(game: String) -> JsValue {
    let game = get_game(game);
    match game_api::teams(&game) {
        Some(teams) => serde_wasm_bindgen::to_value(&teams).expect("teams should be serializable"),
        None => JsValue::UNDEFINED,
    }
}

#[wasm_bindgen(js_name = "dropPlayer")]
pub async fn drop_player(game: String, player_index: usize) -> String {
    let game = get_game(game);
    let game = game_api::drop_player(game, player_index);
    from_game(game)
}

#[wasm_bindgen(js_name = "currentPlayer")]
pub fn current_player(game: String) -> JsValue {
    let game = get_game(game);
    if game.civilization_draft.is_some() || crate::team_trading::prompt(&game).is_some() {
        serde_wasm_bindgen::to_value(&game.active_players()).expect("players should serialize")
    } else {
        JsValue::from_f64(game.active_player() as f64)
    }
}

#[wasm_bindgen(js_name = "canMoveOutOfTurn")]
pub fn can_move_out_of_turn(data: String, move_data: JsValue, player: usize) -> bool {
    let game = get_game(data);
    if let Some(raw) = move_data.as_string()
        && let Ok(crate::action::Action::Trade(trade)) = serde_json::from_str(&raw)
    {
        return crate::team_trading::validate(&game, player, &trade).is_ok();
    }
    if let Some(raw) = move_data.as_string()
        && let Ok(crate::action::Action::QueueMoves { key, .. }) = serde_json::from_str(&raw)
    {
        return crate::action_queue::offer(&game, player)
            .is_some_and(|(current, _)| current == key)
            || game
                .action_plan
                .as_ref()
                .is_some_and(|p| p.player == player && p.key == key && p.error.is_some());
    }
    if let Some(raw) = move_data.as_string()
        && let Ok(crate::action::Action::QueueChoice { key, response }) = serde_json::from_str(&raw)
    {
        return crate::early_choices::can_save(&game, player, &key, response.as_ref());
    }
    let Some(draft) = &game.civilization_draft else {
        return false;
    };
    if !draft.ready.get(player).copied().unwrap_or(false) || game.dropped_players.contains(&player)
    {
        return false;
    }
    let Some(raw) = move_data.as_string() else {
        return false;
    };
    match serde_json::from_str::<crate::action::Action>(&raw) {
        Ok(crate::action::Action::ChooseCivilization(name)) => draft.offers[player].contains(&name),
        _ => false,
    }
}

#[wasm_bindgen(js_name = "isLiveUpdate")]
pub fn is_live_update(data: String) -> bool {
    let game = get_game(data);
    game.early_choice_update
        || game
            .civilization_draft
            .is_some_and(|draft| draft.live_update)
}

#[wasm_bindgen(js_name = "canUndoMove")]
pub fn can_undo_move(before: String, after: String, player: usize) -> bool {
    console_error_panic_hook::set_once();
    let Ok(before_data) = serde_json::from_str::<GameData>(&before) else {
        return false;
    };
    let Ok(after_data) = serde_json::from_str::<GameData>(&after) else {
        return false;
    };
    let before_cache = Cache::new(&before_data.options);
    let after_cache = Cache::new(&after_data.options);
    let before_game = Game::from_data(before_data, before_cache, GameContext::Play);
    let after_game = Game::from_data(after_data, after_cache, GameContext::Play);
    game_api::can_undo_move(&before_game, &after_game, player)
}

/// Protocol clock hook: a JS array of cumulative human-seat credits, not JSON.
#[wasm_bindgen(js_name = "timeIncrements")]
pub fn time_increments(data: String) -> JsValue {
    with_view_game(data, |game| {
        serde_wasm_bindgen::to_value(&crate::timing::time_increments(game))
            .expect("time increments should serialize")
    })
}

#[wasm_bindgen(js_name = "logLength")]
pub fn log_length(game: String) -> JsValue {
    let game = get_game(game);
    let log_length = game_api::log_length(&game);
    JsValue::from_f64(log_length as f64)
}

#[wasm_bindgen(js_name = "logSlice")]
pub fn log_slice(game: String, options: JsValue) -> JsValue {
    let game = get_game(game);
    let options = serde_wasm_bindgen::from_value(options).expect("options should be serializable");
    let log = game_api::platform_log_slice(&game, &options);
    serde_wasm_bindgen::to_value(&log).expect("log should be serializable")
}

#[derive(Serialize, Deserialize, PartialEq)]
struct ReplayOptions {
    to: Option<usize>,
}

#[wasm_bindgen(js_name = "replay")]
pub fn replay(game: String, options: JsValue) -> Result<String, JsValue> {
    console_error_panic_hook::set_once();

    let r: ReplayGameData = serde_json::from_str(&game).map_err(|e| {
        JsValue::from_str(&format!(
            "Cannot replay this save: current log history is required ({e})"
        ))
    })?;
    let to = serde_wasm_bindgen::from_value::<ReplayOptions>(options)
        .map_err(|e| JsValue::from_str(&format!("Invalid replay options: {e}")))?
        .to;
    let game = replay::replay(r, to).map_err(|e| JsValue::from_str(&e))?;
    Ok(from_game(game))
}

#[wasm_bindgen(js_name = "setPlayerMetaData")]
pub fn set_player_meta_data(game: String, player_index: usize, meta_data: JsValue) -> String {
    let game = get_game(game);
    let name = serde_wasm_bindgen::from_value::<PlayerMetaData>(meta_data)
        .expect("meta data should be of type player meta data")
        .name;
    let game = game_api::set_player_name(game, player_index, name);
    from_game(game)
}

#[wasm_bindgen]
pub fn rankings(game: String) -> JsValue {
    let game = get_game(game);
    let rankings = game_api::rankings(&game);
    serde_wasm_bindgen::to_value(&rankings).expect("rankings should be serializable")
}

#[wasm_bindgen(js_name = "round")]
pub fn round_number(game: String) -> JsValue {
    let game = get_game(game);
    JsValue::from_str(&game_api::round(&game))
}

#[wasm_bindgen]
pub fn factions(game: String) -> JsValue {
    let game = get_game(game);
    let factions = game_api::civilizations(game);
    serde_wasm_bindgen::to_value(&factions).expect("faction list should be serializable")
}

#[wasm_bindgen(js_name = "stripSecret")]
pub fn strip_secret(game: String, player_index: Option<usize>) -> String {
    let game = get_game(game);
    let game = game_api::strip_secret(game, player_index);
    from_game(game)
}

#[wasm_bindgen]
pub fn messages(game: String) -> JsValue {
    let mut game = get_game(game);
    let messages = Messages::new(mem::take(&mut game.messages), from_game(game));
    serde_wasm_bindgen::to_value(&messages).expect("messages should be serializable")
}

#[derive(Serialize, Deserialize)]
pub struct Messages {
    messages: Vec<crate::game::GameMessage>,
    data: String,
}

impl Messages {
    #[must_use]
    pub fn new(messages: Vec<crate::game::GameMessage>, data: String) -> Self {
        Self { messages, data }
    }
}

#[wasm_bindgen(js_name = "webView")]
pub fn web_view(data: String, player: Option<usize>) -> Result<String, JsValue> {
    with_view_game(data, |game| {
        serde_json::to_string(&crate::web_view::view(game, player))
    })
    .map_err(|e| JsValue::from_str(&e.to_string()))
}

#[wasm_bindgen(js_name = "webCollectPreview")]
pub fn web_collect_preview(
    data: String,
    player: usize,
    city: String,
    selections: String,
) -> Result<String, JsValue> {
    let selections =
        serde_json::from_str(&selections).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let city = serde_json::from_value(serde_json::Value::String(city))
        .map_err(|e| JsValue::from_str(&e.to_string()))?;
    let result = with_view_game(data, |game| {
        crate::web_view::collect_preview(game, player, city, selections)
    })
    .map_err(|e| JsValue::from_str(&e))?;
    serde_json::to_string(&result).map_err(|e| JsValue::from_str(&e.to_string()))
}

#[wasm_bindgen(js_name = "tryMove")]
pub fn try_move(data: String, action: String, player: usize) -> Result<String, JsValue> {
    let action = serde_json::from_str(&action).map_err(|e| JsValue::from_str(&e.to_string()))?;
    crate::board_history::execute(get_game(data), action, player)
        .map(from_game)
        .map_err(|e| JsValue::from_str(&e))
}

#[wasm_bindgen(js_name = "webRecruitPreview")]
pub fn web_recruit_preview(
    data: String,
    player: usize,
    city: String,
    units: String,
) -> Result<String, JsValue> {
    let units = serde_json::from_str(&units).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let city = serde_json::from_value(serde_json::Value::String(city))
        .map_err(|e| JsValue::from_str(&e.to_string()))?;
    let result = with_view_game(data, |game| {
        crate::web_view::recruit_preview(game, player, city, units)
    })
    .map_err(|e| JsValue::from_str(&e))?;
    serde_json::to_string(&result).map_err(|e| JsValue::from_str(&e.to_string()))
}

#[wasm_bindgen(js_name = "webQuery")]
pub fn web_query(data: String, player: usize, query: String) -> Result<String, JsValue> {
    let query = serde_json::from_str(&query).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let result = with_view_game(data, |game| crate::web_view::query(game, player, query))
        .map_err(|e| JsValue::from_str(&e))?;
    serde_json::to_string(&result).map_err(|e| JsValue::from_str(&e.to_string()))
}

pub fn web_planning_json(game: &Game, player: usize) -> Result<String, String> {
    let Some((key, label)) = crate::action_queue::offer(game, player) else {
        return Ok("null".into());
    };
    let plan = game
        .action_plan
        .as_ref()
        .filter(|p| p.player == player && p.key == key);
    let mut actions = plan.map(|p| p.actions.clone()).unwrap_or_default();
    let waiting = plan.is_some_and(|p| p.waiting);
    let base = crate::action_queue::project(game, player, &[])?;
    let projected = match crate::action_queue::project(game, player, &actions) {
        Ok(projected) => projected,
        Err(_)
            if !actions.is_empty() && !game.player(player).objective_opportunities.is_empty() =>
        {
            actions.clear();
            base.clone()
        }
        Err(error) => return Err(error),
    };
    serde_json::to_string(&serde_json::json!({
        "key": key,
        "label": label,
        "other": game.player(game.active_player()).civilization.name,
        "pendingPlayer": game.active_player(),
        "actions": actions,
        "waiting": waiting,
        "base": from_game(crate::game_api::strip_secret(base, Some(player))),
        "projected": from_game(crate::game_api::strip_secret(projected, Some(player))),
    }))
    .map_err(|e| e.to_string())
}

#[wasm_bindgen(js_name = "webPlanning")]
pub fn web_planning(data: String, player: usize) -> Result<String, JsValue> {
    with_view_game(data, |game| web_planning_json(game, player)).map_err(|e| JsValue::from_str(&e))
}
