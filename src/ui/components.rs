use super::{RepeatUnit, motion, theme::*};
use eframe::egui::*;
use std::sync::Arc;
mod date_input;
mod hover_stepper;
pub(super) mod icons;
mod notification;
mod segmented_input;
mod task_card;
mod time_input;
pub(super) use date_input::DateInput;
use hover_stepper::{HoverStepper, StepDelta};
pub(super) use icons::{Icon, IconWeight};
pub(super) use notification::{Notification, NotificationEvent, NotificationStack};
pub(super) use task_card::{
    TaskCompletion, TaskView, TextMeasurer, draw_event, draw_reminder, draw_task,
    draw_timeline_event, draw_timeline_reminder, draw_timeline_task, event_height,
    event_height_in_ctx, event_height_with_measurer, paint_repeat_icon, reminder_height,
    reminder_height_in_ctx, reminder_height_with_measurer, task_height, task_height_in_ctx,
    task_height_with_measurer,
};
pub(super) use time_input::TimeInput;

pub(super) const CONTAINER_PADDING: i8 = 24;
pub(super) const ACTION_HEIGHT: f32 = 38.0;
pub(super) const DIALOG_ACTION_GAP: f32 = 16.0;
const PICKER_GAP: f32 = 6.0;

pub(super) fn balanced_text(ui: &Ui, mut job: text::LayoutJob) -> Arc<Galley> {
    if !job.wrap.max_width.is_finite() {
        return ui.fonts_mut(|fonts| fonts.layout_job(job));
    }
    ui.fonts_mut(|fonts| {
        let mut widest = job.wrap.max_width;
        let original = fonts.layout_job(job.clone());
        if original.elided
            || original
                .rows
                .windows(2)
                .all(|rows| rows[0].ends_with_newline)
        {
            return trim_wrapped_leading_whitespace(fonts, original);
        }
        let score = |galley: &Galley| {
            let (mut widows, mut raggedness) = (0, 0.0);
            for paragraph in galley.rows.split_inclusive(|row| row.ends_with_newline) {
                if let [first, rest @ .., last] = paragraph {
                    let mean = paragraph.iter().map(|row| row.size.x).sum::<f32>()
                        / paragraph.len() as f32;
                    raggedness += (first.size.x - mean).powi(2)
                        + (last.size.x - mean).powi(2)
                        + rest
                            .iter()
                            .map(|row| (row.size.x - mean).powi(2))
                            .sum::<f32>();
                    let mut words = last
                        .glyphs
                        .split(|glyph| glyph.chr.is_whitespace())
                        .filter(|word| !word.is_empty());
                    widows += usize::from(words.next().is_some() && words.next().is_none());
                }
            }
            let split_words = galley
                .rows
                .windows(2)
                .filter(|pair| {
                    !pair[0].ends_with_newline
                        && pair[0]
                            .glyphs
                            .last()
                            .is_some_and(|glyph| glyph.chr.is_alphanumeric())
                        && pair[1]
                            .glyphs
                            .first()
                            .is_some_and(|glyph| glyph.chr.is_alphanumeric())
                })
                .count();
            (split_words, widows, raggedness)
        };
        let mut best = original.clone();
        let mut best_score = score(&best);
        if best_score.0 == 0 && best_score.1 == 0 && best_score.2 <= (widest * 0.08).powi(2) {
            return trim_wrapped_leading_whitespace(fonts, original);
        }
        let mut narrowest = widest * 0.5;

        for _ in 0..4 {
            let middle = (narrowest + widest) * 0.5;
            job.wrap.max_width = middle;
            let candidate = fonts.layout_job(job.clone());
            if !candidate.elided
                && candidate.size().y == original.size().y
                && candidate.rows.len() == original.rows.len()
                && candidate
                    .rows
                    .iter()
                    .zip(&original.rows)
                    .all(|(a, b)| a.ends_with_newline == b.ends_with_newline)
            {
                let candidate_score = score(&candidate);
                if candidate_score < best_score {
                    best = candidate;
                    best_score = candidate_score;
                }
                widest = middle;
            } else {
                narrowest = middle;
            }
        }
        trim_wrapped_leading_whitespace(fonts, best)
    })
}

fn trim_wrapped_leading_whitespace(
    fonts: &mut epaint::FontsView<'_>,
    galley: Arc<Galley>,
) -> Arc<Galley> {
    let needs_trim = galley.rows.windows(2).any(|pair| {
        !pair[0].ends_with_newline
            && pair[1]
                .glyphs
                .first()
                .is_some_and(|glyph| glyph.chr.is_whitespace())
    });
    if !needs_trim {
        return galley;
    }

    let old_text = &galley.job.text;
    let mut new_text = String::with_capacity(old_text.len() + galley.rows.len());
    let mut old_to_new = vec![0usize; old_text.len() + 1];
    let mut chars = old_text.char_indices().peekable();
    let mut prev_ends_with_newline = true;
    let last_row_idx = galley.rows.len().saturating_sub(1);

    for (row_idx, row) in galley.rows.iter().enumerate() {
        let mut remaining_glyphs = row.glyphs.len();
        if row_idx > 0 && !prev_ends_with_newline {
            let leading_ws = row
                .glyphs
                .iter()
                .take_while(|glyph| glyph.chr.is_whitespace())
                .count();
            if leading_ws > 0 {
                let before_newline = new_text.len();
                new_text.push('\n');
                let after_newline = new_text.len();
                for skipped_idx in 0..leading_ws {
                    if let Some((byte_idx, _)) = chars.next() {
                        old_to_new[byte_idx] = if skipped_idx == 0 {
                            before_newline
                        } else {
                            after_newline
                        };
                    }
                }
                remaining_glyphs -= leading_ws;
            }
        }

        if row_idx == last_row_idx && galley.elided {
            for (byte_idx, ch) in chars.by_ref() {
                old_to_new[byte_idx] = new_text.len();
                new_text.push(ch);
            }
            break;
        }

        for _ in 0..remaining_glyphs {
            if let Some((byte_idx, ch)) = chars.next() {
                old_to_new[byte_idx] = new_text.len();
                new_text.push(ch);
            }
        }

        if row.ends_with_newline
            && let Some((byte_idx, ch)) = chars.next()
        {
            old_to_new[byte_idx] = new_text.len();
            new_text.push(ch);
        }

        prev_ends_with_newline = row.ends_with_newline;
    }

    for (byte_idx, ch) in chars {
        old_to_new[byte_idx] = new_text.len();
        new_text.push(ch);
    }
    old_to_new[old_text.len()] = new_text.len();

    let mut new_job = (*galley.job).clone();
    new_job.text = new_text;
    for section in &mut new_job.sections {
        let start = old_to_new[section.byte_range.start.0.min(old_text.len())];
        let end = old_to_new[section.byte_range.end.0.min(old_text.len())];
        section.byte_range = text::ByteIndex(start)..text::ByteIndex(end.max(start));
    }

    fonts.layout_job(new_job)
}

pub(super) fn balanced_label(ui: &mut Ui, text: impl Into<WidgetText>) -> Response {
    let mut job = Arc::unwrap_or_clone(text.into().into_layout_job(
        ui.style(),
        FontSelection::Default,
        ui.text_valign(),
    ));
    job.wrap.max_width = ui.available_width();
    let galley = balanced_text(ui, job);
    ui.label(galley)
}

pub(super) fn dialog(ctx: &Context, id: &str) -> Modal {
    let id = Id::unique(id);
    let remaining = 1.0 - motion::appearance(ctx, id.with("dialog_motion"));
    Modal::new(id)
        .area(Modal::default_area(id).fade_in(false))
        .backdrop_color(modal_backdrop(1.0 - remaining))
        .frame(
            Frame::popup(&ctx.style_of(Theme::Light))
                .inner_margin(CONTAINER_PADDING)
                .corner_radius(DIALOG_RADIUS),
        )
}

fn dialog_footer(body: Rect) -> Rect {
    Rect::from_min_size(
        pos2(body.left(), body.bottom() + DIALOG_ACTION_GAP),
        vec2(body.width(), ACTION_HEIGHT),
    )
}

pub(super) fn scroll_dialog_body(
    ui: &mut Ui,
    id: &str,
    fields: impl FnOnce(&mut Ui),
) -> (Rect, Rect) {
    let padding = f32::from(CONTAINER_PADDING);
    let max_height = (ui.ctx().content_rect().height() - 2.0 * padding).min(780.0);
    let heading_height = ui.next_widget_position().y - ui.min_rect().top();
    let body_limit =
        max_height - 2.0 * padding - heading_height - ACTION_HEIGHT - DIALOG_ACTION_GAP;

    let bounds = Rect::from_min_size(
        ui.next_widget_position(),
        vec2(ui.available_width(), body_limit.max(1.0)),
    );
    let scroll = ui
        .scope_builder(UiBuilder::new().max_rect(bounds), |ui| {
            ScrollArea::vertical()
                .id_salt(id)
                .min_scrolled_height(0.0)
                .auto_shrink([false, true])
                .show(ui, fields)
        })
        .inner;
    paint_scroll_edge_fades(
        ui.painter(),
        scroll.inner_rect,
        BASE,
        true,
        true,
        scroll.state.clamped_offset().y,
        scroll.content_size.y,
    );
    let body = Rect::from_min_size(
        scroll.inner_rect.min,
        vec2(
            ui.available_width(),
            scroll.content_size.y.min(scroll.inner_rect.height()),
        ),
    );
    (body, dialog_footer(body))
}

pub(super) fn field_label(ui: &mut Ui, text: &str) -> Response {
    ui.label(strong_text(text, 14.0).color(INK))
}

