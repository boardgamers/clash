use crate::ability_initializer::{
    AbilityInitializerBuilder, AbilityInitializerSetup, AbilityListeners,
};
use crate::card::{HandCard, HandCardLocation, draw_card_from_pile, log_card_transfer};
use crate::content::ability::{Ability, AbilityBuilder};
use crate::content::effects::PermanentEffect;
use crate::content::incidents::great_persons::find_great_seer;
use crate::content::objectives::combat_objectives::{
    warmonger_is_eligible, warmonger_uses_corrected_rules,
};
use crate::content::persistent_events::{HandCardsRequest, PersistentEventType};
use crate::events::{EventOrigin, EventPlayer};
use crate::game::Game;
use crate::player::Player;
use crate::utils::{remove_element, remove_element_by};
use itertools::Itertools;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

mod final_objectives;
pub(crate) use final_objectives::complete_final_objectives;

type StatusPhaseCheck = Arc<dyn Fn(&Game, &Player) -> bool + Sync + Send>;

type ProgressCheck = Arc<dyn Fn(&Game, &Player) -> Vec<ObjectiveProgress> + Sync + Send>;

#[derive(Serialize)]
pub(crate) struct ObjectiveProgress {
    label: String,
    pub(crate) current: usize,
    pub(crate) target: usize,
}

impl ObjectiveProgress {
    pub(crate) fn new(label: impl Into<String>, current: usize, target: usize) -> Self {
        Self {
            label: label.into(),
            current,
            target,
        }
    }

    fn met(&self) -> bool {
        self.current >= self.target
    }
}

type StatusPhaseUpdate = Arc<dyn Fn(&mut Game, &EventPlayer) + Sync + Send>;

pub enum ObjectiveType {
    Instant,
    StatusPhase,
    InstantAndStatusPhase,
}

#[derive(Clone)]
pub struct Objective {
    pub name: String,
    pub description: String,
    pub(crate) requires_player_combat: bool,
    pub(crate) listeners: AbilityListeners,
    pub(crate) status_phase_check: Option<StatusPhaseCheck>,
    pub(crate) instant_check: Option<StatusPhaseCheck>,
    pub(crate) progress: Option<ProgressCheck>,
    pub(crate) status_phase_update: Option<StatusPhaseUpdate>,
    pub(crate) contradicting_status_phase_objective: Option<String>,
}

impl Objective {
    #[must_use]
    pub fn builder(name: &str, description: &str) -> ObjectiveBuilder {
        ObjectiveBuilder::new(name, description)
    }

    // high priority means it is checked first
    #[must_use]
    pub fn priority(&self) -> i32 {
        // status_phase_update == we have to pay for this objective
        i32::from(self.status_phase_update.is_none())
    }

    #[must_use]
    pub fn get_type(&self) -> ObjectiveType {
        match (
            self.instant_check.is_some(),
            self.status_phase_check.is_some(),
        ) {
            (true, true) => ObjectiveType::InstantAndStatusPhase,
            (_, true) => ObjectiveType::StatusPhase,
            (_, false) => ObjectiveType::Instant,
        }
    }
}

#[derive(Clone)]
pub struct ObjectiveCard {
    pub id: u8,
    pub objectives: Vec<Objective>,
}

impl ObjectiveCard {
    #[must_use]
    pub fn new(id: u8, first: Objective, second: Objective) -> Self {
        Self {
            id,
            objectives: vec![first, second],
        }
    }

    #[must_use]
    pub(crate) fn has_objective(&self, name: &str) -> bool {
        self.objectives.iter().any(|o| name == o.name)
    }

    #[must_use]
    pub fn name(&self) -> String {
        self.objectives.iter().map(|o| &o.name).join("/")
    }
}

pub struct ObjectiveBuilder {
    name: String,
    description: String,
    requires_player_combat: bool,
    status_phase_check: Option<StatusPhaseCheck>,
    instant_check: Option<StatusPhaseCheck>,
    progress: Option<ProgressCheck>,
    status_phase_update: Option<StatusPhaseUpdate>,
    contradicting_status_phase_objective: Option<String>,
    builder: AbilityInitializerBuilder,
}

