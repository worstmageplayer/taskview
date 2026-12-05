use super::{
    CONTROL_RADIUS, FOCUS, HoverStepper, INK, StepDelta, digits_only, focus_radius, text_selection,
};
use eframe::egui::{
    text::{CCursor, CCursorRange},
    *,
};

pub(super) struct SegmentSpec<'a> {
    pub(super) id: Id,
    pub(super) label: &'a str,
    pub(super) hint: &'a str,
    pub(super) width: f32,
    pub(super) numeric_only: bool,
    pub(super) char_limit: Option<usize>,
    pub(super) normalize: fn(&mut String),
}

#[allow(clippy::disallowed_types)]
pub(super) fn show_segment(
    ui: &mut Ui,
    value: &mut String,
    spec: SegmentSpec<'_>,
) -> WidgetAtomResponse {
    if spec.numeric_only {
        digits_only(ui, spec.id);
    }
    let segment_radius = CONTROL_RADIUS.saturating_sub(4).max(2);
    let mut output = ui
        .scope(|ui| {
            ui.visuals_mut().selection.bg_fill = text_selection();
            ui.visuals_mut().selection.stroke = Stroke::new(0.0, INK);
            let mut edit = TextEdit::singleline(value)
                .id(spec.id)
                .frame(Frame::NONE)
                .align(Align2::CENTER_CENTER)
                .hint_text(spec.hint)
                .desired_width(spec.width)
                .margin(vec2(6.0, 9.0));
            if let Some(limit) = spec.char_limit {
                edit = edit.char_limit(limit);
            }
            edit.show(ui)
        })
        .inner;
    focus_radius(ui.ctx(), output.response.id, segment_radius);
    if output.response.has_focus() && ui.is_rect_visible(output.response.rect) {
        ui.painter().rect_stroke(
            output.response.rect,
            segment_radius,
            Stroke::new(1.5, FOCUS),
            StrokeKind::Inside,
        );
    }
    super::consume_escape_on_blur(ui, &output.response);
    if output.response.lost_focus() {
        (spec.normalize)(value);
    }
    output.response.widget_info(|| {
        let mut info = WidgetInfo::text_edit(ui.is_enabled(), &*value, &*value, spec.hint);
        info.label = Some(spec.label.to_owned());
        info
    });
    if output.response.gained_focus() {
        output.state.cursor.set_char_range(Some(CCursorRange::two(
            CCursor::new(0),
            CCursor::new(value.chars().count()),
        )));
        output.state.store(ui.ctx(), output.response.id);
    }
    output.response
}

#[allow(clippy::disallowed_types)]
pub(super) fn focus_segment(ctx: &Context, id: Id, text: &str) {
    super::focus_input(ctx, id);
    let mut state = TextEdit::load_state(ctx, id).unwrap_or_default();
    state.cursor.set_char_range(Some(CCursorRange::two(
        CCursor::new(0),
        CCursor::new(text.chars().count()),
    )));
    state.store(ctx, id);
}

#[allow(clippy::too_many_arguments)]
pub(super) fn segment_stepper(
    ui: &mut Ui,
    id: Id,
    response: &WidgetAtomResponse,
    up_enabled: bool,
    down_enabled: bool,
    up_label: &str,
    down_label: &str,
    suppressed: bool,
) -> StepDelta {
    let anchor = Rect::from_min_max(
        pos2(response.rect.left(), response.rect.top() - 4.0),
        pos2(response.rect.right(), response.rect.bottom() + 4.0),
    );
    HoverStepper::new(
        id,
        anchor,
        up_enabled,
        down_enabled,
        up_label,
        down_label,
        response.has_focus(),
        suppressed,
    )
    .show(ui)
}
