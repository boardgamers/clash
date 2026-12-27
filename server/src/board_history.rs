//! Public board snapshots for visual playback; never simulation states.
use crate::action::{Action, try_execute_action};
use crate::card::{HandCardLocation, HandCardType};
use crate::city::CityData;
use crate::game::Game;
use crate::game_api::log_length;
use crate::log::{ActionLogAction, ActionLogEntry};
use crate::map::Terrain;
use crate::playing_actions::PlayingAction;
use crate::position::Position;
use crate::resource_pile::ResourcePile;
use crate::unit::UnitData;
use itertools::Itertools;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct BoardHistory {
    pub id: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub deltas: Vec<BoardFrameDelta>,
}
impl BoardHistory {
    pub fn is_empty(&self) -> bool {
        self.id.is_empty() && self.deltas.is_empty()
    }

    pub(crate) fn ensure_id(&mut self, seed: &str) {
        if self.id.is_empty() {
            self.id = format!("{:x}", Sha256::digest(format!("clash-board-v2:{seed}")));
        }
    }

    #[must_use]
    pub fn latest_state(&self) -> Option<BoardFrame> {
        let mut state = None;
        for delta in &self.deltas {
            apply_delta(&mut state, delta);
        }
        state
    }

    #[must_use]
    pub fn hydrate(&self) -> Vec<BoardFrame> {
        let mut state = None;
        let mut out = Vec::with_capacity(self.deltas.len());
        for delta in &self.deltas {
            apply_delta(&mut state, delta);
            if let Some(frame) = &state {
                out.push(frame.clone());
            }
        }
        out
    }

