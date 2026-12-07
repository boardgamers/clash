use crate::advance_ui::{AdvanceState, show_advance_menu};
use crate::client_state::{ActiveDialog, NO_UPDATE, RenderResult, StateUpdate};
use crate::dialog_ui::{BaseOrCustomDialog, OkTooltip, cancel_button_with_tooltip, ok_button};
use crate::layout_ui::{bottom_center_anchor, bottom_centered_text, icon_pos};
use crate::multiline::MultilineText;
use crate::payment_ui::{Payment, multi_payment_dialog, payment_dialog};
use crate::player_ui::choose_player_dialog;
use crate::render_context::RenderContext;
use crate::select_ui::HighlightType;
use crate::tooltip::show_tooltip_for_circle;
use crate::unit_ui::{UnitSelection, add_unit_description, draw_unit_type};
use itertools::Itertools;
use macroquad::math::vec2;
use server::action::Action;
use server::content::persistent_events::{
    AdvanceRequest, EventResponse, MultiRequest, PlayerRequest, SelectedStructure, UnitTypeRequest,
    UnitsRequest, is_selected_structures_valid,
};
use server::cultural_influence::InfluenceCultureAttempt;
use server::game::Game;
use server::playing_actions::PlayingAction;
use server::position::Position;
use server::resource_pile::ResourcePile;
use server::structure::Structure;
use server::unit::{Unit, validate_units_selection};

pub(crate) fn custom_phase_payment_dialog(
    rc: &RenderContext,
    payments: &[Payment<String>],
) -> RenderResult {
    let update = multi_payment_dialog(
        rc,
        payments,
        |p| ActiveDialog::PaymentRequest(p.clone()),
        payments.len() == 1 && payments[0].optional,
        |p| StateUpdate::response(EventResponse::Payment(p.clone())),
    );
    if matches!(&update, Err(u) if matches!(**u, StateUpdate::Cancel)) {
        return StateUpdate::response(EventResponse::Payment(vec![ResourcePile::empty()]));
    }
    update
}

pub(crate) fn payment_reward_dialog(rc: &RenderContext, payment: &Payment<String>) -> RenderResult {
    payment_dialog(
        rc,
        payment,
        false,
        |p| ActiveDialog::ResourceRewardRequest(p.clone()),
        |p| StateUpdate::response(EventResponse::ResourceReward(p)),
    )
}

pub(crate) fn advance_reward_dialog(
    rc: &RenderContext,
    r: &AdvanceRequest,
    name: &str,
) -> RenderResult {
    let possible = &r.choices;
    show_advance_menu(
        rc,
        &format!("Select advance for {name}"),
        |a, _| {
            if possible.contains(&a.advance) {
                AdvanceState::Available
            } else if rc.shown_player.has_advance(a.advance) {
                AdvanceState::Owned
            } else {
                AdvanceState::Unavailable
            }
        },
        |a| {
            StateUpdate::execute_with_confirm(
                vec![format!("Select {}?", a.name)],
                Action::Response(EventResponse::SelectAdvance(a.advance)),
            )
        },
    )
}

pub(crate) fn unit_request_dialog(rc: &RenderContext, r: &UnitTypeRequest) -> RenderResult {
    bottom_centered_text(rc, &r.description);

    let c = &r.choices;
    let anchor = bottom_center_anchor(rc) + vec2(0., 60.);
    for (i, u) in c.iter().enumerate() {
        let x = (c.len() - i) as i8 - 1;
        let center = icon_pos(x, -2) + anchor;

        if draw_unit_type(rc, HighlightType::None, center, *u, r.player_index, 20.) {
            return StateUpdate::response(EventResponse::SelectUnitType(*u));
        }
        let mut tooltip = MultilineText::of(rc, &u.name(rc.game));
        add_unit_description(rc, &mut tooltip, *u);
        show_tooltip_for_circle(rc, &tooltip, center, 20.);
    }
    NO_UPDATE
}

#[derive(Clone, Debug)]
pub(crate) struct UnitsSelection {
    pub player: usize,
    pub selection: MultiSelection<u32>,
}

impl UnitsSelection {
    pub(crate) fn new(r: &UnitsRequest) -> Self {
        UnitsSelection {
            player: r.player,
            selection: MultiSelection::new(r.request.clone()),
        }
    }
}

impl UnitSelection for UnitsSelection {
    fn selected_units_mut(&mut self) -> &mut Vec<u32> {
        &mut self.selection.selected
    }

    fn can_select(&self, _game: &Game, unit: &Unit) -> bool {
        self.selection.request.choices.contains(&unit.id)
    }

