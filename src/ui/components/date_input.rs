use super::{
    ACCENT, ButtonKind, CONTROL_RADIUS, ERROR_FILL, FIELD_STROKE, FOCUS, INK, LINE, MUTED,
    ON_ACCENT, PAPER, PICKER_GAP, PeriodAction, RED, SELECTION, action, digits_only, focus_radius,
    text_selection,
    period_action, picker_frame, strong_text, surface,
};
use crate::ui::motion;
use chrono::{Datelike, Duration, Local, Months, NaiveDate};
use eframe::egui::{
    text::{CCursor, CCursorRange},
    *,
};

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

pub(crate) struct DateInput {
    day: String,
    month: String,
    year: String,
    viewed_month: NaiveDate,
}

impl DateInput {
    pub(crate) fn new(date: NaiveDate) -> Self {
        let mut input = Self {
            day: String::new(),
            month: String::new(),
            year: String::new(),
            viewed_month: crate::model::month(date),
        };
        input.set(date);
        input
    }

    pub(crate) fn from_text(text: &str, today: NaiveDate) -> Self {
        if let Ok(date) = NaiveDate::parse_from_str(text.trim(), "%Y-%m-%d")
            && (1..=9999).contains(&date.year())
        {
            return Self::new(date);
        }
        let mut input = Self::new(today);
        let parts: Vec<_> = text.split('/').collect();
        if parts.len() == 3 {
            input.day = parts[0].into();
            input.month = parts[1].into();
            input.year = parts[2].into();
        } else {
            input.day = text.into();
            input.month.clear();
            input.year.clear();
        }
        input
    }

    pub(crate) fn storage_text(&self) -> String {
        self.value()
            .map(|date| date.to_string())
            .unwrap_or_else(|| format!("{}/{}/{}", self.day, self.month, self.year))
    }

    pub(crate) fn invalid_example() -> Self {
        let mut input = Self::new(Local::now().date_naive());
        input.day = "31".into();
        input.month = "Feb".into();
        input
    }

    pub(crate) fn value(&self) -> Option<NaiveDate> {
        let month = self
            .month
            .trim()
            .parse::<u32>()
            .ok()
            .filter(|month| (1..=12).contains(month))
            .or_else(|| {
                MONTHS
                    .iter()
                    .position(|month| month.eq_ignore_ascii_case(self.month.trim()))
                    .map(|index| index as u32 + 1)
            })?;
        let year = self
            .year
            .trim()
            .parse::<i32>()
            .ok()
            .filter(|year| (1..=9999).contains(year))?;
        NaiveDate::from_ymd_opt(year, month, self.day.trim().parse().ok()?)
    }

    fn set(&mut self, date: NaiveDate) {
        self.day = date.day().to_string();
        self.month = MONTHS[date.month0() as usize].into();
        self.year = date.year().to_string();
        self.viewed_month = crate::model::month(date);
    }

    pub(crate) fn show(&mut self, ui: &mut Ui, id: &str, today: NaiveDate) {
        self.show_with_overdue(ui, id, today, true);
    }