    pub(crate) fn push_after(&mut self, prev: Option<&BoardFrame>, next: &BoardFrame) {
        self.deltas.push(diff_frame(prev, next));
    }
}
#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct BoardFrameDelta {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub combat: Option<BoardCombat>,
    pub cursor: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actor: Option<usize>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ended_turn: bool,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub age: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub round: Option<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tiles: Vec<(Position, Terrain)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tiles_removed: Vec<Position>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<BoardEffect>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub players: Vec<BoardPlayerDelta>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub players_removed: Vec<usize>,
}
#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct BoardPlayerDelta {
    pub id: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub civilization: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resources: Option<ResourcePile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resource_limit: Option<ResourcePile>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cities: Vec<CityData>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cities_removed: Vec<Position>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub units: Vec<UnitData>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub units_removed: Vec<u32>,
}
#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct BoardFrame {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub combat: Option<BoardCombat>,
    pub cursor: usize,
    pub actor: Option<usize>,
    pub ended_turn: bool,
    pub title: String,
    pub age: u32,
    pub round: u32,
    pub tiles: Vec<(Position, Terrain)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<BoardEffect>,
    pub players: Vec<BoardPlayer>,
}
// Only public battlefield locations; never pending tactics or hidden event data.
#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct BoardCombat {
    pub round: u32,
    pub attacker: BoardCombatSide,
    pub defender: BoardCombatSide,
}
#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct BoardCombatSide {
    pub player: usize,
    pub position: Position,
}
fn board_combat(game: &Game) -> Option<BoardCombat> {
    use crate::content::persistent_events::PersistentEventType;
    for event in game.events.iter().rev() {
        let stats = match &event.event_type {
            PersistentEventType::CombatStart(c) => &c.stats,
            PersistentEventType::CombatRoundStart(r) => &r.combat.stats,
            PersistentEventType::CombatRoundEnd(r) => &r.combat.stats,
            PersistentEventType::CombatEnd(_) => return None,
            _ => continue,
        };
        return Some(BoardCombat {
            round: stats.round,
            attacker: BoardCombatSide {
                player: stats.attacker.player,
                position: stats.attacker.position,
            },
            defender: BoardCombatSide {
                player: stats.defender.player,
                position: stats.defender.position,
            },
        });
    }
    None
}
#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct BoardEffect {
    pub player: usize,
    pub kind: String,
    pub label: String,
}
#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct BoardPlayer {
    pub id: usize,
    pub civilization: String,
    // Public, actual balances after the action, not deltas inferred from the log.
    pub resources: ResourcePile,
    pub resource_limit: ResourcePile,
    pub cities: Vec<CityData>,
    pub units: Vec<UnitData>,
}
pub(crate) fn snapshot(
    game: &Game,
    actor: Option<usize>,
    title: String,
    ended_turn: bool,
) -> BoardFrame {
    BoardFrame {
        combat: board_combat(game),
        effects: vec![],
        cursor: log_length(game),
        actor,
        title,
        ended_turn,
        age: game.age,
        round: game.round,
        tiles: game
            .map
            .tiles
            .iter()
            .map(|(p, t)| (*p, t.clone()))
            .sorted_by_key(|(p, _)| *p)
            .collect(),
        players: game
            .players
            .iter()
            .map(|p| BoardPlayer {
                id: p.index,
                civilization: p.civilization.name.clone(),
                resources: p.resources.clone(),
                resource_limit: p.resource_limit.clone(),
                cities: p
                    .cities
                    .iter()
                    .map(|c| c.cloned_data())
                    .sorted_by_key(|c| c.position)
                    .collect(),
                units: p
                    .units
                    .iter()
                    .sorted_by_key(|u| u.id)
                    .map(crate::unit::Unit::data)
                    .collect(),
            })
            .collect(),
    }
}
fn diff_frame(prev: Option<&BoardFrame>, next: &BoardFrame) -> BoardFrameDelta {
    let Some(prev) = prev else {
        return BoardFrameDelta {
            combat: next.combat.clone(),
            cursor: next.cursor,
            actor: next.actor,
            ended_turn: next.ended_turn,
            title: next.title.clone(),
            age: Some(next.age),
            round: Some(next.round),
            tiles: next.tiles.clone(),
            tiles_removed: vec![],
            effects: next.effects.clone(),
            players: next
                .players
                .iter()
                .map(|p| BoardPlayerDelta {
                    id: p.id,
                    civilization: Some(p.civilization.clone()),
                    resources: Some(p.resources.clone()),
                    resource_limit: Some(p.resource_limit.clone()),
                    cities: p.cities.clone(),
                    cities_removed: vec![],
                    units: p.units.clone(),
                    units_removed: vec![],
                })
                .collect(),
            players_removed: vec![],
        };
    };

    let mut tiles = Vec::new();
    let mut tiles_removed = Vec::new();
    if prev.tiles != next.tiles {
        let mut i = 0;
        let mut j = 0;
        while i < prev.tiles.len() && j < next.tiles.len() {
            match prev.tiles[i].0.cmp(&next.tiles[j].0) {
                std::cmp::Ordering::Less => {
                    tiles_removed.push(prev.tiles[i].0);
                    i += 1;
                }
                std::cmp::Ordering::Greater => {
                    tiles.push(next.tiles[j].clone());
                    j += 1;
                }
                std::cmp::Ordering::Equal => {
                    if prev.tiles[i].1 != next.tiles[j].1 {
                        tiles.push(next.tiles[j].clone());
                    }
                    i += 1;
                    j += 1;
                }
            }
        }
        for (pos, _) in &prev.tiles[i..] {
            tiles_removed.push(*pos);
        }
        for tile in &next.tiles[j..] {
            tiles.push(tile.clone());
        }
    }

    let mut players = Vec::new();
    let mut players_removed = Vec::new();
    for np in &next.players {
        match prev.players.iter().find(|pp| pp.id == np.id) {
            None => players.push(BoardPlayerDelta {
                id: np.id,
                civilization: Some(np.civilization.clone()),
                resources: Some(np.resources.clone()),
                resource_limit: Some(np.resource_limit.clone()),
                cities: np.cities.clone(),
                cities_removed: vec![],
                units: np.units.clone(),
                units_removed: vec![],
            }),
            Some(pp) if pp != np => {
                let mut cities = Vec::new();
                let mut cities_removed = Vec::new();
                if pp.cities != np.cities {
                    for nc in &np.cities {
                        if pp
                            .cities
                            .iter()
                            .find(|pc| pc.position == nc.position)
                            .is_none_or(|pc| pc != nc)
                        {
                            cities.push(nc.clone());
                        }
                    }
                    for pc in &pp.cities {
                        if !np.cities.iter().any(|nc| nc.position == pc.position) {
                            cities_removed.push(pc.position);
                        }
                    }
                }
                let mut units = Vec::new();
                let mut units_removed = Vec::new();
                if pp.units != np.units {
                    for nu in &np.units {
                        if pp
                            .units
                            .iter()
                            .find(|pu| pu.id == nu.id)
                            .is_none_or(|pu| pu != nu)
                        {
                            units.push(nu.clone());
                        }
                    }
                    for pu in &pp.units {
                        if !np.units.iter().any(|nu| nu.id == pu.id) {
                            units_removed.push(pu.id);
                        }
                    }
                }
                players.push(BoardPlayerDelta {
                    id: np.id,
                    civilization: (np.civilization != pp.civilization)
                        .then(|| np.civilization.clone()),
                    resources: (np.resources != pp.resources).then(|| np.resources.clone()),
                    resource_limit: (np.resource_limit != pp.resource_limit)
                        .then(|| np.resource_limit.clone()),
                    cities,
                    cities_removed,
                    units,
                    units_removed,
                });
            }
            Some(_) => {}
        }
    }
    for pp in &prev.players {
        if !next.players.iter().any(|np| np.id == pp.id) {
            players_removed.push(pp.id);
        }
    }

    BoardFrameDelta {
        combat: next.combat.clone(),
        cursor: next.cursor,
        actor: next.actor,
        ended_turn: next.ended_turn,
        title: next.title.clone(),
        age: (next.age != prev.age).then_some(next.age),
        round: (next.round != prev.round).then_some(next.round),
        tiles,
        tiles_removed,
        effects: next.effects.clone(),
        players,
        players_removed,
    }
}
fn apply_delta(state: &mut Option<BoardFrame>, delta: &BoardFrameDelta) {
    let frame = state.get_or_insert_with(|| BoardFrame {
        combat: None,
        cursor: delta.cursor,
        actor: None,
        ended_turn: false,
        title: String::new(),
        age: 0,
        round: 0,
        tiles: vec![],
        effects: vec![],
        players: vec![],
    });
    frame.combat = delta.combat.clone();
    frame.cursor = delta.cursor;
    frame.actor = delta.actor;
    frame.ended_turn = delta.ended_turn;
    frame.title = delta.title.clone();
    if let Some(age) = delta.age {
        frame.age = age;
    }
    if let Some(round) = delta.round {
        frame.round = round;
    }
    frame.effects = delta.effects.clone();
    if !delta.tiles_removed.is_empty() {
        frame
            .tiles
            .retain(|(pos, _)| !delta.tiles_removed.contains(pos));
    }
    if !delta.tiles.is_empty() {
        for (pos, terrain) in &delta.tiles {
            match frame.tiles.binary_search_by_key(pos, |(p, _)| *p) {
                Ok(idx) => frame.tiles[idx].1 = terrain.clone(),
                Err(idx) => frame.tiles.insert(idx, (*pos, terrain.clone())),
            }
        }
    }
    if !delta.players_removed.is_empty() {
        frame
            .players
            .retain(|p| !delta.players_removed.contains(&p.id));
    }
    for dp in &delta.players {
        let player = match frame.players.iter_mut().find(|p| p.id == dp.id) {
            Some(existing) => existing,
            None => {
                frame.players.push(BoardPlayer {
                    id: dp.id,
                    civilization: String::new(),
                    resources: ResourcePile::empty(),
                    resource_limit: ResourcePile::empty(),
                    cities: vec![],
                    units: vec![],
                });
                frame.players.sort_by_key(|p| p.id);
                frame
                    .players
                    .iter_mut()
                    .find(|p| p.id == dp.id)
                    .expect("just inserted")
            }
        };
        if let Some(civ) = &dp.civilization {
            player.civilization = civ.clone();
        }
        if let Some(resources) = &dp.resources {
            player.resources = resources.clone();
        }
        if let Some(limit) = &dp.resource_limit {
            player.resource_limit = limit.clone();
        }
        if !dp.cities_removed.is_empty() {
            player
                .cities
                .retain(|c| !dp.cities_removed.contains(&c.position));
        }
        if !dp.cities.is_empty() {
            for city in &dp.cities {
                match player
                    .cities
                    .binary_search_by_key(&city.position, |c| c.position)
                {
                    Ok(idx) => player.cities[idx] = city.clone(),
                    Err(idx) => player.cities.insert(idx, city.clone()),
                }
            }
        }
        if !dp.units_removed.is_empty() {
            player.units.retain(|u| !dp.units_removed.contains(&u.id));
        }
        if !dp.units.is_empty() {
            for unit in &dp.units {
                match player.units.binary_search_by_key(&unit.id, |u| u.id) {
                    Ok(idx) => player.units[idx] = unit.clone(),
                    Err(idx) => player.units.insert(idx, unit.clone()),
                }
            }
        }
    }
}
fn title(action: &Action) -> String {
    let name = match action {
        Action::Movement(_) => "Move".to_owned(),
        Action::Response(_) => "Resolve choice".to_owned(),
        Action::ChooseCivilization(_) => "Choose civilization".to_owned(),
        Action::Playing(a) => {
            let value = serde_json::to_value(a).expect("action serializes");
            value
                .as_str()
                .map(str::to_owned)
                .or_else(|| value.as_object()?.keys().next().cloned())
                .unwrap_or_default()
        }
        _ => "Action".to_owned(),
    };
    match name.as_str() {
        "Advance" => "Advance",
        "Construct" => "Construct",
        "EndTurn" => "End turn",
        "FoundCity" => "Found city",
        "IncreaseHappiness" => "Increase happiness",
        "ActionCard" => "Play action card",
        "WonderCard" => "Construct wonder",
        "InfluenceCultureAttempt" => "Cultural influence",
        "Custom" => "Civilization ability",
        _ => &name,
    }
    .to_owned()
}