    fn player_index(&self) -> usize {
        self.player
    }
}

pub(crate) fn select_units_dialog(rc: &RenderContext, s: &UnitsSelection) -> RenderResult {
    let selected = &s.selection.selected;
    bottom_centered_text(
        rc,
        format!(
            "{}: {} units selected",
            s.selection.request.description,
            selected.len()
        )
        .as_str(),
    );

    if ok_button(
        rc,
        multi_select_tooltip_from_error(
            &s.selection,
            s.selection.is_valid(),
            "units",
            validate_units_selection(selected, rc.game, rc.shown_player).err(),
        ),
    ) {
        StateUpdate::response(EventResponse::SelectUnits(selected.clone()))
    } else {
        NO_UPDATE
    }
}

#[derive(Clone, Debug)]
pub(crate) struct MultiSelection<T>
where
    T: Clone + PartialEq + Ord,
{
    pub request: MultiRequest<T>,
    pub selected: Vec<T>,
}

impl<T: Clone + PartialEq + Ord> MultiSelection<T> {
    pub(crate) fn new(request: MultiRequest<T>) -> Self {
        MultiSelection {
            request,
            selected: vec![],
        }
    }

    pub(crate) fn is_valid(&self) -> bool {
        self.request.is_valid(&self.selected)
    }

    pub(crate) fn toggle(self, value: T) -> Self {
        if let Some(i) = self.selected.iter().position(|s| s == &value) {
            let mut new = self.clone();
            new.selected.remove(i);
            return new;
        }
        if self.request.choices.contains(&value) {
            let mut new = self.clone();
            new.selected.push(value);
            return new;
        }
        self
    }
}

#[derive(Clone, PartialEq, Eq, Ord, PartialOrd, Debug)]
pub(crate) enum SelectedStructureStatus {
    Valid,
    Warn,
    Invalid,
}

#[derive(Clone, PartialEq, Eq, Ord, PartialOrd, Debug)]
pub(crate) struct SelectedStructureInfo {
    pub position: Position,
    pub(crate) structure: Structure,
    pub status: SelectedStructureStatus,
    pub tooltip: Option<String>,
}

impl SelectedStructureInfo {
    pub(crate) fn new(
        position: Position,
        structure: Structure,
        status: SelectedStructureStatus,
        tooltip: Option<String>,
    ) -> Self {
        SelectedStructureInfo {
            position,
            structure,
            status,
            tooltip,
        }
    }

    pub(crate) fn selected(&self) -> SelectedStructure {
        SelectedStructure::new(self.position, self.structure.clone())
    }

    pub(crate) fn highlight_type(&self) -> HighlightType {
        match self.status {
            SelectedStructureStatus::Valid => HighlightType::Choices,
            SelectedStructureStatus::Warn => HighlightType::Warn,
            SelectedStructureStatus::Invalid => HighlightType::Invalid,
        }
    }
}

pub(crate) fn select_structures_dialog(
    rc: &RenderContext,
    d: Option<&BaseOrCustomDialog>,
    s: &MultiSelection<SelectedStructureInfo>,
) -> RenderResult {
    bottom_centered_text(
        rc,
        format!(
            "{}: {} structures selected",
            s.request.description,
            s.selected.len()
        )
        .as_str(),
    );

    let sel = s
        .selected
        .iter()
        .map(SelectedStructureInfo::selected)
        .collect_vec();
    if ok_button(
        rc,
        multi_select_tooltip(
            s,
            s.request.is_valid(&s.selected) && is_selected_structures_valid(rc.game, &sel),
            "structures (city center must be the last one)",
        ),
    ) {
        if let Some(d) = d {
            if s.selected.is_empty() {
                return StateUpdate::close_dialog();
            }
            StateUpdate::execute(Action::Playing(PlayingAction::InfluenceCultureAttempt(
                InfluenceCultureAttempt::new(s.selected[0].selected(), d.action_type.clone()),
            )))
        } else {
            StateUpdate::response(EventResponse::SelectStructures(sel))
        }
    } else {
        NO_UPDATE
    }
}

pub(crate) fn multi_select_tooltip_from_error<T: Clone + PartialEq + Ord>(
    s: &MultiSelection<T>,
    valid: bool,
    name: &str,
    error: Option<String>,
) -> OkTooltip {
    if valid && let Some(e) = error {
        OkTooltip::Invalid(e)
    } else {
        multi_select_tooltip(s, valid, name)
    }
}

