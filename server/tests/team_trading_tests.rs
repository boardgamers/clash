//! Teammate trades exercise the live engine, filtered views, save/load and seed replay.
use server::action::{Action, try_execute_action};
use server::cache::Cache;
use server::card::HandCard;
use server::game::{Game, GameContext, GameOptions, TeamMode};
use server::game_api;
use server::playing_actions::PlayingAction;
use server::replay::{ReplayGameData, replay};
use server::resource_pile::ResourcePile as R;
use server::team_trading::{TradeAction as T, TradeMode, TradeSide};
use server::web_view;
use server::wonder::Wonder;

fn game(mode: TeamMode) -> Game {
    game_api::init(
        4,
        "trading-integration".into(),
        GameOptions {
            teams: mode,
            ..GameOptions::default()
        },
    )
}
fn side(resources: R, cards: Vec<HandCard>) -> TradeSide {
    TradeSide { resources, cards }
}
fn exchanged(mut held: R, outgoing: R, incoming: R) -> R {
    held -= outgoing;
    held += incoming;
    held
}
fn resources(give: R, take: R, mode: TradeMode) -> T {
    T::Post {
        to: 1,
        give: side(give, vec![]),
        take: side(take, vec![]),
        mode,
    }
}
fn play(g: Game, actor: usize, action: T) -> Game {
    try_execute_action(g, Action::Trade(action), actor).expect("valid team trade")
}
fn reject(g: &Game, actor: usize, action: T) {
    let before = serde_json::to_value(g.cloned_data()).unwrap();
    let err = try_execute_action(g.clone(), Action::Trade(action), actor).err();
    assert!(err.is_some(), "illegal trade accepted for actor {actor}");
    assert_eq!(
        before,
        serde_json::to_value(g.cloned_data()).unwrap(),
        "rejection mutated source"
    );
}
fn stocked() -> Game {
    let mut g = game(TeamMode::Opposite);
    g.current_player_index = 0;
    for i in [0, 1] {
        g.players[i].resources = R::new(4, 4, 4, 4, 4, 4, 4);
        g.players[i].resource_limit = R::new(20, 20, 20, 20, 20, 20, 20);
    }
    g
}
fn cards(g: &mut Game) -> (Vec<HandCard>, Vec<HandCard>) {
    let actions: Vec<_> = g
        .cache
        .get_action_cards()
        .iter()
        .filter(|c| !c.public && c.id < 100)
        .take(4)
        .map(|c| c.id)
        .collect();
    let objectives: Vec<_> = g
        .cache
        .get_objective_cards()
        .iter()
        .take(4)
        .map(|c| c.id)
        .collect();
    let wonders: Vec<_> = g
        .cache
        .get_wonders()
        .iter()
        .take(4)
        .map(|w| w.wonder)
        .collect();
    assert_eq!((actions.len(), objectives.len(), wonders.len()), (4, 4, 4));
    g.players[0].action_cards = vec![actions[0], actions[1]];
    g.players[1].action_cards = vec![actions[2], actions[3]];
    g.players[0].objective_cards = vec![objectives[0], objectives[1]];
    g.players[1].objective_cards = vec![objectives[2], objectives[3]];
    g.players[0].wonder_cards = vec![wonders[0], wonders[1]];
    g.players[1].wonder_cards = vec![wonders[2], wonders[3]];
    (
        vec![
            HandCard::ActionCard(actions[0]),
            HandCard::ObjectiveCard(objectives[0]),
            HandCard::Wonder(wonders[0]),
        ],
        vec![
            HandCard::ActionCard(actions[2]),
            HandCard::ObjectiveCard(objectives[2]),
            HandCard::Wonder(wonders[2]),
        ],
    )
}
fn offer_id(g: &Game) -> u64 {
    g.trade_offers.last().unwrap().id
}
fn end(g: Game) -> Game {
    let seat = g.active_player();
    try_execute_action(g, Action::Playing(PlayingAction::EndTurn), seat).unwrap()
}

#[test]
fn ask_now_accepts_atomic_multicategory_exchange_and_restores_turn() {
    let mut g = stocked();
    let (a, b) = cards(&mut g);
    // Synthetic objective hands need their matching runtime listeners initialized.
    g = Game::from_data(g.cloned_data(), Cache::new(&g.options), GameContext::Play);
    let give = side(R::food(1) + R::ore(1) + R::mood_tokens(1), a.clone());
    let take = side(R::wood(1) + R::gold(1) + R::culture_tokens(1), b.clone());
    let before = g.clone();
    let posted = play(
        g,
        0,
        T::Post {
            to: 1,
            give: give.clone(),
            take: take.clone(),
            mode: TradeMode::AskNow,
        },
    );
    let id = offer_id(&posted);
    assert_eq!(posted.current_player_index, 0);
    assert_eq!(
        posted.active_player(),
        0,
        "turn owner stays put while the trade prompt waits"
    );
    assert_eq!(
        posted.active_players(),
        vec![0, 1],
        "ask-now keeps both proposer and recipient active so proposer's clock never pauses"
    );
    assert!(
        posted.early_choice_update,
        "ask-now post uses the live-update path"
    );
    assert_eq!(
        web_view::view(&posted, Some(1))["activePlayers"],
        serde_json::json!([0, 1]),
        "ask-now view keeps both proposer and recipient in activePlayers"
    );
    assert_eq!(web_view::view(&posted, Some(0))["canPlay"], false);
    assert_eq!(web_view::view(&posted, Some(1))["canPlay"], false);
    reject(
        &posted,
        0,
        resources(R::food(1), R::wood(1), TradeMode::AskNow),
    );
    assert!(
        try_execute_action(posted.clone(), Action::Playing(PlayingAction::EndTurn), 1).is_err()
    );
    let accepted = play(posted, 1, T::Respond { id, accept: true });
    assert!(accepted.trade_offers.is_empty());
    assert_eq!(accepted.active_player(), 0);
    assert_eq!(accepted.current_player_index, 0);
    assert_eq!(
        accepted.actions_left, before.actions_left,
        "trade must not consume normal actions"
    );
    assert_eq!(
        accepted.players[0].resources,
        exchanged(
            before.players[0].resources.clone(),
            give.resources.clone(),
            take.resources.clone()
        )
    );
    assert_eq!(
        accepted.players[1].resources,
        exchanged(
            before.players[1].resources.clone(),
            take.resources,
            give.resources
        )
    );
    for (out, incoming) in a.iter().zip(&b) {
        assert!(!has_card(&accepted, 0, out));
        assert!(has_card(&accepted, 1, out));
        assert!(!has_card(&accepted, 1, incoming));
        assert!(has_card(&accepted, 0, incoming));
    }
    assert!(
        try_execute_action(accepted, Action::Playing(PlayingAction::EndTurn), 0).is_ok(),
        "normal turn continues after acceptance"
    );
}
fn has_card(g: &Game, seat: usize, card: &HandCard) -> bool {
    let p = &g.players[seat];
    match card {
        HandCard::ActionCard(id) => p.action_cards.contains(id),
        HandCard::ObjectiveCard(id) => p.objective_cards.contains(id),
        HandCard::Wonder(w) => p.wonder_cards.contains(w),
    }
}

#[test]
fn ask_now_decline_or_cancel_returns_to_same_turn_without_transfer() {
    for answer in [Some(false), None] {
        let g = stocked();
        let before = (
            g.players[0].resources.clone(),
            g.players[1].resources.clone(),
            g.actions_left,
        );
        let posted = play(g, 0, resources(R::food(1), R::wood(1), TradeMode::AskNow));
        let id = offer_id(&posted);
        let after = match answer {
            Some(accept) => play(posted, 1, T::Respond { id, accept }),
            None => play(posted, 0, T::Cancel { id }),
        };
        assert!(after.trade_offers.is_empty());
        assert_eq!(after.active_player(), 0);
        assert_eq!(
            (
                after.players[0].resources.clone(),
                after.players[1].resources.clone(),
                after.actions_left
            ),
            before
        );
        reject(&after, 1, T::Respond { id, accept: true });
    }
}

#[test]
fn leave_open_offturn_post_decline_cancel_and_cross_turn_accept_preserve_clock() {
    let mut g = stocked();
    g.current_player_index = 2;
    let (round, age, actions, cursor) = (g.round, g.age, g.actions_left, g.log_index);
    let posted = play(
        g,
        0,
        resources(R::food(1), R::wood(1), TradeMode::LeaveOpen),
    );
    let id = offer_id(&posted);
    assert_eq!(
        (
            posted.current_player_index,
            posted.round,
            posted.age,
            posted.actions_left
        ),
        (2, round, age, actions)
    );
    assert_eq!(
        posted.log_index, cursor,
        "off-turn metadata must not change replay cursor"
    );
    assert_eq!(posted.active_player(), 2);
    reject(&posted, 1, T::Respond { id, accept: true }); // open trades cannot accept on opponent's turn
    let declined = play(posted.clone(), 1, T::Respond { id, accept: false });
    assert_eq!(declined.current_player_index, 2);
    assert!(declined.trade_offers.is_empty());
    let cancelled = play(posted.clone(), 0, T::Cancel { id });
    assert!(cancelled.trade_offers.is_empty());
    // Open trades can be accepted during the proposer teammate's turn too.
    let mut on_teammate_turn = posted.clone();
    on_teammate_turn.current_player_index = 0;
    let accepted_on_ally_turn = play(on_teammate_turn, 1, T::Respond { id, accept: true });
    assert_eq!(accepted_on_ally_turn.current_player_index, 0);
    assert_eq!(accepted_on_ally_turn.players[0].resources.food, 3);
    assert_eq!(accepted_on_ally_turn.players[1].resources.food, 5);
    assert!(accepted_on_ally_turn.trade_offers.is_empty());
    // And on the recipient's own turn as before.
    let mut on_turn = posted;
    on_turn.current_player_index = 1;
    let accepted = play(on_turn, 1, T::Respond { id, accept: true });
    assert_eq!(accepted.current_player_index, 1);
    assert_eq!(accepted.players[0].resources.food, 3);
    assert_eq!(accepted.players[1].resources.food, 5);
    assert!(accepted.trade_offers.is_empty());
}