pub(super) fn priority_field(ui: &mut Ui, priority: &mut u32, overdue: bool) {
    ui.vertical(|ui| {
        let label = field_label(ui, "Priority");
        ui.horizontal(|ui| {
            priority_stepper(ui, priority, overdue, label.id);
            ui.label(RichText::new("1 is highest").size(12.0).color(MUTED));
        });
    });
}

fn priority_stepper(ui: &mut Ui, priority: &mut u32, overdue: bool, label_id: Id) {
    const FIELD_WIDTH: f32 = 76.0;
    let prev_id_key = ui.make_persistent_id("priority_input_id");
    let focused_before = ui
        .ctx()
        .data(|d| d.get_temp::<Id>(prev_id_key))
        .is_some_and(|id| ui.ctx().memory(|m| m.focused() == Some(id)));
    if focused_before {
        match hover_stepper::consume_arrow_key(ui, *priority > 1, *priority < u32::MAX) {
            StepDelta::Up => *priority = (*priority).saturating_sub(1).max(1),
            StepDelta::Down => *priority = priority.saturating_add(1),
            StepDelta::None => {}
        }
    }
    let (rest, hover, pressed) = task_card_colors(*priority, overdue, false);
    ui.scope(|ui| {
        ui.visuals_mut().button_frame = false;
        ui.visuals_mut().text_edit_bg_color = Some(Color32::TRANSPARENT);
        ui.visuals_mut().selection.bg_fill = text_selection();
        ui.visuals_mut().selection.stroke = Stroke::new(0.0, INK);
        let widgets = &mut ui.visuals_mut().widgets;
        for widget in [
            &mut widgets.noninteractive,
            &mut widgets.inactive,
            &mut widgets.hovered,
            &mut widgets.active,
        ] {
            widget.bg_fill = Color32::TRANSPARENT;
            widget.weak_bg_fill = Color32::TRANSPARENT;
        }
        let background = ui.painter().add(Shape::Noop);
        let input = ui
            .add_sized(
                [FIELD_WIDTH, ACTION_HEIGHT],
                integer_input(DragValue::new(priority).range(1..=u32::MAX)),
            )
            .labelled_by(label_id);
        consume_escape_on_blur(ui, &input);
        ui.ctx()
            .data_mut(|d| d.insert_temp(prev_id_key, input.id));
        let rect = input.rect;
        focus_radius(ui.ctx(), input.id, CONTROL_RADIUS);
        if ui.is_rect_visible(rect) {
            let fill = motion::background(ui, &input, rest, hover, pressed);
            ui.painter().set(background, fill.shape(rect, CONTROL_RADIUS));
            ui.painter().rect_stroke(
                rect,
                CONTROL_RADIUS,
                Stroke::new(1.0, FIELD_STROKE),
                StrokeKind::Inside,
            );
        }
        let delta = HoverStepper::new(
            input.id,
            rect,
            *priority > 1,
            *priority < u32::MAX,
            "Increase Priority",
            "Decrease Priority",
        )
        .with_colors(hover, pressed)
        .show(ui);
        match delta {
            StepDelta::Up => {
                *priority = (*priority).saturating_sub(1).max(1);
                if input.has_focus() {
                    ui.ctx().memory_mut(|m| m.surrender_focus(input.id));
                }
            }
            StepDelta::Down => {
                *priority = priority.saturating_add(1);
                if input.has_focus() {
                    ui.ctx().memory_mut(|m| m.surrender_focus(input.id));
                }
            }
            StepDelta::None => {}
        }
    });
}

pub(super) fn date_offset_field(ui: &mut Ui, days: &mut u32, repeat: bool) -> bool {
    ui.horizontal(|ui| {
        let label = ui.label(if repeat { "Starts In" } else { "Due In" });
        let response = number_field(ui, days, 0..=365000, "Increase Days", "Decrease Days")
            .labelled_by(label.id);
        ui.label(if *days == 1 { "Day" } else { "Days" });
        response.changed()
    })
    .inner
}

pub(super) fn occurrence_count_field(ui: &mut Ui, count: &mut u32, after_weeks: Option<&mut bool>) {
    let response = number_field(ui, count, 1..=u32::MAX, "Increase Count", "Decrease Count");
    match after_weeks {
        Some(weeks) => {
            let text = if *weeks {
                if *count == 1 { "Week" } else { "Weeks" }
            } else if *count == 1 {
                "Task Total"
            } else {
                "Tasks Total"
            };
            let toggle = action(ui, text, ButtonKind::Secondary)
                .on_hover_text("Click to switch between tasks total and weeks");
            if toggle.clicked() {
                *weeks = !*weeks;
            }
            response.labelled_by(toggle.id);
        }
        None => {
            let label = ui.label(if *count == 1 {
                "Task Total"
            } else {
                "Tasks Total"
            });
            response.labelled_by(label.id);
        }
    }
}

fn integer_input(value: DragValue<'_>) -> impl Widget + '_ {
    move |ui: &mut Ui| {
        ui.scope(|ui| {
            ui.visuals_mut().selection.bg_fill = text_selection();
            ui.visuals_mut().selection.stroke = Stroke::new(0.0, INK);
            digits_only(ui, ui.next_auto_id());
            value
                .custom_parser(|text| decimal_digits(text).then_some(text)?.parse().ok())
                .ui(ui)
        })
        .inner
    }
}

fn digits_only(ui: &Ui, id: Id) {
    if !ui.memory(|memory| memory.has_focus(id)) {
        return;
    }

    ui.input_mut(|input| {
        input.events.retain(|event| match event {
            Event::Text(text)
            | Event::Paste(text)
            | Event::Ime(ImeEvent::Preedit { text, .. } | ImeEvent::Commit(text)) => {
                decimal_digits(text)
            }
            Event::AccessKitActionRequest(accesskit::ActionRequest {
                target_node,
                data: Some(accesskit::ActionData::Value(text)),
                ..
            }) if *target_node == id.accesskit_id() => decimal_digits(text),
            _ => true,
        });
    });
}

fn decimal_digits(text: &str) -> bool {
    text.bytes().all(|byte| byte.is_ascii_digit())
}

fn keep_popup_above_modal(ui: &Ui, popup_id: Id) {
    let popup_layer = LayerId::new(Order::Foreground, popup_id);
    if ui.layer_id().order != popup_layer.order {
        return;
    }

    let mut root = ui.layer_id();
    let mut nested = false;
    while let Some(parent) = ui.ctx().memory(|mem| mem.areas().parent_layer(root)) {
        if parent == root {
            break;
        }
        root = parent;
        nested = true;
    }
    ui.ctx().set_sublayer(root, popup_layer);
    if nested {
        ui.ctx()
            .memory_mut(|mem| mem.areas_mut().move_to_top(popup_layer));
    }
}

pub(super) const REPEAT_PANEL_WIDTH: f32 = 424.0;

pub(super) fn repeat_panel(
    ui: &mut Ui,
    open: &mut bool,
    summary: Option<&str>,
    contents: impl FnOnce(&mut Ui) -> Vec<crate::model::Date>,
) -> Option<RepeatAction> {
    let label = field_label(ui, "Repeat");
    let text = summary.unwrap_or("Off");
    let button = surface(
        ui,
        if summary.is_some() || *open {
            SELECTION
        } else {
            PAPER
        },
        |ui| {
            ui.add_sized(
                [ui.available_width(), ACTION_HEIGHT],
                Button::new(text)
                    .right_text("  ")
                    .truncate()
                    .fill(Color32::TRANSPARENT),
            )
            .on_hover_cursor(CursorIcon::PointingHand)
        },
    )
    .labelled_by(label.id);
    dropdown_arrow(ui, &button);
    let close_from_trigger = button.clicked() && *open;
    *open |= button.clicked();
    if !*open {
        return None;
    }
    keep_popup_above_modal(ui, Popup::default_response_id(&button));

    let viewport = ui.ctx().content_rect().shrink(12.0);
    let panel_width = viewport.width().min(REPEAT_PANEL_WIDTH);
    let below = viewport.bottom() - button.rect.bottom() - PICKER_GAP;
    let above = button.rect.top() - viewport.top() - PICKER_GAP;

    let (align, room) = if below >= 320.0 || below >= above {
        (RectAlign::BOTTOM_START, below)
    } else {
        (RectAlign::TOP_START, above)
    };
    let nested_popup_open = Popup::is_any_open(ui.ctx());
    let escape_before = ui.input(|input| input.key_pressed(Key::Escape));
    let popup = Popup::from_response(&button)
        .gap(PICKER_GAP)
        .align(align)
        .align_alternatives(&[])
        .width(panel_width)
        .accessible_name("Repeat Schedule")
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .frame(Frame::NONE);
    let previous_size = popup.get_expected_size();
    if let Some(popup) = popup.show(|ui| {
        ui.set_opacity(1.0);
        let frame = picker_frame(ui)
            .fill(BASE)
            .stroke(Stroke::new(1.0, LINE))
            .inner_margin(12);
        let content_size =
            (vec2(panel_width, room.min(484.0)) - frame.total_margin().sum()).max(Vec2::splat(1.0));
        frame
            .show(ui, |ui| {
                ui.set_max_size(content_size);
                ui.set_width(content_size.x);
                let date_height =
                    ui.fonts_mut(|fonts| fonts.row_height(&FontId::proportional(13.0)));
                let preview_height = ui.text_style_height(&TextStyle::Body)
                    + ui.spacing().item_spacing.y
                    + 2.0 * date_height
                    + 6.0;
                let footer_height = preview_height.max(ACTION_HEIGHT);
                let body_height = content_size.y - footer_height - ui.spacing().item_spacing.y;
                let scroll = ScrollArea::vertical()
                    .max_height(body_height.max(1.0))
                    .min_scrolled_height(0.0)
                    .auto_shrink([false, true])
                    .show(ui, contents);
                paint_scroll_edge_fades(
                    ui.painter(),
                    scroll.inner_rect,
                    PAPER,
                    true,
                    true,
                    scroll.state.clamped_offset().y,
                    scroll.content_size.y,
                );
                let dates = scroll.inner;
                repeat_footer(ui, &dates, summary.is_some())
            })
            .inner
    }) {
        let escape_consumed =
            escape_before && !ui.input(|input| input.key_pressed(Key::Escape));
        if close_from_trigger
            || popup.inner.is_some()
            || (!nested_popup_open && !escape_consumed && popup.response.should_close())
        {
            *open = false;
            if popup.inner.is_some() || ui.input(|input| input.key_pressed(Key::Escape)) {
                button.request_focus();
            }
        } else if align == RectAlign::TOP_START
            && previous_size.is_some_and(|size| (size.y - popup.response.rect.height()).abs() > 1.0)
        {
            ui.ctx()
                .request_discard("Reposition the resized Repeat popup before painting");
        }
        return popup.inner;
    }
    None
}

#[derive(PartialEq, Eq)]
pub(super) enum RepeatAction {
    Done,
    TurnOff,
}

fn repeat_footer(ui: &mut Ui, dates: &[crate::model::Date], active: bool) -> Option<RepeatAction> {
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), ACTION_HEIGHT),
        Layout::left_to_right(Align::Max),
        |ui| {
            if !dates.is_empty() {
                ui.vertical(|ui| {
                    ui.label(strong_text("Upcoming", 14.0).color(INK));
                    Grid::new("repeat_preview")
                        .num_columns(2)
                        .min_row_height(0.0)
                        .spacing(vec2(18.0, 6.0))
                        .show(ui, |ui| {
                            for row in dates.chunks(2) {
                                for date in row {
                                    ui.add(
                                        Label::new(
                                            RichText::new(date.format("%a %-d %b %Y").to_string())
                                                .size(13.0),
                                        )
                                        .extend(),
                                    );
                                }
                                ui.end_row();
                            }
                        });
                });
            }
            ui.with_layout(Layout::right_to_left(Align::Max), |ui| {
                let done = ui
                    .add_enabled_ui(!dates.is_empty(), |ui| {
                        action(ui, "Done", ButtonKind::Secondary)
                    })
                    .inner
                    .clicked();
                let turn_off = active && action(ui, "Turn Off", ButtonKind::Quiet).clicked();
                if turn_off {
                    Some(RepeatAction::TurnOff)
                } else {
                    done.then_some(RepeatAction::Done)
                }
            })
            .inner
        },
    )
    .inner
}

