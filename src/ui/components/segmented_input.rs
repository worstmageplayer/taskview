use super::{
    CONTROL_RADIUS, ERROR_FILL, FIELD_STROKE, FOCUS, HoverStepper, INK, PAPER, RED, StepDelta,
    digits_only, focus_radius, text_selection,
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
    pub(super) compact: bool,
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
            let margin = if spec.compact {
                vec2(3.0, 5.0)
            } else {
                vec2(6.0, 9.0)
            };
            let mut edit = TextEdit::singleline(value)
                .id(spec.id)
                .frame(Frame::NONE)
                .align(Align2::CENTER_CENTER)
                .hint_text(spec.hint)
                .desired_width(spec.width)
                .margin(margin);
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

pub(super) struct SegmentKeyEvents {
    pub(super) has_text_input: bool,
    pub(super) separator_pressed: bool,
    pub(super) backspace_pressed: bool,
    pub(super) right_pressed: bool,
}

pub(super) fn segmented_frame(invalid: bool) -> Frame {
    Frame::new()
        .fill(if invalid { ERROR_FILL } else { PAPER })
        .stroke(Stroke::new(1.0, if invalid { RED } else { FIELD_STROKE }))
        .corner_radius(CONTROL_RADIUS)
        .inner_margin(4)
}

pub(super) fn segmented_frame_compact(invalid: bool) -> Frame {
    Frame::new()
        .fill(if invalid { ERROR_FILL } else { PAPER })
        .stroke(Stroke::new(1.0, if invalid { RED } else { FIELD_STROKE }))
        .corner_radius(CONTROL_RADIUS)
        .inner_margin(Margin::symmetric(4, 3))
}

pub(super) fn segment_key_events(
    ui: &Ui,
    separator_text: &str,
    separator_key: Key,
) -> SegmentKeyEvents {
    ui.input(|input| SegmentKeyEvents {
        has_text_input: input.events.iter().any(|event| {
            matches!(
                event,
                Event::Text(_) | Event::Paste(_) | Event::Ime(ImeEvent::Commit(_))
            )
        }),
        separator_pressed: input
            .events
            .iter()
            .any(|event| matches!(event, Event::Text(text) if text == separator_text))
            || input.key_pressed(separator_key),
        backspace_pressed: input.key_pressed(Key::Backspace),
        right_pressed: input.key_pressed(Key::ArrowRight),
    })
}

pub(super) fn strip_separator_text(ui: &mut Ui, separator_text: &str) {
    ui.input_mut(|input| {
        input
            .events
            .retain(|event| !matches!(event, Event::Text(text) if text == separator_text));
    });
}

pub(super) fn segment_stepper(
    ui: &mut Ui,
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
        response.id,
        anchor,
        up_enabled,
        down_enabled,
        up_label,
        down_label,
    )
    .with_focus(response.has_focus(), suppressed)
    .show(ui)
}
