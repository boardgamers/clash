use crate::ability_initializer::AbilityInitializerSetup;
use crate::action_card::discard_action_card;
use crate::advance::Bonus::{CultureToken, MoodToken};
use crate::advance::{Advance, AdvanceBuilder, AdvanceInfo};
use crate::card::{HandCard, HandCardLocation, HandCardType, hand_cards, log_card_transfer};
use crate::city_pieces::Building::Market;
use crate::content::ability::{AbilityBuilder, building_event_origin};
use crate::content::advances::trade_routes::{
    TradeRoute, relevant_trade_route_market_players, trade_route_log,
    trade_route_reward_with_markets, trade_route_uses_pygmalion, uses_trade_route_markets,
};
use crate::content::advances::{AdvanceGroup, AdvanceGroupInfo, advance_group_builder};
use crate::content::civilizations::vikings::add_raid_bonus;
use crate::content::custom_actions::CustomActionType;
use crate::content::custom_actions::CustomActionType::Taxes;
use crate::content::persistent_events::{
    HandCardsRequest, PersistentEventHandler, PersistentEventRequest, PlayersRequest,
    ResourceRewardRequest,
};
use crate::events::EventOrigin;
use crate::game::{Game, GameOptions};
use crate::log::add_start_turn_action_if_needed;
use crate::objective_card::discard_objective_card;
use crate::player::Player;
use crate::player_events::{PersistentEvent, PersistentEvents};
use crate::position::Position;
use crate::resource::{ResourceType, gain_resources};
use crate::resource_pile::ResourcePile;
use crate::special_advance::SpecialAdvance;
use crate::utils::remove_element;
use itertools::Itertools;

const TRADE_ROUTE_ALLOWED_MARKETS_KEY: &str = "trade_route_allowed_markets";
const TRADE_ROUTE_PENDING_ROUTES_KEY: &str = "trade_route_pending_routes";
const TRADE_ROUTE_PYGMALION_KEY: &str = "trade_route_pygmalion";

#[must_use]
pub(crate) fn is_trade_route_markets_handler(h: &PersistentEventHandler) -> bool {
    matches!(h.request, PersistentEventRequest::SelectPlayers(_))
        && matches!(
            h.origin,
            EventOrigin::Advance(Advance::TradeRoutes) | EventOrigin::CivilCard(125)
        )
}

fn clear_trade_route_state(player: &mut Player) {
    player.event_info.remove(TRADE_ROUTE_ALLOWED_MARKETS_KEY);
    player.event_info.remove(TRADE_ROUTE_PENDING_ROUTES_KEY);
    player.event_info.remove(TRADE_ROUTE_PYGMALION_KEY);
}

fn set_allowed_trade_route_markets(player: &mut Player, players: &[usize]) {
    let encoded = players.iter().map(usize::to_string).join(",");
    player
        .event_info
        .insert(TRADE_ROUTE_ALLOWED_MARKETS_KEY.to_string(), encoded);
}

fn allowed_trade_route_markets(player: &Player) -> Option<Vec<usize>> {
    player
        .event_info
        .get(TRADE_ROUTE_ALLOWED_MARKETS_KEY)
        .map(|s| {
            if s.is_empty() {
                vec![]
            } else {
                s.split(',')
                    .filter_map(|part| part.parse::<usize>().ok())
                    .collect()
            }
        })
}

fn set_pending_trade_routes(player: &mut Player, routes: &[TradeRoute]) {
    let encoded = routes
        .iter()
        .map(|r| {
            let unit = r
                .unit_id
                .map_or_else(|| "p".to_string(), |id| id.to_string());
            format!("{unit}:{}-{}", r.from, r.to)
        })
        .join(",");
    player
        .event_info
        .insert(TRADE_ROUTE_PENDING_ROUTES_KEY.to_string(), encoded);
}

fn take_pending_trade_routes(player: &mut Player) -> Option<Vec<TradeRoute>> {
    player
        .event_info
        .remove(TRADE_ROUTE_PENDING_ROUTES_KEY)
        .map(|s| {
            if s.is_empty() {
                return vec![];
            }
            s.split(',')
                .filter_map(|entry| {
                    let (unit, endpoints) = entry.split_once(':')?;
                    let (from, to) = endpoints.split_once('-')?;
                    let unit_id = if unit == "p" {
                        None
                    } else {
                        Some(unit.parse::<u32>().ok()?)
                    };
                    Some(TradeRoute {
                        unit_id,
                        from: Position::from_offset(from),
                        to: Position::from_offset(to),
                    })
                })
                .collect()
        })
}

fn set_trade_route_pygmalion(player: &mut Player, triggered: bool) {
    player.event_info.insert(
        TRADE_ROUTE_PYGMALION_KEY.to_string(),
        if triggered { "true" } else { "false" }.to_string(),
    );
}

