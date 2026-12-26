use crate::ability_initializer::{AbilityInitializerSetup, SelectedWithoutChoices};
use crate::advance::Advance;
use crate::combat::{Combat, CombatRetreatState, capture_position, log_round};
use crate::combat_roll::CombatHits;
use crate::combat_stats::CombatStats;
use crate::content::ability::{Ability, combat_event_origin};
use crate::content::persistent_events::{PersistentEventType, PositionRequest, UnitsRequest};
use crate::events::{EventOrigin, EventPlayer};
use crate::game::Game;
use crate::log::current_action_log_mut;
use crate::movement::{MovementRestriction, move_units, move_units_with_terrain};
use crate::player::gain_unit;
use crate::player_events::{PersistentEvent, PersistentEvents};
use crate::special_advance::SpecialAdvance;
use crate::tactics_card::{CombatRole, TacticsCard, TacticsCardTarget};
use crate::unit::{UnitType, kill_units};
use itertools::Itertools;
use num::Zero;
use serde::{Deserialize, Serialize};

#[cfg(test)]
#[path = "battle_objective_timing_tests.rs"]
mod timing_tests;

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct CombatStrength {
    #[serde(default)]
    #[serde(skip_serializing_if = "u8::is_zero")]
    pub extra_dies: u8,
    #[serde(default)]
    #[serde(skip_serializing_if = "i8::is_zero")]
    pub extra_combat_value: i8,
    #[serde(default)]
    #[serde(skip_serializing_if = "u8::is_zero")]
    pub hit_cancels: u8,
    #[serde(default)]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub roll_log: Vec<String>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tactics_card: Option<u8>,
    #[serde(default)]
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub deny_combat_abilities: bool,
    #[serde(default)]
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub deny_tactics_card: bool,
}

impl Default for CombatStrength {
    fn default() -> Self {
        Self::new()
    }
}