pub fn execute(mut game: Game, action: Action, player: usize) -> Result<Game, String> {
    if let Action::Trade(ref trade) = action {
        // Metadata-only negotiations never consume the replay cursor, clocks, or
        // board snapshot. Logged settlements still bypass automatic turn plans.
        let metadata = crate::team_trading::is_metadata(&game, trade);
        let mut next = if metadata {
            try_execute_action(game, action, player)?
        } else {
            execute_one(game, action, player)?
        };
        crate::early_choices::prune_objectives(&mut next);
        return Ok(next);
    }
    if matches!(
        action,
        Action::QueueChoice { .. } | Action::QueueMoves { .. }
    ) {
        return try_execute_action(game, action, player);
    }
    if let Action::CalendarBury {
        turn,
        incident,
        payment,
    } = &action
    {
        if game.secrets_stripped
            || !crate::calendar_knowledge::eligible(&game, player)
            || crate::calendar_knowledge::turn(&game) != *turn
            || crate::calendar_knowledge::known(&game, player) != Some(*incident)
            || payment.is_empty()
        {
            return Err("Invalid Calendar preview".into());
        }
        let payment = payment.clone();
        let open = Action::Playing(PlayingAction::Custom(
            crate::content::custom_actions::CustomAction::new(
                crate::content::custom_actions::CustomActionType::Calendar,
                None,
            ),
        ));
        let game = execute(game, open, player)?;
        return execute(
            game,
            Action::Response(crate::content::persistent_events::EventResponse::Payment(
                vec![payment],
            )),
            player,
        );
    }
    crate::calendar_knowledge::disclose(&mut game);
    // Look-only Calendar is a bounded live update, not an atomic logged action.
    // Keep this ahead of snapshots, clock credits, automatic choices and plans.
    if game.uncommitted_calendar {
        if player != game.active_player() {
            return Err(format!("Player {player} is not the active player"));
        }
        if game.events.len() != 1 || !crate::content::civilizations::maya::is_calendar_event(&game)
        {
            return Err("Invalid Calendar preview".into());
        }
        let keep = match &action {
            Action::Undo => true,
            Action::Response(response) => {
                crate::content::civilizations::maya::validate_calendar_response(
                    &game, response, player,
                )?;
                matches!(response, crate::content::persistent_events::EventResponse::Payment(p)
                    if p[0].is_empty())
            }
            _ => return Err("Calendar is waiting for a response".into()),
        };
        let event = game.events.pop().expect("Calendar event");
        game.uncommitted_calendar = false;
        if keep {
            game.early_choice_update = true;
            return Ok(game);
        }
        // Commit the original start and the paid response as TWO ordinary
        // actions. A composite undo patch would rewind two states but one cursor.
        let crate::content::persistent_events::PersistentEventType::CustomAction(start) =
            event.event_type
        else {
            unreachable!("validated Calendar event")
        };
        game = execute_one(
            game,
            Action::Playing(PlayingAction::Custom(start.action)),
            player,
        )?;
    } else if matches!(&action, Action::Playing(PlayingAction::Custom(custom))
        if custom.action == crate::content::custom_actions::CustomActionType::Calendar)
        && game.events.is_empty()
    {
        if player != game.active_player() {
            return Err(format!("Player {player} is not the active player"));
        }
        // Special action cost lookup assumes the ability exists. Reject an
        // unavailable Calendar before entering that lower-level executor.
        if !game.player(player).special_actions.contains_key(
            &crate::content::custom_actions::SpecialAction::Custom(
                crate::content::custom_actions::CustomActionType::Calendar,
            ),
        ) {
            return Err("Custom action not available".into());
        }
        if game.secrets_stripped && crate::calendar_knowledge::known(&game, player).is_none() {
            return Err("Invalid Calendar preview".into());
        }
        let prepared = try_execute_action(game.clone(), action, player)?;
        if prepared.events.len() != 1
            || !crate::content::civilizations::maya::is_calendar_event(&prepared)
            || prepared.current_event_handler().is_none()
        {
            return Err("Invalid Calendar preview".into());
        }
        // The clone alone may replenish/shuffle an empty deck. Only the private
        // request comes back; cancel never changes authoritative RNG or decks.
        game.events = prepared.events;
        game.uncommitted_calendar = true;
        // Knowledge cannot be undone, including Astronomy purchased beforehand.
        // This is deliberately NOT information_revealed(): no clock credit.
        if crate::calendar_knowledge::known(&game, player).is_none() {
            game.lock_undo();
            crate::calendar_knowledge::remember(&mut game, player);
        }
        game.early_choice_update = true;
        return Ok(game);
    }
    let history_navigation = matches!(action, Action::Undo | Action::Redo);
    let mut game = execute_one(game, action, player)?;
    crate::early_choices::prune_objectives(&mut game);
    // Navigating history must not start fresh automatic actions or resume plans:
    // those could otherwise award credits (and make Undo immediately redo itself).
    if history_navigation {
        return Ok(game);
    }
    settle(game)
}