fn take_trade_route_pygmalion(player: &mut Player) -> Option<bool> {
    player
        .event_info
        .remove(TRADE_ROUTE_PYGMALION_KEY)
        .map(|v| v == "true")
}

pub(crate) fn economy(options: &GameOptions) -> AdvanceGroupInfo {
    advance_group_builder(
        AdvanceGroup::Economy,
        "Economy",
        options,
        vec![bartering(), trade_routes(), taxes(), currency()],
    )
}

fn currency() -> AdvanceBuilder {
    AdvanceInfo::builder(
        Advance::Currency,
        "Currency",
        "You may collect gold instead of food for Trade Routes and Taxes",
    )
    .with_advance_bonus(CultureToken)
}

fn bartering() -> AdvanceBuilder {
    AdvanceInfo::builder(
        Advance::Bartering,
        "Bartering",
        "Once per turn, discard a card from your hand (action, objective, or wonder) to gain 1 gold or 1 culture token without spending an action.",
    )
    .with_advance_bonus(MoodToken)
    .add_custom_action(
        CustomActionType::Bartering,
        |c| c.once_per_turn().free_action().no_resources(),
        use_bartering,
        |game, p| !hand_cards(p, &HandCardType::get_all(), game).is_empty(),
    )
    .with_unlocked_building(Market)
}

fn use_bartering(b: AbilityBuilder) -> AbilityBuilder {
    b.add_hand_card_request(
        |event| &mut event.custom_action,
        1,
        |game, p, _| {
            Some(HandCardsRequest::new(
                hand_cards(p.get(game), &HandCardType::get_all(), game),
                1..=1,
                "Select a card from your hand to discard",
            ))
        },
        |game, s, _e| match s.choice[0] {
            HandCard::ActionCard(card) => discard_action_card(
                game,
                s.player_index,
                card,
                &s.origin,
                HandCardLocation::DiscardPile,
            ),
            HandCard::ObjectiveCard(card) => discard_objective_card(
                game,
                s.player_index,
                card,
                &s.origin,
                HandCardLocation::DiscardPile,
            ),
            HandCard::Wonder(wonder) => {
                remove_element(&mut game.player_mut(s.player_index).wonder_cards, &wonder)
                    .expect("wonder card must be in hand");
                crate::card::discard_card(
                    |g| &mut g.wonders_discarded,
                    wonder,
                    s.player_index,
                    game,
                );
                log_card_transfer(
                    game,
                    &HandCard::Wonder(wonder),
                    HandCardLocation::Hand(s.player_index),
                    HandCardLocation::DiscardPile,
                    &s.origin,
                );
            }
        },
    )
    .add_resource_request(
        |event| &mut event.custom_action,
        0,
        |_game, p, _| {
            Some(ResourceRewardRequest::new(
                p.reward_options()
                    .sum(1, &[ResourceType::Gold, ResourceType::CultureTokens]),
                "Select a resource to gain".to_string(),
            ))
        },
    )
}

fn taxes() -> AdvanceBuilder {
    AdvanceInfo::builder(
        Advance::Taxes,
        "Taxes",
        "Once per turn, spend 1 action and 1 mood token to gain any mix of food, wood and ore, totaling 1 resource per city you own. With Currency, you may also choose gold. Your cities do not activate.",
    )
    .add_custom_action(
        Taxes,
        |c| {
            c.once_per_turn()
                .action()
                .resources(ResourcePile::mood_tokens(1))
        },
        use_taxes,
        |_, _| true,
    )
}

pub(crate) fn use_taxes(b: AbilityBuilder) -> AbilityBuilder {
    b.add_resource_request(
        |event| &mut event.custom_action,
        0,
        |game, p, _| {
            let player = p.get(game);
            let mut c = vec![ResourceType::Food, ResourceType::Wood, ResourceType::Ore];
            if player.can_use_advance(Advance::Currency) {
                c.insert(0, ResourceType::Gold);
            }
            Some(ResourceRewardRequest::new(
                p.reward_options().sum(player.cities.len() as u8, &c),
                "Select a resource to gain".to_string(),
            ))
        },
    )
}

fn trade_routes() -> AdvanceBuilder {
    add_trade_routes(
        AdvanceInfo::builder(
            Advance::TradeRoutes,
            "Trade Routes",
            "At the beginning of your turn, you gain 1 food for every trade route \
        you can make, to a maximum of 4. A trade route is made between one of your \
        Settlers or Ships and a non-Angry enemy player city within 2 spaces \
        (without counting through unrevealed Regions). Each Settler or Ship can only be paired \
        with one enemy player city. Likewise, each enemy player city must be paired with \
        a different Settler or Ship. In other words, to gain X food you must have at least \
        X Units (Settlers or Ships), each paired with X different enemy cities.",
        ),
        |event| &mut event.turn_start,
    )
}

