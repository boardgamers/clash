use crate::ability_initializer::AbilityInitializerSetup;
use crate::action_card::{ActionCard, discard_action_card};
use crate::card::HandCardLocation;
use crate::content::ability::Ability;
use crate::content::effects::PermanentEffect;
use crate::content::incidents::great_persons::{
    GREAT_PERSON_OFFSET, GreatPersonType, great_person_card,
};
use crate::events::{EventOrigin, EventPlayer};
use crate::game::Game;
use crate::incident::IncidentBuilder;
use crate::player_events::IncidentTarget;
use crate::utils::remove_element_by;
use serde::{Deserialize, Serialize};

pub(crate) const DIPLOMAT_ID: u8 = 57;

pub(crate) fn great_diplomat() -> ActionCard {
    great_person_card::<_>(
        DIPLOMAT_ID,
        GreatPersonType::Public,
        "Great Diplomat",
        "Choose another player. \
        You cannot attack each other, unless the attacker pays the defender 2 culture tokens. \
        Discard this card if either player attacks the other. \
        You may discard the card as a regular action.",
        // action for ending diplomatic relations
        |c| c.action().no_resources(),
        vec![],
        |_game, _player| true,
    )
    .add_simple_persistent_event_listener(
        |e| &mut e.play_action_card,
        0,
        |game, p, _| {
            p.log(game, "Ended diplomatic relations.");
            end_diplomatic_relations_by_owner(game, p.index);
        },
    )
    .build()
}

fn end_diplomatic_relations_by_owner(game: &mut Game, owner: usize) {
    if let Some(PermanentEffect::DiplomaticRelations(relations)) = remove_element_by(
        &mut game.permanent_effects,
        |e| matches!(e, PermanentEffect::DiplomaticRelations(r) if r.active_player == owner),
    ) {
        let partner = relations.passive_player;
        game.add_effect_message(
            &format!("great-diplomat-end-{owner}-{partner}"),
            &format!(
                "{} ended the Great Diplomat treaty with {}.",
                game.player_name(owner),
                game.player_name(partner),
            ),
        );
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct DiplomaticRelations {
    pub active_player: usize,
    pub passive_player: usize,
}

impl DiplomaticRelations {
    pub fn new(active_player: usize, passive_player: usize) -> Self {
        Self {
            active_player,
            passive_player,
        }
    }

    pub fn partner(&self, player: usize) -> Option<usize> {
        if player == self.passive_player {
            Some(self.active_player)
        } else if player == self.active_player {
            Some(self.passive_player)
        } else {
            None
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Negotiations {
    #[serde(flatten)]
    pub relations: DiplomaticRelations,
    pub remaining_turns: usize,
}

pub(crate) fn choose_diplomat_partner(b: IncidentBuilder) -> IncidentBuilder {
    b.add_incident_player_request(
        IncidentTarget::SelectedPlayer,
        "Select a player to be your diplomat partner",
        |_, _, _| true,
        1,
        |game, s, _| {
            s.log(
                game,
                &format!(
                    "Initiated diplomatic relations with {}",
                    game.player_name(s.choice),
                ),
            );
            game.permanent_effects
                .push(PermanentEffect::DiplomaticRelations(
                    DiplomaticRelations::new(s.player_index, s.choice),
                ));
            game.add_effect_message(
                &format!("great-diplomat-start-{}-{}", s.player_index, s.choice),
                &format!(
                    "{} established a Great Diplomat treaty with {}: either player must pay the other 2 culture tokens to attack them, ending the treaty.",
                    game.player_name(s.player_index),
                    game.player_name(s.choice),
                ),
            );
        },
    )
}

pub(crate) fn use_diplomatic_relations() -> Ability {
    Ability::builder("Diplomatic Relations", "")
        .add_simple_persistent_event_listener(
            |e| &mut e.combat_start,
            2,
            |game, _, combat| {
                end_diplomatic_relations_on_attack(game, combat.attacker(), combat.defender());
            },
        )
        .build()
}

pub(crate) fn end_diplomatic_relations_on_attack(
    game: &mut Game,
    attacker: usize,
    defender: usize,
) {
    let Some(PermanentEffect::DiplomaticRelations(relations)) = remove_element_by(
        &mut game.permanent_effects,
        |e| matches!(e, PermanentEffect::DiplomaticRelations(r) if r.partner(attacker) == Some(defender)),
    ) else {
        return;
    };
    let player = EventPlayer::new(
        attacker,
        EventOrigin::Ability("Diplomatic Relations".into()),
    );
    crate::resource::gain_resources(
        game,
        defender,
        crate::resource_pile::ResourcePile::culture_tokens(2),
        player.origin.clone(),
    );
    player.log(
        game,
        &format!(
            "Diplomatic relations with {} ended with a surprise attack.",
            game.player_name(defender),
        ),
    );
    game.add_effect_message(
        &format!("great-diplomat-attack-{attacker}-{defender}"),
        &format!(
            "{} broke the Great Diplomat treaty by attacking {} and paid them 2 culture tokens.",
            game.player_name(attacker),
            game.player_name(defender),
        ),
    );
    let card = DIPLOMAT_ID + GREAT_PERSON_OFFSET;
    if game
        .player(relations.active_player)
        .action_cards
        .contains(&card)
    {
        discard_action_card(
            game,
            relations.active_player,
            card,
            &player.origin,
            HandCardLocation::DiscardPile,
        );
    }
}

pub(crate) fn diplomatic_relations_partner(game: &Game, p: usize) -> Option<usize> {
    game.permanent_effects.iter().find_map(|e| {
        if let PermanentEffect::DiplomaticRelations(d) = e {
            d.partner(p)
        } else {
            None
        }
    })
}

/// Discarding an already active treaty is not playing an Action card.
pub(crate) fn end_diplomatic_relations_action() -> Ability {
    Ability::builder(
        "End diplomatic relations",
        "Discard Great Diplomat and end its agreement. Costs 1 action.",
    )
    .add_custom_action(
        crate::content::custom_actions::CustomActionType::EndDiplomaticRelations,
        |c| c.any_times().action().no_resources(),
        |b| {
            b.add_simple_persistent_event_listener(
                |e| &mut e.custom_action,
                0,
                |game, p, _| {
                    end_diplomatic_relations_by_owner(game, p.index);
                    let card = DIPLOMAT_ID + GREAT_PERSON_OFFSET;
                    if p.get(game).action_cards.contains(&card) {
                        discard_action_card(
                            game,
                            p.index,
                            card,
                            &p.origin,
                            HandCardLocation::DiscardPile,
                        );
                    }
                    p.log(game, "Ended diplomatic relations.");
                },
            )
        },
        |game, p| {
            game.permanent_effects.iter().any(|e| {
                matches!(e, PermanentEffect::DiplomaticRelations(r) if r.active_player == p.index)
            })
        },
    )
    .build()
}