/// Shared authoritative boundary for ordinary moves and platform withdrawal.
/// Queries do not call this: generated actions must be saved with responder metadata.
pub(crate) fn settle(mut game: Game) -> Result<Game, String> {
    crate::withdrawal::discard_plans(&mut game);
    // Old withdrawal code advanced the pointer before resolving the suspended
    // turn. A still-current player turn log proves its owner; do not infer this
    // from the responder (who can be a defender or another living participant).
    if !game.events.is_empty()
        && !game.log.is_empty()
        && let crate::log::TurnType::Player(owner) = crate::log::current_turn_log(&game).turn_type
        && game.dropped_players.contains(&owner)
        && game.current_player_index != owner
    {
        game.current_player_index = owner;
    }
    if let Some(event) = game.events.first()
        && matches!(
            event.event_type,
            crate::content::persistent_events::PersistentEventType::TurnStart
        )
        && game.dropped_players.contains(&event.player.index)
        && game.current_player_index != event.player.index
    {
        return Err(crate::withdrawal::AMBIGUOUS_OWNER.into());
    }
    // Save automatic responses as ordinary actions. Replay then reproduces them
    // without needing past settings; undo never immediately replays a skipped choice.
    let mut steps = 0;
    while game.context == crate::game::GameContext::Play {
        if matches!(game.state, crate::game::GameState::Finished) || game.finish_after_drop() {
            break;
        }
        steps += 1;
        if steps > 512 {
            return Err(crate::withdrawal::CASCADE_LIMIT.into());
        }
        if let Some(action) = crate::withdrawal::next_action(&game)? {
            let player = game.active_player();
            let before = (
                game.events.clone(),
                game.state.clone(),
                game.current_player_index,
                game.age,
                game.round,
            );
            game = execute_one(game, action, player)?;
            let after = (
                game.events.clone(),
                game.state.clone(),
                game.current_player_index,
                game.age,
                game.round,
            );
            if before == after {
                return Err(crate::withdrawal::NO_PROGRESS.into());
            }
            crate::early_choices::prune_objectives(&mut game);
            continue;
        }
        if let Some(response) = crate::early_choices::take_ready(&mut game) {
            let player = game.active_player();
            game = execute_one(game, Action::Response(response), player)?;
            crate::early_choices::prune_objectives(&mut game);
            continue;
        }
        if auto_keep_government(&game) {
            let player = game.active_player();
            game = execute_one(
                game,
                Action::Response(crate::content::persistent_events::EventResponse::Payment(
                    vec![crate::resource_pile::ResourcePile::empty()],
                )),
                player,
            )?;
            continue;
        }
        if !auto_keep_cities(&game) {
            break;
        }
        let player = game.active_player();
        game = execute_one(
            game,
            Action::Response(
                crate::content::persistent_events::EventResponse::SelectPositions(vec![]),
            ),
            player,
        )?;
    }
    let mut game = if matches!(game.state, crate::game::GameState::Finished) {
        game
    } else {
        crate::action_queue::resume(game)
    };
    crate::calendar_knowledge::disclose(&mut game);
    Ok(game)
}