fn picker_frame(ui: &Ui) -> Frame {
    Frame::popup(ui.style())
        .fill(PAPER)
        .stroke(Stroke::NONE)
        .shadow(popup_shadow())
}

pub(super) fn repeat_row_label(ui: &mut Ui, label: &str) -> Response {
    ui.add_sized(
        [48.0, ACTION_HEIGHT],
        Label::new(strong_text(label, 14.0).color(INK)).halign(Align::Min),
    )
}

pub(super) fn repeat_frequency(ui: &mut Ui, interval: &mut u32, unit: &mut RepeatUnit) {
    ui.horizontal(|ui| {
        let label = repeat_row_label(ui, "Every");
        number_field(
            ui,
            interval,
            1..=u32::MAX,
            "Increase Interval",
            "Decrease Interval",
        )
        .labelled_by(label.id);
        choice_menu(ui, "unit", unit, RepeatUnit::OPTIONS, 128.0);
    });
}

fn number_field(
    ui: &mut Ui,
    value: &mut u32,
    range: std::ops::RangeInclusive<u32>,
    up_label: &str,
    down_label: &str,
) -> Response {
    let min = *range.start();
    let max = *range.end();
    let prev_id_key = ui.make_persistent_id(("number_input_id", up_label));
    let focused_before = ui
        .ctx()
        .data(|d| d.get_temp::<Id>(prev_id_key))
        .is_some_and(|id| ui.ctx().memory(|m| m.focused() == Some(id)));
    let mut key_changed = false;
    if focused_before {
        match hover_stepper::consume_arrow_key(ui, *value < max, *value > min) {
            StepDelta::Up => {
                let next = value.saturating_add(1).min(max);
                if next != *value {
                    *value = next;
                    key_changed = true;
                }
            }
            StepDelta::Down => {
                let next = value.saturating_sub(1).max(min);
                if next != *value {
                    *value = next;
                    key_changed = true;
                }
            }
            StepDelta::None => {}
        }
    }
    ui.scope(|ui| {
        ui.visuals_mut().button_frame = false;
        let mut response = surface(ui, PAPER, |ui| {
            ui.add_sized(
                [76.0, ACTION_HEIGHT],
                integer_input(DragValue::new(value).range(range)),
            )
        });
        ui.ctx()
            .data_mut(|d| d.insert_temp(prev_id_key, response.id));
        consume_escape_on_blur(ui, &response);
        if key_changed {
            response.mark_changed();
        }
        if ui.is_rect_visible(response.rect) && !response.has_focus() {
            ui.painter().rect_stroke(
                response.rect,
                CONTROL_RADIUS,
                Stroke::new(1.0, FIELD_STROKE),
                StrokeKind::Inside,
            );
        }
        let delta = HoverStepper::new(
            response.id,
            response.rect,
            *value < max,
            *value > min,
            up_label,
            down_label,
        )
        .show(ui);
        match delta {
            StepDelta::Up => {
                let next = value.saturating_add(1).min(max);
                if next != *value {
                    *value = next;
                    response.mark_changed();
                }
                if response.has_focus() {
                    ui.ctx().memory_mut(|m| m.surrender_focus(response.id));
                }
            }
            StepDelta::Down => {
                let next = value.saturating_sub(1).max(min);
                if next != *value {
                    *value = next;
                    response.mark_changed();
                }
                if response.has_focus() {
                    ui.ctx().memory_mut(|m| m.surrender_focus(response.id));
                }
            }
            StepDelta::None => {}
        }
        response
    })
    .inner
}

#[derive(Clone, Copy)]
pub(super) enum ButtonKind {
    Primary,
    Secondary,
    Quiet,
    Danger,
}

fn action_style(
    ui: &mut Ui,
    kind: ButtonKind,
    render: impl FnOnce(&mut Ui) -> Response,
) -> Response {
    let (fill, hover, pressed, color) = match kind {
        ButtonKind::Primary => (ACCENT, PRIMARY_HOVER, PRIMARY_PRESSED, ON_ACCENT),
        ButtonKind::Secondary => (PAPER, HOVER, PRESSED, INK),
        ButtonKind::Quiet => (Color32::TRANSPARENT, HOVER, PRESSED, INK),
        ButtonKind::Danger => (ERROR_FILL, ERROR_HOVER, ERROR_PRESSED, RED),
    };
    ui.scope(|ui| {
        ui.visuals_mut().override_text_color = Some(color);
        button_surface(ui, [fill, hover, pressed], render)
    })
    .inner
}

fn button_surface(
    ui: &mut Ui,
    fills: [Color32; 3],
    render: impl FnOnce(&mut Ui) -> Response,
) -> Response {
    button_surface_with_radius(ui, fills, CONTROL_RADIUS, render)
}

fn button_surface_with_radius(
    ui: &mut Ui,
    [rest, hover, pressed]: [Color32; 3],
    radius: u8,
    render: impl FnOnce(&mut Ui) -> Response,
) -> Response {
    let background = ui.painter().add(Shape::Noop);
    let response = render(ui);
    if ui.is_rect_visible(response.rect) {
        let fill = motion::background(ui, &response, rest, hover, pressed);
        ui.painter()
            .set(background, fill.shape(response.rect, radius));
    }
    response
}

pub(super) fn icon_button_width(ui: &Ui, labels: &[&str], kind: ButtonKind) -> f32 {
    let font = match kind {
        ButtonKind::Primary => strong_font(15.0),
        _ => FontId::proportional(14.0),
    };
    let icon_gap = 7.0;
    let icon_w = 12.0;
    let h_pad = 12.0;
    labels
        .iter()
        .map(|label| {
            let galley = ui
                .painter()
                .layout_no_wrap((*label).to_owned(), font.clone(), INK);
            (h_pad * 2.0 + icon_w + icon_gap + galley.size().x).max(36.0)
        })
        .fold(36.0_f32, f32::max)
}

pub(super) fn action_with_icon(ui: &mut Ui, icon: Icon, label: &str, kind: ButtonKind) -> Response {
    let (icon_color, label_color) = match kind {
        ButtonKind::Primary => (ON_ACCENT, ON_ACCENT),
        ButtonKind::Danger => (INK, RED),
        ButtonKind::Secondary | ButtonKind::Quiet => (INK, INK),
    };
    action_with_icon_colored(ui, icon, icon_color, label, label_color, kind, 0.0)
}

