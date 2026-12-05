use super::{
    ButtonKind, CONTROL_RADIUS, ERROR_FILL, FIELD_STROKE, MUTED, PAPER, RED, StepDelta, action,
    segmented_input::{SegmentSpec, focus_segment, segment_stepper, show_segment},
};
use crate::model::{format_time, parse_time};
use chrono::{NaiveTime, Timelike};
use eframe::egui::*;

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
                hour: format_time_segment(time.hour()),
                minute: format_time_segment(time.minute()),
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

                        let hour_response = show_segment(
                            ui,
                            &mut self.hour,
                            SegmentSpec {
                                id: hour_id,
                                label: "Hour",
                                hint: "HH",
                                width: 44.0,
                                numeric_only: true,
                                char_limit: Some(2),
                                normalize: normalize_hour,
                            },
                        );
                        ui.colored_label(MUTED, ":");
                        let minute_response = show_segment(
                            ui,
                            &mut self.minute,
                            SegmentSpec {
                                id: minute_id,
                                label: "Minute",
                                hint: "MM",
                                width: 44.0,
                                numeric_only: true,
                                char_limit: Some(2),
                                normalize: normalize_minute,
                            },
                        );

                        match segment_stepper(
                            ui,
                            hour_id,
                            &hour_response,
                            true,
                            true,
                            "Increase Hour",
                            "Decrease Hour",
                            false,
                        ) {
                            StepDelta::Up => self.step_hour(1),
                            StepDelta::Down => self.step_hour(-1),
                            StepDelta::None => {}
                        }

                        match segment_stepper(
                            ui,
                            minute_id,
                            &minute_response,
                            true,
                            true,
                            "Increase Minute",
                            "Decrease Minute",
                            false,
                        ) {
                            StepDelta::Up => self.step_minute(1),
                            StepDelta::Down => self.step_minute(-1),
                            StepDelta::None => {}
                        }

                        if ((colon_pressed || right_pressed)
                            && focused_before == Some(hour_id)
                            && parse_hour(&self.hour).is_some())
                            || (hour_response.changed()
                                && has_text_input
                                && should_advance_hour(&self.hour))
                        {
                            normalize_hour(&mut self.hour);
                            focus_segment(ui.ctx(), minute_id, &self.minute);
                        } else if backspace_pressed
                            && focused_before == Some(minute_id)
                            && minute_was_empty
                        {
                            focus_segment(ui.ctx(), hour_id, &self.hour);
                        }

                        let focused_after = ui.ctx().memory(|m| m.focused());
                        let focus_left_time = (hour_response.lost_focus()
                            || minute_response.lost_focus())
                            && focused_after != Some(hour_id)
                            && focused_after != Some(minute_id);
                        if focus_left_time
                            && parse_hour(&self.hour).is_some()
                            && self.minute.trim().is_empty()
                        {
                            self.minute = format_time_segment(0);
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

    fn step_hour(&mut self, dir: i32) {
        let current = parse_hour(&self.hour).unwrap_or(0);
        let next = (current as i32 + dir).rem_euclid(24) as u32;
        self.hour = format_time_segment(next);
        if self.minute.trim().is_empty() {
            self.minute = format_time_segment(0);
        }
    }

    fn step_minute(&mut self, dir: i32) {
        let current = parse_minute(&self.minute).unwrap_or(0);
        let next = (current as i32 + dir).rem_euclid(60) as u32;
        self.minute = format_time_segment(next);
        if self.hour.trim().is_empty() {
            self.hour = format_time_segment(0);
        }
    }
}

fn format_time_segment(value: u32) -> String {
    format!("{value:02}")
}

fn parse_hour(raw: &str) -> Option<u32> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 2 {
        return None;
    }
    trimmed.parse::<u32>().ok().filter(|&h| h <= 23)
}

fn normalize_hour(hour: &mut String) {
    if let Some(h) = parse_hour(hour) {
        *hour = format_time_segment(h);
    }
}

fn parse_minute(raw: &str) -> Option<u32> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 2 {
        return None;
    }
    trimmed.parse::<u32>().ok().filter(|&m| m <= 59)
}