#[test]
fn invalid_terms_seats_and_hidden_or_duplicate_cards_are_rejected_without_partial_transfers() {
    let mut g = stocked();
    let (a, b) = cards(&mut g);
    let good = resources(R::food(1), R::wood(1), TradeMode::LeaveOpen);
    reject(
        &g,
        0,
        T::Post {
            to: 0,
            give: side(R::food(1), vec![]),
            take: side(R::wood(1), vec![]),
            mode: TradeMode::LeaveOpen,
        },
    );
    for seat in [2, 3, 4, 5, 99] {
        reject(
            &g,
            0,
            T::Post {
                to: seat,
                give: side(R::food(1), vec![]),
                take: side(R::wood(1), vec![]),
                mode: TradeMode::LeaveOpen,
            },
        );
    }
    reject(&g, 4, good.clone());
    reject(
        &g,
        1,
        T::Post {
            to: 0,
            give: side(R::food(1), vec![]),
            take: side(R::wood(1), vec![]),
            mode: TradeMode::AskNow,
        },
    );
    let invalid = [
        (side(R::empty(), vec![]), side(R::empty(), vec![])),
        (side(R::food(2), vec![]), side(R::wood(1), vec![])),
        (side(R::food(1), vec![]), side(R::food(1), vec![])),
        (side(R::food(5), vec![]), side(R::wood(5), vec![])),
        (
            side(
                R {
                    captives: 1,
                    ..R::empty()
                },
                vec![],
            ),
            side(
                R {
                    captives: 1,
                    ..R::empty()
                },
                vec![],
            ),
        ),
        (
            side(R::empty(), vec![a[0].clone(), a[0].clone()]),
            side(R::empty(), vec![b[0].clone(), b[1].clone()]),
        ),
        (
            side(R::empty(), vec![HandCard::ActionCard(0)]),
            side(R::empty(), vec![b[0].clone()]),
        ),
        (
            side(R::empty(), vec![HandCard::ObjectiveCard(0)]),
            side(R::empty(), vec![b[1].clone()]),
        ),
        (
            side(R::empty(), vec![HandCard::Wonder(Wonder::Hidden)]),
            side(R::empty(), vec![b[2].clone()]),
        ),
        (
            side(R::empty(), vec![b[0].clone()]),
            side(R::empty(), vec![a[0].clone()]),
        ),
        (
            side(R::empty(), vec![a[0].clone()]),
            side(R::empty(), vec![a[0].clone()]),
        ),
    ];
    for (give, take) in invalid {
        reject(
            &g,
            0,
            T::Post {
                to: 1,
                give,
                take,
                mode: TradeMode::LeaveOpen,
            },
        );
    }
    g.options.teams = TeamMode::None;
    reject(&g, 0, good);
    let mut later = stocked();
    later.age = 2;
    let dropped = game_api::drop_player(later, 1);
    reject(
        &dropped,
        0,
        resources(R::food(1), R::wood(1), TradeMode::LeaveOpen),
    );
}

#[test]
fn resource_and_token_one_for_one_and_great_people_are_action_cards() {
    for (give, take) in [
        (R::food(1), R::wood(1)),
        (R::ore(1), R::ideas(1)),
        (R::gold(1), R::food(1)),
        (R::mood_tokens(1), R::culture_tokens(1)),
    ] {
        let g = stocked();
        let before = g.players[0].resources.clone();
        let posted = play(
            g,
            0,
            resources(give.clone(), take.clone(), TradeMode::AskNow),
        );
        let done = play(
            posted.clone(),
            1,
            T::Respond {
                id: offer_id(&posted),
                accept: true,
            },
        );
        assert_eq!(done.players[0].resources, exchanged(before, give, take));
    }
    let mut g = stocked();
    let great = 119; // Great Artist: incident 19 + Great Person offset 100.
    assert_eq!(g.cache.get_action_card(great).id, great);
    let normal = g
        .cache
        .get_action_cards()
        .iter()
        .find(|c| c.id > 0 && c.id < 100 && !c.public)
        .unwrap()
        .id;
    g.players[0].action_cards.push(great);
    g.players[1].action_cards.push(normal);
    let post = T::Post {
        to: 1,
        give: side(R::empty(), vec![HandCard::ActionCard(great)]),
        take: side(R::empty(), vec![HandCard::ActionCard(normal)]),
        mode: TradeMode::AskNow,
    };
    let posted = play(g, 0, post);
    let done = play(
        posted.clone(),
        1,
        T::Respond {
            id: offer_id(&posted),
            accept: true,
        },
    );
    assert!(done.players[1].action_cards.contains(&great));
    assert!(done.players[0].action_cards.contains(&normal));
}

#[test]
fn marks_toggle_and_swap_only_on_turn_with_teammate_mark_and_prune_on_transfer() {
    let mut g = stocked();
    let (a, b) = cards(&mut g);
    reject(
        &g,
        0,
        T::Swap {
            with: 1,
            give: a[0].clone(),
            take: b[0].clone(),
        },
    );
    let marked = play(
        g,
        1,
        T::Mark {
            card: b[0].clone(),
            marked: true,
        },
    );
    assert_eq!(marked.trade_marks.len(), 1);
    reject(
        &marked,
        1,
        T::Mark {
            card: b[0].clone(),
            marked: true,
        },
    );
    reject(
        &marked,
        0,
        T::Swap {
            with: 1,
            give: a[1].clone(),
            take: b[0].clone(),
        },
    );
    let swapped = play(
        marked.clone(),
        0,
        T::Swap {
            with: 1,
            give: a[0].clone(),
            take: b[0].clone(),
        },
    );
    assert!(swapped.trade_marks.is_empty());
    assert!(has_card(&swapped, 0, &b[0]));
    assert!(has_card(&swapped, 1, &a[0]));
    let cleared = play(
        marked,
        1,
        T::Mark {
            card: b[0].clone(),
            marked: false,
        },
    );
    assert!(cleared.trade_marks.is_empty());
    reject(
        &cleared,
        1,
        T::Mark {
            card: b[0].clone(),
            marked: false,
        },
    );
    g = stocked();
    let (a, b) = cards(&mut g);
    let mark = play(
        g,
        0,
        T::Mark {
            card: a[2].clone(),
            marked: true,
        },
    );
    let posted = play(
        mark,
        0,
        T::Post {
            to: 1,
            give: side(R::empty(), vec![a[2].clone()]),
            take: side(R::empty(), vec![b[2].clone()]),
            mode: TradeMode::AskNow,
        },
    );
    let accepted = play(
        posted.clone(),
        1,
        T::Respond {
            id: offer_id(&posted),
            accept: true,
        },
    );
    assert!(accepted.trade_marks.is_empty());
}

#[test]
fn offers_prune_when_either_party_loses_a_committed_card_or_resource() {
    for owner in [0, 1] {
        let mut g = stocked();
        let (a, b) = cards(&mut g);
        let posted = play(
            g.clone(),
            0,
            T::Post {
                to: 1,
                give: side(R::empty(), vec![a[0].clone()]),
                take: side(R::empty(), vec![b[0].clone()]),
                mode: TradeMode::LeaveOpen,
            },
        );
        g = posted;
        if owner == 0 {
            g.players[0].action_cards.retain(|id| {
                *id != match a[0] {
                    HandCard::ActionCard(id) => id,
                    _ => unreachable!(),
                }
            });
        } else {
            g.players[1].action_cards.retain(|id| {
                *id != match b[0] {
                    HandCard::ActionCard(id) => id,
                    _ => unreachable!(),
                }
            });
        }
        g = end(g);
        assert!(
            g.trade_offers.is_empty(),
            "normal action should prune offer when owner {owner} lost committed card"
        );
        let mut g = stocked();
        g = play(
            g,
            0,
            resources(R::food(1), R::wood(1), TradeMode::LeaveOpen),
        );
        if owner == 0 {
            g.players[0].resources.food = 0;
        } else {
            g.players[1].resources.wood = 0;
        }
        g = end(g);
        assert!(
            g.trade_offers.is_empty(),
            "normal action should prune offer when owner {owner} spent committed resource"
        );
    }
}

#[test]
fn objective_transfer_prunes_stale_opportunity_but_preserves_unrelated_one() {
    let mut g = stocked();
    let (a, b) = cards(&mut g);
    let outgoing = match a[1] {
        HandCard::ObjectiveCard(id) => id,
        _ => unreachable!(),
    };
    let name = g.cache.get_objective_card(outgoing).objectives[0]
        .name
        .clone();
    let mut json = serde_json::to_value(g.cloned_data()).unwrap();
    json["players"][0]["objective_opportunities"] =
        serde_json::json!([name, "unrelated queued opportunity"]);
    g = Game::from_data(
        serde_json::from_value(json).unwrap(),
        Cache::new(&g.options),
        GameContext::Play,
    );
    let posted = play(
        g,
        0,
        T::Post {
            to: 1,
            give: side(R::empty(), vec![a[1].clone()]),
            take: side(R::empty(), vec![b[1].clone()]),
            mode: TradeMode::AskNow,
        },
    );
    let done = play(
        posted.clone(),
        1,
        T::Respond {
            id: offer_id(&posted),
            accept: true,
        },
    );
    let saved = serde_json::to_value(done.cloned_data()).unwrap();
    let opportunities = saved["players"][0]["objective_opportunities"]
        .as_array()
        .unwrap();
    assert!(
        !opportunities.contains(&serde_json::json!(name)),
        "transferred objective cannot remain a stale opportunity"
    );
    assert!(opportunities.contains(&serde_json::json!("unrelated queued opportunity")));
    assert!(done.players[1].objective_cards.contains(&outgoing));
}

#[test]
fn private_offers_marks_and_history_do_not_leak_through_filtered_games_or_views() {
    let mut g = stocked();
    let (a, b) = cards(&mut g);
    g = play(
        g,
        0,
        T::Mark {
            card: a[0].clone(),
            marked: true,
        },
    );
    g = play(
        g,
        1,
        T::Mark {
            card: b[1].clone(),
            marked: true,
        },
    );
    g = play(
        g,
        0,
        T::Post {
            to: 1,
            give: side(R::empty(), vec![a[2].clone()]),
            take: side(R::empty(), vec![b[2].clone()]),
            mode: TradeMode::LeaveOpen,
        },
    );
    assert_eq!(g.trade_offers.len(), 1);
    for viewer in [Some(0), Some(1), Some(2), Some(3), None, Some(99)] {
        let filtered = game_api::strip_secret(g.clone(), viewer);
        let team = matches!(viewer, Some(0 | 1));
        assert_eq!(filtered.trade_offers.len(), usize::from(team));
        assert_eq!(filtered.trade_marks.len(), if team { 2 } else { 0 });
        assert_eq!(
            filtered.next_trade_id, 0,
            "next id reveals private commitments"
        );
        let view = web_view::view(&filtered, viewer);
        assert_eq!(
            view["teamTrading"]["offers"].as_array().unwrap().len(),
            usize::from(team)
        );
        assert_eq!(
            view["teamTrading"]["marks"].as_array().unwrap().len(),
            if team { 2 } else { 0 }
        );
        if viewer == Some(0) {
            let offer = &view["teamTrading"]["offers"][0];
            assert!(
                !offer["cancelAction"].is_null(),
                "filtered sender must be able to cancel"
            );
            assert!(offer["acceptAction"].is_null());
            assert!(offer["declineAction"].is_null());
        }
        if viewer == Some(1) {
            let offer = &view["teamTrading"]["offers"][0];
            assert!(
                !offer["declineAction"].is_null(),
                "filtered recipient must be able to decline"
            );
            assert!(
                !offer["acceptAction"].is_null(),
                "filtered recipient can accept leave-open during teammate's turn"
            );
            assert!(offer["cancelAction"].is_null());
        }
        let actions = filtered
            .log
            .iter()
            .flat_map(|age| &age.rounds)
            .flat_map(|round| &round.turns)
            .flat_map(|turn| &turn.actions);
        for entry in actions {
            if let Action::Trade(ref trade) = entry.action {
                assert!(
                    !matches!(trade, T::Post { .. } | T::Mark { .. } | T::Swap { .. }),
                    "historical trade identities/terms must stay secret"
                );
                assert!(entry.undo.is_empty());
            }
        }
    }
}