pub(super) fn action_with_icon_colored(
    ui: &mut Ui,
    icon: Icon,
    icon_color: Color32,
    label: &str,
    label_color: Color32,
    kind: ButtonKind,
    min_width: f32,
) -> Response {
    let (weight, font) = match kind {
        ButtonKind::Primary => (IconWeight::Semibold, strong_font(15.0)),
        _ => (IconWeight::Regular, FontId::proportional(14.0)),
    };
    let icon_color = if ui.is_enabled() { icon_color } else { MUTED };
    let label_color = if ui.is_enabled() { label_color } else { MUTED };
    let response = action_style(ui, kind, |ui| {
        let galley = ui
            .painter()
            .layout_no_wrap(label.to_owned(), font, label_color);
        let icon_gap = 7.0;
        let icon_w = 12.0;
        let h_pad = 12.0;
        let total_w = (h_pad * 2.0 + icon_w + icon_gap + galley.size().x)
            .max(36.0)
            .max(min_width);
        let response = ui.add(
            Button::new("")
                .min_size(vec2(total_w, ACTION_HEIGHT))
                .fill(Color32::TRANSPARENT)
                .corner_radius(CONTROL_RADIUS),
        );
        if ui.is_rect_visible(response.rect) {
            let content_w = icon_w + icon_gap + galley.size().x;
            let start_x = response.rect.center().x - content_w * 0.5;
            let cy = response.rect.center().y;
            icons::paint_scaled(
                ui.painter(),
                icon,
                pos2(start_x + icon_w * 0.5, cy),
                0.95,
                weight,
                icon_color,
            );
            ui.painter().galley(
                pos2(start_x + icon_w + icon_gap, cy - galley.size().y * 0.5),
                galley,
                label_color,
            );
        }
        if ui.is_enabled() {
            response.on_hover_cursor(CursorIcon::PointingHand)
        } else {
            response
        }
    });
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), label));
    response
}

pub(super) fn action(ui: &mut Ui, label: &str, kind: ButtonKind) -> Response {
    let text = match kind {
        ButtonKind::Primary => strong_text(label, 15.0),
        _ => RichText::new(label),
    };
    action_style(ui, kind, |ui| {
        let response = ui.add(
            Button::new(text)
                .min_size(vec2(36.0, ACTION_HEIGHT))
                .fill(Color32::TRANSPARENT)
                .corner_radius(CONTROL_RADIUS),
        );
        if ui.is_enabled() {
            response.on_hover_cursor(CursorIcon::PointingHand)
        } else {
            response
        }
    })
}

#[derive(Clone, Copy)]
pub(super) enum PeriodAction {
    Previous,
    Today,
    Next,
}

pub(super) fn icon_action(
    ui: &mut Ui,
    icon: Icon,
    kind: ButtonKind,
    description: &str,
) -> Response {
    let icon_color = match kind {
        ButtonKind::Primary => ON_ACCENT,
        ButtonKind::Danger => RED,
        ButtonKind::Secondary | ButtonKind::Quiet => INK,
    };
    let response = action_style(ui, kind, |ui| {
        let (rect, response) =
            ui.allocate_exact_size(Vec2::splat(ACTION_HEIGHT), Sense::click());
        icons::paint_scaled(
            ui.painter(),
            icon,
            rect.center(),
            1.15,
            IconWeight::Semibold,
            icon_color,
        );
        if ui.is_enabled() {
            response.on_hover_cursor(CursorIcon::PointingHand)
        } else {
            response
        }
    });
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), description));
    response.on_hover_text(description)
}

pub(super) fn period_action(
    ui: &mut Ui,
    period: PeriodAction,
    kind: ButtonKind,
    description: &str,
) -> Response {
    match period {
        PeriodAction::Today => {
            let response = action(ui, "Today", kind);
            response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), description));
            response.on_hover_text(description)
        }
        PeriodAction::Previous => icon_action(ui, Icon::ChevronLeft, kind, description),
        PeriodAction::Next => icon_action(ui, Icon::ChevronRight, kind, description),
    }
}

pub(super) fn selection_button<'a>(selected: bool, text: impl IntoAtoms<'a>) -> Button<'a> {
    Button::new(text)
        .selected(selected)
        .frame(true)
        .frame_when_inactive(true)
}

pub(super) fn configure(ctx: &Context) {
    #[cfg(not(test))]
    ctx.add_plugin(super::theme::ContinuousCorners);
    ctx.add_plugin(motion::TrackpadScroll::default());
    super::theme::install_fonts(ctx);
    let reduced = motion::reduced_preference();
    let mut style = Style {
        visuals: super::theme::visuals(),
        ..Default::default()
    };
    style.interaction.selectable_labels = false;
    style.spacing.item_spacing = vec2(10.0, 10.0);
    style.spacing.button_padding = vec2(14.0, 9.0);
    style.spacing.interact_size = vec2(38.0, 38.0);
    style.spacing.combo_height = 260.0;
    style.spacing.scroll = style::ScrollStyle::solid();
    style.spacing.scroll.bar_width = 7.0;
    style.spacing.scroll.kinetic.decay_time = if reduced {
        0.0
    } else {
        motion::TRACKPAD_DECAY_TIME
    };
    style.spacing.scroll.kinetic.rubber_band = !reduced;
    style.animation_time = if reduced { 0.0 } else { motion::FEEDBACK };
    style
        .text_styles
        .insert(TextStyle::Body, FontId::proportional(15.0));
    style
        .text_styles
        .insert(TextStyle::Button, FontId::proportional(15.0));
    style
        .text_styles
        .insert(TextStyle::Heading, strong_font(27.0));
    ctx.set_theme(Theme::Light);
    ctx.set_style_of(Theme::Light, style);
}

#[derive(Clone, Copy)]
pub(super) enum TextField<'a> {
    SingleLine { hint: &'a str },
    Multiline { rows: usize },
}

pub(super) fn inline_text_input(
    ui: &mut Ui,
    text: &mut String,
    field: TextField<'_>,
    desired_width: f32,
) -> Response {
    inline_text_input_inner(ui, None, None, text, field, desired_width)
}

pub(super) struct SheetCellInputSpec<'a> {
    pub(super) id: Id,
    pub(super) hint: &'a str,
    pub(super) size: Vec2,
    pub(super) invalid: bool,
    pub(super) align_right: bool,
    pub(super) font_size: Option<f32>,
}

#[allow(clippy::disallowed_types)]
pub(super) fn sheet_cell_input(
    ui: &mut Ui,
    text: &mut String,
    spec: SheetCellInputSpec<'_>,
) -> Response {
    ui.scope(|ui| {
        ui.spacing_mut().interact_size.y = spec.size.y;
        ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::NONE;
        ui.visuals_mut().widgets.hovered.bg_stroke = Stroke::NONE;
        ui.visuals_mut().widgets.active.bg_stroke = Stroke::NONE;
        ui.visuals_mut().selection.bg_fill = text_selection();
        ui.visuals_mut().selection.stroke = Stroke::new(0.0, INK);
        let pad_y = if spec.size.y <= 30.0 { 2 } else { 4 };
        let mut input = TextEdit::singleline(text)
            .id(spec.id)
            .hint_text(spec.hint)
            .min_size(spec.size)
            .desired_width(spec.size.x)
            .align(if spec.align_right {
                Align2::RIGHT_CENTER
            } else {
                Align2::LEFT_CENTER
            })
            .margin(Margin {
                left: 10,
                right: 10,
                top: pad_y,
                bottom: pad_y,
            });
        if let Some(px) = spec.font_size {
            input = input.font(FontId::proportional(px));
        }
        let response = ui.add(input);
        consume_escape_on_blur(ui, &response);
        focus_radius(ui.ctx(), response.id, CONTROL_RADIUS);
        if ui.is_rect_visible(response.rect) {
            let stroke = if spec.invalid {
                Stroke::new(1.5, RED)
            } else if response.has_focus() {
                Stroke::new(1.5, FOCUS)
            } else if response.hovered() {
                Stroke::new(1.0, MUTED)
            } else {
                Stroke::new(1.0, FIELD_STROKE)
            };
            ui.painter()
                .rect_stroke(response.rect, CONTROL_RADIUS, stroke, StrokeKind::Inside);
        }
        response
    })
    .inner
}

pub(super) fn formatted_text_input_with_prefix_and_id(
    ui: &mut Ui,
    id: Id,
    prefix: &str,
    text: &mut String,
    hint: &str,
    desired_width: f32,
    normalize: fn(&mut String),
) -> Response {
    let response = inline_text_input_inner(
        ui,
        Some(id),
        Some(prefix),
        text,
        TextField::SingleLine { hint },
        desired_width,
    );
    if response.lost_focus() {
        normalize(text);
    }
    response
}

pub(super) fn focus_input(ctx: &Context, id: Id) {
    ctx.memory_mut(|memory| memory.request_focus(id));
    ctx.data_mut(|data| data.insert_temp(id.with("was_focused_input"), true));
}

pub(super) fn consume_escape_on_blur(ui: &mut Ui, response: &Response) {
    let key = response.id.with("was_focused_input");
    let was_focused = ui
        .ctx()
        .data(|data| data.get_temp::<bool>(key))
        .unwrap_or(false);
    if was_focused
        && (response.lost_focus() || response.has_focus())
        && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape))
    {
        ui.ctx()
            .memory_mut(|memory| memory.surrender_focus(response.id));
    }
    let is_focused = ui
        .ctx()
        .memory(|memory| memory.focused() == Some(response.id));
    ui.ctx().data_mut(|data| data.insert_temp(key, is_focused));
}

#[allow(clippy::disallowed_types)]
pub(super) fn text_has_selection(ctx: &Context, id: Id) -> bool {
    TextEdit::load_state(ctx, id)
        .and_then(|state| state.cursor.char_range())
        .is_some_and(|range| range.primary.index != range.secondary.index)
}