    pub(crate) fn show_with_overdue(
        &mut self,
        ui: &mut Ui,
        id: &str,
        today: NaiveDate,
        overdue_past: bool,
    ) {
        ui.push_id(id, |ui| {
            let before = self.value();
            let invalid = before.is_none();
            let popup_id = ui.make_persistent_id("calendar_popup");
            let frame = Frame::new()
                .fill(if invalid { ERROR_FILL } else { PAPER })
                .stroke(Stroke::new(1.0, if invalid { RED } else { FIELD_STROKE }))
                .corner_radius(CONTROL_RADIUS)
                .inner_margin(4)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        let day_id = ui.make_persistent_id("day");
                        let month_id = ui.make_persistent_id("month");
                        let year_id = ui.make_persistent_id("year");
                        let focused_before = ui.ctx().memory(|m| m.focused());
                        let (has_text_input, slash_pressed, backspace_pressed) =
                            ui.input(|input| {
                                let has_text = input.events.iter().any(|event| {
                                    matches!(
                                        event,
                                        Event::Text(_)
                                            | Event::Paste(_)
                                            | Event::Ime(ImeEvent::Commit(_))
                                    )
                                });
                                let slash =
                                    input.events.iter().any(
                                        |event| matches!(event, Event::Text(text) if text == "/"),
                                    ) || input.key_pressed(Key::Slash);
                                let backspace = input.key_pressed(Key::Backspace);
                                (has_text, slash, backspace)
                            });
                        let month_was_empty = self.month.is_empty();
                        let year_was_empty = self.year.is_empty();

                        if slash_pressed && focused_before == Some(month_id) {
                            ui.input_mut(|input| {
                                input.events.retain(
                                    |event| !matches!(event, Event::Text(text) if text == "/"),
                                );
                            });
                        }

                        let day_response =
                            segment(ui, day_id, true, "Day", &mut self.day, "DD", 44.0);
                        ui.colored_label(MUTED, "/");
                        let month_response =
                            segment(ui, month_id, false, "Month", &mut self.month, "MMM", 64.0);
                        ui.colored_label(MUTED, "/");
                        segment(ui, year_id, true, "Year", &mut self.year, "YYYY", 70.0);

                        if slash_pressed
                            && focused_before == Some(day_id)
                            && is_valid_day(&self.day)
                        {
                            focus_segment(ui.ctx(), month_id, &self.month);
                        } else if slash_pressed
                            && focused_before == Some(month_id)
                            && is_valid_month(&self.month)
                        {
                            normalize_month(&mut self.month);
                            focus_segment(ui.ctx(), year_id, &self.year);
                        } else if day_response.changed()
                            && has_text_input
                            && should_advance_day(&self.day)
                        {
                            focus_segment(ui.ctx(), month_id, &self.month);
                        } else if month_response.changed()
                            && has_text_input
                            && should_advance_month(&self.month)
                        {
                            normalize_month(&mut self.month);
                            focus_segment(ui.ctx(), year_id, &self.year);
                        } else if backspace_pressed
                            && focused_before == Some(year_id)
                            && year_was_empty
                        {
                            focus_segment(ui.ctx(), month_id, &self.month);
                        } else if backspace_pressed
                            && focused_before == Some(month_id)
                            && month_was_empty
                        {
                            focus_segment(ui.ctx(), day_id, &self.day);
                        } else if month_response.lost_focus() {
                            normalize_month(&mut self.month);
                        }

                        let button = action(ui, "  ", ButtonKind::Quiet)
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text("Choose Date from Calendar");
                        button.widget_info(|| {
                            WidgetInfo::labeled(
                                Role::Button,
                                ui.is_enabled(),
                                "Choose Date from Calendar",
                            )
                        });
                        let icon_color = motion::icon_colour(
                            ui.ctx(),
                            button.id.with("icon"),
                            button.hovered() || button.has_focus(),
                        );
                        super::icons::paint_scaled(
                            ui.painter(),
                            super::Icon::Calendar,
                            button.rect.center(),
                            1.45,
                            super::IconWeight::Regular,
                            icon_color,
                        );
                        button
                    })
                    .inner
                });
            let button = frame.inner;
            if self.value() != before
                && let Some(date) = self.value()
            {
                self.viewed_month = crate::model::month(date);
            }
            if button.clicked()
                && !Popup::is_id_open(ui.ctx(), popup_id)
                && let Some(date) = self.value()
            {
                self.viewed_month = crate::model::month(date);
            }
            let escape_pressed = ui.input(|input| input.key_pressed(Key::Escape));
            if let Some(popup) = Popup::menu(&button)
                .id(popup_id)
                .anchor(frame.response.rect)
                .gap(PICKER_GAP)
                .frame(picker_frame(ui).stroke(Stroke::new(1.0, LINE)))
                .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| self.calendar(ui, today))
            {
                super::keep_popup_above_modal(ui, popup_id);
                if popup.inner || (popup.response.should_close() && escape_pressed) {
                    button.request_focus();
                }
            }
            if let Some(date) = self.value() {
                super::date_caption_with_overdue(ui, date, Some(today), overdue_past);
            } else {
                super::balanced_label(
                    ui,
                    RichText::new("Enter a valid day, month and year (1–9999), or choose a date.")
                        .color(RED),
                );
            }
        });
    }

    fn calendar(&mut self, ui: &mut Ui, today: NaiveDate) -> bool {
        const GRID_WIDTH: f32 = 7.0 * 40.0 + 6.0 * 4.0;
        let mut picked = false;
        ui.allocate_ui_with_layout(
            vec2(GRID_WIDTH, super::ACTION_HEIGHT),
            Layout::left_to_right(Align::Center),
            |ui| {
                let previous = self
                    .viewed_month
                    .checked_sub_months(Months::new(1))
                    .filter(|date| date.year() >= 1);
                ui.add_enabled_ui(previous.is_some(), |ui| {
                    if period_action(
                        ui,
                        PeriodAction::Previous,
                        ButtonKind::Quiet,
                        "Previous Month",
                    )
                    .clicked()
                        && let Some(previous) = previous
                    {
                        self.viewed_month = previous;
                    }
                });
                let heading_width = (ui.available_width() - super::ACTION_HEIGHT - 10.0).max(1.0);
                ui.add_sized(
                    [heading_width, super::ACTION_HEIGHT],
                    Label::new(
                        strong_text(self.viewed_month.format("%B %Y").to_string(), 15.0).color(INK),
                    ),
                );
                let next = self
                    .viewed_month
                    .checked_add_months(Months::new(1))
                    .filter(|date| date.year() <= 9999);
                ui.add_enabled_ui(next.is_some(), |ui| {
                    if period_action(ui, PeriodAction::Next, ButtonKind::Quiet, "Next Month")
                        .clicked()
                        && let Some(next) = next
                    {
                        self.viewed_month = next;
                    }
                });
            },
        );
        let selected = self.value();
        let first = self.viewed_month
            - Duration::days(self.viewed_month.weekday().num_days_from_monday() as i64);
        Grid::new("calendar_grid")
            .spacing(vec2(4.0, 4.0))
            .show(ui, |ui| {
                for name in ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"] {
                    ui.add_sized(
                        [40.0, 26.0],
                        Label::new(RichText::new(name).color(MUTED).size(12.0)),
                    );
                }
                ui.end_row();
                for offset in 0..42 {
                    let date = first + Duration::days(offset);
                    let is_selected = selected == Some(date);
                    let is_today = date == today;
                    let fill = if is_selected {
                        SELECTION
                    } else if is_today {
                        ACCENT
                    } else {
                        Color32::TRANSPARENT
                    };
                    let color = if is_today && !is_selected {
                        ON_ACCENT
                    } else if date.month() == self.viewed_month.month() {
                        INK
                    } else {
                        MUTED
                    };

                    ui.push_id(date, |ui| {
                        ui.add_enabled_ui((1..=9999).contains(&date.year()), |ui| {
                            let response = surface(ui, fill, |ui| {
                                let label = if is_today {
                                    strong_text(date.day().to_string(), 15.0).color(color)
                                } else {
                                    RichText::new(date.day().to_string()).color(color)
                                };
                                ui.add_sized(
                                    [40.0, 36.0],
                                    Button::new(label).fill(Color32::TRANSPARENT),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand)
                            });
                            if is_today && is_selected {
                                ui.painter().rect_stroke(
                                    response.rect,
                                    CONTROL_RADIUS,
                                    Stroke::new(1.5, ACCENT),
                                    StrokeKind::Inside,
                                );
                            }
                            if response.clicked() {
                                self.set(date);
                                picked = true;
                                ui.close();
                            }
                        });
                    });
                    if offset % 7 == 6 {
                        ui.end_row();
                    }
                }
            });
        picked
    }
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

