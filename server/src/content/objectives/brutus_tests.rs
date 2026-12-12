use crate::action::Action;
use crate::combat_listeners::{CombatResult, on_end_combat};
use crate::combat_stats::{Battleground, CombatPlayerStats, CombatStats};
use crate::content::persistent_events::PersistentEventType;
use crate::game::{Game, GameContext};
use crate::game_data::GameData;
use crate::log::{ActionLogAction, current_turn_log_mut};
use crate::position::Position;
use crate::unit::{UnitType, Units};

fn offered(stats: CombatStats, claimant: usize, historical_boundary: Option<usize>) -> bool {
    let mut value: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/test_games/combat/ship_combat.json"
    ))
    .unwrap();
    for player in 0..2 {
        value["players"][player]["objective_cards"] = serde_json::json!([35]);
    }
    let data: GameData = serde_json::from_value(value).unwrap();
    let cache = crate::cache::Cache::new(&data.options);
    let mut game = Game::from_data(data, cache, GameContext::Play);
    if let Some(boundary) = historical_boundary {
        game.historical_actions = true;
        game.brutus_rules_from = (boundary != usize::MAX).then_some(boundary);
    }
    current_turn_log_mut(&mut game)
        .actions
        .push(ActionLogAction::new(Action::StartTurn, 0, None, 0));
    game.log_index = 1;
    on_end_combat(&mut game, stats);
    game.events.iter().any(|e| {
        matches!(&e.event_type,
        PersistentEventType::SelectObjectives(info)
        if info.shown_objective.as_deref() == Some("Brutus") && e.player.index == claimant)
    })
}

fn stats(sea: bool, result: CombatResult, opponent_losses: &[UnitType]) -> CombatStats {
    let mut s = CombatStats::new(
        if sea {
            Battleground::Sea
        } else {
            Battleground::Land
        },
        false,
        CombatPlayerStats::new(0, Units::empty(), Position::from_offset("C3")),
        CombatPlayerStats::new(1, Units::empty(), Position::from_offset("D2")),
        Some(result),
        None,
    );
    s.defender.add_losses(opponent_losses);
    s
}

#[test]
fn king_slayer_requires_victory_and_the_correct_fighter_type() {
    let leader = UnitType::Leader(crate::leader::Leader::Hanno);
    for sea in [false, true] {
        let qualifies = if sea {
            vec![leader, UnitType::Ship, UnitType::Ship]
        } else {
            vec![leader, UnitType::Elephant, UnitType::Infantry]
        };
        assert!(offered(
            stats(sea, CombatResult::AttackerWins, &qualifies),
            0,
            None
        ));
        assert!(!offered(
            stats(sea, CombatResult::DefenderWins, &qualifies),
            0,
            None
        ));
        assert!(!offered(
            stats(sea, CombatResult::Draw, &qualifies),
            0,
            None
        ));
        assert!(!offered(
            stats(sea, CombatResult::AttackerWins, &qualifies[..2]),
            0,
            None
        ));
    }
    let mixed = [leader, UnitType::Ship, UnitType::Elephant];
    assert!(!offered(
        stats(true, CombatResult::AttackerWins, &mixed),
        0,
        None
    ));
    assert!(!offered(
        stats(false, CombatResult::AttackerWins, &mixed),
        0,
        None
    ));
    // Old history keeps both its eligibility and response cursor unchanged.
    assert!(offered(
        stats(true, CombatResult::DefenderWins, &mixed),
        0,
        Some(usize::MAX)
    ));
    assert!(!offered(
        stats(true, CombatResult::DefenderWins, &mixed),
        0,
        Some(0)
    ));
}