pub(crate) fn multi_select_tooltip<T: Clone + PartialEq + Ord>(
    s: &MultiSelection<T>,
    valid: bool,
    name: &str,
) -> OkTooltip {
    if valid {
        OkTooltip::Valid(format!("Select {name}"))
    } else {
        OkTooltip::Invalid(format!(
            "Need to select {} to {} {name}",
            s.request.needed.start(),
            s.request.needed.end()
        ))
    }
}

pub(crate) fn bool_request_dialog(rc: &RenderContext, description: &str) -> RenderResult {
    bottom_centered_text(rc, description);
    if ok_button(rc, OkTooltip::Valid("OK".to_string())) {
        return bool_answer(true);
    }
    if cancel_button_with_tooltip(rc, "Decline") {
        return bool_answer(false);
    }
    NO_UPDATE
}

fn bool_answer(answer: bool) -> RenderResult {
    StateUpdate::execute(Action::Response(EventResponse::Bool(answer)))
}

pub(crate) fn player_request_dialog(rc: &RenderContext, r: &PlayerRequest) -> RenderResult {
    choose_player_dialog(rc, r, |p| Action::Response(EventResponse::SelectPlayer(p)))
}

pub(crate) fn players_request_dialog(
    rc: &RenderContext,
    s: &MultiSelection<usize>,
) -> RenderResult {
    use crate::layout_ui::{
        ICON_SIZE, bottom_centered_text_with_offset, draw_scaled_icon_with_tooltip,
    };
    let choices = &s.request.choices;
    let h = -50.;
    bottom_centered_text_with_offset(
        rc,
        &format!("{}: {} selected", s.request.description, s.selected.len()),
        vec2(0., choices.len() as f32 * h + 50.),
        &MultilineText::default(),
    );

    for (i, player) in choices.iter().enumerate() {
        let offset = vec2(0., i as f32 * h + 35.);
        let selected = s.selected.contains(player);
        let name = if selected {
            format!("[x] {}", rc.game.player_name(*player))
        } else {
            format!("[ ] {}", rc.game.player_name(*player))
        };
        let tooltip = MultilineText::of(rc, "Click to select");
        bottom_centered_text_with_offset(rc, &name, offset, &tooltip);
        if draw_scaled_icon_with_tooltip(
            rc,
            &rc.assets().ok,
            &tooltip,
            bottom_center_anchor(rc) + offset + vec2(100., -70.),
            ICON_SIZE,
        ) {
            return StateUpdate::open_dialog(ActiveDialog::PlayersRequest(
                s.clone().toggle(*player),
            ));
        }
    }
    if ok_button(rc, multi_select_tooltip(s, s.is_valid(), "players")) {
        StateUpdate::response(EventResponse::SelectPlayers(s.selected.clone()))
    } else {
        NO_UPDATE
    }
}

pub(crate) fn position_request_dialog(
    rc: &RenderContext,
    s: &MultiSelection<Position>,
) -> RenderResult {
    bottom_centered_text(
        rc,
        format!("{}: {} selected", s.request.description, s.selected.len()).as_str(),
    );
    if ok_button(rc, multi_select_tooltip(s, s.is_valid(), "positions")) {
        StateUpdate::response(EventResponse::SelectPositions(s.selected.clone()))
    } else {
        NO_UPDATE
    }
}

pub(crate) fn captives_request_dialog(
    rc: &RenderContext,
    s: &MultiSelection<server::content::persistent_events::Captive>,
) -> RenderResult {
    bottom_centered_text(
        rc,
        &format!("{}: {} selected", s.request.description, s.selected.len()),
    );
    let anchor = bottom_center_anchor(rc) + vec2(0., 60.);
    for (i, captive) in s.request.choices.iter().enumerate() {
        let center = icon_pos((s.request.choices.len() - i) as i8 - 1, -2) + anchor;
        let highlight = if s.selected.contains(captive) {
            HighlightType::Primary
        } else {
            HighlightType::Choices
        };
        if draw_unit_type(rc, highlight, center, captive.unit_type, captive.owner, 20.) {
            return StateUpdate::open_dialog(ActiveDialog::CaptivesRequest(
                s.clone().toggle(captive.clone()),
            ));
        }
        let tooltip = MultilineText::of(
            rc,
            &format!(
                "{}: {}",
                rc.game.player(captive.owner).civilization.name,
                captive.unit_type.name(rc.game)
            ),
        );
        show_tooltip_for_circle(rc, &tooltip, center, 20.);
    }
    if ok_button(rc, multi_select_tooltip(s, s.is_valid(), "captives")) {
        StateUpdate::response(EventResponse::SelectCaptives(s.selected.clone()))
    } else {
        NO_UPDATE
    }
}