fn is_valid_day(day: &str) -> bool {
    day.trim()
        .parse::<u32>()
        .ok()
        .is_some_and(|day| (1..=31).contains(&day))
}

fn should_advance_day(day: &str) -> bool {
    let trimmed = day.trim();
    trimmed.len() == 2 && is_valid_day(trimmed)
}

fn parse_month(month: &str) -> Option<u32> {
    let trimmed = month.trim();
    trimmed
        .parse::<u32>()
        .ok()
        .filter(|month| (1..=12).contains(month))
        .or_else(|| {
            MONTHS
                .iter()
                .position(|name| name.eq_ignore_ascii_case(trimmed))
                .map(|index| index as u32 + 1)
        })
}

fn normalize_month(month: &mut String) {
    if let Some(m) = parse_month(month) {
        *month = MONTHS[(m - 1) as usize].into();
    }
}

fn is_valid_month(month: &str) -> bool {
    parse_month(month).is_some()
}

fn should_advance_month(month: &str) -> bool {
    let trimmed = month.trim();
    let is_two_digit_numeric = trimmed.len() == 2
        && trimmed
            .parse::<u32>()
            .ok()
            .is_some_and(|month| (1..=12).contains(&month));
    let is_three_letter_name =
        trimmed.len() == 3 && MONTHS.iter().any(|name| name.eq_ignore_ascii_case(trimmed));
    is_two_digit_numeric || is_three_letter_name
}

