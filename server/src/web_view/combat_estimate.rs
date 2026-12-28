//! Run the real combat rules on disposable copies, with a separate random stream.
//! Unknown mandatory choices fail closed rather than producing misleading odds.
use crate::action::{Action, execute_without_undo};
use crate::combat_listeners::CombatResult;
use crate::content::persistent_events::{
    EventResponse, PersistentEventRequest as Request, PersistentEventType,
};
use crate::game::{Game, GameContext};
use crate::log::current_turn_log;
use crate::movement::MovementAction;
use crate::resource_pile::ResourcePile;
use crate::unit::UnitType;
use crate::utils::Rng;
use serde_json::{Value, json};

#[cfg(test)]
thread_local! {
    pub(crate) static SAMPLE_OBSERVER: std::cell::RefCell<Option<Box<dyn FnMut(&Game)>>> =
        const { std::cell::RefCell::new(None) };
}

/// Compact Monte Carlo combat summary used by the heuristic bot (`moveAI`)
/// to evaluate attack risk, dice advantage, expected casualties, and Leader loss risk.
#[derive(Clone, Copy, Debug)]
pub(crate) struct AttackOdds {
    pub win_prob: f64,
    pub draw_prob: f64,
    pub loss_prob: f64,
    pub expected_own_losses: f64,
    pub expected_enemy_losses: f64,
    pub leader_loss_prob: f64,
}

/// Run `samples` fast deterministic combat rollouts on a secret-stripped copy.
/// Returns `None` if the battle requires an unsupported mandatory choice.
pub(crate) fn quick_attack_odds(
    game: &Game,
    seat: usize,
    action: &Action,
    samples: u64,
) -> Option<AttackOdds> {
    let count = samples.clamp(1, 32);
    let mut visible = crate::game_api::strip_secret(game.clone(), Some(seat));
    visible.board_history = Default::default();
    if let Some(exact) = super::combat_estimate_exact::try_exact_for_move_or_continue(
        &visible, seat, action, 0, true,
    ) {
        return Some(exact.odds);
    }
    let had_leader = visible.player(seat).units.iter().any(|u| u.is_leader());

    let mut wins = 0u64;
    let mut draws = 0u64;
    let mut losses = 0u64;
    let mut own_losses = 0u64;
    let mut enemy_losses = 0u64;
    let mut leader_losses = 0u64;

    for sample in 0..count {
        let mut sim = visible.clone();
        sim.context = GameContext::CombatPreview;
        sim.rng = Rng::from_seed(0x636c6173685f6f646473_u128.wrapping_mul(u128::from(sample) + 1));
        for _ in 0..8 {
            sim.rng.next_seed();
        }
        sim.dice_roll_outcomes.clear();
        sim.dice_roll_log.clear();
        for player in &mut sim.players {
            player.action_cards.retain(|id| *id != 0);
        }
        let start = sim.log_index;
        execute_without_undo(&mut sim, action.clone(), seat).ok()?;
        let mut result = None;
        for _ in 0..128 {
            if let Some(stats) = current_turn_log(&sim)
                .actions
                .iter()
                .skip(start)
                .find_map(|a| a.combat_stats.as_ref())
            {
                result = Some(stats.clone());
                break;
            }
            let event = sim.events.last()?;
            if matches!(event.event_type, PersistentEventType::CombatEnd(_)) {
                return None;
            }
            let who = sim.active_player();
            let handler = event.player.handler.as_ref()?;
            let name = handler.origin.name(&sim);
            let response = match &handler.request {
                Request::Payment(fields) => {
                    let mut available = sim.player(who).resources.clone();
                    let mut payments = vec![];
                    for field in fields {
                        let use_it = !field.optional || name == "Steel Weapons";
                        let payment = if use_it {
                            field
                                .cost
                                .first_valid_payment(&available)
                                .unwrap_or_else(ResourcePile::empty)
                        } else {
                            ResourcePile::empty()
                        };
                        available -= payment.clone();
                        payments.push(payment);
                    }
                    EventResponse::Payment(payments)
                }
                Request::ResourceReward(r) if name == "Pirate ship destroyed" => {
                    EventResponse::ResourceReward(r.reward.payment_options.default_payment())
                }
                Request::SelectHandCards(r) if *r.needed.start() == 0 => {
                    EventResponse::SelectHandCards(vec![])
                }
                Request::BoolRequest(_) => EventResponse::Bool(false),
                Request::SelectUnits(r)
                    if name == "Choose Casualties"
                        || name == "Choose Casualties (carried units)" =>
                {
                    let mut units = r.request.choices.clone();
                    units.sort_by_key(|id| match sim.player(r.player).get_unit(*id).unit_type {
                        UnitType::Settler => 0,
                        UnitType::Infantry | UnitType::Ship => 1,
                        UnitType::Cavalry => 2,
                        UnitType::Elephant => 3,
                        UnitType::Leader(_) => 4,
                    });
                    units.truncate(*r.request.needed.start() as usize);
                    EventResponse::SelectUnits(units)
                }
                _ => return None,
            };
            execute_without_undo(&mut sim, Action::Response(response), who).ok()?;
        }
        let stats = result?;
        let own_attacks = stats.attacker.player == seat;
        match stats.result {
            Some(CombatResult::Draw) => draws += 1,
            Some(CombatResult::AttackerWins) if own_attacks => wins += 1,
            Some(CombatResult::DefenderWins | CombatResult::Retreat) if !own_attacks => wins += 1,
            Some(_) => losses += 1,
            None => return None,
        }
        let enemy = if own_attacks {
            stats.defender.player
        } else {
            stats.attacker.player
        };
        let removed = |player: usize| -> u64 {
            visible
                .player(player)
                .units
                .iter()
                .filter(|unit| !sim.player(player).units.iter().any(|u| u.id == unit.id))
                .count() as u64
        };
        own_losses += removed(seat);
        enemy_losses += removed(enemy);
        if had_leader && !sim.player(seat).units.iter().any(|u| u.is_leader()) {
            leader_losses += 1;
        }
    }

    let n = count as f64;
    Some(AttackOdds {
        win_prob: (wins as f64) / n,
        draw_prob: (draws as f64) / n,
        loss_prob: (losses as f64) / n,
        expected_own_losses: (own_losses as f64) / n,
        expected_enemy_losses: (enemy_losses as f64) / n,
        leader_loss_prob: (leader_losses as f64) / n,
    })
}