impl CombatStrength {
    #[must_use]
    pub fn new() -> Self {
        Self {
            extra_dies: 0,
            extra_combat_value: 0,
            hit_cancels: 0,
            roll_log: vec![],
            tactics_card: None,
            deny_combat_abilities: false,
            deny_tactics_card: false,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub enum CombatEventPhase {
    AllowTacticsCard,
    Loyalty,
    #[default]
    Default,
    RevealTacticsCard,
    TacticsCard,
    Retreat,
    RoundEndModifiers,
    RoundEndFinalize,
    Routing,
    RoutingCasualties,
    RoundEndSurvivors,
    Done,
}

impl CombatEventPhase {
    #[must_use]
    pub fn is_default(&self) -> bool {
        matches!(self, CombatEventPhase::Default)
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub enum PreparationStep {
    AttackerAbilities,
    Eligibility,
    Loyalty,
    AttackerTactics,
    DefenderAbilities,
    DefenderTactics,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct CombatRoundStart {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preparation: Option<PreparationStep>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub displaced_unit: Option<u32>,
    pub combat: Combat,
    #[serde(default)]
    #[serde(skip_serializing_if = "CombatEventPhase::is_default")]
    pub phase: CombatEventPhase,
    pub attacker_strength: CombatStrength,
    pub defender_strength: CombatStrength,
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub final_result: Option<CombatResult>,
}

impl CombatRoundStart {
    #[must_use]
    pub fn new(combat: Combat) -> Self {
        Self {
            preparation: (combat.asynchronous_preparation && combat.first_round())
                .then_some(PreparationStep::AttackerAbilities),
            combat,
            displaced_unit: None,
            attacker_strength: CombatStrength::new(),
            defender_strength: CombatStrength::new(),
            phase: CombatEventPhase::AllowTacticsCard,
            final_result: None,
        }
    }

    #[must_use]
    pub fn is_active(&self, player: usize, action_card: u8, target: TacticsCardTarget) -> bool {
        !self
            .combat
            .stats
            .ignored_tactics_cards
            .contains(&action_card)
            && target.is_active(
                player,
                &self.combat,
                action_card,
                self.attacker_strength.tactics_card.as_ref(),
            )
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub enum CombatResult {
    AttackerWins,
    DefenderWins,
    Draw,
}

impl CombatResult {
    #[must_use]
    pub fn winner(&self) -> Option<CombatRole> {
        match self {
            CombatResult::AttackerWins => Some(CombatRole::Attacker),
            CombatResult::DefenderWins => Some(CombatRole::Defender),
            CombatResult::Draw => None,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct CombatEnd {
    pub result: CombatResult,
    pub combat: Combat,
}

impl CombatEnd {
    #[must_use]
    pub fn new(result: CombatResult, combat: Combat) -> Self {
        Self { result, combat }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct CombatRoundEnd {
    #[serde(default)]
    #[serde(skip_serializing_if = "CombatEventPhase::is_default")]
    pub phase: CombatEventPhase,
    pub(crate) attacker: CombatHits,
    pub(crate) defender: CombatHits,
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub final_result: Option<CombatResult>,
    pub combat: Combat,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) retreat_decided: bool,
}

impl CombatRoundEnd {
    #[must_use]
    pub(crate) fn new(attacker: CombatHits, defender: CombatHits, combat: Combat) -> Self {
        let mut combat_round_end = Self {
            attacker,
            defender,
            final_result: None,
            combat,
            phase: CombatEventPhase::TacticsCard,
            retreat_decided: false,
        };
        combat_round_end.set_final_result();
        combat_round_end
    }

    pub(crate) fn can_retreat(&self) -> bool {
        self.combat.retreat == CombatRetreatState::CanRetreat
            && !self.attacker.all_opponents_killed()
            && !self.defender.all_opponents_killed()
    }

    fn set_final_result(&mut self) {
        let attackers_dead = self.defender.all_opponents_killed();
        let defenders_dead = self.attacker.all_opponents_killed();

        self.final_result = if attackers_dead && defenders_dead {
            Some(CombatResult::Draw)
        } else if attackers_dead {
            Some(CombatResult::DefenderWins)
        } else if defenders_dead {
            Some(CombatResult::AttackerWins)
        } else {
            None
        };
    }

    #[must_use]
    pub fn is_active(&self, player: usize, card: u8, target: TacticsCardTarget) -> bool {
        !self.combat.stats.ignored_tactics_cards.contains(&card)
            && target.is_active(
                player,
                &self.combat,
                card,
                self.attacker.tactics_card.as_ref(),
            )
    }

    #[must_use]
    pub fn hits(&self, role: CombatRole) -> u8 {
        if role.is_attacker() {
            self.attacker.hits()
        } else {
            self.defender.hits()
        }
    }

    #[must_use]
    pub fn losses(&self, role: CombatRole) -> u8 {
        if role.is_attacker() {
            self.defender.hits()
        } else {
            self.attacker.hits()
        }
    }

    // Both Routing cards compare the ordinary casualties, not casualties added
    // by whichever Routing card happens to resolve first.
    pub(crate) fn losses_before_routing(&self, role: CombatRole) -> u8 {
        let mut hits = if role.is_attacker() {
            self.defender.clone()
        } else {
            self.attacker.clone()
        };
        hits.extra_hits = 0;
        hits.hits()
    }

    pub(crate) fn update_hits(
        &mut self,
        role: CombatRole,
        do_update: bool,
        update: impl Fn(&mut CombatHits),
    ) -> bool {
        let h = if role.is_attacker() {
            &mut self.attacker
        } else {
            &mut self.defender
        };
        if do_update {
            update(h);
            self.set_final_result();
            true
        } else {
            let mut copy = h.clone();
            update(&mut copy);
            h.hits() != copy.hits()
        }
    }

    #[must_use]
    pub fn role(&self, player: usize) -> CombatRole {
        self.combat.role(player)
    }
}

const ROUND_START_TYPES: &[CombatEventPhase; 5] = &[
    CombatEventPhase::AllowTacticsCard,
    CombatEventPhase::Loyalty,
    CombatEventPhase::Default,
    CombatEventPhase::RevealTacticsCard,
    CombatEventPhase::TacticsCard,
];

pub(crate) fn combat_round_start(
    game: &mut Game,
    mut start: CombatRoundStart,
) -> Option<CombatRoundStart> {
    if start.preparation.is_some() {
        start = prepare_first_round(game, start)?;
    }
    event_with_tactics(
        game,
        start,
        PersistentEventType::CombatRoundStart,
        ROUND_START_TYPES,
        |phase| match phase {
            CombatEventPhase::AllowTacticsCard => |e| &mut e.combat_round_start_allow_tactics,
            CombatEventPhase::Loyalty => |e| &mut e.loyalty,
            CombatEventPhase::Default => |e| &mut e.combat_round_start,
            CombatEventPhase::RevealTacticsCard => |e| &mut e.combat_round_start_reveal_tactics,
            CombatEventPhase::TacticsCard => |e| &mut e.combat_round_start_tactics,
            CombatEventPhase::Retreat
            | CombatEventPhase::RoundEndModifiers
            | CombatEventPhase::RoundEndFinalize
            | CombatEventPhase::Routing
            | CombatEventPhase::RoutingCasualties
            | CombatEventPhase::RoundEndSurvivors
            | CombatEventPhase::Done => panic!("Invalid round type"),
        },
        |s| &mut s.phase,
        |s| &s.combat,
        |s| s.attacker_strength.tactics_card.as_ref(),
        |s| s.defender_strength.tactics_card.as_ref(),
    )
}

// Start listeners still receive Combat; the serialized continuation contains the
// entire round, including the attacker's hidden selection while the defender pays.
fn prepare_first_round(game: &mut Game, mut round: CombatRoundStart) -> Option<CombatRoundStart> {
    use PreparationStep::*;
    while let Some(step) = round.preparation.clone() {
        match step {
            AttackerAbilities | DefenderAbilities => {
                let player = if step == AttackerAbilities {
                    round.combat.attacker()
                } else {
                    round.combat.defender()
                };
                let saved = round.clone();
                round.combat = game.trigger_persistent_event(
                    &[player],
                    |e| &mut e.combat_start,
                    round.combat.clone(),
                    move |combat| {
                        let mut continuation = saved.clone();
                        continuation.combat = combat;
                        PersistentEventType::CombatRoundStart(continuation)
                    },
                )?;
            }
            Eligibility => {
                round = game.trigger_persistent_event(
                    &round.combat.players(),
                    |e| &mut e.combat_round_start_allow_tactics,
                    round,
                    PersistentEventType::CombatRoundStart,
                )?;
            }
            Loyalty => {
                if let Some(player) =
                    crate::content::civilizations::celts::loyalty_controller(game, &round.combat)
                {
                    round = game.trigger_persistent_event(
                        &[player],
                        |e| &mut e.loyalty,
                        round,
                        PersistentEventType::CombatRoundStart,
                    )?;
                }
            }
            AttackerTactics | DefenderTactics => {
                let player = if step == AttackerTactics {
                    round.combat.attacker()
                } else {
                    round.combat.defender()
                };
                round = game.trigger_persistent_event(
                    &[player],
                    |e| &mut e.combat_round_start,
                    round,
                    PersistentEventType::CombatRoundStart,
                )?;
            }
        }
        round.preparation = match step {
            AttackerAbilities => Some(Eligibility),
            Eligibility => Some(Loyalty),
            Loyalty => Some(AttackerTactics),
            AttackerTactics => Some(DefenderAbilities),
            DefenderAbilities => Some(DefenderTactics),
            DefenderTactics => None,
        };
        round.phase = match round.preparation {
            Some(AttackerAbilities | Eligibility) => CombatEventPhase::AllowTacticsCard,
            Some(Loyalty) => CombatEventPhase::Loyalty,
            Some(AttackerTactics | DefenderAbilities | DefenderTactics) => {
                CombatEventPhase::Default
            }
            None => CombatEventPhase::RevealTacticsCard,
        };
    }
    Some(round)
}

const ROUND_END_TYPES: &[CombatEventPhase; 3] = &[
    CombatEventPhase::TacticsCard,
    CombatEventPhase::Default,
    CombatEventPhase::Retreat,
];

// Round-end priorities above 10 are hit modifiers; priorities <= 10 consume
// finalized hits (Solar Eclipse, pirate rewards, casualties, legacy retreat, Dido).
// Keep the original event intact for old battles and their saved response cursors.
const FINALIZED_ROUND_END_TYPES: &[CombatEventPhase] = &[
    CombatEventPhase::TacticsCard,
    CombatEventPhase::RoundEndModifiers,
    CombatEventPhase::RoundEndFinalize,
    CombatEventPhase::Retreat,
];

// Routing is printed as "After removing casualties". Its extra casualties must
// also finish before surviving-leader effects (Dido) and the retreat decision.
const ROUTING_ROUND_END_TYPES: &[CombatEventPhase] = &[
    CombatEventPhase::TacticsCard,
    CombatEventPhase::RoundEndModifiers,
    CombatEventPhase::RoundEndFinalize,
    CombatEventPhase::Routing,
    CombatEventPhase::RoutingCasualties,
    CombatEventPhase::RoundEndSurvivors,
    CombatEventPhase::Retreat,
];

/// Whether this listener invocation is the final retreat phase of a battle.
/// `combat_retreat` runs every round, so callers must not treat it as a
/// once-per-battle event. Forced retreats set the state without a Bool prompt.
pub(crate) fn is_final_retreat(round: &CombatRoundEnd) -> bool {
    round.phase == CombatEventPhase::Retreat
        && round.final_result.is_none()
        && round.combat.retreat == CombatRetreatState::EndAfterCurrentRound
}

/// Evaluate a retreat listener immediately before its callback. The mandatory
/// Retreat decision always runs first; later effects see the updated round.
pub(crate) fn retreat_listener_enabled(
    game: &Game,
    round: &CombatRoundEnd,
    origin: &EventOrigin,
) -> bool {
    if matches!(origin, EventOrigin::Ability(name) if name == "Retreat") {
        return true;
    }
    if !is_final_retreat(round) || game.context == crate::game::GameContext::CombatPreview {
        return false;
    }
    match origin {
        EventOrigin::Objective(name) if name == "Great Battle" => {
            crate::log::uses_great_battle_retreat(game)
        }
        EventOrigin::Objective(name)
            if matches!(name.as_str(), "General" | "Aggressor" | "Resistance") =>
        {
            crate::log::uses_retreat_objectives(game)
        }
        EventOrigin::SpecialAdvance(crate::special_advance::SpecialAdvance::Embalming)
        | EventOrigin::SpecialAdvance(crate::special_advance::SpecialAdvance::RuneStones) => {
            crate::log::uses_retreat_objectives(game)
        }
        EventOrigin::LeaderAbility(name) if name == "Mythical" => {
            crate::log::uses_retreat_objectives(game)
        }
        _ => true,
    }
}

pub(crate) fn combat_round_end(game: &mut Game, r: CombatRoundEnd) -> Option<Combat> {
    let phases = if r.combat.routing_after_casualties {
        for player in r.combat.players() {
            let events = &mut game.player_mut(player).events.persistent;
            events.combat_round_end_modifiers = events.combat_round_end.priority_band(|p| p > 10);
            events.combat_round_end_finalize = events
                .combat_round_end
                .priority_band(|p| (0..10).contains(&p));
            // Reuse only casualty selection/reporting, never rewards or modifiers.
            events.combat_routing_casualties =
                events.combat_round_end.priority_band(|p| p == 1 || p == 9);
            // Solar Eclipse's winner reward (10) also needs Routing's result.
            events.combat_round_end_survivors =
                events.combat_round_end.priority_band(|p| p < 0 || p == 10);
        }
        ROUTING_ROUND_END_TYPES
    } else if r.combat.finalized_round_end {
        for player in r.combat.players() {
            let events = &mut game.player_mut(player).events.persistent;
            events.combat_round_end_modifiers = events.combat_round_end.priority_band(|p| p > 10);
            events.combat_round_end_finalize = events.combat_round_end.priority_band(|p| p <= 10);
        }
        FINALIZED_ROUND_END_TYPES
    } else {
        ROUND_END_TYPES
    };
    let e = event_with_tactics(
        game,
        r,
        PersistentEventType::CombatRoundEnd,
        phases,
        |phase| match phase {
            CombatEventPhase::Default => |e| &mut e.combat_round_end,
            CombatEventPhase::RoundEndModifiers => |e| &mut e.combat_round_end_modifiers,
            CombatEventPhase::RoundEndFinalize => |e| &mut e.combat_round_end_finalize,
            CombatEventPhase::Routing => |e| &mut e.combat_round_end_routing,
            CombatEventPhase::RoutingCasualties => |e| &mut e.combat_routing_casualties,
            CombatEventPhase::RoundEndSurvivors => |e| &mut e.combat_round_end_survivors,
            CombatEventPhase::TacticsCard => |e| &mut e.combat_round_end_tactics,
            CombatEventPhase::Retreat => |e| &mut e.combat_retreat,
            _ => panic!("Invalid round type"),
        },
        |s| &mut s.phase,
        |s| &s.combat,
        |s| s.attacker.tactics_card.as_ref(),
        |s| s.defender.tactics_card.as_ref(),
    );
    let e = e?;
    restrict_defenders_after_battle(game, &e.combat.stats);

    if let Some(f) = &e.final_result {
        let c = e.combat;
        match f {
            CombatResult::AttackerWins => attacker_wins(game, c),
            CombatResult::DefenderWins => defender_wins(game, c),
            CombatResult::Draw => draw(game, c),
        }
        None
    } else if matches!(e.combat.retreat, CombatRetreatState::EndAfterCurrentRound) {
        retreat_road_attackers(game, &e.combat);
        if game.context == crate::game::GameContext::CombatPreview {
            // A forced retreat (notably Solar Eclipse) finishes a real battle
            // without a victory event in live play. Record the defender holding
            // for the estimator only; do not grant live combat-win rewards or
            // change historical logs/replay semantics.
            end_combat_and_store_stats(game, CombatEnd::new(CombatResult::DefenderWins, e.combat));
        }
        None
    } else {
        let mut c = e.combat;
        c.stats.round += 1;
        log_round(game, &c);
        Some(c)
    }
}

fn retreat_road_attackers(game: &mut Game, combat: &Combat) {
    let Some(to) = combat.roads_retreat_position else {
        // Adjacent attacks and battles loaded from older saves already leave
        // the attackers at their original position.
        return;
    };
    let attacker = combat.attacker();
    let origin = combat.stats.attacker.position;
    let survivors = combat
        .attackers
        .iter()
        .copied()
        .filter(|id| {
            game.player(attacker)
                .try_get_unit(*id)
                .is_some_and(|unit| unit.position == origin)
        })
        .collect_vec();
    if !survivors.is_empty() {
        // Roads ignored forest/mountain arrival restrictions on the attack;
        // the retreat is the same paid move, not a second movement action.
        // Move the entire surviving group, including accompanying settlers.
        move_units_with_terrain(game, attacker, &survivors, to, None, true);
    }
}

fn attacker_wins(game: &mut Game, mut c: Combat) {
    // Also recover the condition for combats saved before this field existed.
    c.stats.city_has_temple |= c.defender_temple(game);
    log_winner(game, c.attacker(), None);
    move_units(
        game,
        c.attacker(),
        &c.attackers,
        c.defender_position(),
        None,
    );
    if game.context != crate::game::GameContext::CombatPreview {
        capture_position(game, &mut c.stats);
    }
    end_combat_and_store_stats(game, CombatEnd::new(CombatResult::AttackerWins, c));
}

fn log_winner(game: &mut Game, player_index: usize, origin: Option<EventOrigin>) {
    EventPlayer::new(player_index, origin.unwrap_or(combat_event_origin()))
        .log(game, "wins the battle");
}

fn defender_wins(game: &mut Game, c: Combat) {
    log_winner(game, c.defender(), None);
    end_combat_and_store_stats(game, CombatEnd::new(CombatResult::DefenderWins, c));
}

pub(crate) fn draw(game: &mut Game, c: Combat) {
    if c.defender_fortress(game) && c.first_round() {
        log_winner(
            game,
            c.defender(),
            Some(EventOrigin::Ability("fortress".to_string())),
        );
        return end_combat_and_store_stats(game, CombatEnd::new(CombatResult::DefenderWins, c));
    }
    EventPlayer::new(c.attacker(), combat_event_origin()).log(game, "ends the battle in a draw");
    end_combat_and_store_stats(game, CombatEnd::new(CombatResult::Draw, c));
}

fn end_combat_and_store_stats(game: &mut Game, e: CombatEnd) {
    let city_has_temple = e.combat.defender_temple(game);
    let mut stats = e.combat.stats;
    stats.city_has_temple |= city_has_temple;
    stats.record_defender_city(game);
    stats.result = Some(e.result.clone());
    end_combat(game, stats);
}

fn restrict_defenders_after_battle(game: &mut Game, s: &CombatStats) {
    // An incident can make the turn owner defend, but status-phase incidents
    // are not part of that player's turn. current_player_index still points at
    // the last turn owner then; inspect the enclosing event, not GameState or
    // just the top (combat) event. Otherwise these flags survive into next age.
    // Do this before combat-end rewards: newly gained units did not fight.
    let defender = s.defender.player;
    if defender == game.current_player_index
        && game.player(defender).is_human()
        && crate::status_phase::get_status_phase(game).is_none()
    {
        let longships = game
            .player(defender)
            .has_special_advance(SpecialAdvance::Longships);
        let on_water = !s.battleground.is_land();
        for unit in game.player_mut(defender).get_units_mut(s.defender.position) {
            let fought = if on_water {
                unit.is_ship()
            } else {
                unit.unit_type.is_army_unit()
            };
            if fought
                && !(unit.is_ship() && longships)
                && !unit
                    .movement_restrictions
                    .contains(&MovementRestriction::Battle)
            {
                unit.movement_restrictions.push(MovementRestriction::Battle);
            }
        }
    }
}

pub(crate) fn end_combat(game: &mut Game, s: CombatStats) {
    current_action_log_mut(game).combat_stats = Some(s.clone());
    if game.context != crate::game::GameContext::CombatPreview {
        on_end_combat(game, s);
    }
}

pub(crate) fn on_end_combat(game: &mut Game, mut stats: CombatStats) {
    if !matches!(
        game.events.last().map(|event| &event.event_type),
        Some(PersistentEventType::CombatEnd(_))
    ) {
        stats.objectives_before_settler = !game.historical_actions
            || game
                .battle_objectives_from
                .is_some_and(|from| crate::game_api::log_length(game) >= from);
    }
    let _ = game.trigger_persistent_event(
        &[stats.attacker.player, stats.defender.player],
        |events| &mut events.combat_end,
        stats,
        PersistentEventType::CombatEnd,
    );
}

pub(crate) type GetCombatEvent<T> = fn(&mut PersistentEvents) -> &mut PersistentEvent<T>;

#[allow(clippy::too_many_arguments)]
pub(crate) fn event_with_tactics<T: Clone + PartialEq>(
    game: &mut Game,
    mut event_type: T,
    store_type: impl Fn(T) -> PersistentEventType + Clone + 'static + Sync + Send,
    round_types: &[CombatEventPhase],
    event: fn(&CombatEventPhase) -> GetCombatEvent<T>,
    get_round_type: impl Fn(&mut T) -> &mut CombatEventPhase,
    get_combat: impl Fn(&T) -> &Combat + Clone + 'static + Sync + Send,
    attacker_tactics_card: impl Fn(&T) -> Option<&u8>,
    defender_tactics_card: impl Fn(&T) -> Option<&u8>,
) -> Option<T> {
    let from = round_types
        .iter()
        .position(|t| t == get_round_type(&mut event_type))
        .expect("invalid round type");
    for t in round_types.iter().skip(from) {
        *get_round_type(&mut event_type) = t.clone();

        let store_type = store_type.clone();
        let get_combat = get_combat.clone();
        let event = event(t);
        let reveal_card = matches!(t, CombatEventPhase::RevealTacticsCard);

        event_type = (match t {
            CombatEventPhase::Default
            | CombatEventPhase::AllowTacticsCard
            | CombatEventPhase::Retreat
            | CombatEventPhase::RoundEndModifiers
            | CombatEventPhase::RoundEndFinalize
            | CombatEventPhase::RoutingCasualties
            | CombatEventPhase::RoundEndSurvivors => game.trigger_persistent_event(
                &get_combat(&event_type).players(),
                event,
                event_type,
                store_type,
            ),
            CombatEventPhase::RevealTacticsCard
            | CombatEventPhase::TacticsCard
            | CombatEventPhase::Routing => trigger_tactics_event(
                game,
                event_type,
                event,
                get_combat,
                |s| attacker_tactics_card(s),
                |s| defender_tactics_card(s),
                store_type,
                reveal_card,
            ),
            CombatEventPhase::Loyalty => {
                if let Some(player) = crate::content::civilizations::celts::loyalty_controller(
                    game,
                    get_combat(&event_type),
                ) {
                    game.trigger_persistent_event(&[player], event, event_type, store_type)
                } else {
                    Some(event_type)
                }
            }
            CombatEventPhase::Done => panic!("Invalid round type"),
        })?;
    }
    *get_round_type(&mut event_type) = CombatEventPhase::Done;
    Some(event_type)
}

pub(crate) fn trigger_tactics_event<T>(
    game: &mut Game,
    event_type: T,
    event: fn(&mut PersistentEvents) -> &mut PersistentEvent<T>,
    get_combat: impl Fn(&T) -> &Combat,
    get_attacker_tactics_card: impl Fn(&T) -> Option<&u8>,
    get_defender_tactics_card: impl Fn(&T) -> Option<&u8>,
    store_type: impl Fn(T) -> PersistentEventType,
    reveal_card: bool,
) -> Option<T>
where
    T: Clone + PartialEq,
{
    let attacker_card = |event_type: &T, game: &Game| -> Option<TacticsCard> {
        get_attacker_tactics_card(event_type).map(move |c| game.cache.get_tactics_card(*c).clone())
    };
    let defender_card = |event_type: &T, game: &Game| -> Option<TacticsCard> {
        get_defender_tactics_card(event_type).map(move |c| game.cache.get_tactics_card(*c).clone())
    };

    if get_attacker_tactics_card(&event_type).is_none()
        && get_defender_tactics_card(&event_type).is_none()
    {
        return Some(event_type);
    }

    let combat = get_combat(&event_type);

    add_tactics_listener(
        game,
        reveal_card,
        attacker_card(&event_type, game),
        combat,
        CombatRole::Attacker,
    );
    add_tactics_listener(
        game,
        reveal_card,
        defender_card(&event_type, game),
        combat,
        CombatRole::Defender,
    );

    let players = &combat.players();
    let result = game.trigger_persistent_event(players, event, event_type.clone(), store_type);

    if let Some(card) = attacker_card(&event_type, game) {
        let card = card.clone();
        for p in players {
            card.listeners.deinit(game, *p);
        }
    }
    if let Some(card) = defender_card(&event_type, game) {
        let card = card.clone();
        for p in players {
            card.listeners.deinit(game, *p);
        }
    }

    result
}

fn add_tactics_listener(
    game: &mut Game,
    reveal_card: bool,
    card: Option<TacticsCard>,
    combat: &Combat,
    role: CombatRole,
) {
    let players = &combat.players();

    if let Some(card) = card {
        for p in players {
            match role {
                // Keep attacker card requests before defender card requests, but
                // below reveal abilities (see the reserved tactics bands).
                CombatRole::Attacker => card.listeners.init_with_prio_delta(
                    game,
                    *p,
                    crate::tactics_card::TACTICS_PRIORITY_BAND,
                ),
                CombatRole::Defender => card.listeners.init(game, *p),
            }
        }
        if reveal_card {
            game.log(
                combat.player(role),
                &EventOrigin::Advance(Advance::Tactics),
                &format!("Reveal Tactics Card {}", card.name),
            );
        }
    }
}

pub(crate) fn choose_fighter_casualties() -> Ability {
    Ability::builder("Choose Casualties", "Choose which carried units to remove.")
        .add_simple_persistent_event_listener(
            |event| &mut event.combat_round_end,
            9,
            |game, player, r| {
                if r.combat.finalized_round_end && r.role(player.index).is_attacker() {
                    // Publish both ordinary totals before either casualty prompt.
                    // Routing publishes only changed totals, without duplicating
                    // the other side's unchanged report.
                    let routing = r.phase == CombatEventPhase::RoutingCasualties;
                    if !routing || r.attacker.extra_hits > 0 {
                        r.attacker.report(game, r.combat.attacker());
                    }
                    if !routing || r.defender.extra_hits > 0 {
                        r.defender.report(game, r.combat.defender());
                    }
                }
            },
        )
        .add_units_request(
            |event| &mut event.combat_round_end,
            1,
            move |game, player, r| {
                let mut choices = r.combat.fighting_units(game, player.index).clone();
                choices.sort_by_key(|id| !game.player(player.index).get_unit(*id).pirate);

                let role = r.role(player.index);
                let role_str = if role.is_attacker() {
                    "attacking"
                } else {
                    "defending"
                };
                // Preserve legacy reporting order for old saved battles. New
                // battles published both totals before either casualty prompt.
                if !r.combat.finalized_round_end {
                    if role.is_attacker() {
                        r.defender.report(game, r.combat.defender());
                    } else {
                        r.attacker.report(game, r.combat.attacker());
                    }
                }
                let casualties = if r.phase == CombatEventPhase::RoutingCasualties {
                    if role.is_attacker() {
                        r.defender.extra_hits
                    } else {
                        r.attacker.extra_hits
                    }
                } else {
                    r.losses(role)
                };
                if casualties == 0 {
                    return None;
                }
                let p = game.player(player.index);
                if casualties == choices.len() as u8 {
                    player.log(game, &format!("Remove all {role_str} units",));
                    let player1 = player.index;
                    let c = &mut r.combat;
                    kill_combat_units(game, c, player1, &choices);
                    return None;
                }

                let first_type = p.get_unit(*choices.first().expect("no units")).unit_type;
                if choices
                    .iter()
                    .all(|u| p.get_unit(*u).unit_type == first_type)
                    || !p.is_human()
                {
                    player.log(
                        game,
                        &format!("Remove {casualties} of their {role_str} units",),
                    );
                    let player1 = player.index;
                    let killed_unit_ids = &choices[..casualties as usize];
                    let c = &mut r.combat;
                    kill_combat_units(game, c, player1, killed_unit_ids);
                    return None;
                }

                player.log(
                    game,
                    &format!("Remove {casualties} of their {role_str} units",),
                );
                Some(UnitsRequest::new(
                    player.index,
                    choices,
                    casualties..=casualties,
                    &format!("Remove {casualties} {role_str} units"),
                ))
            },
            move |game, s, e| {
                let player = s.player_index;
                let killed_unit_ids = &s.choice;
                let c = &mut e.combat;
                kill_combat_units(game, c, player, killed_unit_ids);
            },
        )
        .build()
}

pub(crate) fn offer_retreat() -> Ability {
    Ability::builder("Retreat", "Do you want to retreat?")
        // Accept an already saved retreat response from the old round-end phase,
        // but never create new prompts before the defender's casualties.
        .add_bool_request(
            |event| &mut event.combat_round_end,
            0,
            |_, _, _| None,
            resolve_retreat,
        )
        .add_bool_request(
            |event| &mut event.combat_retreat,
            0,
            |game, p, r| {
                let player = p.index;
                let c = &r.combat;
                if c.attacker() == player && !r.retreat_decided && r.can_retreat() {
                    let name = game.player_name(player);
                    p.log(game, &format!("{name} can retreat",));
                    Some("Do you want to retreat?".to_string())
                } else {
                    None
                }
            },
            resolve_retreat,
        )
        .build()
}

fn resolve_retreat(game: &mut Game, s: &SelectedWithoutChoices<bool>, e: &mut CombatRoundEnd) {
    e.retreat_decided = true;
    if s.choice {
        s.log(game, "Retreat");
        e.combat.retreat = CombatRetreatState::EndAfterCurrentRound;
    } else {
        s.log(game, "Do not retreat");
    }
}

// After every combat-end reward/check, but before replacement Settler placement.
pub(crate) const BATTLE_OBJECTIVES_PRIORITY: i32 = -9999;

pub(crate) fn place_settler() -> Ability {
    Ability::builder(
        "Place Settler",
        "After losing a city, place a settler in another city.",
    )
    .add_position_request(
        |event| &mut event.combat_end,
        102,
        |game, p, stats| {
            if stats.objectives_before_settler {
                None
            } else {
                replacement_settler_request(game, p.index, stats)
            }
        },
        |game, s, _| gain_unit(game, &s.player(), s.choice[0], UnitType::Settler),
    )
    .add_simple_persistent_event_listener(
        |event| &mut event.combat_end,
        BATTLE_OBJECTIVES_PRIORITY,
        |game, p, stats| {
            if stats.objectives_before_settler
                && replacement_settler_request(game, p.index, stats).is_some()
            {
                // Only the losing defender can reach this checkpoint. The
                // attacker's listeners and all the defender's rewards/checks
                // have finished, so offer both sides exactly as at completion.
                crate::objective_card::present_instant_objective_cards(
                    game,
                    stats.result.as_ref().map(|_| stats.attacker.player),
                );
            }
        },
    )
    .add_position_request(
        |event| &mut event.combat_end,
        BATTLE_OBJECTIVES_PRIORITY - 1,
        |game, p, stats| {
            if stats.objectives_before_settler {
                replacement_settler_request(game, p.index, stats)
            } else {
                None
            }
        },
        |game, s, _| gain_unit(game, &s.player(), s.choice[0], UnitType::Settler),
    )
    .build()
}

fn replacement_settler_request(
    game: &Game,
    player: usize,
    stats: &CombatStats,
) -> Option<PositionRequest> {
    let p = game.player(player);
    (stats.is_defender(player)
        && stats.is_loser(player)
        && stats.battleground.is_city()
        && !p.cities.is_empty()
        && p.available_units().settlers > 0
        && p.is_human())
    .then(|| {
        PositionRequest::new(
            p.cities.iter().map(|city| city.position).collect(),
            1..=1,
            "Select a city to place the free Settler Unit",
        )
    })
}

pub(crate) fn kill_combat_units(
    game: &mut Game,
    c: &mut Combat,
    player: usize,
    killed_unit_ids: &[u32],
) {
    kill_units_with_stats(&mut c.stats, game, player, killed_unit_ids);
    for unit in killed_unit_ids {
        if player == c.attacker() {
            c.attackers.retain(|id| id != unit);
        }
    }
}

pub(crate) fn kill_units_with_stats(
    stats: &mut CombatStats,
    game: &mut Game,
    player: usize,
    killed_unit_ids: &[u32],
) {
    if killed_unit_ids.is_empty() {
        return;
    }

    let p = game.player(player);
    stats.player_mut(stats.role(player)).add_losses(
        &killed_unit_ids
            .iter()
            .map(|id| p.get_unit(*id).unit_type)
            .collect_vec(),
    );
    // A ship's destruction can immediately and automatically remove its last
    // passengers inside the nested UnitsKilled event. That listener updates the
    // stored CombatRoundEnd, but the currently executing round owns a separate
    // local stats value which will overwrite the stored copy. Count only the
    // passengers actually removed *synchronously* here; a pending explicit
    // passenger choice updates the saved round when its response is applied.
    let carried = if stats.battleground.is_land() || !crate::log::uses_brutus_rules(game) {
        vec![]
    } else {
        let position = game.player(player).get_unit(killed_unit_ids[0]).position;
        game.player(player)
            .get_units(position)
            .iter()
            .filter(|unit| unit.carrier_id.is_some())
            .map(|unit| (unit.id, unit.unit_type))
            .collect_vec()
    };
    kill_units(
        game,
        killed_unit_ids,
        player,
        Some(stats.opponent(player).player),
        &combat_event_origin(),
    );
    let lost = carried
        .into_iter()
        .filter(|(id, _)| game.player(player).try_get_unit(*id).is_none())
        .map(|(_, unit_type)| unit_type)
        .collect_vec();
    stats.player_mut(stats.role(player)).add_losses(&lost);
}
