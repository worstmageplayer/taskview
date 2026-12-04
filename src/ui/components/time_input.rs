use super::{
    ButtonKind, CONTROL_RADIUS, ERROR_FILL, FIELD_STROKE, FOCUS, INK, MUTED, PAPER, RED, action,
    digits_only, focus_radius, text_selection,
};
use crate::model::{format_time, parse_time};
use chrono::{NaiveTime, Timelike};
use eframe::egui::{
    text::{CCursor, CCursorRange},
    *,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TimeInput {
    hour: String,
    minute: String,
}

impl TimeInput {
    pub(crate) fn from_text(text: &str) -> Self {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Self {
                hour: String::new(),
                minute: String::new(),
            };
        }
        if let Ok(time) = parse_time(trimmed) {
            return Self {
                hour: format!("{:02}", time.hour()),
                minute: format!("{:02}", time.minute()),
            };
        }
        if let Some((h, m)) = trimmed.split_once(':') {
            Self {
                hour: h.trim().to_owned(),
                minute: m.trim().to_owned(),
            }
        } else {
            Self {
                hour: trimmed.to_owned(),
                minute: String::new(),
            }
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.hour.trim().is_empty() && self.minute.trim().is_empty()
    }

    pub(crate) fn value(&self) -> Option<NaiveTime> {
        if self.is_empty() {
            return None;
        }
        let hour = parse_hour(&self.hour)?;
        let minute = if self.minute.trim().is_empty() {
            0
        } else {
            parse_minute(&self.minute)?
        };
        NaiveTime::from_hms_opt(hour, minute, 0)
    }

    pub(crate) fn is_invalid(&self) -> bool {
        !self.is_empty() && self.value().is_none()
    }

    pub(crate) fn storage_text(&self) -> String {
        if self.is_empty() {
            String::new()
        } else if let Some(time) = self.value() {
            format_time(time)
        } else {
            format!("{}:{}", self.hour.trim(), self.minute.trim())
        }
    }

    pub(crate) fn show(&mut self, ui: &mut Ui, id: &str) {
        ui.push_id(id, |ui| {
            let invalid = self.is_invalid();
            Frame::new()
                .fill(if invalid { ERROR_FILL } else { PAPER })
                .stroke(Stroke::new(1.0, if invalid { RED } else { FIELD_STROKE }))
                .corner_radius(CONTROL_RADIUS)
                .inner_margin(4)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        let hour_id = ui.make_persistent_id("hour");
                        let minute_id = ui.make_persistent_id("minute");
                        let focused_before = ui.ctx().memory(|m| m.focused());
                        let (has_text_input, colon_pressed, right_pressed, backspace_pressed) =
                            ui.input(|input| {
                                let has_text = input.events.iter().any(|event| {
                                    matches!(
                                        event,
                                        Event::Text(_)
                                            | Event::Paste(_)
                                            | Event::Ime(ImeEvent::Commit(_))
                                    )
                                });
                                let colon = input
                                    .events
                                    .iter()
                                    .any(|event| matches!(event, Event::Text(t) if t == ":"))
                                    || input.key_pressed(Key::Colon);
                                let right = input.key_pressed(Key::ArrowRight);
                                let backspace = input.key_pressed(Key::Backspace);
                                (has_text, colon, right, backspace)
                            });
                        let minute_was_empty = self.minute.is_empty();

                        if colon_pressed && focused_before == Some(hour_id) {
                            ui.input_mut(|input| {
                                input.events.retain(
                                    |event| !matches!(event, Event::Text(t) if t == ":"),
                                );
                            });
                        }

                        let hour_response =
                            segment(ui, hour_id, "Hour", &mut self.hour, "HH", 44.0);
                        ui.colored_label(MUTED, ":");
                        segment(ui, minute_id, "Minute", &mut self.minute, "MM", 44.0);

                        if (colon_pressed || right_pressed)
                            && focused_before == Some(hour_id)
                            && parse_hour(&self.hour).is_some()
                        {
                            focus_segment(ui.ctx(), minute_id, &self.minute);
                        } else if hour_response.changed()
                            && has_text_input
                            && should_advance_hour(&self.hour)
                        {
                            focus_segment(ui.ctx(), minute_id, &self.minute);
                        } else if backspace_pressed
                            && focused_before == Some(minute_id)
                            && minute_was_empty
                        {
                            focus_segment(ui.ctx(), hour_id, &self.hour);
                        }

                        if !self.is_empty() {
                            let clear = action(ui, "×", ButtonKind::Quiet)
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .on_hover_text("Clear Time");
                            clear.widget_info(|| {
                                WidgetInfo::labeled(Role::Button, ui.is_enabled(), "Clear Time")
                            });
                            if clear.clicked() {
                                self.hour.clear();
                                self.minute.clear();
                            }
                        }
                    });
                });
        });
    }
}