pub(super) fn estimate(game: &Game, seat: usize, input: &Value) -> Result<Value, String> {
    let mut visible = crate::game_api::strip_secret(game.clone(), Some(seat));
    // Replay frames have no rules effect and can dominate late-game copy costs.
    visible.board_history = Default::default();
    let game = &visible;
    let action: Action =
        serde_json::from_value(input["action"].clone()).map_err(|e| e.to_string())?;
    if seat != game.active_player() {
        return Err("Not your decision".into());
    }
    match &action {
        Action::Movement(MovementAction::Move(m)) => {
            let legal = super::actions::movement(
                game,
                seat,
                m.units.clone(),
                m.transport_units.as_deref(),
            )?;
            if !legal["destinations"].as_array().is_some_and(|ds| {
                ds.iter()
                    .any(|d| d["attack"] == true && d["action"] == input["action"])
            }) {
                return Err("Choose a legal attack".into());
            }
        }
        Action::Response(EventResponse::Bool(false))
            if game.events.last().is_some_and(|e| {
                matches!(e.event_type, PersistentEventType::CombatRoundEnd(_))
                    && matches!(&e.player.handler, Some(h)
                        if matches!(&h.origin, crate::events::EventOrigin::Ability(name) if name == "Retreat")
                        && matches!(h.request, Request::BoolRequest(_)))
            }) =>
        {
            // From the retreat prompt, estimate the outcome of continuing the
            // *remaining* battle, not the already-resolved first round.
        }
        Action::Response(_)
            if game.events.iter().any(|e| {
                matches!(
                    e.event_type,
                    PersistentEventType::CombatStart(_) | PersistentEventType::CombatRoundStart(_)
                )
            }) =>
        {
            ()
        }
        _ => return Err("Choose an attack or combat option".into()),
    }
    let count = input["samples"].as_u64().unwrap_or(32).clamp(1, 64);
    let offset = input["offset"].as_u64().unwrap_or(0).min(100_000);
    let siege = input["siege"].as_u64().unwrap_or(0).min(3);
    let steel = input["steel"].as_bool().unwrap_or(true);

    #[cfg(test)]
    let has_observer = SAMPLE_OBSERVER.with(|o| o.borrow().is_some());
    #[cfg(not(test))]
    let has_observer = false;

    if !has_observer
        && let Some(exact) = super::combat_estimate_exact::try_exact_for_move_or_continue(
            game, seat, &action, siege, steel,
        )
    {
        let [w, d, l] = rounded_counts(
            [
                exact.odds.win_prob,
                exact.odds.draw_prob,
                exact.odds.loss_prob,
            ],
            count,
        );
        // Use `+ 0.5` + `floor()` (WASM `f64.floor` opcode) instead of `f64::round()`,
        // which emits an `extern "C" round` symbol that collides with `wasm_bindgen` `pub fn round`.
        let own_losses = (exact.odds.expected_own_losses * (count as f64) + 0.5).floor() as u64;
        let enemy_losses = (exact.odds.expected_enemy_losses * (count as f64) + 0.5).floor() as u64;
        return Ok(json!({
            "exact": true,
            "samples": count,
            "wins": w,
            "draws": d,
            "losses": l,
            "ownLosses": own_losses,
            "enemyLosses": enemy_losses,
            "winProb": exact.odds.win_prob,
            "drawProb": exact.odds.draw_prob,
            "lossProb": exact.odds.loss_prob,
            "ownLossAvg": exact.odds.expected_own_losses,
            "enemyLossAvg": exact.odds.expected_enemy_losses,
            "cost": exact.cost,
        }));
    }

    let mut wins = 0;
    let mut draws = 0;
    let mut losses = 0;
    let mut own_losses = 0;
    let mut enemy_losses = 0;
    let mut cost = ResourcePile::empty();
    for sample in offset..offset + count {
        let mut sim = game.clone();
        sim.context = GameContext::CombatPreview;
        // Never use the live seed, queued test dice, or future dice log.
        sim.rng = Rng::from_seed(0x636c6173685f6f646473_u128.wrapping_mul(u128::from(sample) + 1));
        for _ in 0..8 {
            sim.rng.next_seed();
        }
        sim.dice_roll_outcomes.clear();
        sim.dice_roll_log.clear();
        // Hidden hand slots are sentinel IDs, not playable cards. Never inspect them.
        for player in &mut sim.players {
            player.action_cards.retain(|id| *id != 0);
        }
        for event in &mut sim.events {
            if let PersistentEventType::CombatRoundStart(round) = &mut event.event_type {
                if round.attacker_strength.tactics_card == Some(0) {
                    round.attacker_strength.tactics_card = None;
                }
                if round.defender_strength.tactics_card == Some(0) {
                    round.defender_strength.tactics_card = None;
                }
            }
        }
        // Removing hidden tactics can invalidate a card that requires an enemy
        // commitment (Scouts). Fail closed rather than executing an invalid
        // response or substituting a guessed hidden card in the simulation.
        if let Action::Response(EventResponse::SelectHandCards(cards)) = &action
            && let Some(event) = sim.events.last()
            && let PersistentEventType::CombatRoundStart(round) = &event.event_type
        {
            let combat_player = if round.combat.players().contains(&seat) {
                seat
            } else {
                round
                    .combat
                    .players()
                    .into_iter()
                    .find(|player| sim.player(*player).civilization.is_barbarian())
                    .ok_or("Unsupported combat choice")?
            };
            for card in cards {
                if let crate::card::HandCard::ActionCard(id) = card {
                    let card = sim.cache.get_action_card(*id);
                    if !crate::tactics_card::can_play_tactics_card(&sim, combat_player, card, round)
                    {
                        return Err(format!(
                            "Estimate unavailable for {}",
                            card.tactics_card
                                .as_ref()
                                .map_or(card.civil_card.name.as_str(), |tactics| tactics
                                    .name
                                    .as_str())
                        ));
                    }
                }
            }
        }
        let start = sim.log_index;
        execute_without_undo(&mut sim, action.clone(), seat)?;
        let mut result = None;
        let mut paid = ResourcePile::empty();
        let mut used_siege = 0;
        for _ in 0..256 {
            if let Some(stats) = current_turn_log(&sim)
                .actions
                .iter()
                .skip(start)
                .find_map(|a| a.combat_stats.as_ref())
            {
                result = Some(stats.clone());
                break;
            }
            let event = sim.events.last().ok_or("Battle did not finish")?;
            if matches!(event.event_type, PersistentEventType::CombatEnd(_)) {
                return Err("Battle already ended".into());
            }
            let who = sim.active_player();
            let handler = event
                .player
                .handler
                .as_ref()
                .ok_or("Unsupported combat choice")?;
            let name = handler.origin.name(&sim);
            let response = match &handler.request {
                Request::Payment(fields) => {
                    let mut available = sim.player(who).resources.clone();
                    let mut payments = vec![];
                    for (i, field) in fields.iter().enumerate() {
                        let use_it = !field.optional
                            || (name == "Steel Weapons" && (who != seat || steel))
                            || (name == "Siegecraft" && who == seat && siege & (1 << i) != 0);
                        let payment = if use_it {
                            match field.cost.first_valid_payment(&available) {
                                Some(p) => p,
                                None if name == "Siegecraft" && who == seat => {
                                    return Err("Cannot afford this Siegecraft combination".into());
                                }
                                None if field.optional => ResourcePile::empty(),
                                None => return Err("Cannot pay combat cost".into()),
                            }
                        } else {
                            ResourcePile::empty()
                        };
                        if name == "Siegecraft" && who == seat && !payment.is_empty() {
                            used_siege |= 1 << i;
                        }
                        available -= payment.clone();
                        if who == seat && (name == "Steel Weapons" || name == "Siegecraft") {
                            paid += payment.clone();
                        }
                        payments.push(payment);
                    }
                    EventResponse::Payment(payments)
                }
                Request::ResourceReward(r) if name == "Pirate ship destroyed" => {
                    // This round reward is fixed gold, including an empty reward
                    // when no pirate was hit. Resolve it before the next round.
                    EventResponse::ResourceReward(r.reward.payment_options.default_payment())
                }
                Request::SelectHandCards(r) if *r.needed.start() == 0 => {
                    EventResponse::SelectHandCards(vec![])
                }
                Request::BoolRequest(_) => EventResponse::Bool(false),
                Request::SelectUnits(r)
                    if name == "Choose Casualties"
                        || name == "Choose Casualties (carried units)" =>
                {
                    let mut units = r.request.choices.clone();
                    // Preserve leaders and expensive units. This is a policy, not optimal play.
                    units.sort_by_key(|id| match sim.player(r.player).get_unit(*id).unit_type {
                        UnitType::Settler => 0,
                        UnitType::Infantry | UnitType::Ship => 1,
                        UnitType::Cavalry => 2,
                        UnitType::Elephant => 3,
                        UnitType::Leader(_) => 4,
                    });
                    units.truncate(*r.request.needed.start() as usize);
                    EventResponse::SelectUnits(units)
                }
                _ => return Err(format!("Estimate unavailable for {name}")),
            };
            execute_without_undo(&mut sim, Action::Response(response), who)?;
        }
        let stats = result.ok_or("Combat simulation limit reached")?;
        if used_siege != siege {
            return Err("Cannot afford this Siegecraft combination".into());
        }
        let own_attacks = stats.attacker.player == seat;
        match stats.result {
            Some(CombatResult::Draw) => draws += 1,
            Some(CombatResult::AttackerWins) if own_attacks => wins += 1,
            Some(CombatResult::DefenderWins | CombatResult::Retreat) if !own_attacks => wins += 1,
            Some(_) => losses += 1,
            None => return Err("Battle did not finish".into()),
        }
        // Stats omit some automatic passenger losses when the last ship sinks.
        // Count actual removed unit IDs instead, starting at this decision.
        let enemy = if own_attacks {
            stats.defender.player
        } else {
            stats.attacker.player
        };
        let removed = |player: usize| -> u64 {
            game.player(player)
                .units
                .iter()
                .filter(|unit| {
                    !sim.player(player)
                        .units
                        .iter()
                        .any(|remaining| remaining.id == unit.id)
                })
                .count() as u64
        };
        own_losses += removed(seat);
        enemy_losses += removed(enemy);
        cost = paid;
        #[cfg(test)]
        SAMPLE_OBSERVER.with(|observer| {
            if let Some(observer) = observer.borrow_mut().as_mut() {
                observer(&sim);
            }
        });
    }
    Ok(
        json!({"samples":count,"wins":wins,"draws":draws,"losses":losses,"ownLosses":own_losses,"enemyLosses":enemy_losses,"cost":cost}),
    )
}

/// Largest-remainder rounding so integer `wins + draws + losses == count` exactly.
fn rounded_counts(probs: [f64; 3], count: u64) -> [u64; 3] {
    let scaled = probs.map(|p| (p.clamp(0.0, 1.0)) * (count as f64));
    let mut floors = scaled.map(|v| v.floor() as u64);
    let mut order = [0usize, 1, 2];
    order.sort_by(|&a, &b| {
        (scaled[b] - floors[b] as f64).total_cmp(&(scaled[a] - floors[a] as f64))
    });
    let rem = count.saturating_sub(floors[0] + floors[1] + floors[2]);
    for i in 0..(rem as usize).min(3) {
        floors[order[i]] += 1;
    }
    floors
}
