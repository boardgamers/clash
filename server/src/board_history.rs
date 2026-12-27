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
    pub frames: Vec<BoardFrame>,
}
impl BoardHistory {
    pub fn is_empty(&self) -> bool {
        self.id.is_empty() && self.frames.is_empty()
    }

    pub(crate) fn ensure_id(&mut self, seed: &str) {
        if self.id.is_empty() {
            self.id = format!("{:x}", Sha256::digest(format!("clash-board-v1:{seed}")));
        }
    }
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
    // Old recordings omit these fields; absence must not deserialize as zero.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resources: Option<ResourcePile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resource_limit: Option<ResourcePile>,
    pub cities: Vec<CityData>,
    pub units: Vec<UnitData>,
}
fn snapshot(game: &Game, actor: Option<usize>, title: String, ended_turn: bool) -> BoardFrame {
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
                resources: Some(p.resources.clone()),
                resource_limit: Some(p.resource_limit.clone()),
                cities: p.cities.iter().map(|c| c.cloned_data()).collect(),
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

fn execute_one(mut game: Game, action: Action, player: usize) -> Result<Game, String> {
    let choosing_civilization = matches!(game.state, crate::game::GameState::ChooseCivilization);
    // Kept outside the undo patch: undo trims playback; it never creates new history.
    let mut history = std::mem::take(&mut game.board_history);
    let before_cursor = log_length(&game);
    let before = snapshot(&game, None, "Earlier position".to_owned(), false);
    history.ensure_id(&game.seed);
    history.frames.retain(|frame| frame.cursor <= before.cursor);
    if !before.tiles.is_empty()
        && history
            .frames
            .last()
            .is_none_or(|f| f.cursor != before.cursor)
    {
        history.frames.push(before);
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
    let label = if let Action::Playing(PlayingAction::Custom(custom)) = recorded {
        game.player(player)
            .special_actions
            .get(&crate::content::custom_actions::SpecialAction::Custom(
                custom.action,
            ))
            .map(|info| info.event_origin.name(&game))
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
            .map(|handler| handler.origin.name(&game))
            .unwrap_or_else(|| title(recorded))
    } else {
        title(recorded)
    };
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
    history.frames.retain(|f| f.cursor <= after.cursor);
    if !undo
        && !after.tiles.is_empty()
        && history
            .frames
            .last()
            .is_none_or(|f| f.cursor != after.cursor)
    {
        history.frames.push(after);
    }
    // Keep several turns while bounding save and download size on long games.
    if history.frames.len() > 192 {
        history.frames.drain(..history.frames.len() - 192);
    }
    next.board_history = history;
    Ok(next)
}

fn effects(game: &Game, from: usize) -> Vec<BoardEffect> {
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
    fn legacy_resource_snapshots_remain_absent_instead_of_zero() {
        let old = serde_json::json!({"id": 0, "civilization": "Rome", "cities": [], "units": []});
        let player: BoardPlayer = serde_json::from_value(old.clone()).unwrap();
        assert!(player.resources.is_none());
        assert!(player.resource_limit.is_none());
        assert_eq!(serde_json::to_value(player).unwrap(), old);
        let known_zero = BoardPlayer {
            id: 0,
            civilization: "Rome".into(),
            resources: Some(ResourcePile::empty()),
            resource_limit: Some(ResourcePile::empty()),
            cities: vec![],
            units: vec![],
        };
        let value = serde_json::to_value(known_zero).unwrap();
        assert_eq!(value["resources"], serde_json::json!({}));
        assert_eq!(value["resource_limit"], serde_json::json!({}));
    }

    #[test]
    fn resource_snapshots_are_exact_public_piles_without_hands() {
        let data: crate::game_data::GameData =
            serde_json::from_str(include_str!("../tests/test_games/base/collect.json")).unwrap();
        let cache = crate::cache::Cache::new(&data.options);
        let mut game = Game::from_data(data, cache, crate::game::GameContext::Play);
        let frame = snapshot(&game, None, "Earlier position".into(), false);
        for (recorded, actual) in frame.players.iter().zip(&game.players) {
            assert_eq!(recorded.resources.as_ref(), Some(&actual.resources));
            assert_eq!(
                recorded.resource_limit.as_ref(),
                Some(&actual.resource_limit)
            );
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
        game.board_history.frames.push(frame);
        let before = serde_json::to_value(&game.board_history.frames).unwrap();
        let public = crate::game_api::strip_secret(game, None);
        assert_eq!(
            serde_json::to_value(&public.board_history.frames).unwrap(),
            before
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
