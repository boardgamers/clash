//! Public combat context: deterministic pre-roll bonuses and current round
//! totals, never simulated outcomes. Preview listeners are shared with combat
//! resolution; no payment or tactics is executed.
use crate::advance::Advance;
use crate::combat::{Combat, CombatModifier};
use crate::combat_listeners::CombatStrength;
use crate::combat_roll::CombatHits;
use crate::content::persistent_events::PersistentEventType;
use crate::game::Game;
use serde_json::{Value, json};

/// Current committed round state, including modifiers already resolved, but
/// never a prediction of the pending response. Do not reconstruct this from
/// CombatRoll/CombatHitReport history: those reports may precede other reactions.
/// Selecting a tactics card has no roll yet and must not expose hidden strength.
pub(super) fn round_status(game: &Game) -> Value {
    game.events
        .iter()
        .rev()
        .find_map(|event| match &event.event_type {
            PersistentEventType::CombatRoundEnd(round) => {
                let side =
                    |hits: &CombatHits| json!({"value": hits.combat_value, "hits": hits.hits()});
                Some(json!({"round": round.combat.stats.round,
                    "attacker": side(&round.attacker), "defender": side(&round.defender)}))
            }
            // Stop at the current combat boundary rather than returning an old
            // round under another combat. Unrelated nested ability events may
            // sit above the active round and must not hide its public numbers.
            PersistentEventType::CombatStart(_)
            | PersistentEventType::CombatRoundStart(_)
            | PersistentEventType::CombatEnd(_) => Some(Value::Null),
            _ => None,
        })
        .unwrap_or(Value::Null)
}

fn strength(game: &Game, combat: &Combat, player: usize) -> CombatStrength {
    let mut result = CombatStrength::new();
    // Exclude tactics-dependent bonuses (e.g. Prepared) rather than assuming
    // that an unchosen or hidden card means no card will be played.
    result.tactics_card = Some(0);
    game.player(player)
        .trigger_event(|e| &e.combat_strength_preview, &mut result, combat, game);
    game.player(combat.opponent(player)).trigger_event(
        |e| &e.combat_opponent_strength_preview,
        &mut result,
        combat,
        game,
    );
    result
}

pub(super) fn describe(game: &Game) -> Value {
    let combat = game
        .events
        .iter()
        .rev()
        .find_map(|event| match &event.event_type {
            PersistentEventType::CombatEnd(_) | PersistentEventType::CombatRoundEnd(_) => {
                Some(None)
            }
            PersistentEventType::CombatStart(c) => Some(Some(c)),
            PersistentEventType::CombatRoundStart(r) => Some(Some(&r.combat)),
            _ => None,
        })
        .flatten();
    let Some(c) = combat else {
        return Value::Null;
    };
    let side = |player, modifier| {
        let mut s = strength(game, c, player);
        let mut inactive = Vec::new();
        if c.is_land_battle(game)
            && game.player(player).can_use_advance(Advance::SteelWeapons)
            && !c.modifiers.contains(&modifier)
        {
            let mut activated = c.clone();
            activated.modifiers.push(modifier);
            let bonus =
                strength(game, &activated, player).extra_combat_value - s.extra_combat_value;
            let pending = game.events.iter().any(|event| match &event.event_type {
                PersistentEventType::CombatStart(_) => !event.players_used.contains(&player),
                PersistentEventType::CombatRoundStart(round) => {
                    use crate::combat_listeners::PreparationStep;
                    if player == c.attacker() {
                        round.preparation == Some(PreparationStep::AttackerAbilities)
                    } else {
                        round.preparation.is_some()
                            && round.preparation != Some(PreparationStep::DefenderTactics)
                    }
                }
                _ => false,
            });
            inactive.push(if pending {
                format!("Steel Weapons pending: +{bonus} value if activated")
            } else {
                format!("Steel Weapons not activated: +{bonus} value if activated")
            });
        }
        if crate::content::civilizations::persia::caps_opponent_bonus(game, c, player) {
            s.extra_combat_value = s.extra_combat_value.min(2);
            s.roll_log
                .push("Round 1: total bonus capped at +2, including dice-symbol bonuses".into());
        }
        json!({"dice": c.fighting_units(game, player).len() + usize::from(s.extra_dies),
            "extraDice":s.extra_dies,"valueBonus":s.extra_combat_value,
            "hitCancels":s.hit_cancels,"effects":s.roll_log,"inactive":inactive})
    };
    json!({"round":c.stats.round,
        "attacker":side(c.attacker(), CombatModifier::SteelWeaponsAttacker),
        "defender":side(c.defender(), CombatModifier::SteelWeaponsDefender)})
}