#[allow(clippy::disallowed_types)]
fn inline_text_input_inner(
    ui: &mut Ui,
    id: Option<Id>,
    prefix: Option<&str>,
    text: &mut String,
    field: TextField<'_>,
    desired_width: f32,
) -> Response {
    ui.scope(|ui| {
        ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::NONE;
        ui.visuals_mut().widgets.hovered.bg_stroke = Stroke::NONE;
        ui.visuals_mut().widgets.active.bg_stroke = Stroke::NONE;
        ui.visuals_mut().selection.bg_fill = text_selection();
        ui.visuals_mut().selection.stroke = Stroke::new(0.0, INK);
        let prefix_galley = prefix.map(|prefix| {
            ui.painter()
                .layout_no_wrap(prefix.to_owned(), strong_font(14.0), MUTED)
        });
        let left_margin = match &prefix_galley {
            Some(galley) => (12.0 + galley.size().x + 4.0).ceil().min(i8::MAX as f32) as i8,
            None => 12,
        };
        let mut input = match field {
            TextField::SingleLine { hint } => TextEdit::singleline(text).hint_text(hint),
            TextField::Multiline { rows } => TextEdit::multiline(text).desired_rows(rows),
        };
        if let Some(id) = id {
            input = input.id(id);
        }
        let response = ui.add(input.desired_width(desired_width).margin(Margin {
            left: left_margin,
            right: 12,
            top: 11,
            bottom: 11,
        }));
        consume_escape_on_blur(ui, &response);
        focus_radius(ui.ctx(), response.id, CONTROL_RADIUS);
        if ui.is_rect_visible(response.rect) {
            if let Some(galley) = prefix_galley {
                let prefix_pos = pos2(
                    response.rect.left() + 12.0,
                    response.rect.center().y - galley.size().y * 0.5,
                );
                ui.painter().galley(prefix_pos, galley, MUTED);
            }
            let stroke = if response.has_focus() {
                Stroke::new(1.5, FOCUS)
            } else if response.hovered() {
                Stroke::new(1.0, MUTED)
            } else {
                Stroke::new(1.0, FIELD_STROKE)
            };
            ui.painter()
                .rect_stroke(response.rect, CONTROL_RADIUS, stroke, StrokeKind::Inside);
        }
        response
    })
    .inner
}

pub(super) fn text_field(
    ui: &mut Ui,
    label: &str,
    text: &mut String,
    field: TextField<'_>,
) -> Response {
    let label = field_label(ui, label);
    inline_text_input(ui, text, field, f32::INFINITY).labelled_by(label.id)
}

pub(super) fn menu(
    ui: &mut Ui,
    id: &str,
    selected: &mut usize,
    options: &[&str],
) -> InnerResponse<Option<Vec<Response>>> {
    menu_with_width(ui, id, selected, options, f32::INFINITY)
}

pub(super) fn choice_menu<T: Copy + PartialEq, const N: usize>(
    ui: &mut Ui,
    id: &str,
    choice: &mut T,
    options: [(&str, T); N],
    width: f32,
) {
    let mut index = options
        .iter()
        .position(|(_, value)| value == choice)
        .unwrap_or(0);
    menu_with_width(ui, id, &mut index, &options.map(|(label, _)| label), width);
    if let Some((_, selected)) = options.get(index) {
        *choice = *selected;
    }
}

fn dropdown_arrow(ui: &Ui, button: &Response) {
    let center = pos2(button.rect.right() - 18.0, button.rect.center().y);
    icons::paint(
        ui.painter(),
        Icon::ChevronDown,
        center,
        IconWeight::Regular,
        if ui.is_enabled() { INK } else { MUTED },
    );
}

pub(super) fn menu_with_width(
    ui: &mut Ui,
    id: &str,
    selected: &mut usize,
    options: &[&str],
    width: f32,
) -> InnerResponse<Option<Vec<Response>>> {
    ui.push_id(id, |ui| {
        let popup_id = ui.make_persistent_id("options");
        let highlight_id = popup_id.with("keyboard_highlight");
        let open = Popup::is_id_open(ui.ctx(), popup_id);
        let mut keyboard_highlight = if open {
            ui.ctx()
                .data(|data| data.get_temp::<Option<usize>>(highlight_id))
                .flatten()
        } else {
            ui.ctx()
                .data_mut(|data| data.remove::<Option<usize>>(highlight_id));
            None
        };
        let mut commit_highlight = false;
        if open && !options.is_empty() {
            if ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::ArrowDown)) {
                keyboard_highlight =
                    Some(keyboard_highlight.map_or(*selected, |index| (index + 1) % options.len()));
            } else if ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::ArrowUp)) {
                keyboard_highlight = Some(keyboard_highlight.map_or(*selected, |index| {
                    if index == 0 {
                        options.len() - 1
                    } else {
                        index - 1
                    }
                }));
            } else if keyboard_highlight.is_some()
                && ui.input_mut(|input| {
                    input.consume_key(Modifiers::NONE, Key::Enter)
                        || input.consume_key(Modifiers::NONE, Key::Space)
                })
            {
                commit_highlight = true;
            }
            ui.ctx()
                .data_mut(|data| data.insert_temp(highlight_id, keyboard_highlight));
        }
        let resting = if open { SELECTION } else { PAPER };
        let trigger_w = ui.available_width().min(width);
        let btn_font = ui
            .style()
            .text_styles
            .get(&TextStyle::Button)
            .cloned()
            .unwrap_or_else(|| FontId::proportional(15.0));
        let trigger_max_w = (trigger_w - 38.0).max(24.0);
        let mut trigger_job = text::LayoutJob::single_section(
            options[*selected].to_owned(),
            TextFormat::simple(btn_font.clone(), INK),
        );
        trigger_job.wrap = text::TextWrapping {
            max_width: trigger_max_w,
            max_rows: 1,
            break_anywhere: false,
            overflow_character: Some('…'),
        };
        let trigger_galley = ui.painter().layout_job(trigger_job);
        let trigger_elided = trigger_galley.elided;
        let mut button = surface(ui, resting, |ui| {
            ui.add_sized(
                [trigger_w, ACTION_HEIGHT],
                Button::new(trigger_galley)
                    .right_text("  ")
                    .selected(open)
                    .fill(Color32::TRANSPARENT),
            )
            .on_hover_cursor(CursorIcon::PointingHand)
        });
        if trigger_elided {
            button = button.on_hover_text(options[*selected]);
        }
        button.widget_info(|| {
            WidgetInfo::labeled(Role::ComboBox, ui.is_enabled(), options[*selected])
        });
        dropdown_arrow(ui, &button);
        if !open
            && button.has_focus()
            && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::ArrowDown))
        {
            Popup::open_id(ui.ctx(), popup_id);
            ui.ctx()
                .data_mut(|data| data.insert_temp(highlight_id, Some(*selected)));
        }
        let escape_pressed = ui.input(|input| input.key_pressed(Key::Escape));
        let popup = Popup::menu(&button)
            .id(popup_id)
            .gap(6.0)
            .width(button.rect.width())
            .frame(
                Frame::popup(ui.style())
                    .fill(PAPER)
                    .stroke(Stroke::new(1.0, LINE))
                    .inner_margin(6)
                    .shadow(popup_shadow()),
            )
            .show(|ui| {
                ui.set_min_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 3.0;
                ui.spacing_mut().button_padding = vec2(12.0, 6.0);
                ui.spacing_mut().interact_size.y = 32.0;
                let scroll = ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                    options
                        .iter()
                        .enumerate()
                        .map(|(i, option)| {
                            let is_selected = *selected == i;
                            let is_highlighted = keyboard_highlight == Some(i);
                            let resting = if is_selected {
                                SELECTION
                            } else if is_highlighted {
                                HOVER
                            } else {
                                Color32::TRANSPARENT
                            };
                            let row_radius = concentric_radius(CARD_RADIUS, 6);
                            let opt_max_w = (ui.available_width() - 28.0).max(40.0);
                            let mut opt_job = text::LayoutJob::single_section(
                                (*option).to_owned(),
                                TextFormat::simple(btn_font.clone(), INK),
                            );
                            opt_job.wrap = text::TextWrapping {
                                max_width: opt_max_w,
                                max_rows: 1,
                                break_anywhere: false,
                                overflow_character: Some('…'),
                            };
                            let opt_galley = ui.painter().layout_job(opt_job);
                            let opt_elided = opt_galley.elided;
                            let mut row = surface_with_radius(ui, resting, row_radius, |ui| {
                                ui.add(
                                    Button::selectable(is_selected, opt_galley)
                                        .corner_radius(row_radius)
                                        .right_text("")
                                        .fill(Color32::TRANSPARENT),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand)
                            });
                            if opt_elided {
                                row = row.on_hover_text(*option);
                            }
                            if row.hovered()
                                && keyboard_highlight.is_some()
                                && ui.input(|i| i.pointer.delta() != Vec2::ZERO)
                            {
                                ui.ctx()
                                    .data_mut(|data| data.insert_temp(highlight_id, None::<usize>));
                            }
                            if row.clicked() || (commit_highlight && is_highlighted) {
                                *selected = i;
                                row.mark_changed();
                                ui.ctx()
                                    .data_mut(|data| data.remove::<Option<usize>>(highlight_id));
                                button.request_focus();
                                ui.close();
                            }
                            row
                        })
                        .collect()
                });
                paint_scroll_edge_fades(
                    ui.painter(),
                    scroll.inner_rect,
                    PAPER,
                    true,
                    true,
                    scroll.state.clamped_offset().y,
                    scroll.content_size.y,
                );
                scroll.inner
            });
        if let Some(popup) = &popup {
            keep_popup_above_modal(ui, popup_id);
            if popup.response.should_close() && escape_pressed {
                button.request_focus();
            }
        }
        InnerResponse {
            inner: popup.map(|popup| popup.inner),
            response: button,
        }
    })
    .inner
}