fn parse_hour(raw: &str) -> Option<u32> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 2 {
        return None;
    }
    trimmed.parse::<u32>().ok().filter(|&h| h <= 23)
}

fn parse_minute(raw: &str) -> Option<u32> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 2 {
        return None;
    }
    trimmed.parse::<u32>().ok().filter(|&m| m <= 59)
}

fn should_advance_hour(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.len() == 2 {
        return parse_hour(trimmed).is_some();
    }
    if trimmed.len() == 1 {
        return matches!(trimmed.as_bytes()[0], b'3'..=b'9');
    }
    false
}

fn focus_segment(ctx: &Context, id: Id, text: &str) {
    ctx.memory_mut(|memory| memory.request_focus(id));
    let mut state = TextEdit::load_state(ctx, id).unwrap_or_default();
    state.cursor.set_char_range(Some(CCursorRange::two(
        CCursor::new(0),
        CCursor::new(text.chars().count()),
    )));
    state.store(ctx, id);
}

fn segment(
    ui: &mut Ui,
    widget_id: Id,
    label: &str,
    value: &mut String,
    hint: &str,
    width: f32,
) -> WidgetAtomResponse {
    digits_only(ui, widget_id);
    let segment_radius = CONTROL_RADIUS.saturating_sub(4).max(2);
    let output = ui
        .scope(|ui| {
            ui.visuals_mut().selection.bg_fill = text_selection();
            ui.visuals_mut().selection.stroke = Stroke::new(0.0, INK);
            TextEdit::singleline(value)
                .id(widget_id)
                .frame(Frame::NONE)
                .align(Align2::CENTER_CENTER)
                .hint_text(hint)
                .char_limit(2)
                .desired_width(width)
                .margin(vec2(6.0, 9.0))
                .show(ui)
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
    output.response.widget_info(|| {
        let mut info = WidgetInfo::text_edit(ui.is_enabled(), &*value, &*value, hint);
        info.label = Some(label.to_owned());
        info
    });
    output.response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_input_parses_partial_hours_and_rejects_out_of_range() {
        let empty = TimeInput::from_text("");
        assert!(empty.is_empty());
        assert!(!empty.is_invalid());
        assert_eq!(empty.value(), None);
        assert_eq!(empty.storage_text(), "");

        let hour_only = TimeInput {
            hour: "14".into(),
            minute: String::new(),
        };
        assert!(!hour_only.is_invalid());
        assert_eq!(hour_only.value(), NaiveTime::from_hms_opt(14, 0, 0));
        assert_eq!(hour_only.storage_text(), "14:00");

        let invalid_hour = TimeInput {
            hour: "25".into(),
            minute: "00".into(),
        };
        assert!(invalid_hour.is_invalid());
        assert_eq!(invalid_hour.value(), None);

        let minute_only = TimeInput {
            hour: String::new(),
            minute: "30".into(),
        };
        assert!(minute_only.is_invalid());
        assert_eq!(minute_only.value(), None);
    }

    #[test]
    fn hour_auto_advance_triggers_on_single_digit_3_to_9_or_two_valid_digits() {
        assert!(!should_advance_hour("0"));
        assert!(!should_advance_hour("1"));
        assert!(!should_advance_hour("2"));
        assert!(should_advance_hour("3"));
        assert!(should_advance_hour("9"));
        assert!(should_advance_hour("09"));
        assert!(should_advance_hour("14"));
        assert!(should_advance_hour("23"));
        assert!(!should_advance_hour("24"));
        assert!(!should_advance_hour("99"));
    }
}
