//! One date value, edited by segments or a calendar popup.
use super::{
    ACCENT, ButtonKind, CONTROL_RADIUS, ERROR_FILL, FIELD_STROKE, ICON_STROKE_REGULAR, INK, LINE,
    MUTED, ON_ACCENT, PAPER, PICKER_GAP, PeriodAction, RED, SELECTION, action, digits_only,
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
                        segment(ui, "day", "Day", &mut self.day, "DD", 44.0);
                        ui.colored_label(MUTED, "/");
                        segment(ui, "month", "Month", &mut self.month, "MMM", 64.0);
                        ui.colored_label(MUTED, "/");
                        segment(ui, "year", "Year", &mut self.year, "YYYY", 70.0);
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
                        let icon = Rect::from_center_size(button.rect.center(), vec2(17.0, 16.0));
                        let icon_color = motion::icon_colour(
                            ui.ctx(),
                            button.id.with("icon"),
                            button.hovered() || button.has_focus(),
                        );
                        let stroke = Stroke::new(ICON_STROKE_REGULAR, icon_color);
                        ui.painter().add(Shape::closed_line(
                            vec![
                                icon.left_top(),
                                icon.right_top(),
                                icon.right_bottom(),
                                icon.left_bottom(),
                            ],
                            stroke,
                        ));
                        ui.painter().line_segment(
                            [
                                icon.left_top() + vec2(0.0, 5.0),
                                icon.right_top() + vec2(0.0, 5.0),
                            ],
                            stroke,
                        );
                        for x in [4.0, 12.0] {
                            ui.painter().line_segment(
                                [
                                    icon.left_top() + vec2(x, -2.0),
                                    icon.left_top() + vec2(x, 2.0),
                                ],
                                stroke,
                            );
                        }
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
                super::date_caption(ui, date, Some(today));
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
                    // A date has one selection marker: its background tint.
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

fn segment(ui: &mut Ui, id: &str, label: &str, value: &mut String, hint: &str, width: f32) {
    let widget_id = ui.make_persistent_id(id);
    if matches!(id, "day" | "year") {
        digits_only(ui, widget_id);
    }
    let mut output = TextEdit::singleline(value)
        .id(widget_id)
        .hint_text(hint)
        .desired_width(width)
        .margin(vec2(8.0, 9.0))
        .show(ui);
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
        for (text, rejected) in [("20", Some("29d")), ("Feb", None), ("2028", Some("202x"))] {
            frame(&mut input, &ctx, vec![key(Key::Tab)]);
            frame(&mut input, &ctx, vec![]);
            if let Some(rejected) = rejected {
                frame(&mut input, &ctx, vec![Event::Paste(rejected.into())]);
                assert!(input.value().is_some());
            }
            frame(&mut input, &ctx, vec![Event::Text(text.into())]);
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

        // Open with Enter, move focus inside the popup, then close with Escape.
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

        // Reopen with Enter (confirming focus returned), then pick a date.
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
}