impl ObjectiveBuilder {
    #[must_use]
    pub fn new(name: &str, description: &str) -> Self {
        Self {
            name: name.to_string(),
            description: description.to_string(),
            requires_player_combat: false,
            status_phase_check: None,
            instant_check: None,
            progress: None,
            status_phase_update: None,
            contradicting_status_phase_objective: None,
            builder: AbilityInitializerBuilder::new(),
        }
    }

    #[must_use]
    pub(crate) fn requires_player_combat(mut self) -> Self {
        self.requires_player_combat = true;
        self
    }

    #[must_use]
    pub(crate) fn status_phase_check<F>(mut self, f: F) -> Self
    where
        F: Fn(&Game, &Player) -> bool + 'static + Sync + Send,
    {
        self.status_phase_check = Some(Arc::new(f));
        self
    }

    /// An ongoing condition, unlike a listener that must witness a specific event.
    #[must_use]
    pub(crate) fn instant_check<F>(mut self, f: F) -> Self
    where
        F: Fn(&Game, &Player) -> bool + 'static + Sync + Send,
    {
        self.instant_check = Some(Arc::new(f));
        self
    }

    /// Use the same counters for scoring and the private objective progress display.
    #[must_use]
    pub(crate) fn status_phase_progress<F>(mut self, f: F) -> Self
    where
        F: Fn(&Game, &Player) -> Vec<ObjectiveProgress> + 'static + Sync + Send,
    {
        let progress: ProgressCheck = Arc::new(f);
        let check = progress.clone();
        self.status_phase_check = Some(Arc::new(move |g, p| {
            check(g, p).iter().all(ObjectiveProgress::met)
        }));
        self.progress = Some(progress);
        self
    }

    #[must_use]
    pub(crate) fn progress<F>(mut self, f: F) -> Self
    where
        F: Fn(&Game, &Player) -> Vec<ObjectiveProgress> + 'static + Sync + Send,
    {
        self.progress = Some(Arc::new(f));
        self
    }

    #[must_use]
    pub(crate) fn status_phase_update<F>(mut self, f: F) -> Self
    where
        F: Fn(&mut Game, &EventPlayer) + 'static + Sync + Send,
    {
        self.status_phase_update = Some(Arc::new(f));
        self
    }

    #[must_use]
    pub(crate) fn contradicting_status_phase_objective(mut self, name: &str) -> Self {
        self.contradicting_status_phase_objective = Some(name.to_string());
        self
    }

    #[must_use]
    pub(crate) fn build(self) -> Objective {
        Objective {
            name: self.name,
            description: self.description,
            requires_player_combat: self.requires_player_combat,
            listeners: self.builder.build(),
            status_phase_check: self.status_phase_check,
            instant_check: self.instant_check,
            progress: self.progress,
            status_phase_update: self.status_phase_update,
            contradicting_status_phase_objective: self.contradicting_status_phase_objective,
        }
    }
}

impl AbilityInitializerSetup for ObjectiveBuilder {
    fn builder(&mut self) -> &mut AbilityInitializerBuilder {
        &mut self.builder
    }

    fn get_key(&self) -> EventOrigin {
        EventOrigin::Objective(self.name.clone())
    }

    fn name(&self) -> String {
        self.name.clone()
    }