fn segment(
    ui: &mut Ui,
    widget_id: Id,
    numeric_only: bool,
    label: &str,
    value: &mut String,
    hint: &str,
    width: f32,
) -> WidgetAtomResponse {
    if numeric_only {
        digits_only(ui, widget_id);
    }
    let segment_radius = CONTROL_RADIUS.saturating_sub(4).max(2);
    let mut output = ui
        .scope(|ui| {
            ui.visuals_mut().selection.bg_fill = text_selection();
            ui.visuals_mut().selection.stroke = Stroke::new(0.0, INK);
            TextEdit::singleline(value)
                .id(widget_id)
                .frame(Frame::NONE)
                .align(Align2::CENTER_CENTER)
                .hint_text(hint)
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
    if output.response.gained_focus() {
        output.state.cursor.set_char_range(Some(CCursorRange::two(
            CCursor::new(0),
            CCursor::new(value.chars().count()),
        )));
        output.state.store(ui.ctx(), output.response.id);
    }
    output.response
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(input: &mut DateInput, ctx: &Context, events: Vec<Event>) -> FullOutput {
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900.0, 650.0))),
                events,
                ..Default::default()
            },
            |ui| {
                input.show(
                    ui,
                    "test_date",
                    NaiveDate::from_ymd_opt(2026, 11, 18).unwrap(),
                )
            },
        );
        output.textures_delta.clear();
        output
    }

    fn key(key: Key) -> Event {
        Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }
    }

    #[test]
    fn date_segments_validate_without_changing_invalid_text() {
        let mut input = DateInput::new(NaiveDate::from_ymd_opt(2026, 11, 18).unwrap());
        input.day = "29".into();
        input.month = "02".into();
        assert!(input.value().is_none());
        input.year = "2028".into();
        assert_eq!(input.value(), NaiveDate::from_ymd_opt(2028, 2, 29));
        input.month = "fEb".into();
        assert_eq!(input.value(), NaiveDate::from_ymd_opt(2028, 2, 29));
        for (day, month, year) in [
            ("31", "Feb", "2028"),
            ("311", "Nov", "2026"),
            ("20", "Nov", "10000"),
            ("", "Nov", "2026"),
            ("1", "13", "2026"),
            ("1", "Jan", "0"),
        ] {
            input.day = day.into();
            input.month = month.into();
            input.year = year.into();
            assert!(input.value().is_none());
            assert_eq!(
                (&*input.day, &*input.month, &*input.year),
                (day, month, year)
            );
        }
    }

    #[test]
    fn typing_and_calendar_selection_share_one_date() {
        let ctx = Context::default();
        super::super::configure(&ctx);
        let mut input = DateInput::new(NaiveDate::from_ymd_opt(2026, 11, 18).unwrap());
        frame(&mut input, &ctx, vec![]);
        frame(&mut input, &ctx, vec![key(Key::Tab)]);
        frame(&mut input, &ctx, vec![]);
        for (text, rejected) in [("20", Some("29d")), ("Feb", None), ("2028", Some("202x"))] {
            if let Some(rejected) = rejected {
                frame(&mut input, &ctx, vec![Event::Paste(rejected.into())]);
                assert!(input.value().is_some());
            }
            frame(&mut input, &ctx, vec![Event::Text(text.into())]);
            frame(&mut input, &ctx, vec![]);
        }
        assert_eq!(input.value(), NaiveDate::from_ymd_opt(2028, 2, 20));
        assert_eq!(
            input.viewed_month,
            NaiveDate::from_ymd_opt(2028, 2, 1).unwrap()
        );
        frame(&mut input, &ctx, vec![key(Key::Tab)]);
        frame(&mut input, &ctx, vec![key(Key::Enter)]);
        for _ in 0..20 {
            frame(&mut input, &ctx, vec![]);
        }
        let output = frame(&mut input, &ctx, vec![]);
        fn text_center(shape: &Shape, label: &str) -> Option<Pos2> {
            match shape {
                Shape::Text(text) if text.galley.text() == label => {
                    Some(text.pos + text.galley.size() / 2.0)
                }
                Shape::Vec(shapes) => shapes.iter().find_map(|shape| text_center(shape, label)),
                _ => None,
            }
        }
        let pos = output
            .shapes
            .iter()
            .find_map(|clipped| text_center(&clipped.shape, "29"))
            .expect("calendar should show February's leap day");
        assert!(
            output
                .shapes
                .iter()
                .all(|clipped| text_center(&clipped.shape, "Today").is_none()),
            "calendar popup should not show a Today button"
        );
        frame(&mut input, &ctx, vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            frame(
                &mut input,
                &ctx,
                vec![Event::PointerButton {
                    pos,
                    pressed,
                    button: PointerButton::Primary,
                    modifiers: Modifiers::NONE,
                }],
            );
        }
        assert_eq!(input.value(), NaiveDate::from_ymd_opt(2028, 2, 29));
        assert_eq!(
            (&*input.day, &*input.month, &*input.year),
            ("29", "Feb", "2028")
        );
    }

    #[test]
    fn calendar_popup_returns_focus_to_trigger_on_escape_and_selection() {
        fn text_center(shape: &Shape, label: &str) -> Option<Pos2> {
            match shape {
                Shape::Text(text) if text.galley.text() == label => {
                    Some(text.pos + text.galley.size() / 2.0)
                }
                Shape::Vec(shapes) => shapes.iter().find_map(|shape| text_center(shape, label)),
                _ => None,
            }
        }

        let ctx = Context::default();
        super::super::configure(&ctx);
        let mut input = DateInput::new(NaiveDate::from_ymd_opt(2026, 11, 18).unwrap());
        frame(&mut input, &ctx, vec![]);
        for _ in 0..4 {
            frame(&mut input, &ctx, vec![key(Key::Tab)]);
        }
        let button_id = ctx
            .memory(|m| m.focused())
            .expect("calendar trigger button should be focused");

        frame(&mut input, &ctx, vec![key(Key::Enter)]);
        frame(&mut input, &ctx, vec![]);
        assert!(Popup::is_any_open(&ctx));
        frame(&mut input, &ctx, vec![key(Key::Tab)]);
        frame(&mut input, &ctx, vec![]);
        assert_ne!(ctx.memory(|m| m.focused()), Some(button_id));

        frame(&mut input, &ctx, vec![key(Key::Escape)]);
        frame(&mut input, &ctx, vec![]);
        assert!(!Popup::is_any_open(&ctx));
        assert_eq!(ctx.memory(|m| m.focused()), Some(button_id));

        frame(&mut input, &ctx, vec![key(Key::Enter)]);
        frame(&mut input, &ctx, vec![]);
        let output = frame(&mut input, &ctx, vec![]);
        assert!(Popup::is_any_open(&ctx));
        let pos = output
            .shapes
            .iter()
            .find_map(|clipped| text_center(&clipped.shape, "15"))
            .expect("calendar should show day 15");
        frame(&mut input, &ctx, vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            frame(
                &mut input,
                &ctx,
                vec![Event::PointerButton {
                    pos,
                    pressed,
                    button: PointerButton::Primary,
                    modifiers: Modifiers::NONE,
                }],
            );
        }
        frame(&mut input, &ctx, vec![]);
        assert!(!Popup::is_any_open(&ctx));
        assert_eq!(input.value(), NaiveDate::from_ymd_opt(2026, 11, 15));
        assert_eq!(ctx.memory(|m| m.focused()), Some(button_id));
    }

    #[test]
    fn auto_advance_requires_two_digits_or_three_letter_month_and_stays_in_year() {
        let ctx = Context::default();
        super::super::configure(&ctx);
        let mut input = DateInput::new(NaiveDate::from_ymd_opt(2026, 11, 18).unwrap());
        frame(&mut input, &ctx, vec![]);
        frame(&mut input, &ctx, vec![key(Key::Tab)]);
        frame(&mut input, &ctx, vec![]);
        let day_id = ctx.memory(|m| m.focused()).expect("day should be focused");

        frame(&mut input, &ctx, vec![Event::Text("2".into())]);
        frame(&mut input, &ctx, vec![]);
        assert_eq!(ctx.memory(|m| m.focused()), Some(day_id));

        frame(&mut input, &ctx, vec![Event::Text("4".into())]);
        frame(&mut input, &ctx, vec![]);
        let month_id = ctx
            .memory(|m| m.focused())
            .expect("month should be focused");
        assert_ne!(month_id, day_id);
        assert_eq!(input.day, "24");

        frame(&mut input, &ctx, vec![Event::Text("0".into())]);
        frame(&mut input, &ctx, vec![]);
        assert_eq!(ctx.memory(|m| m.focused()), Some(month_id));

        frame(&mut input, &ctx, vec![Event::Text("5".into())]);
        frame(&mut input, &ctx, vec![]);
        let year_id = ctx.memory(|m| m.focused()).expect("year should be focused");
        assert_ne!(year_id, month_id);
        assert_eq!(input.month, "May");

        frame(&mut input, &ctx, vec![Event::Text("2029".into())]);
        frame(&mut input, &ctx, vec![]);
        assert_eq!(ctx.memory(|m| m.focused()), Some(year_id));
        assert_eq!(input.value(), NaiveDate::from_ymd_opt(2029, 5, 24));
    }

    #[test]
    fn slash_advances_valid_single_digit_segments_without_inserting_slash() {
        let ctx = Context::default();
        super::super::configure(&ctx);
        let mut input = DateInput::new(NaiveDate::from_ymd_opt(2026, 11, 18).unwrap());
        frame(&mut input, &ctx, vec![]);
        frame(&mut input, &ctx, vec![key(Key::Tab)]);
        frame(&mut input, &ctx, vec![]);
        let day_id = ctx.memory(|m| m.focused()).expect("day should be focused");

        frame(&mut input, &ctx, vec![Event::Text("4".into())]);
        frame(&mut input, &ctx, vec![]);
        assert_eq!(ctx.memory(|m| m.focused()), Some(day_id));

        frame(&mut input, &ctx, vec![Event::Text("/".into())]);
        frame(&mut input, &ctx, vec![]);
        let month_id = ctx
            .memory(|m| m.focused())
            .expect("month should be focused");
        assert_ne!(month_id, day_id);
        assert_eq!(input.day, "4");

        frame(&mut input, &ctx, vec![Event::Text("2".into())]);
        frame(&mut input, &ctx, vec![]);
        assert_eq!(ctx.memory(|m| m.focused()), Some(month_id));

        frame(&mut input, &ctx, vec![Event::Text("/".into())]);
        frame(&mut input, &ctx, vec![]);
        let year_id = ctx.memory(|m| m.focused()).expect("year should be focused");
        assert_ne!(year_id, month_id);
        assert_eq!(input.month, "Feb");
    }

    #[test]
    fn invalid_segments_do_not_advance_and_have_no_rail_boxes() {
        let ctx = Context::default();
        super::super::configure(&ctx);
        let mut input = DateInput::new(NaiveDate::from_ymd_opt(2026, 11, 18).unwrap());
        frame(&mut input, &ctx, vec![]);
        frame(&mut input, &ctx, vec![key(Key::Tab)]);
        frame(&mut input, &ctx, vec![]);
        let day_id = ctx.memory(|m| m.focused()).expect("day should be focused");

        frame(&mut input, &ctx, vec![Event::Text("32".into())]);
        let output = frame(&mut input, &ctx, vec![]);
        assert_eq!(ctx.memory(|m| m.focused()), Some(day_id));
        assert!(input.value().is_none());

        frame(&mut input, &ctx, vec![Event::Text("/".into())]);
        frame(&mut input, &ctx, vec![]);
        assert_eq!(ctx.memory(|m| m.focused()), Some(day_id));

        fn has_rect_fill(shape: &Shape, fill: Color32) -> bool {
            match shape {
                Shape::Rect(rect) => rect.fill == fill,
                Shape::Vec(shapes) => shapes.iter().any(|s| has_rect_fill(s, fill)),
                _ => false,
            }
        }
        assert!(
            output
                .shapes
                .iter()
                .any(|c| has_rect_fill(&c.shape, ERROR_FILL)),
            "invalid date input should render ERROR_FILL container"
        );
        assert!(
            output
                .shapes
                .iter()
                .all(|c| !has_rect_fill(&c.shape, super::super::RAIL)),
            "invalid date input should not render inner RAIL text-edit boxes"
        );
    }

    #[test]
    fn backspace_on_empty_segment_moves_focus_backward() {
        let ctx = Context::default();
        super::super::configure(&ctx);
        let mut input = DateInput::new(NaiveDate::from_ymd_opt(2026, 11, 18).unwrap());
        frame(&mut input, &ctx, vec![]);
        frame(&mut input, &ctx, vec![key(Key::Tab)]);
        frame(&mut input, &ctx, vec![]);
        let day_id = ctx.memory(|m| m.focused()).unwrap();
        frame(&mut input, &ctx, vec![key(Key::Tab)]);
        frame(&mut input, &ctx, vec![]);
        let month_id = ctx.memory(|m| m.focused()).unwrap();
        frame(&mut input, &ctx, vec![key(Key::Tab)]);
        frame(&mut input, &ctx, vec![]);
        let year_id = ctx.memory(|m| m.focused()).unwrap();

        frame(&mut input, &ctx, vec![key(Key::Backspace)]);
        frame(&mut input, &ctx, vec![]);
        assert_eq!(input.year, "");
        assert_eq!(ctx.memory(|m| m.focused()), Some(year_id));

        frame(&mut input, &ctx, vec![key(Key::Backspace)]);
        frame(&mut input, &ctx, vec![]);
        assert_eq!(ctx.memory(|m| m.focused()), Some(month_id));

        frame(&mut input, &ctx, vec![key(Key::Backspace)]);
        frame(&mut input, &ctx, vec![]);
        assert_eq!(input.month, "");
        assert_eq!(ctx.memory(|m| m.focused()), Some(month_id));

        frame(&mut input, &ctx, vec![key(Key::Backspace)]);
        frame(&mut input, &ctx, vec![]);
        assert_eq!(ctx.memory(|m| m.focused()), Some(day_id));
    }

    #[test]
    fn pasting_complete_valid_segment_auto_advances() {
        let ctx = Context::default();
        super::super::configure(&ctx);
        let mut input = DateInput::new(NaiveDate::from_ymd_opt(2026, 11, 18).unwrap());
        frame(&mut input, &ctx, vec![]);
        frame(&mut input, &ctx, vec![key(Key::Tab)]);
        frame(&mut input, &ctx, vec![]);
        let day_id = ctx.memory(|m| m.focused()).unwrap();

        frame(&mut input, &ctx, vec![Event::Paste("24".into())]);
        frame(&mut input, &ctx, vec![]);
        let month_id = ctx.memory(|m| m.focused()).unwrap();
        assert_ne!(month_id, day_id);

        frame(&mut input, &ctx, vec![Event::Paste("Mar".into())]);
        frame(&mut input, &ctx, vec![]);
        let year_id = ctx.memory(|m| m.focused()).unwrap();
        assert_ne!(year_id, month_id);
        assert_eq!(input.value(), NaiveDate::from_ymd_opt(2026, 3, 24));
    }
}