pub(super) fn surface(
    ui: &mut Ui,
    fill: Color32,
    render: impl FnOnce(&mut Ui) -> Response,
) -> Response {
    surface_with_radius(ui, fill, CONTROL_RADIUS, render)
}

fn surface_with_radius(
    ui: &mut Ui,
    fill: Color32,
    radius: u8,
    render: impl FnOnce(&mut Ui) -> Response,
) -> Response {
    let fills = if fill == SELECTION {
        [fill; 3]
    } else if fill == ACCENT {
        [ACCENT, PRIMARY_HOVER, PRIMARY_PRESSED]
    } else {
        [fill, HOVER, PRESSED]
    };
    button_surface_with_radius(ui, fills, radius, render)
}

pub(super) fn paint_scroll_edge_fades(
    painter: &Painter,
    viewport: Rect,
    bg: Color32,
    fade_top: bool,
    fade_bottom: bool,
    scroll_offset_y: f32,
    content_height: f32,
) {
    const FADE_HEIGHT: f32 = 18.0;
    let max_fade = FADE_HEIGHT.min(viewport.height() * 0.25);
    if max_fade <= 0.0 || !viewport.is_positive() {
        return;
    }
    if fade_top && scroll_offset_y > 0.5 {
        let h = max_fade.min(scroll_offset_y);
        let rect = Rect::from_min_max(
            viewport.left_top(),
            pos2(viewport.right(), viewport.top() + h),
        );
        paint_vertical_fade(painter, rect, bg, Color32::TRANSPARENT);
    }
    let remaining = content_height - viewport.height() - scroll_offset_y;
    if fade_bottom && remaining > 0.5 {
        let h = max_fade.min(remaining);
        let rect = Rect::from_min_max(
            pos2(viewport.left(), viewport.bottom() - h),
            viewport.right_bottom(),
        );
        paint_vertical_fade(painter, rect, Color32::TRANSPARENT, bg);
    }
}

fn paint_vertical_fade(painter: &Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = epaint::Mesh::default();
    let idx = mesh.vertices.len() as u32;
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.add_triangle(idx, idx + 1, idx + 2);
    mesh.add_triangle(idx, idx + 2, idx + 3);
    painter.add(Shape::mesh(mesh));
}

pub(super) fn animated_selection(
    ui: &mut Ui,
    labels: &[&str],
    from: usize,
    to: usize,
    progress: f32,
) -> Vec<Response> {
    let highlight = ui.painter().add(Shape::Noop);
    let buttons: Vec<_> = labels
        .iter()
        .enumerate()
        .map(|(index, label)| {
            let clear = Color32::TRANSPARENT;
            let fills = if index == to {
                [clear; 3]
            } else {
                [clear, HOVER, PRESSED]
            };
            button_surface(ui, fills, |ui| {
                let response = ui.add(selection_button(index == to, *label).fill(clear));
                if ui.is_enabled() {
                    response.on_hover_cursor(CursorIcon::PointingHand)
                } else {
                    response
                }
            })
        })
        .collect();
    let source = buttons[from].rect;
    let target = buttons[to].rect;
    let t = progress.clamp(0.0, 1.0);
    let rect = Rect::from_min_max(
        source.min.lerp(target.min, t),
        source.max.lerp(target.max, t),
    );
    ui.painter().set(
        highlight,
        Shape::rect_filled(rect, CONTROL_RADIUS, SELECTION),
    );
    buttons
}

pub(super) fn focus_radius(ctx: &Context, id: Id, radius: u8) {
    ctx.data_mut(|data| {
        data.insert_temp(
            Id::unique("focused_control_radius"),
            (id, CornerRadius::same(radius)),
        );
    });
}

pub(super) fn paint_focus(ctx: &Context) {
    if let Some(response) = ctx
        .memory(|memory| memory.focused())
        .and_then(|id| ctx.read_response(id))
        .filter(|response| response.enabled())
    {
        let radius = ctx
            .data(|data| data.get_temp::<(Id, CornerRadius)>(Id::unique("focused_control_radius")))
            .filter(|(id, _)| *id == response.id)
            .map_or(CornerRadius::same(CONTROL_RADIUS), |(_, radius)| radius);
        ctx.layer_painter(response.layer_id)
            .with_clip_rect(response.interact_rect)
            .rect_stroke(
                response.rect,
                radius,
                Stroke::new(1.5, FOCUS),
                StrokeKind::Inside,
            );
    }
}

pub(super) fn selectable<'a>(ui: &mut Ui, selected: bool, text: impl IntoAtoms<'a>) -> Response {
    selectable_with_min_width(ui, selected, text, 0.0)
}

pub(super) fn selectable_with_min_width<'a>(
    ui: &mut Ui,
    selected: bool,
    text: impl IntoAtoms<'a>,
    min_width: f32,
) -> Response {
    let fills = if selected {
        [SELECTION, SELECTION, PRESSED]
    } else {
        [Color32::TRANSPARENT, HOVER, PRESSED]
    };
    button_surface(ui, fills, |ui| {
        let mut button = selection_button(selected, text).fill(Color32::TRANSPARENT);
        if min_width > 0.0 {
            button = button.min_size(vec2(min_width, 0.0));
        }
        let response = ui.add(button);
        if ui.is_enabled() {
            response.on_hover_cursor(CursorIcon::PointingHand)
        } else {
            response
        }
    })
}

pub(super) fn toggle_button(
    ui: &mut Ui,
    on: &mut bool,
    off_label: &str,
    on_label: &str,
) -> Response {
    let font = ui
        .style()
        .text_styles
        .get(&TextStyle::Button)
        .cloned()
        .unwrap_or_else(|| FontId::proportional(15.0));
    let pad_x = ui.spacing().button_padding.x * 2.0 + 4.0;
    let max_text_w = ui.fonts_mut(|fonts| {
        let off_w = fonts
            .layout_no_wrap(off_label.to_owned(), font.clone(), INK)
            .size()
            .x;
        let on_w = fonts
            .layout_no_wrap(on_label.to_owned(), font, INK)
            .size()
            .x;
        off_w.max(on_w)
    });
    let label = if *on { on_label } else { off_label };
    let mut response = selectable_with_min_width(ui, *on, label, max_text_w + pad_x);
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    response
}

pub(super) fn focus_feedback(ctx: &Context) {
    let id = Id::unique("shared_keyboard_focus");
    let mut keyboard = ctx.data_mut(|data| data.get_temp::<bool>(id).unwrap_or(false));
    ctx.input(|input| {
        for event in &input.events {
            match event {
                Event::Key { pressed: true, .. } => keyboard = true,
                Event::PointerButton { pressed: true, .. } => keyboard = false,
                _ => {}
            }
        }
    });
    ctx.data_mut(|data| data.insert_temp(id, keyboard));
    if keyboard {
        paint_focus(ctx);
    }
}

pub(super) fn date_caption(
    ui: &mut Ui,
    date: crate::model::Date,
    relative_to: Option<crate::model::Date>,
) {
    date_caption_with_overdue(ui, date, relative_to, true);
}