fn auto_keep_government(game: &Game) -> bool {
    use crate::content::persistent_events::{PersistentEventRequest, PersistentEventType};
    game.player(game.active_player()).settings.keep_government == Some(true)
        && game.events.last().is_some_and(|event| {
            matches!(event.event_type, PersistentEventType::StatusPhase(crate::status_phase::StatusPhaseState::ChangeGovernmentType(_)))
                && event.player.handler.as_ref().is_some_and(|h| matches!(&h.request,
                    PersistentEventRequest::Payment(rs) if rs.len() == 1 && rs[0].optional && rs[0].name == "Pay to change government"))
        })
}

fn auto_keep_cities(game: &Game) -> bool {
    use crate::content::persistent_events::{PersistentEventRequest, PersistentEventType};
    let Some(event) = game.events.last() else {
        return false;
    };
    matches!(
        event.event_type,
        PersistentEventType::StatusPhase(crate::status_phase::StatusPhaseState::RazeSize1City)
    ) && game.player(game.active_player()).settings.skip_raze_city == Some(true)
        && event.player.handler.as_ref().is_some_and(|handler| {
            matches!(&handler.origin, crate::events::EventOrigin::Ability(name) if name == "Raze city")
                && matches!(
                    &handler.request,
                    PersistentEventRequest::SelectPositions(request) if request.needed == (0..=1)
                )
        })
}