    fn description(&self) -> String {
        self.description.clone()
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct SelectObjectivesInfo {
    pub(crate) objective_opportunities: Vec<String>,
    pub(crate) shown_objective: Option<String>,
    // Provenance survives reload and successive players' objective prompts.
    // Set by a completed CombatEnd or its post-reward objective checkpoint.
    // Planning validates the parent for nested prompts; old saves fail closed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) combat_turn_owner: Option<usize>,
}

impl SelectObjectivesInfo {
    #[must_use]
    pub(crate) fn new(objective_opportunities: Vec<String>) -> Self {
        Self {
            objective_opportunities,
            shown_objective: None,
            combat_turn_owner: None,
        }
    }

    pub(crate) fn strip_secret(&mut self) {
        self.shown_objective = None;
        self.objective_opportunities.clear();
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct CompletedObjective {
    pub card: u8,
    pub name: String,
}

pub(crate) fn objective_is_ready(player: &mut Player, name: &str) {
    let o = &mut player.objective_opportunities;
    o.push(name.to_string());
    o.sort();
    o.dedup(); // can't fulfill 2 objectives with the same name at once
}

fn remove_invalid_warmonger(game: &Game, player: usize, opportunities: &mut Vec<String>) -> bool {
    if opportunities.iter().any(|name| name == "Warmonger") && !warmonger_is_eligible(game, player)
    {
        opportunities.retain(|name| name != "Warmonger");
        return true;
    }
    false
}

fn revalidate_warmonger_opportunities(game: &mut Game) -> bool {
    let mut changed = false;
    for player in 0..game.players.len() {
        let mut opportunities = std::mem::take(&mut game.players[player].objective_opportunities);
        changed |= remove_invalid_warmonger(game, player, &mut opportunities);
        game.players[player].objective_opportunities = opportunities;
    }
    changed
}

/// Repair unclaimed Warmonger opportunities from saves made before its turn and
/// participation checks. Call after all player listeners have been initialized.
/// Completed objectives and their points/history are deliberately left alone.
pub(crate) fn revalidate_pending_warmonger(game: &mut Game) {
    // Opponents' private objective data is absent on stripped client views.
    if game.secrets_stripped || game.historical_actions {
        return;
    }
    let mut changed = revalidate_warmonger_opportunities(game);
    let mut resume = false;
    let last = game.events.len().checked_sub(1);
    for index in 0..game.events.len() {
        let player = game.events[index].player.index;
        let PersistentEventType::SelectObjectives(mut info) = game.events[index].event_type.clone()
        else {
            continue;
        };
        changed |= remove_invalid_warmonger(game, player, &mut info.objective_opportunities);
        if info.shown_objective.as_deref() == Some("Warmonger")
            && !warmonger_is_eligible(game, player)
        {
            changed = true;
            info.shown_objective = None;
            // Skip just the stale choice, retaining the listener cursor so the
            // next ready objective is offered by the ordinary event machinery.
            let state = &mut game.events[index].player;
            if let Some(handler) = state.handler.take() {
                state.last_priority_used = Some(handler.priority);
            }
            resume |= Some(index) == last;
        }
        game.events[index].event_type = PersistentEventType::SelectObjectives(info);
    }
    if changed {
        // Undo can restore a pre-fix prompt. Its recorded response cannot be
        // replayed once that prompt has been removed. Keep the active prefix,
        // but explicitly retire this unusable future rather than enable a panic.
        crate::log::discard_incompatible_redo(game);
    }
    if resume {
        let event = game.current_event().clone();
        crate::action::execute_custom_phase_action(game, event.player.index, event.event_type)
            .expect("resuming a removed Warmonger choice should succeed");
    }
}

pub(crate) fn current_condition_objectives_enabled(game: &Game) -> bool {
    !game.historical_actions
        || game
            .wonderful_instant_from
            .is_some_and(|from| crate::game_api::log_length(game) >= from)
}

fn instant_offer_key(name: &str) -> String {
    format!("Instant objective offered: {name}")
}

fn is_objective_owner_turn(game: &Game, player: usize) -> bool {
    game.current_player_index == player
        && game
            .log
            .last()
            .and_then(|age| age.rounds.last())
            .and_then(|round| round.turns.last())
            .is_some_and(|turn| turn.turn_type == crate::log::TurnType::Player(player))
}

/// Offer ongoing conditions at a stable point in the owner's turn, including a
/// live load after an upgrade. Never interrupt another event or reconstruct a
/// missing historical prompt. A skip lasts until the next turn, not forever.
pub(crate) fn present_current_condition_objectives(game: &mut Game) {
    if game.secrets_stripped
        || !current_condition_objectives_enabled(game)
        || !game.events.is_empty()
        || game.uncommitted_calendar
        || !matches!(
            game.state,
            crate::game::GameState::Playing | crate::game::GameState::Movement(_)
        )
        || game.dropped_players.contains(&game.current_player_index)
    {
        return;
    }
    let player = game.current_player_index;
    if !is_objective_owner_turn(game, player) {
        return;
    }
    let p = game.player(player);
    let opportunities = p
        .objective_cards
        .iter()
        // Legacy filtered/planning snapshots may use hidden-card sentinels
        // without the newer secrets_stripped flag.
        .filter(|id| **id != 0)
        .flat_map(|id| &game.cache.get_objective_card(*id).objectives)
        .filter(|o| !p.event_info.contains_key(&instant_offer_key(&o.name)))
        .filter(|o| o.instant_check.as_ref().is_some_and(|check| check(game, p)))
        .map(|o| o.name.clone())
        .unique()
        .collect_vec();
    if opportunities.is_empty() {
        return;
    }
    // A prompt injected when loading an old live save must be recreated before
    // its first recorded response, rather than while replaying earlier moves.
    let next = crate::game_api::log_length(game).saturating_add(1);
    game.wonderful_instant_from.get_or_insert(next);
    if !game.historical_actions {
        game.wonderful_instant_from = game.wonderful_instant_from.map(|from| from.min(next));
        crate::log::discard_incompatible_redo(game);
    }
    crate::log::add_start_turn_action_if_needed(game, player);
    present_objective_cards(game, player, opportunities);
}

pub(crate) fn present_instant_objective_cards(game: &mut Game, combat_turn_owner: Option<usize>) {
    if warmonger_uses_corrected_rules(game) {
        revalidate_warmonger_opportunities(game);
    }
    let Some(player) = game
        .players
        .iter()
        .find_map(|p| (!p.objective_opportunities.is_empty()).then_some(p.index))
    else {
        return;
    };

    let opportunities = std::mem::take(&mut game.player_mut(player).objective_opportunities);

    let mut info = sorted_objective_info(game, opportunities);
    info.combat_turn_owner = combat_turn_owner;
    on_objective_cards(game, player, info);
}

pub(crate) fn present_objective_cards(game: &mut Game, player: usize, opportunities: Vec<String>) {
    let info = sorted_objective_info(game, opportunities);
    on_objective_cards(game, player, info);
}

fn sorted_objective_info(game: &Game, mut opportunities: Vec<String>) -> SelectObjectivesInfo {
    opportunities.sort_by_cached_key(|name| {
        let o = game.cache.get_objective(name);
        (-o.priority(), o.name.clone())
    });
    opportunities.dedup(); // can't use 2 objectives with the same name at once
    SelectObjectivesInfo::new(opportunities)
}

pub(crate) fn on_objective_cards(game: &mut Game, player_index: usize, info: SelectObjectivesInfo) {
    let _ = game.trigger_persistent_event(
        &[player_index],
        |events| &mut events.select_objective_cards,
        info,
        PersistentEventType::SelectObjectives,
    );
}

pub(crate) fn select_objectives() -> Ability {
    let mut b = Ability::builder(
        "Select Objective Cards to Complete",
        "Select which Objective Cards to use \
        (because the requirements are now met)",
    );
    // probably less than this at most
    for i in 0..10 {
        b = add_select_objective_card_to_complete(b, i);
    }
    b.build()
}

fn add_select_objective_card_to_complete(b: AbilityBuilder, priority: i32) -> AbilityBuilder {
    b.add_hand_card_request(
        |e| &mut e.select_objective_cards,
        priority,
        |game, player, i| {
            if warmonger_uses_corrected_rules(game) {
                remove_invalid_warmonger(game, player.index, &mut i.objective_opportunities);
            }
            if i.objective_opportunities.is_empty() {
                return None;
            }
            let objective = i.objective_opportunities.remove(0);
            i.shown_objective = Some(objective.clone());
            if current_condition_objectives_enabled(game)
                && is_objective_owner_turn(game, player.index)
                && game.cache.get_objective(&objective).instant_check.is_some()
            {
                player
                    .get_mut(game)
                    .event_info
                    .insert(instant_offer_key(&objective), "yes".into());
            }

            let cards = player
                .get(game)
                .objective_cards
                .iter()
                .filter_map(|&card_id| {
                    let card = game.cache.get_objective_card(card_id);
                    card.has_objective(&objective)
                        .then_some(HandCard::ObjectiveCard(card.id))
                })
                .collect_vec();

            Some(HandCardsRequest::new(
                cards.clone(),
                0..=1,
                &format!("You may select a card to complete objective: {objective}"),
            ))
        },
        |game, s, i| {
            // Old pending prompts may predate the offered marker. A decline of
            // one must not immediately reopen the same current-condition offer.
            if current_condition_objectives_enabled(game)
                && is_objective_owner_turn(game, s.player_index)
                && let Some(name) = &i.shown_objective
                && game.cache.get_objective(name).instant_check.is_some()
            {
                s.player()
                    .get_mut(game)
                    .event_info
                    .insert(instant_offer_key(name), "yes".into());
            }
            let card_id = match s.choice.first() {
                None => {
                    s.log(game, "No card selected");
                    return;
                }
                Some(HandCard::ObjectiveCard(card_id)) => card_id,
                _ => {
                    panic!("Expected an objective card to be selected");
                }
            };

            if let Some(contradicting) = game
                .cache
                .get_objective_card(*card_id)
                .objectives
                .iter()
                .find_map(|o| o.contradicting_status_phase_objective.as_ref())
            {
                i.objective_opportunities.retain(|o| o != contradicting);
            }

            complete_objective_card(
                game,
                s.player_index,
                *card_id,
                i.shown_objective
                    .as_ref()
                    .expect("Expected current objective to be set"),
            );
        },
    )
}

pub(crate) fn status_phase_completable(game: &Game, player: &Player, id: u8) -> Vec<String> {
    game.cache
        .get_objective_card(id)
        .objectives
        .iter()
        .filter_map(|objective| {
            objective
                .status_phase_check
                .as_ref()
                .is_some_and(|s| s(game, player))
                .then_some(objective.name.clone())
        })
        .collect()
}

pub(crate) fn complete_objective_card(game: &mut Game, player: usize, id: u8, objective: &str) {
    // Defense in depth for old in-memory prompts as well as loaded saves. A
    // rejected claim consumes neither the card nor awards points; the normal
    // response machinery still finishes the choice and resumes the turn.
    if objective == "Warmonger"
        && warmonger_uses_corrected_rules(game)
        && !warmonger_is_eligible(game, player)
    {
        return;
    }
    if let Some(s) = game
        .cache
        .get_objective_card(id)
        .objectives
        .iter()
        .find(|o| o.name == objective)
        .and_then(|o| o.status_phase_update.clone())
    {
        s(
            game,
            &EventPlayer::new(player, EventOrigin::Objective(objective.to_string())),
        );
    }

    discard_objective_card(
        game,
        player,
        id,
        &EventOrigin::Ability("Complete Objectives".to_string()),
        HandCardLocation::CompleteObjective(objective.to_string()),
    );
    let completed_objective = CompletedObjective {
        card: id,
        name: objective.to_string(),
    };
    game.player_mut(player)
        .completed_objectives
        .push(completed_objective.clone());
    game.player_mut(player)
        .event_info
        .remove(&instant_offer_key(objective));
}

pub(crate) fn gain_objective_card_from_pile(game: &mut Game, player: &EventPlayer) {
    if let Some(c) = draw_objective_card_from_pile(game, player) {
        gain_objective_card(game, player.index, c);
    }
}

pub(crate) fn log_gain_objective_card(
    game: &mut Game,
    player: &EventPlayer,
    objective_card: u8,
    from: HandCardLocation,
) {
    log_card_transfer(
        game,
        &HandCard::ObjectiveCard(objective_card),
        from,
        HandCardLocation::Hand(player.index),
        &player.origin,
    );
}

pub(crate) fn player_has_or_completed_objective(player: &Player, id: u8) -> bool {
    player.objective_cards.contains(&id) || player.completed_objectives.iter().any(|o| o.card == id)
}

pub(crate) fn draw_objective_card_from_pile(game: &mut Game, player: &EventPlayer) -> Option<u8> {
    draw_objective_card_from_pile_excluding(game, player, &[])
}

pub(crate) fn draw_objective_card_from_pile_excluding(
    game: &mut Game,
    player: &EventPlayer,
    exclude: &[u8],
) -> Option<u8> {
    draw_great_seer_card(game, player).or_else(|| {
        if game.total_human_players() <= 4 {
            // Legacy saves did not store objective discards. Preserve their existing
            // recycle rules, but retire the public pile when it returns to the deck.
            if game.objective_cards_left.is_empty() {
                game.objective_cards_discarded.clear();
            }
            let card = draw_card_from_pile(
                game,
                player,
                "Objective Card",
                |g| &mut g.objective_cards_left,
                |g| g.cache.get_objective_cards().iter().map(|c| c.id).collect(),
                |p| {
                    p.objective_cards
                        .clone()
                        .into_iter()
                        .chain(p.completed_objectives.iter().map(|o| o.card))
                        .collect_vec()
                },
            );
            if let Some(card) = card {
                log_gain_objective_card(game, player, card, HandCardLocation::DrawPile);
            }
            return card;
        }
        draw_six_player_objective_card(game, player, exclude)
    })
}

fn draw_six_player_objective_card(
    game: &mut Game,
    player: &EventPlayer,
    exclude: &[u8],
) -> Option<u8> {
    use crate::utils::Shuffle;
    use std::collections::HashMap;

    let name = "Objective Card";
    if game.objective_cards_left.is_empty() {
        game.objective_cards_discarded.clear();
        let mut copies: HashMap<u8, usize> = HashMap::new();
        for p in &game.players {
            for &id in &p.objective_cards {
                *copies.entry(id).or_default() += 1;
            }
            for o in &p.completed_objectives {
                *copies.entry(o.card).or_default() += 1;
            }
        }
        for e in &game.permanent_effects {
            if let PermanentEffect::GreatSeer(seer) = e {
                for o in &seer.assigned_objectives {
                    *copies.entry(o.objective_card).or_default() += 1;
                }
            }
        }
        for &id in exclude {
            *copies.entry(id).or_default() += 1;
        }
        let all_ids: Vec<u8> = game
            .cache
            .get_objective_cards()
            .iter()
            .map(|c| c.id)
            .collect();
        // Recycle unused discards from the first deck before opening a second deck.
        let mut new_pile: Vec<u8> = all_ids
            .iter()
            .copied()
            .filter(|id| copies.get(id).copied().unwrap_or(0) == 0)
            .collect();
        if new_pile.is_empty() {
            new_pile = all_ids
                .into_iter()
                .filter(|id| copies.get(id).copied().unwrap_or(0) < 2)
                .collect();
        }
        if !new_pile.is_empty() {
            player.log(game, &format!("Reshuffling {name} pile"));
            game.objective_cards_left = new_pile.shuffled(&mut game.rng);
        }
    }

    // Never deal a player a second copy of an objective they already hold or completed.
    let pos = game.objective_cards_left.iter().position(|&id| {
        !exclude.contains(&id) && !player_has_or_completed_objective(game.player(player.index), id)
    });
    let Some(pos) = pos else {
        player.log(game, &format!("No {name} left to draw"));
        return None;
    };

    if game.age > 0 {
        game.information_revealed();
    }
    let card = game.objective_cards_left.remove(pos);
    log_gain_objective_card(game, player, card, HandCardLocation::DrawPile);
    Some(card)
}

fn draw_great_seer_card(game: &mut Game, player: &EventPlayer) -> Option<u8> {
    let mut remove_great_seer = false;
    let mut revealed = false;
    let mut result = None;
    if let Some(great_seer) = find_great_seer(game)
        && let Some(o) = great_seer.assigned_objectives.iter().find_map(|o| {
            if o.player == player.index {
                Some(o.clone())
            } else {
                None
            }
        })
    {
        revealed = great_seer.player != player.index;
        remove_element(&mut great_seer.assigned_objectives, &o)
            .unwrap_or_else(|| panic!("should be able to remove objective card {o:?}"));
        remove_great_seer = great_seer.assigned_objectives.is_empty();
        result = Some(o.objective_card);
        log_gain_objective_card(
            game,
            player,
            o.objective_card,
            HandCardLocation::GreatSeer(player.index),
        );
    }

    if remove_great_seer {
        remove_element_by(&mut game.permanent_effects, |e| {
            matches!(e, PermanentEffect::GreatSeer(_))
        })
        .unwrap_or_else(|| panic!("should be able to remove great seer"));
    }
    if revealed {
        game.information_revealed();
    }
    result
}

pub(crate) fn gain_objective_card(game: &mut Game, player_index: usize, objective_card: u8) {
    init_objective_card(game, player_index, objective_card);
    game.players[player_index]
        .objective_cards
        .push(objective_card);
}

pub(crate) fn init_objective_card(game: &mut Game, player_index: usize, id: u8) {
    for o in &game.cache.get_objective_card(id).objectives.clone() {
        o.listeners.init(game, player_index);
    }
}

pub(crate) fn deinit_objective_card(game: &mut Game, player: usize, card: u8) {
    for o in &game.cache.get_objective_card(card).objectives.clone() {
        o.listeners.deinit(game, player);
    }
}

pub(crate) fn discard_objective_card(
    game: &mut Game,
    player: usize,
    card: u8,
    origin: &EventOrigin,
    to: HandCardLocation,
) {
    let card = remove_element_by(&mut game.player_mut(player).objective_cards, |&id| {
        id == card
    })
    .unwrap_or_else(|| panic!("should be able to discard objective card {card}"));
    deinit_objective_card(game, player, card);
    // Completed objectives stay with the player; New Goals returns to the deck.
    if to == HandCardLocation::DiscardPile {
        crate::card::discard_card(|g| &mut g.objective_cards_discarded, card, player, game);
    }
    log_card_transfer(
        game,
        &HandCard::ObjectiveCard(card),
        HandCardLocation::Hand(player),
        to,
        origin,
    );
}

#[cfg(test)]
mod discard_tests {
    use super::*;
    use crate::{cache::Cache, game::GameContext, game_data::GameData};

    #[test]
    fn objective_discard_is_retired_on_recycle_and_completed_cards_stay_out() {
        let data: GameData =
            serde_json::from_str(include_str!("../tests/test_games/advances/bartering.json"))
                .unwrap();
        let cache = Cache::new(&data.options);
        let mut game = Game::from_data(data, cache, GameContext::Play);
        game.log[0].rounds[0].turns[0]
            .actions
            .push(crate::log::ActionLogAction::new(
                crate::action::Action::StartTurn,
                0,
                None,
                0,
            ));
        game.log_index = 1;
        let player = EventPlayer::new(0, EventOrigin::Ability("Test".into()));
        gain_objective_card(&mut game, 0, 1);
        discard_objective_card(
            &mut game,
            0,
            1,
            &player.origin,
            HandCardLocation::DiscardPile,
        );
        assert_eq!(game.objective_cards_discarded, vec![1]);
        game.objective_cards_left = vec![2];
        assert_eq!(draw_objective_card_from_pile(&mut game, &player), Some(2));
        assert_eq!(game.objective_cards_discarded, vec![1]);
        game.objective_cards_left.clear();
        // All other objectives are held or completed, so only this discard recycles.
        game.players[1].objective_cards = game
            .cache
            .get_objective_cards()
            .iter()
            .map(|c| c.id)
            .filter(|id| *id != 1 && *id != 2)
            .collect();
        game.players[1]
            .completed_objectives
            .push(CompletedObjective {
                card: 2,
                name: "Test".into(),
            });
        assert_eq!(draw_objective_card_from_pile(&mut game, &player), Some(1));
        assert!(game.objective_cards_discarded.is_empty());
        gain_objective_card(&mut game, 0, 1);
        assert_eq!(draw_objective_card_from_pile(&mut game, &player), None);
        // Completing a card is not an ordinary, recyclable discard.
        discard_objective_card(
            &mut game,
            0,
            1,
            &player.origin,
            HandCardLocation::CompleteObjective("Test".into()),
        );
        assert!(game.objective_cards_discarded.is_empty());
    }

    #[test]
    fn six_player_opens_second_objective_deck_without_per_player_duplicates() {
        use crate::game_setup::{GameSetupBuilder, setup_game};
        use std::collections::{HashMap, HashSet};

        let mut game = setup_game(&GameSetupBuilder::new(6).seed("six-obj-deck".into()).build());
        game.log
            .last_mut()
            .unwrap()
            .rounds
            .last_mut()
            .unwrap()
            .turns
            .last_mut()
            .unwrap()
            .actions
            .push(crate::log::ActionLogAction::new(
                crate::action::Action::StartTurn,
                0,
                None,
                0,
            ));
        game.log_index = 1;
        let deck_size = game.cache.get_objective_cards().len();
        let all_ids: Vec<u8> = game
            .cache
            .get_objective_cards()
            .iter()
            .map(|c| c.id)
            .collect();
        // Reset hands so we can drive deck 1 -> discard recycle -> deck 2 deterministically.
        for p in &mut game.players {
            p.objective_cards.clear();
            p.completed_objectives.clear();
        }
        game.objective_cards_left.clear();
        game.objective_cards_discarded = vec![all_ids[0]];
        // Hold/complete all cards except all_ids[0] across seats 0..6.
        for (i, &id) in all_ids.iter().skip(1).enumerate() {
            let seat = i % 6;
            if i % 3 == 0 {
                game.players[seat]
                    .completed_objectives
                    .push(CompletedObjective {
                        card: id,
                        name: "Test".into(),
                    });
            } else {
                gain_objective_card(&mut game, seat, id);
            }
        }
        assert!(crate::analysis::can_create(&game));

        // First empty-pile draw recycles the unused discard from deck 1 before opening deck 2.
        let p0 = EventPlayer::new(0, EventOrigin::Ability("Test".into()));
        let recycled = draw_objective_card_from_pile(&mut game, &p0);
        assert_eq!(recycled, Some(all_ids[0]));
        assert!(game.objective_cards_discarded.is_empty());
        assert!(game.objective_cards_left.is_empty());

        // Drawing a second card across the deck-1 -> deck-2 boundary while excluding
        // the just-drawn card (as in New Plans) never deals the same card twice.
        let second = draw_objective_card_from_pile_excluding(&mut game, &p0, &[all_ids[0]])
            .expect("six-player game should open a second objective deck");
        assert_ne!(second, all_ids[0]);
        assert!(!player_has_or_completed_objective(game.player(0), second));
        gain_objective_card(&mut game, 0, all_ids[0]);
        gain_objective_card(&mut game, 0, second);
        assert_eq!(game.objective_cards_left.len(), deck_size - 1);
        assert!(
            !crate::analysis::can_create(&game),
            "analysis fails closed after the second objective deck opens"
        );

        // Draw the entire rest of the second deck across all 6 players.
        let mut seat = 1;
        while !game.objective_cards_left.is_empty() {
            let ep = EventPlayer::new(seat, EventOrigin::Ability("Test".into()));
            if let Some(id) = draw_objective_card_from_pile(&mut game, &ep) {
                assert!(
                    !player_has_or_completed_objective(game.player(seat), id),
                    "seat {seat} received duplicate objective {id}"
                );
                gain_objective_card(&mut game, seat, id);
            }
            seat = (seat + 1) % 6;
        }

        // Verify total copies across table == 2 per card, zero per-player duplicates,
        // and drawing further returns None.
        let mut counts: HashMap<u8, usize> = HashMap::new();
        for p in game.players.iter().filter(|p| p.is_human()) {
            let mut seen = HashSet::new();
            for &id in &p.objective_cards {
                assert!(seen.insert(id), "duplicate in hand for seat {}", p.index);
                *counts.entry(id).or_default() += 1;
            }
            for o in &p.completed_objectives {
                assert!(
                    seen.insert(o.card),
                    "duplicate completed for seat {}",
                    p.index
                );
                *counts.entry(o.card).or_default() += 1;
            }
        }
        assert_eq!(counts.len(), deck_size);
        assert!(counts.values().all(|&c| c == 2));
        assert_eq!(draw_objective_card_from_pile(&mut game, &p0), None);
    }
}