pub(crate) fn add_trade_routes<E, S, V>(b: S, event: E) -> S
where
    E: Fn(&mut PersistentEvents) -> &mut PersistentEvent<V> + 'static + Clone + Sync + Send,
    S: AbilityInitializerSetup,
    V: Clone + PartialEq,
{
    b.add_players_request(
        event.clone(),
        1,
        |game, p, _| request_trade_route_markets(game, p),
        |game, s, _| {
            set_allowed_trade_route_markets(game.player_mut(s.player_index), &s.choice);
        },
    )
    .add_resource_request_with_response(
        event.clone(),
        0,
        |game, p, _| request_trade_route_reward(game, p),
        |game, s, _| handle_trade_route_response(game, s),
    )
    .add_resource_request(event, -1, |game, p, _| request_pygmalion_bonus(game, p))
}

fn request_trade_route_markets(
    game: &mut Game,
    p: &crate::events::EventPlayer,
) -> Option<PlayersRequest> {
    clear_trade_route_state(p.get_mut(game));
    if !uses_trade_route_markets(game) || !p.get(game).can_use_advance(Advance::TradeRoutes) {
        return None;
    }
    let choices = relevant_trade_route_market_players(game, p.get(game));
    if choices.is_empty() {
        return None;
    }
    add_start_turn_action_if_needed(game, p.index);
    let max = choices.len() as u8;
    Some(PlayersRequest::new(
        choices,
        0..=max,
        "Choose which opponents’ Markets to trade with",
    ))
}

fn request_trade_route_reward(
    game: &mut Game,
    p: &crate::events::EventPlayer,
) -> Option<ResourceRewardRequest> {
    if !p.get(game).can_use_advance(Advance::TradeRoutes) {
        return None;
    }
    add_start_turn_action_if_needed(game, p.index);
    let allowed = allowed_trade_route_markets(p.get(game));
    let Some((reward, routes)) = trade_route_reward_with_markets(game, p, allowed.as_deref())
    else {
        if allowed.is_some() {
            p.log(game, "Skipped trade routes");
        }
        clear_trade_route_state(p.get_mut(game));
        if uses_trade_route_markets(game) {
            set_trade_route_pygmalion(p.get_mut(game), false);
        }
        return None;
    };
    if uses_trade_route_markets(game) {
        set_pending_trade_routes(p.get_mut(game), &routes);
    } else {
        gain_market_bonus(game, &routes);
    }
    Some(ResourceRewardRequest::new(
        reward,
        "Collect trade routes reward".to_string(),
    ))
}

fn handle_trade_route_response(
    game: &mut Game,
    s: &crate::ability_initializer::SelectedWithoutChoices<ResourcePile>,
) {
    let pending = take_pending_trade_routes(game.player_mut(s.player_index));
    let routes = if let Some(routes) = pending {
        gain_market_bonus(game, &routes);
        routes
    } else {
        let allowed = allowed_trade_route_markets(game.player(s.player_index));
        trade_route_reward_with_markets(game, &s.player(), allowed.as_deref())
            .expect("No trade route reward")
            .1
    };
    let log = trade_route_log(game, s.player_index, &routes, s.actively_selected);
    for l in &log {
        s.log(game, l);
    }
    let player_index = s.player_index;
    if game
        .player(player_index)
        .has_special_advance(SpecialAdvance::Raiding)
    {
        add_raid_bonus(game, player_index, &routes);
    }
    let pygmalion = trade_route_uses_pygmalion(game.player(player_index), &routes);
    if uses_trade_route_markets(game) {
        set_trade_route_pygmalion(game.player_mut(player_index), pygmalion);
    }
    game.player_mut(player_index)
        .event_info
        .remove(TRADE_ROUTE_ALLOWED_MARKETS_KEY);
}

fn request_pygmalion_bonus(
    game: &mut Game,
    p: &crate::events::EventPlayer,
) -> Option<ResourceRewardRequest> {
    let recorded = take_trade_route_pygmalion(p.get_mut(game));
    if p.get(game).active_leader() != Some(crate::leader::Leader::Pygmalion) {
        return None;
    }
    let triggered = recorded.unwrap_or_else(|| {
        let routes =
            crate::content::advances::trade_routes::find_trade_routes(game, p.get(game), false);
        trade_route_uses_pygmalion(p.get(game), &routes)
    });
    triggered.then(|| {
        ResourceRewardRequest::new(
            p.reward_options()
                .sum(1, &[ResourceType::Gold, ResourceType::CultureTokens]),
            "Mediterranean Trader · Extra trade income".into(),
        )
    })
}

fn gain_market_bonus(game: &mut Game, routes: &[TradeRoute]) {
    let players = routes
        .iter()
        .filter_map(|r| {
            game.try_get_any_city(r.to).and_then(|c| {
                if c.pieces.market.is_some() {
                    Some(c.player_index)
                } else {
                    None
                }
            })
        })
        .unique()
        .collect_vec();
    for p in players {
        gain_resources(
            game,
            p,
            ResourcePile::gold(1),
            building_event_origin(Market),
        );
    }
}