#[test]
fn analysis_drops_live_trade_secrets_and_rejects_an_immediate_private_prompt() {
    let source = game(TeamMode::Adjacent);
    let actor = source.current_player_index;
    let ally = actor ^ 1;
    let give = HandCard::ActionCard(source.players[actor].action_cards[0]);
    let take = HandCard::ActionCard(source.players[ally].action_cards[0]);
    let marked = play(
        source,
        actor,
        T::Mark {
            card: give.clone(),
            marked: true,
        },
    );
    let offer = |mode| T::Post {
        to: ally,
        give: side(R::empty(), vec![give.clone()]),
        take: side(R::empty(), vec![take.clone()]),
        mode,
    };
    let open = play(marked.clone(), actor, offer(TradeMode::LeaveOpen));
    for seat in [None, Some(actor), Some(ally), Some(actor ^ 2)] {
        let branch =
            server::analysis::create(open.clone(), seat, "private-trade-analysis").unwrap();
        assert!(branch.trade_offers.is_empty());
        assert!(branch.trade_marks.is_empty());
        assert_eq!(branch.next_trade_id, 0);
        assert!(!branch.early_choice_update);
    }
    assert_eq!(open.trade_offers.len(), 1);
    assert_eq!(open.trade_marks.len(), 1);
    let asked = play(marked, actor, offer(TradeMode::AskNow));
    assert!(!server::analysis::can_create(&asked));
    assert!(server::analysis::create(asked, None, "private-trade-analysis").is_err());
}