fn normalize_minute(minute: &mut String) {
    if let Some(m) = parse_minute(minute) {
        *minute = format_time_segment(m);
    }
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

    #[test]
    fn time_input_hover_steppers_wrap_independently_per_segment_and_seed_empty() {
        let ctx = Context::default();
        ctx.enable_accesskit();
        super::super::configure(&ctx);
        let mut input = TimeInput::from_text("");
        let run = |input: &mut TimeInput, events: Vec<Event>| {
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 200.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    ui.add_space(32.0);
                    input.show(ui, "time");
                },
            );
            output.textures_delta.clear();
            output
        };

        let output = run(&mut input, vec![]);
        assert!(crate::test_support::find_control_rect(&output, "Increase Hour").is_none());
        assert!(crate::test_support::find_control_rect(&output, "Increase Minute").is_none());

        let hour_rect = crate::test_support::named_node_rect(&output, "Hour");
        let minute_rect = crate::test_support::named_node_rect(&output, "Minute");

        let output = run(&mut input, vec![Event::PointerMoved(hour_rect.center())]);
        let inc_hour = crate::test_support::control_rect(&output, "Increase Hour");
        let dec_hour = crate::test_support::control_rect(&output, "Decrease Hour");
        assert!(crate::test_support::find_control_rect(&output, "Increase Minute").is_none());

        run(
            &mut input,
            vec![
                Event::PointerMoved(dec_hour.center()),
                Event::PointerButton {
                    pos: dec_hour.center(),
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
        run(
            &mut input,
            vec![Event::PointerButton {
                pos: dec_hour.center(),
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            }],
        );
        assert_eq!(input.storage_text(), "23:00");

        run(
            &mut input,
            vec![
                Event::PointerMoved(inc_hour.center()),
                Event::PointerButton {
                    pos: inc_hour.center(),
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
        run(
            &mut input,
            vec![Event::PointerButton {
                pos: inc_hour.center(),
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            }],
        );
        assert_eq!(input.storage_text(), "00:00");

        let output = run(&mut input, vec![Event::PointerMoved(minute_rect.center())]);
        let dec_minute = crate::test_support::control_rect(&output, "Decrease Minute");
        let inc_minute = crate::test_support::control_rect(&output, "Increase Minute");
        assert!(crate::test_support::find_control_rect(&output, "Increase Hour").is_none());

        run(
            &mut input,
            vec![
                Event::PointerMoved(dec_minute.center()),
                Event::PointerButton {
                    pos: dec_minute.center(),
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
        run(
            &mut input,
            vec![Event::PointerButton {
                pos: dec_minute.center(),
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            }],
        );
        assert_eq!(input.storage_text(), "00:59");

        run(
            &mut input,
            vec![
                Event::PointerMoved(inc_minute.center()),
                Event::PointerButton {
                    pos: inc_minute.center(),
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
        run(
            &mut input,
            vec![Event::PointerButton {
                pos: inc_minute.center(),
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            }],
        );
        assert_eq!(input.storage_text(), "00:00");
    }

    #[test]
    fn time_input_keyboard_arrows_step_focused_segment_and_ignore_modifiers() {
        let ctx = Context::default();
        super::super::configure(&ctx);
        let mut input = TimeInput::from_text("09:00");
        let key_event = |key: Key, modifiers: Modifiers| Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers,
        };
        let run = |input: &mut TimeInput, events: Vec<Event>| {
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 200.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    input.show(ui, "time_kb");
                },
            );
            output.textures_delta.clear();
        };

        run(&mut input, vec![]);
        run(&mut input, vec![key_event(Key::Tab, Modifiers::NONE)]);
        run(&mut input, vec![]);
        run(&mut input, vec![key_event(Key::ArrowUp, Modifiers::SHIFT)]);
        assert_eq!(input.storage_text(), "09:00");

        run(&mut input, vec![key_event(Key::ArrowUp, Modifiers::NONE)]);
        assert_eq!(input.storage_text(), "10:00");

        run(&mut input, vec![key_event(Key::ArrowDown, Modifiers::NONE)]);
        assert_eq!(input.storage_text(), "09:00");
    }

    #[test]
    fn time_segments_normalize_on_blur_and_fill_empty_minute_when_leaving_field() {
        let ctx = Context::default();
        super::super::configure(&ctx);
        let mut input = TimeInput::from_text("");
        let key_event = |key: Key| Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        let run = |input: &mut TimeInput, events: Vec<Event>| {
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 200.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    input.show(ui, "time_norm");
                    let _ = ui.button("Outside");
                },
            );
            output.textures_delta.clear();
        };

        run(&mut input, vec![]);
        run(&mut input, vec![key_event(Key::Tab)]);
        run(&mut input, vec![]);
        run(&mut input, vec![Event::Text("1".into())]);
        run(&mut input, vec![key_event(Key::Tab)]);
        run(&mut input, vec![]);
        assert_eq!(input.hour, "01");
        assert_eq!(input.minute, "");

        run(&mut input, vec![Event::Text("5".into())]);
        run(&mut input, vec![key_event(Key::Tab)]);
        run(&mut input, vec![]);
        assert_eq!(input.hour, "01");
        assert_eq!(input.minute, "05");

        input = TimeInput::from_text("");
        run(&mut input, vec![]);
        run(&mut input, vec![key_event(Key::Tab)]);
        run(&mut input, vec![]);
        run(&mut input, vec![Event::Text("9".into())]);
        run(&mut input, vec![]);
        assert_eq!(input.hour, "09");
        assert_eq!(input.minute, "");
        run(&mut input, vec![key_event(Key::Tab)]);
        run(&mut input, vec![]);
        assert_eq!(input.hour, "09");
        assert_eq!(input.minute, "00");

        input = TimeInput {
            hour: "25".into(),
            minute: "75".into(),
        };
        run(&mut input, vec![]);
        run(&mut input, vec![key_event(Key::Tab)]);
        run(&mut input, vec![key_event(Key::Tab)]);
        run(&mut input, vec![key_event(Key::Tab)]);
        run(&mut input, vec![]);
        assert_eq!(input.hour, "25");
        assert_eq!(input.minute, "75");
    }
}