pub(crate) fn action_label(game: &Game, recorded: &Action, player: usize) -> String {
    if let Action::Playing(PlayingAction::Custom(custom)) = recorded {
        game.player(player)
            .special_actions
            .get(&crate::content::custom_actions::SpecialAction::Custom(
                custom.action,
            ))
            .map(|info| info.event_origin.name(game))
            .unwrap_or_else(|| title(recorded))
    } else if matches!(recorded, Action::Response(_)) {
        game.events
            .last()
            .and_then(|event| event.player.handler.as_ref())
            .filter(|handler| {
                matches!(
                    handler.origin,
                    crate::events::EventOrigin::Advance(_)
                        | crate::events::EventOrigin::SpecialAdvance(_)
                        | crate::events::EventOrigin::LeaderAbility(_)
                        | crate::events::EventOrigin::Ability(_)
                )
            })
            .map(|handler| handler.origin.name(game))
            .unwrap_or_else(|| title(recorded))
    } else {
        title(recorded)
    }
}

fn execute_one(mut game: Game, action: Action, player: usize) -> Result<Game, String> {
    let choosing_civilization = matches!(game.state, crate::game::GameState::ChooseCivilization);
    // Kept outside the undo patch: undo trims playback; it never creates new history.
    let mut history = std::mem::take(&mut game.board_history);
    let before_cursor = log_length(&game);
    let before = snapshot(&game, None, "Earlier position".to_owned(), false);
    history.ensure_id(&game.seed);
    history.deltas.retain(|frame| frame.cursor <= before.cursor);
    let mut prev = history.latest_state();
    if !before.tiles.is_empty()
        && history
            .deltas
            .last()
            .is_none_or(|f| f.cursor != before.cursor)
    {
        history.push_after(prev.as_ref(), &before);
        prev = Some(before);
    }
    let undo = matches!(action, Action::Undo);
    let recorded = if matches!(action, Action::Redo) {
        crate::log::current_turn_log(&game)
            .actions
            .get(game.log_index)
            .map_or(&action, |a| &a.action)
    } else {
        &action
    };
    let ended_turn = matches!(recorded, Action::Playing(PlayingAction::EndTurn));
    let label = action_label(&game, recorded, player);
    let mut next = crate::timing::execute(game, action, player)?;
    // Simultaneous setup belongs to everyone, regardless of who locked in last.
    let mut after = if choosing_civilization {
        snapshot(&next, None, "Game setup".to_owned(), false)
    } else {
        snapshot(&next, Some(player), label, ended_turn)
    };
    if !undo {
        after.effects = effects(&next, before_cursor);
    }
    let prev_len = history.deltas.len();
    history.deltas.retain(|f| f.cursor <= after.cursor);
    if history.deltas.len() != prev_len {
        prev = history.latest_state();
    }
    if !undo
        && !after.tiles.is_empty()
        && history
            .deltas
            .last()
            .is_none_or(|f| f.cursor != after.cursor)
    {
        history.push_after(prev.as_ref(), &after);
    }
    next.board_history = history;
    Ok(next)
}