#[test]
fn public_log_slice_redacts_trade_payloads_even_on_authoritative_state() {
    let spectator: server::log::LogSliceOptions =
        serde_json::from_str(r#"{"player":-1,"start":0}"#).unwrap();
    assert_eq!(spectator.player, None);
    let mut before = stocked();
    let (a, b) = cards(&mut before);
    let start = game_api::log_length(&before);
    let marked = play(
        before,
        1,
        T::Mark {
            card: b[0].clone(),
            marked: true,
        },
    );
    let swapped = play(
        marked,
        0,
        T::Swap {
            with: 1,
            give: a[0].clone(),
            take: b[0].clone(),
        },
    );
    for player in [None, Some(0), Some(1), Some(2)] {
        let options = server::log::LogSliceOptions {
            player,
            start,
            end: None,
        };
        let public = game_api::platform_log_slice(&swapped, &options);
        assert_eq!(public.len(), 1);
        assert_eq!(public[0].action, &Action::Trade(T::Cancel { id: 0 }));
        assert!(!public[0].text.contains(&a[0].name(&swapped)));
        assert!(!public[0].text.contains(&b[0].name(&swapped)));
        assert!(matches!(
            game_api::log_slice(&swapped, &options)[0],
            Action::Trade(T::SwapCommit { .. })
        ));
    }
}

// A normal, paid gameplay action with an undo patch, independent of any trade metadata.
fn recruit_for_undo(g: Game) -> Game {
    let city = g.players[0].cities[0].position;
    try_execute_action(
        g,
        Action::Playing(PlayingAction::Recruit(server::recruit::Recruit::new(
            &server::unit::Units::new(0, 1, 0, 0, 0, None),
            city,
            R::food(1) + R::ore(1),
        ))),
        0,
    )
    .expect("ordinary recruit is reversible")
}

#[test]
fn mark_and_unmark_do_not_lock_native_undo_or_change_gameplay_history() {
    for marker in [0, 1] {
        let mut g = stocked();
        let (own, teammate) = cards(&mut g);
        let card = if marker == 0 {
            own[0].clone()
        } else {
            teammate[0].clone()
        };
        let initial_units = g.players[0].units.len();
        let acted = recruit_for_undo(g);
        assert!(
            acted.can_undo(),
            "recruit must establish a reversible action"
        );
        let history = (
            acted.log_index,
            game_api::log_length(&acted),
            acted.board_history.frames.len(),
            server::timing::time_increments(&acted),
            acted.actions_left,
            acted.round,
            acted.age,
            acted.current_player_index,
        );
        let marked = play(
            acted.clone(),
            marker,
            T::Mark {
                card: card.clone(),
                marked: true,
            },
        );
        assert!(
            marked.can_undo(),
            "seat {marker} marking cannot seal recruit"
        );
        assert_eq!(web_view::view(&marked, Some(0))["canUndo"], true);
        assert_eq!(marked.trade_marks.len(), 1);
        assert_eq!(marked.trade_marks[0].player, marker);
        let mark_id = marked.next_trade_id;
        assert!(mark_id > acted.next_trade_id);
        assert_eq!(
            (
                marked.log_index,
                game_api::log_length(&marked),
                marked.board_history.frames.len(),
                server::timing::time_increments(&marked),
                marked.actions_left,
                marked.round,
                marked.age,
                marked.current_player_index
            ),
            history,
            "mark must not consume clocks, actions, history or turn"
        );
        let undone = try_execute_action(marked.clone(), Action::Undo, 0).expect("undo after mark");
        assert_eq!(undone.trade_marks, marked.trade_marks);
        assert_eq!(undone.next_trade_id, mark_id);
        assert_eq!(undone.players[0].units.len(), initial_units);
        let redone = try_execute_action(undone, Action::Redo, 0).expect("redo after mark");
        assert_eq!(redone.trade_marks, marked.trade_marks);
        assert_eq!(redone.next_trade_id, mark_id);
        assert_eq!(redone.players[0].units.len(), marked.players[0].units.len());

        let cleared = play(
            marked,
            marker,
            T::Mark {
                card,
                marked: false,
            },
        );
        assert!(cleared.trade_marks.is_empty());
        assert!(
            cleared.can_undo(),
            "seat {marker} unmarking cannot seal recruit"
        );
        assert_eq!(web_view::view(&cleared, Some(0))["canUndo"], true);
        assert!(cleared.next_trade_id > mark_id);
        assert_eq!(
            (
                cleared.log_index,
                game_api::log_length(&cleared),
                cleared.board_history.frames.len(),
                server::timing::time_increments(&cleared),
                cleared.actions_left,
                cleared.round,
                cleared.age,
                cleared.current_player_index
            ),
            history
        );
        let undone =
            try_execute_action(cleared.clone(), Action::Undo, 0).expect("undo after unmark");
        assert!(
            undone.trade_marks.is_empty(),
            "undo cannot resurrect removed mark"
        );
        assert_eq!(undone.next_trade_id, cleared.next_trade_id);
        let redone = try_execute_action(undone, Action::Redo, 0).expect("redo after unmark");
        assert!(redone.trade_marks.is_empty());
        assert_eq!(redone.next_trade_id, cleared.next_trade_id);
        assert_eq!(
            redone.players[0].units.len(),
            cleared.players[0].units.len()
        );
    }
}

#[test]
fn unexecuted_offers_preserve_native_undo_for_every_team_and_response() {
    for proposer in 0..4 {
        for mode in [TradeMode::LeaveOpen, TradeMode::AskNow] {
            if mode == TradeMode::AskNow && proposer != 0 {
                continue;
            }
            for outcome in ["open", "cancel", "decline"] {
                if mode == TradeMode::AskNow && outcome == "open" {
                    continue;
                }
                let mut initial = stocked();
                for p in &mut initial.players[..4] {
                    p.resources = R::new(4, 4, 4, 4, 4, 4, 4);
                }
                let acted = recruit_for_undo(initial.clone());
                let posted = play(
                    acted.clone(),
                    proposer,
                    T::Post {
                        to: proposer ^ 1,
                        give: side(R::food(1), vec![]),
                        take: side(R::wood(1), vec![]),
                        mode,
                    },
                );
                assert!(
                    posted.can_undo(),
                    "unexecuted post must preserve the undo floor"
                );
                if mode == TradeMode::AskNow {
                    let view = web_view::view(&posted, Some(0));
                    assert_eq!(view["canUndo"], false, "resolve the prompt first");
                    assert_eq!(view["canRedo"], false);
                    assert!(try_execute_action(posted.clone(), Action::Undo, 0).is_err());
                }
                let id = offer_id(&posted);
                let edited = match outcome {
                    "cancel" => play(posted, proposer, T::Cancel { id }),
                    "decline" => play(posted, proposer ^ 1, T::Respond { id, accept: false }),
                    _ => posted,
                };
                assert!(edited.can_undo(), "{proposer} {mode:?} {outcome}");
                assert_eq!(web_view::view(&edited, Some(0))["canUndo"], true);
                assert_eq!(edited.undo_limit, acted.undo_limit);
                assert_eq!(edited.log_index, acted.log_index);
                assert_eq!(game_api::log_length(&edited), game_api::log_length(&acted));
                assert_eq!(
                    edited.board_history.frames.len(),
                    acted.board_history.frames.len()
                );
                assert_eq!(
                    server::timing::time_increments(&edited),
                    server::timing::time_increments(&acted)
                );
                assert_eq!(edited.current_player_index, acted.current_player_index);
                assert_eq!(edited.actions_left, acted.actions_left);
                assert_eq!(edited.players[0].resources, acted.players[0].resources);
                let loaded = Game::from_data(
                    edited.cloned_data(),
                    Cache::new(&edited.options),
                    GameContext::Play,
                );
                let undone = try_execute_action(loaded, Action::Undo, 0)
                    .expect("undo after live offer edits");
                assert_eq!(undone.players[0].resources, initial.players[0].resources);
                assert_eq!(
                    undone.players[0].units.len(),
                    initial.players[0].units.len()
                );
                assert_eq!(undone.trade_offers, edited.trade_offers);
                assert_eq!(undone.trade_marks, edited.trade_marks);
                assert_eq!(undone.next_trade_id, edited.next_trade_id);
                assert_eq!(undone.trade_asks_this_turn, edited.trade_asks_this_turn);
                let redone = try_execute_action(undone, Action::Redo, 0)
                    .expect("redo after live offer edits");
                assert_eq!(redone.players[0].resources, acted.players[0].resources);
                assert_eq!(redone.trade_offers, edited.trade_offers);
                assert_eq!(redone.next_trade_id, edited.next_trade_id);
                assert_eq!(redone.trade_asks_this_turn, edited.trade_asks_this_turn);
            }
        }
    }
}

#[test]
fn pending_ask_now_allows_independent_free_advance_queue_edits() {
    let mut g = stocked();
    g.starting_player_index = 0;
    g.current_player_index = 3;
    g.round = 3;
    for p in &mut g.players[..4] {
        p.resources = R::new(4, 4, 4, 4, 4, 4, 4);
    }
    let asked = play(
        g,
        3,
        T::Post {
            to: 2,
            give: side(R::food(1), vec![]),
            take: side(R::wood(1), vec![]),
            mode: TradeMode::AskNow,
        },
    );
    // Includes both unrelated players and the immediate trade's recipient.
    for player in 0..3 {
        let offer = server::early_choices::offers(&asked, player)
            .into_iter()
            .find(|o| o.key.ends_with("status/advance"))
            .expect("next free advance");
        let mut edited = asked.clone();
        for response in [
            Some(offer.options[0].response.clone()),
            Some(offer.options[1].response.clone()),
            None,
        ] {
            assert!(server::early_choices::can_save(
                &edited,
                player,
                &offer.key,
                response.as_ref()
            ));
            edited = server::board_history::execute(
                edited,
                Action::QueueChoice {
                    key: offer.key.clone(),
                    response: response.clone(),
                },
                player,
            )
            .expect("queue edits must agree with off-turn authorization during AskNow");
            assert_eq!(
                edited
                    .early_choices
                    .iter()
                    .find(|c| c.player == player && c.key == offer.key)
                    .map(|c| c.response.clone()),
                response
            );
            assert!(edited.early_choice_update);
            assert_eq!(edited.trade_offers, asked.trade_offers);
            assert_eq!(edited.next_trade_id, asked.next_trade_id);
            assert_eq!(edited.trade_asks_this_turn, asked.trade_asks_this_turn);
            assert_eq!(edited.active_players(), asked.active_players());
            assert_eq!(edited.log_index, asked.log_index);
            assert_eq!(edited.undo_limit, asked.undo_limit);
            assert_eq!(edited.actions_left, asked.actions_left);
            assert_eq!(game_api::log_length(&edited), game_api::log_length(&asked));
            assert_eq!(
                server::timing::time_increments(&edited),
                server::timing::time_increments(&asked)
            );
            for seat in 0..4 {
                assert_eq!(edited.players[seat].advances, asked.players[seat].advances);
                assert_eq!(
                    edited.players[seat].resources,
                    asked.players[seat].resources
                );
            }
        }
        let invalid = Action::QueueChoice {
            key: "stale/advance".into(),
            response: None,
        };
        assert!(server::board_history::execute(edited.clone(), invalid, player).is_err());
        assert!(
            try_execute_action(edited.clone(), Action::Playing(PlayingAction::EndTurn), 3).is_err()
        );
    }
}

#[test]
fn undo_prunes_offers_when_the_promised_resource_gain_is_undone() {
    let mut g = stocked();
    g.players[0].resources.food = 0;
    let city = g.players[0].cities[0].position;
    let collected = try_execute_action(
        g,
        Action::Playing(PlayingAction::Collect(server::collect::Collect::new(
            city,
            vec![server::collect::PositionCollection::new(city, R::food(1))],
            server::playing_actions::PlayingActionType::Collect,
        ))),
        0,
    )
    .expect("collect a resource to offer");
    let posted = play(
        collected,
        0,
        resources(R::food(1), R::wood(1), TradeMode::LeaveOpen),
    );
    let revision = posted.next_trade_id;
    let undone = try_execute_action(posted, Action::Undo, 0).expect("undo offered resource gain");
    assert_eq!(undone.players[0].resources.food, 0);
    assert!(
        undone.trade_offers.is_empty(),
        "cannot keep offering resources no longer held"
    );
    assert_eq!(undone.next_trade_id, revision);
    let redone = try_execute_action(undone, Action::Redo, 0).expect("redo resource gain");
    assert_eq!(redone.players[0].resources.food, 1);
    assert!(
        redone.trade_offers.is_empty(),
        "redo cannot resurrect a pruned offer"
    );
    assert_eq!(redone.next_trade_id, revision);
}

#[test]
fn persisted_undo_patches_cannot_restore_revoked_offers_or_reset_live_metadata() {
    let mut g = stocked();
    let (_, ally) = cards(&mut g);
    // The pending offer predates gameplay, then is revoked after that action.
    let posted = play(
        g,
        0,
        resources(R::food(1), R::wood(1), TradeMode::LeaveOpen),
    );
    let id = offer_id(&posted);
    let acted = recruit_for_undo(posted);
    let cancelled = play(acted, 0, T::Cancel { id });
    let asked = play(
        cancelled,
        0,
        resources(R::food(1), R::wood(1), TradeMode::AskNow),
    );
    let id = offer_id(&asked);
    let declined = play(asked, 1, T::Respond { id, accept: false });
    let mut edited = play(
        declined,
        1,
        T::Mark {
            card: ally[0].clone(),
            marked: true,
        },
    );
    let stale: Vec<json_patch::PatchOperation> = serde_json::from_value(serde_json::json!([
        {"op":"remove", "path":"/trade_offers/99/id"},
        {"op":"remove", "path":"/trade_marks/0"},
        {"op":"replace", "path":"/next_trade_id", "value":0},
        {"op":"replace", "path":"/trade_asks_this_turn", "value":0}
    ]))
    .unwrap();
    server::log::current_turn_log_mut(&mut edited)
        .actions
        .iter_mut()
        .rfind(|entry| !entry.undo.is_empty())
        .unwrap()
        .undo
        .extend(stale);
    let loaded = Game::from_data(
        edited.cloned_data(),
        Cache::new(&edited.options),
        GameContext::Play,
    );
    let undone =
        try_execute_action(loaded, Action::Undo, 0).expect("ignore stale live-metadata patches");
    assert!(undone.trade_offers.is_empty());
    assert_eq!(undone.trade_marks, edited.trade_marks);
    assert_eq!(undone.next_trade_id, edited.next_trade_id);
    assert_eq!(undone.trade_asks_this_turn, 1);
    let redone = try_execute_action(undone, Action::Redo, 0).expect("redo after revoked offer");
    assert!(redone.trade_offers.is_empty());
    assert_eq!(redone.trade_marks, edited.trade_marks);
    assert_eq!(redone.next_trade_id, edited.next_trade_id);
    assert_eq!(redone.trade_asks_this_turn, 1);
}

#[test]
fn undo_prunes_marks_if_restored_ownership_no_longer_contains_card() {
    let mut g = stocked();
    let (own, _) = cards(&mut g);
    let card = own[0].clone();
    let mut acted = recruit_for_undo(g);
    // Synthetic patch: the recruit's reverse patch also removes the card, simulating
    // undo of a card-granting action without relying on a random deck/reveal.
    let patch: json_patch::PatchOperation = serde_json::from_value(serde_json::json!({
        "op": "remove", "path": "/players/0/action_cards/0"
    }))
    .unwrap();
    server::log::current_turn_log_mut(&mut acted)
        .actions
        .iter_mut()
        .rfind(|entry| !entry.undo.is_empty())
        .expect("recruit undo patch")
        .undo
        .push(patch);
    let marked = play(
        acted,
        0,
        T::Mark {
            card: card.clone(),
            marked: true,
        },
    );
    assert!(marked.can_undo());
    let id = marked.next_trade_id;
    let undone = try_execute_action(marked, Action::Undo, 0).expect("synthetic card removal undo");
    assert!(!has_card(&undone, 0, &card));
    assert!(
        undone.trade_marks.is_empty(),
        "no mark may outlive its owner's card"
    );
    assert_eq!(undone.next_trade_id, id, "undo never reuses trade ids");
}

#[test]
fn traded_negotiations_are_playable_only_before_first_normal_action() {
    use server::content::persistent_events::{EventResponse, PersistentEventRequest};

    for id in [23, 24] {
        for marked_swap in [true, false] {
            let acquisition = if marked_swap {
                "marked swap"
            } else {
                "AskNow exchange"
            };
            let mut g = stocked();
            let own = g.players[0]
                .action_cards
                .iter()
                .copied()
                .find(|other| *other != id)
                .unwrap_or(1);
            let own = if own == id { 2 } else { own };
            g.players[0].action_cards = vec![own];
            g.players[1].action_cards = vec![id];
            let give = HandCard::ActionCard(own);
            let take = HandCard::ActionCard(id);
            assert_eq!(g.cache.get_action_card(id).civil_card.name, "Negotiations");
            let received = if marked_swap {
                let marked = play(
                    g,
                    1,
                    T::Mark {
                        card: take.clone(),
                        marked: true,
                    },
                );
                play(
                    marked,
                    0,
                    T::Swap {
                        with: 1,
                        give: give.clone(),
                        take: take.clone(),
                    },
                )
            } else {
                let pending = play(
                    g,
                    0,
                    T::Post {
                        to: 1,
                        give: side(R::empty(), vec![give.clone()]),
                        take: side(R::empty(), vec![take.clone()]),
                        mode: TradeMode::AskNow,
                    },
                );
                assert_eq!(web_view::view(&pending, Some(0))["canPlay"], false);
                assert!(
                    try_execute_action(
                        pending.clone(),
                        Action::Playing(PlayingAction::ActionCard(id)),
                        0
                    )
                    .is_err(),
                    "pending AskNow blocks Negotiations before acceptance"
                );
                let offer = offer_id(&pending);
                play(
                    pending,
                    1,
                    T::Respond {
                        id: offer,
                        accept: true,
                    },
                )
            };
            assert!(has_card(&received, 0, &take));
            assert_eq!(web_view::view(&received, Some(0))["canPlay"], true);
            let card_view = |game: &Game| {
                web_view::view(game, Some(0))["actionCards"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|card| card["id"] == id)
                    .unwrap()
                    .clone()
            };
            assert!(
                !card_view(&received)["action"].is_null(),
                "card {id} acquired by {acquisition} must have a playable viewer action"
            );
            let after_normal = recruit_for_undo(received.clone());
            assert!(
                card_view(&after_normal)["action"].is_null(),
                "card {id} must not be playable after an ordinary action"
            );
            assert!(
                try_execute_action(
                    after_normal,
                    Action::Playing(PlayingAction::ActionCard(id)),
                    0
                )
                .is_err()
            );

            let culture_before = received.players[0].resources.culture_tokens;
            let declared =
                try_execute_action(received, Action::Playing(PlayingAction::ActionCard(id)), 0)
                    .expect("new owner can declare Negotiations at turn start");
            let paid = try_execute_action(
                declared,
                Action::Response(EventResponse::Payment(vec![R::culture_tokens(1)])),
                0,
            )
            .expect("Negotiations culture token payment");
            assert_eq!(paid.players[0].resources.culture_tokens, culture_before - 1);
            assert!(matches!(
                paid.current_event_handler().map(|h| &h.request),
                Some(PersistentEventRequest::SelectPlayer(_))
            ));
            let resolved =
                try_execute_action(paid, Action::Response(EventResponse::SelectPlayer(2)), 0)
                    .expect("Negotiations selects an opposing player");
            assert!(!has_card(&resolved, 0, &take));
            assert!(
                resolved.permanent_effects.iter().any(|effect| matches!(
                    effect,
                    server::content::effects::PermanentEffect::Negotiations(n)
                        if n.relations.active_player == 0 && n.relations.passive_player == 2
                )),
                "card {id} acquired by {acquisition} must establish the selected Negotiations effect"
            );
        }
    }
}

#[test]
fn platform_undo_cannot_cross_net_zero_swaps_or_reverted_teammate_marks() {
    let mut before = stocked();
    let (a, b) = cards(&mut before);
    let give = a[0].clone();
    let take = b[0].clone();
    let marked = play(
        before.clone(),
        1,
        T::Mark {
            card: take.clone(),
            marked: true,
        },
    );
    let unmarked = play(
        marked.clone(),
        1,
        T::Mark {
            card: take.clone(),
            marked: false,
        },
    );
    assert!(unmarked.trade_marks.is_empty());
    assert!(unmarked.next_trade_id > before.next_trade_id);
    assert!(!game_api::can_undo_move(&before, &end(unmarked), 0));

    let first = play(
        marked,
        0,
        T::Swap {
            with: 1,
            give: give.clone(),
            take: take.clone(),
        },
    );
    let remarked = play(
        first,
        1,
        T::Mark {
            card: give.clone(),
            marked: true,
        },
    );
    let restored = play(
        remarked,
        0,
        T::Swap {
            with: 1,
            give: take,
            take: give,
        },
    );
    for seat in [0, 1] {
        let mut original = before.players[seat].action_cards.clone();
        let mut actual = restored.players[seat].action_cards.clone();
        original.sort();
        actual.sort();
        assert_eq!(original, actual);
    }
    let mut after = end(restored);
    // The transaction log itself must seal this boundary independently of the
    // metadata revision (historical replay does not restore past mark edits).
    after.next_trade_id = before.next_trade_id;
    assert!(!game_api::can_undo_move(&before, &after, 0));
}

#[test]
fn completed_trades_lock_native_undo_and_platform_rewinds_remain_guarded() {
    let g = recruit_for_undo(stocked());
    let posted = play(
        g.clone(),
        0,
        resources(R::food(1), R::wood(1), TradeMode::LeaveOpen),
    );
    assert!(posted.can_undo());
    assert!(try_execute_action(posted.clone(), Action::Undo, 0).is_ok());
    let after = end(posted.clone());
    assert!(!game_api::can_undo_move(&g, &after, 0));
    assert!(
        !game_api::can_undo_move(&posted, &after, 0),
        "cross-seat commitment blocks handoff rewind"
    );

    let mut swap_game = stocked();
    let (own, teammate) = cards(&mut swap_game);
    let acted = recruit_for_undo(swap_game);
    let marked = play(
        acted,
        1,
        T::Mark {
            card: teammate[0].clone(),
            marked: true,
        },
    );
    assert!(marked.can_undo(), "mark alone must not lock prior action");
    let swapped = play(
        marked.clone(),
        0,
        T::Swap {
            with: 1,
            give: own[0].clone(),
            take: teammate[0].clone(),
        },
    );
    assert!(
        swapped.can_undo(),
        "automatic swap may be withdrawn on this turn"
    );
    assert_eq!(web_view::view(&swapped, Some(0))["canUndo"], true);
    let undone = try_execute_action(swapped.clone(), Action::Undo, 0).unwrap();
    assert_eq!(
        undone.players[0].action_cards,
        marked.players[0].action_cards
    );
    assert_eq!(
        undone.players[1].action_cards,
        marked.players[1].action_cards
    );
    assert!(
        undone.trade_marks.is_empty(),
        "Undo must not restore consumed consent"
    );
    let redone = try_execute_action(undone, Action::Redo, 0).unwrap();
    assert_eq!(
        redone.players[0].action_cards,
        swapped.players[0].action_cards
    );
    assert_eq!(
        redone.players[1].action_cards,
        swapped.players[1].action_cards
    );
    assert!(redone.can_undo());

    for mode in [TradeMode::AskNow, TradeMode::LeaveOpen] {
        let acted = recruit_for_undo(stocked());
        let proposer = usize::from(mode == TradeMode::LeaveOpen);
        let posted = play(
            acted,
            proposer,
            T::Post {
                to: proposer ^ 1,
                give: side(R::food(1), vec![]),
                take: side(R::wood(1), vec![]),
                mode,
            },
        );
        let id = offer_id(&posted);
        let accepted = play(posted, proposer ^ 1, T::Respond { id, accept: true });
        assert!(
            !accepted.can_undo(),
            "accepted exchange must lock native undo"
        );
        assert_eq!(web_view::view(&accepted, Some(0))["canUndo"], false);
        assert!(try_execute_action(accepted, Action::Undo, 0).is_err());
    }
}

#[test]
fn game_data_round_trip_preserves_pending_offers_marks_and_monotonic_ids() {
    let mut g = stocked();
    let (a, _) = cards(&mut g);
    g = play(
        g,
        0,
        T::Mark {
            card: a[0].clone(),
            marked: true,
        },
    );
    g = play(
        g,
        0,
        resources(R::food(1), R::wood(1), TradeMode::LeaveOpen),
    );
    let saved = serde_json::to_value(g.cloned_data()).unwrap();
    let restored = Game::from_data(
        serde_json::from_value(saved).unwrap(),
        Cache::new(&g.options),
        GameContext::Play,
    );
    assert_eq!(restored.trade_offers, g.trade_offers);
    assert_eq!(restored.trade_marks, g.trade_marks);
    assert_eq!(restored.next_trade_id, g.next_trade_id);
    let id = offer_id(&restored);
    let cancelled = play(restored, 0, T::Cancel { id });
    let next = play(
        cancelled,
        0,
        resources(R::ore(1), R::ideas(1), TradeMode::LeaveOpen),
    );
    assert!(offer_id(&next) > id);
}

#[test]
fn full_and_partial_replay_use_seed_derived_initial_hands_not_synthetic_cards() {
    for mode in [TeamMode::Opposite, TeamMode::Adjacent] {
        let g = game(mode);
        let initial = game_api::log_length(&g);
        let actor = g.active_player();
        let ally = if actor % 2 == 0 { actor + 1 } else { actor - 1 };
        // Unlike other tests, do not edit the initial game: replay must reconstruct
        // these actual seed-dealt hands and resources from the original setup.
        let category = g.players[actor]
            .action_cards
            .iter()
            .find(|id| {
                g.players[ally]
                    .action_cards
                    .iter()
                    .any(|other| other != *id)
            })
            .copied();
        let other = g.players[ally]
            .action_cards
            .iter()
            .find(|id| Some(**id) != category)
            .copied();
        let (give, take) = if let (Some(a), Some(b)) = (category, other) {
            (
                side(R::empty(), vec![HandCard::ActionCard(a)]),
                side(R::empty(), vec![HandCard::ActionCard(b)]),
            )
        } else {
            let a = g.players[actor]
                .objective_cards
                .first()
                .expect("seed starts with objective cards");
            let b = g.players[ally]
                .objective_cards
                .iter()
                .find(|b| *b != a)
                .expect("teammate has another seed-dealt objective");
            (
                side(R::empty(), vec![HandCard::ObjectiveCard(*a)]),
                side(R::empty(), vec![HandCard::ObjectiveCard(*b)]),
            )
        };
        let start = g.clone();
        let marked = play(
            g,
            actor,
            T::Mark {
                card: give.cards[0].clone(),
                marked: true,
            },
        );
        let posted = play(
            marked,
            actor,
            T::Post {
                to: ally,
                give: give.clone(),
                take: take.clone(),
                mode: TradeMode::AskNow,
            },
        );
        let accepted = play(
            posted.clone(),
            ally,
            T::Respond {
                id: offer_id(&posted),
                accept: true,
            },
        );
        let save = serde_json::to_value(accepted.cloned_data()).unwrap();
        let full = replay(
            serde_json::from_value::<ReplayGameData>(save.clone()).unwrap(),
            None,
        )
        .expect("full team-trade replay");
        let partial = replay(
            serde_json::from_value::<ReplayGameData>(save).unwrap(),
            Some(initial),
        )
        .expect("partial team-trade replay");
        assert_eq!(full.trade_offers, accepted.trade_offers);
        assert_eq!(full.trade_marks, accepted.trade_marks);
        assert_eq!(full.next_trade_id, accepted.next_trade_id);
        assert_eq!(
            full.players[actor].action_cards,
            accepted.players[actor].action_cards
        );
        assert_eq!(
            full.players[ally].objective_cards,
            accepted.players[ally].objective_cards
        );
        assert_eq!(
            partial.players[actor].action_cards,
            start.players[actor].action_cards
        );
        assert_eq!(
            partial.players[ally].objective_cards,
            start.players[ally].objective_cards
        );
        assert!(partial.trade_marks.is_empty());
        assert!(partial.trade_offers.is_empty());
    }
}

#[test]
fn replay_rejects_rewritten_trade_commit_mode_or_actor() {
    let g = game(TeamMode::Opposite);
    let from = g.active_player();
    let to = if from % 2 == 0 { from + 1 } else { from - 1 };
    let own = g.players[from].objective_cards[0];
    let other = *g.players[to]
        .objective_cards
        .iter()
        .find(|&&id| id != own)
        .expect("seed gives teammate a distinct objective");
    let before_log = game_api::log_length(&g);
    let posted = play(
        g,
        from,
        T::Post {
            to,
            give: side(R::empty(), vec![HandCard::ObjectiveCard(own)]),
            take: side(R::empty(), vec![HandCard::ObjectiveCard(other)]),
            mode: TradeMode::AskNow,
        },
    );
    assert_eq!(
        game_api::log_length(&posted),
        before_log,
        "AskNow post never adds a log entry"
    );
    let id = offer_id(&posted);
    let accepted = play(posted, to, T::Respond { id, accept: true });
    assert_eq!(
        game_api::log_length(&accepted),
        before_log + 1,
        "AskNow acceptance records exactly one Commit entry"
    );
    let saved = serde_json::to_value(accepted.cloned_data()).unwrap();
    assert!(replay(serde_json::from_value(saved.clone()).unwrap(), None).is_ok());
    for corrupt in ["mode", "actor"] {
        let mut history = saved.clone();
        let commit = history["log"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .flat_map(|age| age["rounds"].as_array_mut().unwrap())
            .flat_map(|round| round["turns"].as_array_mut().unwrap())
            .flat_map(|turn| turn["actions"].as_array_mut().into_iter().flatten())
            .find(|entry| entry["action"]["Trade"].get("Commit").is_some())
            .expect("accepted AskNow records Commit");
        if corrupt == "mode" {
            // Rewriting AskNow on from's turn to LeaveOpen is now also valid;
            // instead test rewriting to AskNow on to's turn by swapping from/to.
            commit["action"]["Trade"]["Commit"]["offer"]["from"] = serde_json::json!(to);
            commit["action"]["Trade"]["Commit"]["offer"]["to"] = serde_json::json!(from);
        } else {
            commit["player"] = serde_json::json!(from);
        }
        assert!(
            replay(serde_json::from_value(history).unwrap(), None).is_err(),
            "corrupted {corrupt} must not replay as a legal trade"
        );
    }
}

#[test]
fn ask_now_lifecycle_uses_live_updates_keeps_both_seats_and_never_logs_unaccepted_offers() {
    let mut g = stocked();
    let clocks = server::timing::time_increments(&g);
    let log_before = game_api::log_length(&g);
    let frames_before = g.board_history.frames.len();
    let offer = resources(R::food(1), R::wood(1), TradeMode::AskNow);

    // Post -> Decline: 0 log entries, 0 board frames, 0 clock credits, live update.
    let asked = server::board_history::execute(g.clone(), Action::Trade(offer.clone()), 0).unwrap();
    assert_eq!(asked.active_players(), vec![0, 1]);
    assert!(asked.early_choice_update);
    assert_eq!(game_api::log_length(&asked), log_before);
    assert_eq!(asked.board_history.frames.len(), frames_before);
    assert_eq!(server::timing::time_increments(&asked), clocks);
    let declined = server::board_history::execute(
        asked.clone(),
        Action::Trade(T::Respond {
            id: offer_id(&asked),
            accept: false,
        }),
        1,
    )
    .unwrap();
    assert_eq!(declined.active_players(), vec![0]);
    assert!(declined.early_choice_update);
    assert_eq!(game_api::log_length(&declined), log_before);
    assert_eq!(declined.board_history.frames.len(), frames_before);
    assert_eq!(server::timing::time_increments(&declined), clocks);

    // Post -> Cancel: 0 log entries, 0 board frames, 0 clock credits, live update.
    let cancelled = server::board_history::execute(
        asked.clone(),
        Action::Trade(T::Cancel {
            id: offer_id(&asked),
        }),
        0,
    )
    .unwrap();
    assert_eq!(cancelled.active_players(), vec![0]);
    assert!(cancelled.early_choice_update);
    assert_eq!(game_api::log_length(&cancelled), log_before);
    assert_eq!(cancelled.board_history.frames.len(), frames_before);
    assert_eq!(server::timing::time_increments(&cancelled), clocks);

    // Post -> Accept: +1 log entry, 0 clock credits, live update, single active seat restored.
    let id = offer_id(&asked);
    let accepted =
        server::board_history::execute(asked, Action::Trade(T::Respond { id, accept: true }), 1)
            .unwrap();
    assert_eq!(accepted.active_players(), vec![0]);
    assert!(accepted.early_choice_update);
    assert_eq!(game_api::log_length(&accepted), log_before + 1);
    assert_eq!(server::timing::time_increments(&accepted), clocks);
    let _ = &mut g;
}

#[test]
fn per_turn_trade_caps_and_open_offer_cap_enforce_and_reset_on_next_turn() {
    // 1. Max 3 Ask now requests per turn; 4th rejected even when cancelled/declined; resets next turn.
    let mut g = stocked();
    for i in 0..3 {
        let asked = play(g, 0, resources(R::food(1), R::wood(1), TradeMode::AskNow));
        let id = offer_id(&asked);
        g = if i % 2 == 0 {
            play(asked, 0, T::Cancel { id })
        } else {
            play(asked, 1, T::Respond { id, accept: false })
        };
    }
    assert_eq!(g.trade_asks_this_turn, 3);
    assert_eq!(
        web_view::view(&g, Some(0))["teamTrading"]["canAskNow"],
        false
    );
    reject(&g, 0, resources(R::food(1), R::wood(1), TradeMode::AskNow));
    // Advance full ring back to seat 0 -> Ask now counter resets.
    let mut next_turn = end(g);
    while next_turn.active_player() != 0 {
        next_turn = end(next_turn);
    }
    assert_eq!(next_turn.trade_asks_this_turn, 0);
    let asked_again = play(
        next_turn,
        0,
        resources(R::food(1), R::wood(1), TradeMode::AskNow),
    );
    assert_eq!(asked_again.trade_asks_this_turn, 1);

    // 2. Max 5 completed trades per turn (Commit + SwapCommit combined); 6th rejected; resets next turn.
    let mut g = stocked();
    let (a, b) = cards(&mut g);
    // Prepare 6 open offers from ally (1) to active player (0), plus a marked card.
    g = play(
        g,
        1,
        T::Mark {
            card: b[0].clone(),
            marked: true,
        },
    );
    let pairs = [
        (R::wood(1), R::food(1)),
        (R::ore(1), R::food(1)),
        (R::ideas(1), R::food(1)),
        (R::gold(1), R::food(1)),
        (R::food(1), R::wood(1)),
    ];
    let mut ids = Vec::new();
    for (give, take) in pairs {
        g = play(
            g,
            1,
            T::Post {
                to: 0,
                give: side(give, vec![]),
                take: side(take, vec![]),
                mode: TradeMode::LeaveOpen,
            },
        );
        ids.push(offer_id(&g));
    }
    // Complete 1 marked swap + 4 LeaveOpen accepts = 5 completed trades this turn.
    g = play(
        g,
        0,
        T::Swap {
            with: 1,
            give: a[0].clone(),
            take: b[0].clone(),
        },
    );
    for &id in &ids[..4] {
        g = play(g, 0, T::Respond { id, accept: true });
    }
    assert_eq!(server::team_trading::completed_trades_this_turn(&g), 5);
    assert_eq!(web_view::view(&g, Some(0))["teamTrading"]["canSwap"], false);
    // 6th trade (LeaveOpen accept, AskNow, or Swap) is rejected on this turn.
    reject(
        &g,
        0,
        T::Respond {
            id: ids[4],
            accept: true,
        },
    );
    reject(&g, 0, resources(R::wood(1), R::food(1), TradeMode::AskNow));
    g = play(
        g,
        1,
        T::Mark {
            card: a[0].clone(),
            marked: true,
        },
    );
    reject(
        &g,
        0,
        T::Swap {
            with: 1,
            give: b[0].clone(),
            take: a[0].clone(),
        },
    );
    // Still allowed to decline/cancel/leave open for a future turn.
    g = play(
        g,
        0,
        resources(R::wood(1), R::gold(1), TradeMode::LeaveOpen),
    );
    // Next turn resets completed trades count.
    let mut rotated = end(g);
    while rotated.active_player() != 0 {
        rotated = end(rotated);
    }
    assert_eq!(
        server::team_trading::completed_trades_this_turn(&rotated),
        0
    );
    rotated = play(
        rotated,
        0,
        T::Respond {
            id: ids[4],
            accept: true,
        },
    );
    assert_eq!(
        server::team_trading::completed_trades_this_turn(&rotated),
        1
    );

    // 3. Max 8 open LeaveOpen offers per player; 9th rejected; cancelling frees a slot.
    let mut g = stocked();
    let combos = [
        (R::food(1), R::wood(1)),
        (R::food(1), R::ore(1)),
        (R::food(1), R::ideas(1)),
        (R::food(1), R::gold(1)),
        (R::wood(1), R::ore(1)),
        (R::wood(1), R::ideas(1)),
        (R::wood(1), R::gold(1)),
        (R::ore(1), R::ideas(1)),
    ];
    for (give, take) in combos {
        g = play(g, 0, resources(give, take, TradeMode::LeaveOpen));
    }
    assert_eq!(g.trade_offers.len(), 8);
    assert_eq!(
        web_view::view(&g, Some(0))["teamTrading"]["canLeaveOpen"],
        false
    );
    reject(
        &g,
        0,
        resources(R::ore(1), R::gold(1), TradeMode::LeaveOpen),
    );
    let last_id = offer_id(&g);
    let cancelled = play(g, 0, T::Cancel { id: last_id });
    let posted = play(
        cancelled,
        0,
        resources(R::ore(1), R::gold(1), TradeMode::LeaveOpen),
    );
    assert_eq!(posted.trade_offers.len(), 8);
}

#[test]
fn accepted_leave_open_replays_without_independent_metadata_history() {
    for mode in [TeamMode::Opposite, TeamMode::Adjacent] {
        let initial = game(mode);
        let from = initial.active_player();
        let to = if from % 2 == 0 { from + 1 } else { from - 1 };
        let give_id = initial.players[from].objective_cards[0];
        let take_id = *initial.players[to]
            .objective_cards
            .iter()
            .find(|&&id| id != give_id)
            .expect("different seed-derived teammate objective");
        let give = side(R::empty(), vec![HandCard::ObjectiveCard(give_id)]);
        let take = side(R::empty(), vec![HandCard::ObjectiveCard(take_id)]);
        let cursor = game_api::log_length(&initial);
        let posted = play(
            initial.clone(),
            from,
            T::Post {
                to,
                give,
                take,
                mode: TradeMode::LeaveOpen,
            },
        );
        assert_eq!(posted.log_index, initial.log_index);
        assert_eq!(game_api::log_length(&posted), cursor);
        // Metadata can disappear from the replay log; acceptance must carry
        // both sides of the actual exchange so replay doesn't depend on it.
        let mut turn = posted;
        while turn.current_player_index != to {
            turn = end(turn);
        }
        let before_accept = game_api::log_length(&turn);
        let id = offer_id(&turn);
        let accepted = play(turn, to, T::Respond { id, accept: true });
        assert_eq!(game_api::log_length(&accepted), before_accept + 1);
        assert!(accepted.players[to].objective_cards.contains(&give_id));
        assert!(accepted.players[from].objective_cards.contains(&take_id));
        let saved = serde_json::to_value(accepted.cloned_data()).unwrap();
        let full = replay(
            serde_json::from_value::<ReplayGameData>(saved.clone()).unwrap(),
            None,
        )
        .expect("accepted unlogged offer must reconstruct from accepted log entry");
        assert_eq!(
            full.players[to].objective_cards,
            accepted.players[to].objective_cards
        );
        assert_eq!(
            full.players[from].objective_cards,
            accepted.players[from].objective_cards
        );
        assert_eq!(full.next_trade_id, accepted.next_trade_id);
        let partial = replay(
            serde_json::from_value::<ReplayGameData>(saved).unwrap(),
            Some(before_accept),
        )
        .expect("partial replay just before accepted offer");
        assert_eq!(
            partial.players[to].objective_cards,
            initial.players[to].objective_cards
        );
        assert_eq!(
            partial.players[from].objective_cards,
            initial.players[from].objective_cards
        );
    }
}

#[test]
fn overflowing_resource_gains_waste_normally_but_token_counters_cannot_wrap() {
    let mut g = stocked();
    g.players[0].resource_limit = R::new(4, 4, 4, 4, 4, 4, 4);
    g.players[1].resource_limit = R::new(4, 4, 4, 4, 4, 4, 4);
    let posted = play(g, 0, resources(R::food(1), R::wood(1), TradeMode::AskNow));
    let id = offer_id(&posted);
    let accepted = play(posted, 1, T::Respond { id, accept: true });
    assert_eq!(accepted.players[0].resources.food, 3);
    assert_eq!(
        accepted.players[0].resources.wood, 4,
        "incoming wood above cap is wasted"
    );
    assert_eq!(accepted.players[1].resources.wood, 3);
    assert_eq!(
        accepted.players[1].resources.food, 4,
        "incoming food above cap is wasted"
    );

    let mut g = stocked();
    g.players[0].resources.mood_tokens = u8::MAX;
    reject(
        &g,
        0,
        resources(
            R::culture_tokens(1),
            R::mood_tokens(1),
            TradeMode::LeaveOpen,
        ),
    );
    g.players[0].resources.mood_tokens = 4;
    g.players[1].resources.culture_tokens = u8::MAX;
    reject(
        &g,
        0,
        resources(
            R::culture_tokens(1),
            R::mood_tokens(1),
            TradeMode::LeaveOpen,
        ),
    );
}

#[test]
fn independent_marks_and_open_offers_remain_editable_during_immediate_prompt() {
    let mut g = stocked();
    let (a, b) = cards(&mut g);
    let pending = play(g, 0, resources(R::food(1), R::wood(1), TradeMode::AskNow));
    let prompt_id = offer_id(&pending);
    let before = (
        pending.log_index,
        pending.actions_left,
        pending.current_player_index,
        pending.round,
    );
    let marked = play(
        pending,
        1,
        T::Mark {
            card: b[0].clone(),
            marked: true,
        },
    );
    let open = play(
        marked,
        0,
        T::Post {
            to: 1,
            give: side(R::empty(), vec![a[0].clone()]),
            take: side(R::empty(), vec![b[0].clone()]),
            mode: TradeMode::LeaveOpen,
        },
    );
    assert_eq!(
        (
            open.log_index,
            open.actions_left,
            open.current_player_index,
            open.round
        ),
        before
    );
    assert_eq!(open.trade_offers.len(), 2);
    assert!(open.trade_offers.iter().any(|o| o.id == prompt_id));
    let resolved = play(
        open,
        1,
        T::Respond {
            id: prompt_id,
            accept: false,
        },
    );
    assert_eq!(resolved.trade_offers.len(), 1);
    assert_eq!(resolved.trade_offers[0].mode, TradeMode::LeaveOpen);
    assert_eq!(resolved.current_player_index, 0);
}

#[test]
fn swapped_objective_listener_follows_new_owner_into_real_recruit_event() {
    use server::advance::Advance;
    use server::content::persistent_events::PersistentEventRequest;
    use server::recruit::Recruit;
    use server::unit::Units;

    let mut g = stocked();
    g.players[0].objective_cards = vec![1]; // Draft listens to recruit events.
    g.players[1].objective_cards = vec![10];
    g.players[1].advances.insert(Advance::Draft);
    g.players[1].resources.mood_tokens = 10;
    g = Game::from_data(g.cloned_data(), Cache::new(&g.options), GameContext::Play);
    g.current_player_index = 0;
    let give = HandCard::ObjectiveCard(1);
    let take = HandCard::ObjectiveCard(10);
    g = play(
        g,
        1,
        T::Mark {
            card: take.clone(),
            marked: true,
        },
    );
    let swapped = play(
        g,
        0,
        T::Swap {
            with: 1,
            give: give.clone(),
            take,
        },
    );
    assert!(!has_card(&swapped, 0, &give));
    assert!(has_card(&swapped, 1, &give));
    let mut turn = swapped;
    turn.current_player_index = 1;
    let city = turn.players[1].cities[0].position;
    let recruit = Action::Playing(PlayingAction::Recruit(Recruit::new(
        &Units::new(0, 1, 0, 0, 0, None),
        city,
        R::mood_tokens(1),
    )));
    let first = try_execute_action(turn, recruit.clone(), 1).expect("first Draft recruit");
    let second = try_execute_action(first, recruit, 1).expect("second Draft recruit");
    let handler = second
        .current_event_handler()
        .expect("transferred Draft listener must offer a claim");
    let PersistentEventRequest::SelectHandCards(request) = &handler.request else {
        panic!("expected a Draft objective choice")
    };
    assert!(request.description.contains("Draft"));
    assert!(request.choices.contains(&give));
    assert!(second.players[0].completed_objectives.is_empty());
    let claimed = try_execute_action(
        second,
        Action::Response(
            server::content::persistent_events::EventResponse::SelectHandCards(vec![give]),
        ),
        1,
    )
    .expect("new owner claims the transferred Draft objective");
    assert!(
        claimed.players[1]
            .completed_objectives
            .iter()
            .any(|o| o.card == 1 && o.name == "Draft")
    );
    assert!(claimed.players[0].completed_objectives.is_empty());
}

#[test]
fn transferred_status_objective_invalidates_saved_early_choice_immediately() {
    use server::content::persistent_events::EventResponse;
    use server::early_choices;

    let mut g = stocked();
    g.players[0].objective_cards = vec![11];
    g.players[1].objective_cards = vec![10]; // Optimized Storage: 3 food, ore and wood
    g = Game::from_data(g.cloned_data(), Cache::new(&g.options), GameContext::Play);
    let offered = early_choices::offers(&g, 1);
    let target = offered
        .iter()
        .find(|o| o.title == "Optimized Storage")
        .expect("teammate can precommit a qualifying status objective");
    let key = target.key.clone();
    let response = EventResponse::SelectHandCards(vec![HandCard::ObjectiveCard(10)]);
    assert!(target.options.iter().any(|o| o.response == response));
    early_choices::save(&mut g, 1, &key, Some(response)).unwrap();
    assert_eq!(g.early_choices.len(), 1);
    let posted = play(
        g,
        0,
        T::Post {
            to: 1,
            give: side(R::empty(), vec![HandCard::ObjectiveCard(11)]),
            take: side(R::empty(), vec![HandCard::ObjectiveCard(10)]),
            mode: TradeMode::AskNow,
        },
    );
    let id = offer_id(&posted);
    let swapped = play(posted, 1, T::Respond { id, accept: true });
    assert!(swapped.players[0].objective_cards.contains(&10));
    assert!(!swapped.players[1].objective_cards.contains(&10));
    assert!(
        swapped
            .early_choices
            .iter()
            .all(|c| c.player != 1 || c.key != key)
    );
}

#[test]
fn terror_regime_completion_on_normal_action_prunes_offers_and_marks() {
    use server::city::{City, MoodState};
    use server::position::Position;

    let mut g = stocked();
    g.players[0].objective_cards = vec![29];
    g.players[1].objective_cards = vec![10];
    g = Game::from_data(g.cloned_data(), Cache::new(&g.options), GameContext::Play);
    for pos in ["A1", "C1", "D1", "E1"] {
        let mut city = City::new(0, Position::from_offset(pos));
        city.mood_state = MoodState::Angry;
        g.players[0].cities.push(city);
    }
    let card = HandCard::ObjectiveCard(29);
    g = play(
        g,
        0,
        T::Mark {
            card: card.clone(),
            marked: true,
        },
    );
    g = play(
        g,
        0,
        T::Post {
            to: 1,
            give: side(R::empty(), vec![card.clone()]),
            take: side(R::empty(), vec![HandCard::ObjectiveCard(10)]),
            mode: TradeMode::LeaveOpen,
        },
    );
    assert_eq!((g.trade_offers.len(), g.trade_marks.len()), (1, 1));
    // A real regular action, rather than a metadata trade, runs after_action.
    let done = try_execute_action(
        g,
        Action::Playing(PlayingAction::Collect(server::collect::Collect::new(
            Position::from_offset("C2"),
            vec![server::collect::PositionCollection::new(
                Position::from_offset("B1"),
                R::wood(1),
            )],
            server::playing_actions::PlayingActionType::Collect,
        ))),
        0,
    )
    .expect("ordinary city collection");
    assert!(
        done.players[0]
            .completed_objectives
            .iter()
            .any(|o| o.card == 29 && o.name == "Terror Regime")
    );
    assert!(!done.players[0].objective_cards.contains(&29));
    assert!(
        done.trade_offers.is_empty(),
        "the now-unpayable offer must disappear after the action"
    );
    assert!(
        done.trade_marks.is_empty(),
        "the consumed card's mark must disappear after the action"
    );
}

#[test]
fn web_trade_can_post_reflects_draft_drop_and_prompt_metadata_permissions() {
    let g = stocked();
    assert_eq!(web_view::view(&g, Some(0))["teamTrading"]["canPost"], true);
    // A real draft is the eligibility gate, not merely the phase display.
    let mut draft = game_api::init(
        4,
        "trading-draft".into(),
        GameOptions {
            teams: TeamMode::Opposite,
            civilization: server::game::CivSetupOption::DraftThree,
            ..GameOptions::default()
        },
    );
    assert!(draft.civilization_draft.is_some());
    assert_eq!(
        web_view::view(&draft, Some(0))["teamTrading"]["canPost"],
        false
    );
    draft = game_api::drop_player(draft, 1);
    assert!(game_api::cancelled(&draft));
    assert_eq!(
        web_view::view(&draft, Some(0))["teamTrading"]["canPost"],
        false
    );
    let mut later = g.clone();
    later.age = 2;
    let dropped = game_api::drop_player(later, 1);
    assert_eq!(
        web_view::view(&dropped, Some(0))["teamTrading"]["canPost"],
        false
    );
    let teammate_card = HandCard::ActionCard(g.players[1].action_cards[0]);
    let pending = play(g, 0, resources(R::food(1), R::wood(1), TradeMode::AskNow));
    for seat in [0, 1] {
        assert_eq!(
            web_view::view(&pending, Some(seat))["teamTrading"]["canPost"],
            true
        );
    }
    let marked = play(
        pending,
        1,
        T::Mark {
            card: teammate_card,
            marked: true,
        },
    );
    assert_eq!(
        web_view::view(&marked, Some(0))["teamTrading"]["marks"]
            .as_array()
            .unwrap()
            .len(),
        1,
        "teammate marks remain visible during AskNow"
    );
    let posted = play(
        marked,
        0,
        resources(R::ore(1), R::ideas(1), TradeMode::LeaveOpen),
    );
    assert_eq!(posted.trade_offers.len(), 2);
    assert_eq!(
        web_view::view(&posted, Some(0))["teamTrading"]["canPost"],
        true
    );
}

#[test]
fn preapproved_card_post_is_one_atomic_commit_without_spending_an_ask() {
    let mut g = stocked();
    let (own, teammate) = cards(&mut g);
    // Two of the same category, plus a different category: every requested
    // exact card must be marked; a single settlement counts against trade cap.
    let own_cards = vec![
        own[0].clone(),
        HandCard::ActionCard(g.players[0].action_cards[1]),
        own[1].clone(),
    ];
    let requested = vec![
        teammate[0].clone(),
        HandCard::ActionCard(g.players[1].action_cards[1]),
        teammate[1].clone(),
    ];
    g = Game::from_data(g.cloned_data(), Cache::new(&g.options), GameContext::Play);
    for card in &requested {
        g = play(
            g,
            1,
            T::Mark {
                card: card.clone(),
                marked: true,
            },
        );
    }
    let post = |mode| T::Post {
        to: 1,
        give: side(R::empty(), own_cards.clone()),
        take: side(R::empty(), requested.clone()),
        mode,
    };
    assert!(!server::team_trading::is_metadata(
        &g,
        &post(TradeMode::AskNow)
    ));
    assert!(server::team_trading::is_metadata(
        &g,
        &post(TradeMode::LeaveOpen)
    ));
    let open = play(g.clone(), 0, post(TradeMode::LeaveOpen));
    assert_eq!(open.trade_offers.len(), 1);
    assert_eq!(game_api::log_length(&open), game_api::log_length(&g));
    assert_eq!(open.trade_marks.len(), requested.len());

    g.trade_asks_this_turn = server::team_trading::MAX_ASK_NOW_PER_TURN;
    let before_log = game_api::log_length(&g);
    let clocks = server::timing::time_increments(&g);
    let settled =
        server::board_history::execute(g.clone(), Action::Trade(post(TradeMode::AskNow)), 0)
            .unwrap();
    assert!(settled.trade_offers.is_empty());
    assert!(settled.trade_marks.is_empty());
    assert_eq!(settled.trade_asks_this_turn, g.trade_asks_this_turn);
    assert_eq!(game_api::log_length(&settled), before_log + 1);
    assert_eq!(
        server::team_trading::completed_trades_this_turn(&settled),
        1
    );
    assert_eq!(
        settled.board_history.frames.last().unwrap().cursor,
        game_api::log_length(&settled)
    );
    assert_eq!(server::timing::time_increments(&settled), clocks);
    assert_eq!(settled.active_players(), vec![0]);
    assert!(settled.can_undo());
    let undone = try_execute_action(settled.clone(), Action::Undo, 0).unwrap();
    assert!(
        undone.trade_marks.is_empty(),
        "consumed marks must not be regranted"
    );
    assert_eq!(undone.players[0].action_cards, g.players[0].action_cards);
    assert_eq!(undone.players[1].action_cards, g.players[1].action_cards);
    assert!(undone.can_redo());
    let redone = try_execute_action(undone, Action::Redo, 0).unwrap();
    assert_eq!(
        redone.players[0].action_cards,
        settled.players[0].action_cards
    );
    assert_eq!(
        redone.players[1].action_cards,
        settled.players[1].action_cards
    );
    assert!(own_cards.iter().all(|c| match c {
        HandCard::ActionCard(id) => settled.players[1].action_cards.contains(id),
        HandCard::ObjectiveCard(id) => settled.players[1].objective_cards.contains(id),
        _ => false,
    }));
    assert!(requested.iter().all(|c| match c {
        HandCard::ActionCard(id) => settled.players[0].action_cards.contains(id),
        HandCard::ObjectiveCard(id) => settled.players[0].objective_cards.contains(id),
        _ => false,
    }));
    for viewer in [None, Some(0), Some(1), Some(2)] {
        let public = game_api::platform_log_slice(
            &settled,
            &server::log::LogSliceOptions {
                player: viewer,
                start: before_log,
                end: None,
            },
        );
        assert_eq!(public.len(), 1);
        assert_eq!(public[0].action, &Action::Trade(T::Cancel { id: 0 }));
    }
}

#[test]
fn preapproved_post_requires_all_marks_and_pure_cards_even_at_ask_quota() {
    let mut g = stocked();
    let (own, teammate) = cards(&mut g);
    let requested = vec![
        teammate[0].clone(),
        HandCard::ActionCard(g.players[1].action_cards[1]),
    ];
    let give = vec![
        own[0].clone(),
        HandCard::ActionCard(g.players[0].action_cards[1]),
    ];
    g = play(
        g,
        1,
        T::Mark {
            card: requested[0].clone(),
            marked: true,
        },
    );
    let post = |give_resources, take_resources, mode| T::Post {
        to: 1,
        give: side(give_resources, give.clone()),
        take: side(take_resources, requested.clone()),
        mode,
    };
    let partial = play(
        g.clone(),
        0,
        post(R::empty(), R::empty(), TradeMode::AskNow),
    );
    assert_eq!(partial.trade_offers.len(), 1);
    assert_eq!(partial.trade_asks_this_turn, 1);
    let mixed = play(
        g.clone(),
        0,
        post(R::food(1), R::wood(1), TradeMode::AskNow),
    );
    assert_eq!(mixed.trade_offers.len(), 1);
    assert_eq!(mixed.trade_asks_this_turn, 1);
    g = play(
        g,
        1,
        T::Mark {
            card: requested[1].clone(),
            marked: true,
        },
    );
    let mixed = play(
        g.clone(),
        0,
        post(R::mood_tokens(1), R::culture_tokens(1), TradeMode::AskNow),
    );
    assert_eq!(mixed.trade_offers.len(), 1);
    assert_eq!(mixed.trade_asks_this_turn, 1);
    g.trade_asks_this_turn = server::team_trading::MAX_ASK_NOW_PER_TURN;
    let capabilities = &web_view::view(&g, Some(0))["teamTrading"];
    assert_eq!(capabilities["canAskNow"], false);
    assert_eq!(capabilities["canSwap"], true);
    assert_eq!(capabilities["canPost"], true);
    reject(&g, 0, post(R::food(1), R::wood(1), TradeMode::AskNow));
    let unmarked = play(
        g.clone(),
        1,
        T::Mark {
            card: requested[1].clone(),
            marked: false,
        },
    );
    reject(
        &unmarked,
        0,
        post(R::empty(), R::empty(), TradeMode::AskNow),
    );
    reject(&g, 2, post(R::empty(), R::empty(), TradeMode::AskNow));
    let settled = play(g, 0, post(R::empty(), R::empty(), TradeMode::AskNow));
    assert_eq!(
        settled.trade_asks_this_turn,
        server::team_trading::MAX_ASK_NOW_PER_TURN
    );
    assert!(settled.trade_offers.is_empty());
    reject(&settled, 0, post(R::empty(), R::empty(), TradeMode::AskNow));
}

#[test]
fn preapproved_post_replays_from_seed_without_transient_marks() {
    let g = game(TeamMode::Opposite);
    let from = g.active_player();
    let to = from ^ 1;
    let give = HandCard::ObjectiveCard(g.players[from].objective_cards[0]);
    let take = HandCard::ObjectiveCard(
        *g.players[to]
            .objective_cards
            .iter()
            .find(|id| **id != g.players[from].objective_cards[0])
            .unwrap(),
    );
    let marked = play(
        g.clone(),
        to,
        T::Mark {
            card: take.clone(),
            marked: true,
        },
    );
    let settled = server::board_history::execute(
        marked,
        Action::Trade(T::Post {
            to,
            give: side(R::empty(), vec![give]),
            take: side(R::empty(), vec![take]),
            mode: TradeMode::AskNow,
        }),
        from,
    )
    .unwrap();
    let history = serde_json::to_value(settled.cloned_data()).unwrap();
    let replayed = replay(serde_json::from_value(history.clone()).unwrap(), None).unwrap();
    assert_eq!(
        settled.players[from].objective_cards,
        replayed.players[from].objective_cards
    );
    assert_eq!(
        settled.players[to].objective_cards,
        replayed.players[to].objective_cards
    );
    assert!(replayed.trade_marks.is_empty());
    assert!(replayed.can_undo());
    let rewind = try_execute_action(replayed, Action::Undo, from).unwrap();
    assert_eq!(
        rewind.players[from].objective_cards,
        g.players[from].objective_cards
    );
    assert_eq!(
        rewind.players[to].objective_cards,
        g.players[to].objective_cards
    );
    let earlier = replay(
        serde_json::from_value(history).unwrap(),
        Some(game_api::log_length(&g)),
    )
    .unwrap();
    assert_eq!(
        earlier.players[from].objective_cards,
        g.players[from].objective_cards
    );
}

#[test]
fn automatic_trade_undo_keeps_newer_metadata_and_revoked_consent_blocks_redo() {
    for swap in [false, true] {
        let mut g = stocked();
        let (own, teammate) = cards(&mut g);
        let give = own[0].clone();
        let take = teammate[0].clone();
        let unrelated = teammate[1].clone();
        g = play(
            g,
            1,
            T::Mark {
                card: take.clone(),
                marked: true,
            },
        );
        let settled = if swap {
            play(
                g.clone(),
                0,
                T::Swap {
                    with: 1,
                    give: give.clone(),
                    take: take.clone(),
                },
            )
        } else {
            play(
                g.clone(),
                0,
                T::Post {
                    to: 1,
                    give: side(R::empty(), vec![give.clone()]),
                    take: side(R::empty(), vec![take.clone()]),
                    mode: TradeMode::AskNow,
                },
            )
        };
        assert!(settled.can_undo());
        // A subsequent teammate edit stays live, and the monotonic revision
        // prevents a recorded exchange being replayed after permissions change.
        let updated = play(
            settled,
            1,
            T::Mark {
                card: unrelated.clone(),
                marked: true,
            },
        );
        let undone = try_execute_action(updated, Action::Undo, 0).unwrap();
        assert_eq!(undone.players[0].action_cards, g.players[0].action_cards);
        assert_eq!(undone.players[1].action_cards, g.players[1].action_cards);
        assert_eq!(undone.trade_marks.len(), 1);
        assert_eq!(undone.trade_marks[0].card, unrelated);
        assert!(!undone.trade_marks.iter().any(|m| m.card == take));
        assert!(!undone.can_redo());
        reject(
            &undone,
            0,
            T::Swap {
                with: 1,
                give: give.clone(),
                take: take.clone(),
            },
        );
        assert!(try_execute_action(undone, Action::Redo, 0).is_err());
    }
}

#[test]
fn old_swap_commit_without_revision_keeps_historical_replay_compatibility() {
    let mut g = game(TeamMode::Opposite);
    let from = g.active_player();
    let to = from ^ 1;
    let give = HandCard::ObjectiveCard(g.players[from].objective_cards[0]);
    let take = HandCard::ObjectiveCard(
        *g.players[to]
            .objective_cards
            .iter()
            .find(|id| **id != g.players[from].objective_cards[0])
            .unwrap(),
    );
    g = play(
        g,
        to,
        T::Mark {
            card: take.clone(),
            marked: true,
        },
    );
    let swapped = play(
        g,
        from,
        T::Swap {
            with: to,
            give,
            take,
        },
    );
    let mut saved = serde_json::to_value(swapped.cloned_data()).unwrap();
    let recorded = saved["log"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .flat_map(|age| age["rounds"].as_array_mut().unwrap())
        .flat_map(|round| round["turns"].as_array_mut().unwrap())
        .flat_map(|turn| turn["actions"].as_array_mut().into_iter().flatten())
        .find(|entry| entry["action"]["Trade"].get("SwapCommit").is_some())
        .unwrap();
    recorded["action"]["Trade"]["SwapCommit"]
        .as_object_mut()
        .unwrap()
        .remove("revision");
    let restored = replay(serde_json::from_value(saved).unwrap(), None).unwrap();
    assert_eq!(
        restored.players[from].objective_cards,
        swapped.players[from].objective_cards
    );
    assert!(!restored.can_undo());
}

#[test]
fn consecutive_automatic_trades_support_multi_undo_and_redo_without_new_metadata() {
    let mut g = stocked();
    let (own, teammate) = cards(&mut g);
    let own_next = HandCard::ActionCard(g.players[0].action_cards[1]);
    let teammate_next = HandCard::ActionCard(g.players[1].action_cards[1]);
    for card in [&teammate[0], &teammate_next] {
        g = play(
            g,
            1,
            T::Mark {
                card: card.clone(),
                marked: true,
            },
        );
    }
    let original = g.clone();
    let first = play(
        g,
        0,
        T::Swap {
            with: 1,
            give: own[0].clone(),
            take: teammate[0].clone(),
        },
    );
    let second = play(
        first,
        0,
        T::Post {
            to: 1,
            give: side(R::empty(), vec![own_next]),
            take: side(R::empty(), vec![teammate_next]),
            mode: TradeMode::AskNow,
        },
    );
    let after_one = try_execute_action(second.clone(), Action::Undo, 0).unwrap();
    let before_both = try_execute_action(after_one, Action::Undo, 0).unwrap();
    assert_eq!(
        before_both.players[0].action_cards,
        original.players[0].action_cards
    );
    assert_eq!(
        before_both.players[1].action_cards,
        original.players[1].action_cards
    );
    assert!(before_both.trade_marks.is_empty());
    assert!(before_both.can_redo());
    let redone_once = try_execute_action(before_both, Action::Redo, 0).unwrap();
    assert!(redone_once.can_redo());
    let redone_twice = try_execute_action(redone_once, Action::Redo, 0).unwrap();
    assert_eq!(
        redone_twice.players[0].action_cards,
        second.players[0].action_cards
    );
    assert_eq!(
        redone_twice.players[1].action_cards,
        second.players[1].action_cards
    );
    assert_eq!(
        server::team_trading::completed_trades_this_turn(&redone_twice),
        2
    );
}