pub(super) fn date_caption_with_overdue(
    ui: &mut Ui,
    date: crate::model::Date,
    relative_to: Option<crate::model::Date>,
    overdue_past: bool,
) {
    let text = relative_to.map_or_else(
        || date.format("%A, %-d %B %Y").to_string(),
        |today| crate::model::date_label_with_overdue(date, today, true, overdue_past),
    );
    ui.label(RichText::new(text).color(MUTED));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn balanced_text_moves_a_word_from_the_previous_line_and_keeps_hard_breaks() {
        let ctx = Context::default();
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            let font = FontId::proportional(15.0);
            let mut job =
                text::LayoutJob::simple("aaaa bbbb cccc dddd\nTyped break".into(), font, INK, 60.0);
            assert!((60..160).any(|width| {
                job.wrap.max_width = width as f32;
                let natural = ui.fonts_mut(|fonts| fonts.layout_job(job.clone()));
                natural.rows.len() == 3 && natural.rows[1].text().trim() == "dddd"
            }));
            let balanced = balanced_text(ui, job);
            assert_eq!(balanced.rows.len(), 3);
            assert_eq!(balanced.rows[0].text().trim(), "aaaa bbbb");
            assert_eq!(balanced.rows[1].text().trim(), "cccc dddd");
            assert!(balanced.rows[1].ends_with_newline);
            assert_eq!(balanced.rows[2].text(), "Typed break");
        });
        output.textures_delta.clear();
    }

    #[test]
    fn selection_surface_moves_and_resizes_without_moving_button_targets() {
        let ctx = Context::default();
        configure(&ctx);
        let render = |progress| {
            let mut bounds = Vec::new();
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 100.0))),
                    ..Default::default()
                },
                |ui| {
                    ui.horizontal(|ui| {
                        bounds = animated_selection(ui, &["Year", "Month", "Day"], 0, 1, progress)
                            .iter()
                            .map(|button| button.rect)
                            .collect();
                    });
                },
            );
            let highlights: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    Shape::Rect(rect) if rect.fill == SELECTION => Some(rect.rect),
                    _ => None,
                })
                .collect();
            output.textures_delta.clear();
            assert_eq!(highlights.len(), 1, "one selection indicator only");
            (bounds, highlights[0])
        };
        let (bounds, start) = render(0.0);
        let (half_bounds, half) = render(0.5);
        let (end_bounds, end) = render(1.0);
        assert_eq!(bounds, half_bounds);
        assert_eq!(bounds, end_bounds);
        assert_eq!(start, bounds[0]);
        assert_eq!(end, bounds[1]);
        assert_eq!(half.min, start.min.lerp(end.min, 0.5));
        assert_eq!(half.max, start.max.lerp(end.max, 0.5));
    }

    #[test]
    fn focus_outline_matches_registered_surface_radius() {
        let ctx = Context::default();
        configure(&ctx);
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            let (rect, response) = ui.allocate_exact_size(vec2(120.0, 48.0), Sense::click());
            response.request_focus();
            focus_radius(ui.ctx(), response.id, PANEL_RADIUS);
            let _ = rect;
        });
        output.textures_delta.clear();
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            let (_, response) = ui.allocate_exact_size(vec2(120.0, 48.0), Sense::click());
            if response.has_focus() {
                focus_radius(ui.ctx(), response.id, PANEL_RADIUS);
            }
            paint_focus(ui.ctx());
        });
        let ring = output
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                Shape::Rect(rect) if rect.stroke.color == FOCUS && rect.stroke.width > 0.0 => {
                    Some(rect.corner_radius)
                }
                _ => None,
            })
            .expect("focused surface should paint a focus ring");
        output.textures_delta.clear();
        assert_eq!(ring, CornerRadius::same(PANEL_RADIUS));
    }

    #[test]
    fn balanced_text_trims_leading_whitespace_on_wrapped_lines() {
        let ctx = Context::default();
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            let font = FontId::proportional(15.0);

            let mut multi_space =
                text::LayoutJob::simple("aaaaaaa  bb".into(), font.clone(), INK, 60.0);
            assert!((20..120).any(|width| {
                multi_space.wrap.max_width = width as f32;
                let natural = ui.fonts_mut(|fonts| fonts.layout_job(multi_space.clone()));
                natural.rows.len() == 2 && natural.rows[1].text().starts_with(' ')
            }));
            let trimmed = balanced_text(ui, multi_space);
            assert_eq!(trimmed.rows.len(), 2);
            assert_eq!(trimmed.rows[1].text(), "bb");

            let mut single_space = text::LayoutJob::simple("aaaaaaa bb".into(), font, INK, 60.0);
            assert!((20..120).any(|width| {
                single_space.wrap.max_width = width as f32;
                let natural = ui.fonts_mut(|fonts| fonts.layout_job(single_space.clone()));
                natural.rows.len() == 2 && natural.rows[1].text().starts_with(' ')
            }));
            let trimmed_single = balanced_text(ui, single_space);
            assert_eq!(trimmed_single.rows.len(), 2);
            assert_eq!(trimmed_single.rows[1].text(), "bb");
        });
        output.textures_delta.clear();
    }

    #[test]
    fn balanced_text_preserves_leading_whitespace_after_hard_newline() {
        let ctx = Context::default();
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            let font = FontId::proportional(15.0);
            let job = text::LayoutJob::simple("aaaa\n  bbbb".into(), font, INK, 200.0);
            let galley = balanced_text(ui, job);
            assert_eq!(galley.rows.len(), 2);
            assert_eq!(galley.rows[0].text(), "aaaa");
            assert_eq!(galley.rows[1].text(), "  bbbb");
        });
        output.textures_delta.clear();
    }

    #[test]
    fn balanced_text_trims_wrapped_whitespace_with_multiple_sections() {
        let ctx = Context::default();
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            let font = FontId::proportional(15.0);
            let mut job = text::LayoutJob::default();
            job.append("aaaaaaa ", 0.0, TextFormat::simple(font.clone(), INK));
            job.append(" bb", 0.0, TextFormat::simple(font, RED));
            assert!((20..120).any(|width| {
                job.wrap.max_width = width as f32;
                let natural = ui.fonts_mut(|fonts| fonts.layout_job(job.clone()));
                natural.rows.len() == 2 && natural.rows[1].text().starts_with(' ')
            }));
            let galley = balanced_text(ui, job);
            assert_eq!(galley.rows.len(), 2);
            assert_eq!(galley.rows[1].text(), "bb");
            assert_eq!(galley.job.sections.len(), 2);
            assert_eq!(galley.job.sections[1].format.color, RED);
            let range = &galley.job.sections[1].byte_range;
            assert_eq!(&galley.job.text[range.start.0..range.end.0], "bb");
        });
        output.textures_delta.clear();
    }

    #[test]
    fn priority_stepper_preserves_outer_border_and_uses_full_focus_radius() {
        let ctx = Context::default();
        configure(&ctx);
        let mut priority = 5;
        let tab = || Event::Key {
            key: Key::Tab,
            physical_key: Some(Key::Tab),
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        let mut render = |events: Vec<Event>| {
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 200.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    priority_field(ui, &mut priority, false);
                    paint_focus(ui.ctx());
                },
            );
            output.textures_delta.clear();
            output.shapes
        };

        render(vec![]);
        render(vec![tab()]);
        let shapes = render(vec![]);
        let has_outer_border = shapes.iter().any(|clipped| match &clipped.shape {
            Shape::Rect(rect) => {
                rect.stroke == Stroke::new(1.0, FIELD_STROKE)
                    && rect.corner_radius == CornerRadius::same(CONTROL_RADIUS)
            }
            _ => false,
        });
        assert!(
            has_outer_border,
            "outer priority border should remain visible when focused"
        );
        let focus_ring = shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                Shape::Rect(rect) if rect.stroke.color == FOCUS && rect.stroke.width > 0.0 => {
                    Some(rect.corner_radius)
                }
                _ => None,
            })
            .expect("focused priority field should paint a focus ring");
        assert_eq!(focus_ring, CornerRadius::same(CONTROL_RADIUS));
    }

    #[test]
    fn number_field_hover_stepper_steps_within_bounds_and_reports_change() {
        let ctx = Context::default();
        ctx.enable_accesskit();
        configure(&ctx);
        let mut days = 0u32;
        let run = |days: &mut u32, events: Vec<Event>| {
            let mut changed = false;
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 200.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    ui.add_space(32.0);
                    changed = date_offset_field(ui, days, false);
                },
            );
            output.textures_delta.clear();
            (output, changed)
        };

        let (output, _) = run(&mut days, vec![]);
        assert!(crate::test_support::find_control_rect(&output, "Increase Days").is_none());

        let field_pos = crate::test_support::label_center(&output, "0");
        let (output, _) = run(&mut days, vec![Event::PointerMoved(field_pos)]);
        let inc_rect = crate::test_support::control_rect(&output, "Increase Days");
        let dec_rect = crate::test_support::control_rect(&output, "Decrease Days");
        assert!(inc_rect.bottom() <= field_pos.y);
        assert!(dec_rect.top() >= field_pos.y);

        run(
            &mut days,
            vec![
                Event::PointerMoved(dec_rect.center()),
                Event::PointerButton {
                    pos: dec_rect.center(),
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
        run(
            &mut days,
            vec![Event::PointerButton {
                pos: dec_rect.center(),
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            }],
        );
        assert_eq!(days, 0);

        let (_, changed) = run(
            &mut days,
            vec![
                Event::PointerMoved(inc_rect.center()),
                Event::PointerButton {
                    pos: inc_rect.center(),
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
        assert_eq!(days, 1);
        assert!(changed);
        run(
            &mut days,
            vec![Event::PointerButton {
                pos: inc_rect.center(),
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            }],
        );
        assert_eq!(days, 1);
    }

    #[test]
    fn priority_and_number_fields_step_with_unmodified_arrow_keys_and_keep_arrows_out_of_tab_order() {
        let ctx = Context::default();
        ctx.enable_accesskit();
        configure(&ctx);
        let mut priority = 5u32;
        let mut days = 0u32;
        let key_event = |key: Key, modifiers: Modifiers| Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers,
        };
        let run = |priority: &mut u32, days: &mut u32, events: Vec<Event>| {
            let mut days_changed = false;
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 200.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    priority_field(ui, priority, false);
                    days_changed = date_offset_field(ui, days, false);
                },
            );
            output.textures_delta.clear();
            (output, days_changed)
        };

        let (output, _) = run(&mut priority, &mut days, vec![]);
        let priority_pos = crate::test_support::label_center(&output, "5");
        run(
            &mut priority,
            &mut days,
            vec![Event::PointerMoved(priority_pos)],
        );
        run(
            &mut priority,
            &mut days,
            vec![key_event(Key::Tab, Modifiers::NONE)],
        );
        let priority_id = ctx.memory(|m| m.focused()).unwrap();

        run(
            &mut priority,
            &mut days,
            vec![key_event(Key::ArrowUp, Modifiers::SHIFT)],
        );
        assert_eq!(priority, 5);

        run(
            &mut priority,
            &mut days,
            vec![key_event(Key::ArrowUp, Modifiers::NONE)],
        );
        assert_eq!(priority, 4);

        run(
            &mut priority,
            &mut days,
            vec![key_event(Key::ArrowDown, Modifiers::NONE)],
        );
        assert_eq!(priority, 5);

        run(
            &mut priority,
            &mut days,
            vec![key_event(Key::Tab, Modifiers::NONE)],
        );
        let days_id = ctx.memory(|m| m.focused()).unwrap();
        assert_ne!(days_id, priority_id);

        let (_, changed) = run(
            &mut priority,
            &mut days,
            vec![key_event(Key::ArrowUp, Modifiers::SHIFT)],
        );
        assert_eq!(days, 0);
        assert!(!changed);

        let (_, changed) = run(
            &mut priority,
            &mut days,
            vec![key_event(Key::ArrowUp, Modifiers::NONE)],
        );
        assert_eq!(days, 1);
        assert!(changed);

        let (_, changed) = run(
            &mut priority,
            &mut days,
            vec![key_event(Key::ArrowDown, Modifiers::NONE)],
        );
        assert_eq!(days, 0);
        assert!(changed);
    }

    #[test]
    fn bordered_inputs_and_buttons_keep_identical_height_across_states() {
        let ctx = Context::default();
        configure(&ctx);
        let mut amount = String::new();
        let mut selected = false;
        let mut time = 0.0;

        let mut render = |events: Vec<Event>, selected_flag: bool| {
            time += 0.1;
            let mut input_rect = Rect::NOTHING;
            let mut button_rect = Rect::NOTHING;
            let mut chip_rect = Rect::NOTHING;
            let mut out = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 200.0))),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ui| {
                    input_rect = inline_text_input(
                        ui,
                        &mut amount,
                        TextField::SingleLine { hint: "Required" },
                        120.0,
                    )
                    .rect;
                    button_rect = action(ui, "Expense", ButtonKind::Secondary).rect;
                    chip_rect = selectable(ui, selected_flag, "Transaction").rect;
                },
            );
            out.textures_delta.clear();
            (input_rect, button_rect, chip_rect)
        };

        let (rest_input, rest_btn, rest_chip) = render(vec![], selected);

        let (hover_input, _, _) = render(vec![Event::PointerMoved(rest_input.center())], selected);
        assert_eq!(rest_input.height(), hover_input.height());

        let _ = render(
            vec![
                Event::PointerButton {
                    pos: rest_input.center(),
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
                Event::PointerButton {
                    pos: rest_input.center(),
                    button: PointerButton::Primary,
                    pressed: false,
                    modifiers: Modifiers::NONE,
                },
            ],
            selected,
        );
        let (focus_input, _, _) = render(vec![], selected);
        assert_eq!(rest_input.height(), focus_input.height());

        let (_, hover_btn, _) = render(vec![Event::PointerMoved(rest_btn.center())], selected);
        assert_eq!(rest_btn.height(), hover_btn.height());

        selected = true;
        let (_, _, sel_chip) = render(vec![Event::PointerMoved(rest_chip.center())], selected);
        assert_eq!(rest_chip.height(), sel_chip.height());
    }

    #[test]
    fn labels_are_not_selectable_and_text_inputs_use_translucent_selection() {
        let ctx = Context::default();
        configure(&ctx);
        assert!(!ctx.style_of(Theme::Light).interaction.selectable_labels);
        let highlight = text_selection();
        assert!(highlight.a() > 0 && highlight.a() < 255);

        let mut text = String::from("345");
        let input_id = Id::unique("selection_input");
        let mut selection_fill = None;
        let mut input_rect = Rect::NOTHING;
        let mut first_out = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 200.0))),
                ..Default::default()
            },
            |ui| {
                input_rect = formatted_text_input_with_prefix_and_id(
                    ui,
                    input_id,
                    "$",
                    &mut text,
                    "",
                    120.0,
                    |_| {},
                )
                .rect;
            },
        );
        first_out.textures_delta.clear();
        let mut click_out = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 200.0))),
                events: vec![
                    Event::PointerMoved(input_rect.center()),
                    Event::PointerButton {
                        pos: input_rect.center(),
                        button: PointerButton::Primary,
                        pressed: true,
                        modifiers: Modifiers::NONE,
                    },
                    Event::PointerButton {
                        pos: input_rect.center(),
                        button: PointerButton::Primary,
                        pressed: false,
                        modifiers: Modifiers::NONE,
                    },
                ],
                ..Default::default()
            },
            |ui| {
                formatted_text_input_with_prefix_and_id(
                    ui,
                    input_id,
                    "$",
                    &mut text,
                    "",
                    120.0,
                    |_| {},
                );
            },
        );
        click_out.textures_delta.clear();

        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 200.0))),
                events: vec![Event::Key {
                    key: Key::A,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::COMMAND | Modifiers::CTRL,
                }],
                ..Default::default()
            },
            |ui| {
                formatted_text_input_with_prefix_and_id(
                    ui,
                    input_id,
                    "$",
                    &mut text,
                    "",
                    120.0,
                    |_| {},
                );
            },
        );
        output.textures_delta.clear();
        fn find_fill(shape: &Shape, target: Color32) -> bool {
            match shape {
                Shape::Rect(rect) => rect.fill == target,
                Shape::Text(text) => text.galley.rows.iter().any(|row| {
                    row.visuals
                        .mesh
                        .vertices
                        .iter()
                        .any(|vertex| vertex.color == target)
                }),
                Shape::Vec(children) => children.iter().any(|child| find_fill(child, target)),
                _ => false,
            }
        }
        if output
            .shapes
            .iter()
            .any(|clipped| find_fill(&clipped.shape, highlight))
        {
            selection_fill = Some(highlight);
        }
        assert_eq!(selection_fill, Some(highlight));
        let mut selected_glyphs_visible = false;
        fn check_selected_glyphs(shape: &Shape) -> bool {
            match shape {
                Shape::Text(text) => text.galley.rows.iter().any(|row| {
                    let range = row.visuals.glyph_vertex_range.clone();
                    !range.is_empty()
                        && row.visuals.mesh.vertices[range]
                            .iter()
                            .all(|vertex| vertex.color == INK)
                }),
                Shape::Vec(children) => children.iter().any(check_selected_glyphs),
                _ => false,
            }
        }
        if output
            .shapes
            .iter()
            .any(|clipped| check_selected_glyphs(&clipped.shape))
        {
            selected_glyphs_visible = true;
        }
        assert!(selected_glyphs_visible);
    }

    #[test]
    fn toggle_button_click_flips_state_and_swaps_label() {
        let ctx = Context::default();
        configure(&ctx);
        ctx.enable_accesskit();
        let mut on = false;
        let mut time = 0.0;

        let mut render = |on: &mut bool, events: Vec<Event>| {
            time += 0.1;
            let mut rect = Rect::NOTHING;
            let mut changed = false;
            let mut out = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 120.0))),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let response = toggle_button(ui, on, "Include Forecast", "Hide Forecast");
                    rect = response.rect;
                    changed = response.changed();
                },
            );
            out.textures_delta.clear();
            (out, rect, changed)
        };

        let (initial_out, rect, changed) = render(&mut on, vec![]);
        assert!(!on);
        assert!(!changed);
        assert!(crate::test_support::has_label(
            &initial_out,
            "Include Forecast"
        ));

        let click = vec![
            Event::PointerMoved(rect.center()),
            crate::test_support::pointer_button(rect.center(), true),
            crate::test_support::pointer_button(rect.center(), false),
        ];
        let (_, _, changed_on) = render(&mut on, click.clone());
        assert!(on);
        assert!(changed_on);

        let (on_out, _, _) = render(&mut on, vec![]);
        assert!(crate::test_support::has_label(&on_out, "Hide Forecast"));

        let (_, _, changed_off) = render(&mut on, click);
        assert!(!on);
        assert!(changed_off);

        let (off_out, _, _) = render(&mut on, vec![]);
        assert!(crate::test_support::has_label(&off_out, "Include Forecast"));
    }

    #[test]
    fn toggle_button_locks_width_to_wider_label_across_both_states() {
        let ctx = Context::default();
        configure(&ctx);
        let mut time = 0.0;

        for (off_label, on_label) in [
            ("Include Forecast", "Hide"),
            ("Show", "Hide Detailed Forecast"),
        ] {
            let mut render = |on_flag: bool| {
                time += 0.1;
                let mut toggle_rect = Rect::NOTHING;
                let mut wider_rect = Rect::NOTHING;
                let wider_label = if off_label.len() >= on_label.len() {
                    off_label
                } else {
                    on_label
                };
                let mut on = on_flag;
                let mut out = ctx.run_ui(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 200.0))),
                        time: Some(time),
                        ..Default::default()
                    },
                    |ui| {
                        toggle_rect = toggle_button(ui, &mut on, off_label, on_label).rect;
                        wider_rect = selectable(ui, false, wider_label).rect;
                    },
                );
                out.textures_delta.clear();
                (toggle_rect, wider_rect)
            };

            let (off_rect, wider_rect) = render(false);
            let (on_rect, _) = render(true);
            assert_eq!(off_rect, on_rect);
            assert!(off_rect.width() >= wider_rect.width());
        }
    }

    #[test]
    fn menu_escape_closes_popup_and_returns_focus_to_trigger() {
        let ctx = Context::default();
        configure(&ctx);
        let mut selected = 0usize;
        let options = ["Days", "Weeks", "Months"];
        let render = |selected: &mut usize, events: Vec<Event>| {
            let mut button_id = Id::NULL;
            let mut button_rect = Rect::NOTHING;
            let mut out = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let response = menu(ui, "unit_menu", selected, &options).response;
                    button_id = response.id;
                    button_rect = response.rect;
                },
            );
            out.textures_delta.clear();
            (button_id, button_rect)
        };

        let (button_id, button_rect) = render(&mut selected, vec![]);
        let center = button_rect.center();
        render(
            &mut selected,
            vec![
                Event::PointerMoved(center),
                Event::PointerButton {
                    pos: center,
                    pressed: true,
                    button: PointerButton::Primary,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
        render(
            &mut selected,
            vec![Event::PointerButton {
                pos: center,
                pressed: false,
                button: PointerButton::Primary,
                modifiers: Modifiers::NONE,
            }],
        );
        render(&mut selected, vec![]);
        assert!(Popup::is_any_open(&ctx));

        render(
            &mut selected,
            vec![Event::Key {
                key: Key::Escape,
                physical_key: Some(Key::Escape),
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
        );
        render(&mut selected, vec![]);
        assert!(!Popup::is_any_open(&ctx));
        assert_eq!(ctx.memory(|m| m.focused()), Some(button_id));
    }
}