pub(crate) fn effects(game: &Game, from: usize) -> Vec<BoardEffect> {
    let turns: Vec<_> = game
        .log
        .iter()
        .flat_map(|a| a.rounds.iter().flat_map(|r| &r.turns))
        .collect();
    let actions: Vec<&ActionLogAction> = turns
        .iter()
        .enumerate()
        .flat_map(|(i, t)| {
            t.actions.iter().take(if i + 1 == turns.len() {
                game.log_index
            } else {
                t.actions.len()
            })
        })
        .collect();
    actions
        .into_iter()
        .skip(from)
        .flat_map(|a| &a.items)
        .filter_map(|item| {
            let ActionLogEntry::HandCard { card, from, to } = &item.entry else {
                return None;
            };
            if let HandCardLocation::CompleteObjective(name) = to {
                return Some(BoardEffect {
                    player: item.player,
                    kind: "completed".into(),
                    label: name.clone(),
                });
            }
            if !matches!(
                from,
                HandCardLocation::DrawPile
                    | HandCardLocation::DrawPilePeeked(_)
                    | HandCardLocation::Incident
            ) {
                return None;
            }
            let (HandCardLocation::Hand(player) | HandCardLocation::RevealedHand(player)) = to
            else {
                return None;
            };
            let kind = match card.card_type() {
                HandCardType::Action | HandCardType::Public => "action",
                HandCardType::Objective => "objective",
                HandCardType::Wonder => "wonder",
            };
            Some(BoardEffect {
                player: *player,
                kind: kind.into(),
                label: format!("Drew {}", card.card_type()),
            })
        })
        .collect()
}

#[cfg(test)]
mod terminology_tests {
    use super::*;

    #[test]
    fn resource_snapshots_are_exact_public_piles_without_hands() {
        let data: crate::game_data::GameData =
            serde_json::from_str(include_str!("../tests/test_games/base/collect.json")).unwrap();
        let cache = crate::cache::Cache::new(&data.options);
        let mut game = Game::from_data(data, cache, crate::game::GameContext::Play);
        let frame = snapshot(&game, None, "Earlier position".into(), false);
        for (recorded, actual) in frame.players.iter().zip(&game.players) {
            assert_eq!(recorded.resources, actual.resources);
            assert_eq!(recorded.resource_limit, actual.resource_limit);
            let value = serde_json::to_value(recorded).unwrap();
            for private in [
                "action_cards",
                "objective_cards",
                "wonder_cards",
                "settings",
            ] {
                assert!(value.get(private).is_none());
            }
        }
        game.board_history.push_after(None, &frame);
        let before = serde_json::to_value(&game.board_history.deltas).unwrap();
        let public = crate::game_api::strip_secret(game, None);
        assert_eq!(
            serde_json::to_value(&public.board_history.deltas).unwrap(),
            before
        );
        assert!(public.board_history.hydrate() == vec![frame]);
    }

    #[test]
    fn delta_history_roundtrips_without_truncating_long_games() {
        let data: crate::game_data::GameData =
            serde_json::from_str(include_str!("../tests/test_games/base/collect.json")).unwrap();
        let cache = crate::cache::Cache::new(&data.options);
        let game = Game::from_data(data, cache, crate::game::GameContext::Play);
        let base = snapshot(&game, None, "Earlier position".into(), false);
        let mut history = BoardHistory::default();
        history.ensure_id("delta-long-game");
        let mut expected = Vec::new();
        let mut current = base.clone();
        history.push_after(None, &current);
        expected.push(current.clone());
        for step in 1..=260usize {
            let mut next = current.clone();
            next.cursor = step;
            next.actor = Some(step % 2);
            next.title = if step % 5 == 0 {
                "End turn".into()
            } else {
                "Collect".into()
            };
            next.ended_turn = step % 5 == 0;
            if step % 20 == 0 {
                next.round += 1;
            }
            if step % 3 == 0 {
                next.players[0].resources.food = (step as u8) % 7;
            }
            if step == 50 {
                next.players[0].units.pop();
            }
            if step == 100 {
                next.tiles[0].1 = Terrain::Barren;
            }
            history.push_after(Some(&current), &next);
            expected.push(next.clone());
            current = next;
        }
        assert_eq!(history.deltas.len(), 261, "no 192-frame cap");
        assert!(history.hydrate() == expected);
        assert!(history.latest_state().as_ref() == expected.last());
        let raw_deltas = serde_json::to_string(&history).unwrap();
        let raw_full = serde_json::to_string(&expected).unwrap();
        assert!(
            raw_deltas.len() * 5 < raw_full.len(),
            "delta history ({}) should be >5x smaller than full frames ({})",
            raw_deltas.len(),
            raw_full.len()
        );
    }

    #[test]
    fn action_titles_use_printed_names_without_renaming_action_variants() {
        for (value, expected) in [
            (
                serde_json::json!({"Playing":{"WonderCard":"Pyramids"}}),
                "Construct wonder",
            ),
            (
                serde_json::json!({"Playing":{"Advance":{"advance":"Storage","payment":{}}}}),
                "Advance",
            ),
            (
                serde_json::json!({"Playing":{"Construct":{"city_position":"C2","city_piece":"Academy","payment":{},"port_position":null}}}),
                "Construct",
            ),
        ] {
            let action: Action = serde_json::from_value(value.clone()).unwrap();
            assert_eq!(title(&action), expected);
            assert_eq!(serde_json::to_value(action).unwrap(), value);
        }
    }
}
